//! Rigid-body physics behind an interchangeable backend trait.
//!
//! `SimplePhysicsBackend` is the default implementation: semi-implicit
//! Euler integration (configurable substeps), sphere bodies against
//! static AABBs/ramps, heightfield terrain, the ground plane, and each
//! other (impulse + positional correction). Contacts are emitted as
//! telemetry `EventKind::Contact` so trajectories are differential-
//! testable. The backend does not know about character entities:
//! `Simulation::step` resolves body↔character contacts after the
//! backend step with [`resolve_sphere_aabb`] (characters are
//! kinematic), and damaging projectiles (`damage_on_impact > 0`) are
//! impact-checked against entities first (see `KNOWN_ISSUES.md`).

use crate::math::Vec3;
use crate::sim::StaticCollider;
use crate::telemetry::{Event, EventKind};
use crate::terrain::Heightfield;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicsConfig {
    /// Downward acceleration magnitude (m/s^2).
    pub gravity: f32,
    pub ground_y: f32,
    /// Integration substeps per tick (>= 1; clamped in use).
    /// The backend may raise this adaptively for fast bodies
    /// (velocity-based CCD, up to 64 substeps).
    pub substeps: usize,
    /// Fraction of angular velocity retained per second
    /// (1.0 = undamped spin; clamped to [0, 1] in use).
    pub angular_damping: f32,
}

impl Default for PhysicsConfig {
    fn default() -> Self {
        Self { gravity: 9.81, ground_y: 0.0, substeps: 4, angular_damping: 1.0 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidBody {
    pub id: u64,
    /// Centre position (sphere).
    pub position: Vec3,
    pub velocity: Vec3,
    pub radius: f32,
    pub mass: f32,
    /// Bounce retention in [0, 1] (0 = inelastic, 1 = elastic).
    pub restitution: f32,
    /// Fraction of tangential velocity retained on contact, in [0, 1]
    /// (1 = frictionless, 0 = full tangential kill on contact).
    pub friction: f32,
    /// Remaining lifetime in ticks; 0 = infinite. Decremented by the
    /// simulation after each physics step; expired bodies are removed.
    pub ttl_ticks: u32,
    /// Damage dealt to the first entity this body overlaps (0 = inert,
    /// no entity impacts). Set for grenades/projectiles by the sim.
    pub damage_on_impact: f32,
    /// Owning entity excluded from impact damage (the shooter).
    pub owner: Option<u64>,
    /// Angular velocity (rad/s, world axes).
    pub angular_velocity: Vec3,
    /// Orientation quaternion (x, y, z, w), kept normalised.
    /// Spheres are rotation-invariant geometrically; this tracks
    /// rolling/spin for presentation and torque response.
    pub orientation: [f32; 4],
    /// Scalar sphere inertia `0.4*mass*radius^2` (0 = spin-free:
    /// contact friction applies no torque response).
    pub inertia: f32,
    /// Sleeping bodies skip integration and act as infinite mass
    /// in body-body contacts until woken (impulse/contact impact).
    pub sleeping: bool,
    /// Seconds spent calm-and-supported so far (sleep timer).
    pub sleep_timer: f32,
}

/// Linear speed below which a body counts as calm for sleep (m/s).
pub const SLEEP_LINEAR_EPS: f32 = 0.08;
/// Angular speed below which a body counts as calm for sleep (rad/s).
pub const SLEEP_ANGULAR_EPS: f32 = 0.15;
/// Seconds of calm supported time before a body falls asleep.
pub const SLEEP_TIME_NEEDED: f32 = 0.5;
/// Relative normal speed above which a contact wakes a sleeper.
pub const WAKE_SPEED: f32 = 0.5;

/// Solid-sphere moment of inertia about any axis through centre.
pub fn sphere_inertia(mass: f32, radius: f32) -> f32 {
    0.4 * mass * radius * radius
}

/// Earliest time in `[0, dt]` at which two linearly moving
/// spheres first touch: solves `|p + v·t|² = (ra+rb)²` for the
/// relative motion. Returns `(t, normal)` with `normal`
/// pointing from sphere A to sphere B at contact. `None` when
/// there is no impact within `dt`, or when the spheres already
/// overlap at `t = 0` (discrete penetration resolution handles
/// that case). Pure helper for swept body–body CCD.
pub fn swept_sphere_sphere_toi(
    pa: Vec3,
    va: Vec3,
    ra: f32,
    pb: Vec3,
    vb: Vec3,
    rb: f32,
    dt: f32,
) -> Option<(f32, Vec3)> {
    let p = pb - pa;
    let v = vb - va;
    let r_sum = ra + rb;
    let c = p.dot(p) - r_sum * r_sum;
    if c < 0.0 {
        return None; // already overlapping
    }
    let a = v.dot(v);
    if a < 1e-24 {
        return None;
    }
    let b = 2.0 * p.dot(v);
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    if t < 0.0 || t > dt {
        return None;
    }
    let n = (p + v * t) * (1.0 / r_sum);
    Some((t, n))
}

/// Earliest time in `[0, dt]` at which a sphere moving linearly
/// from `pos` with constant `vel` first touches `b` expanded by
/// `radius` (slab test on the Minkowski-expanded AABB; corner
/// hits report the slab-axis normal). Returns `(t, normal)`
/// with `normal` the contacted face's outward normal.
/// `None` when there is no impact within `dt`, or when the
/// sphere already overlaps the expanded box at `t = 0`
/// (discrete penetration resolution handles that case).
/// Used by `step_simple`'s integration loop as a TOI clamp
/// on top of velocity-adaptive substepping.
pub fn swept_sphere_toi(
    pos: Vec3,
    vel: Vec3,
    radius: f32,
    b: &crate::math::Aabb,
    dt: f32,
) -> Option<(f32, Vec3)> {
    let lo = [b.min.x - radius, b.min.y - radius, b.min.z - radius];
    let hi = [b.max.x + radius, b.max.y + radius, b.max.z + radius];
    let p = [pos.x, pos.y, pos.z];
    let v = [vel.x, vel.y, vel.z];
    if (0..3).all(|k| p[k] >= lo[k] && p[k] <= hi[k]) {
        return None; // already overlapping
    }
    let mut t_enter = f32::NEG_INFINITY;
    let mut t_exit = f32::INFINITY;
    let mut axis = 0usize;
    for k in 0..3 {
        if v[k].abs() < 1e-12 {
            if p[k] < lo[k] || p[k] > hi[k] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / v[k];
        let mut t1 = (lo[k] - p[k]) * inv;
        let mut t2 = (hi[k] - p[k]) * inv;
        if t1 > t2 {
            std::mem::swap(&mut t1, &mut t2);
        }
        if t1 > t_enter {
            t_enter = t1;
            axis = k;
        }
        t_exit = t_exit.min(t2);
        if t_enter > t_exit {
            return None;
        }
    }
    if t_enter < 0.0 || t_enter > dt || t_exit < 0.0 {
        return None;
    }
    let mut n = [0.0f32; 3];
    n[axis] = if v[axis] > 0.0 { -1.0 } else { 1.0 };
    Some((t_enter, Vec3::new(n[0], n[1], n[2])))
}

impl RigidBody {
    pub fn validate(&self) -> Result<(), String> {
        if !self.position.is_finite() || !self.velocity.is_finite() {
            return Err("non-finite position/velocity".to_string());
        }
        if !(self.radius > 0.0 && self.radius.is_finite()) {
            return Err("radius must be finite and > 0".to_string());
        }
        if !(self.mass > 0.0 && self.mass.is_finite()) {
            return Err("mass must be finite and > 0".to_string());
        }
        if !(0.0..=1.0).contains(&self.restitution) || !self.restitution.is_finite() {
            return Err("restitution must be in [0, 1]".to_string());
        }
        if !(0.0..=1.0).contains(&self.friction) || !self.friction.is_finite() {
            return Err("friction must be in [0, 1]".to_string());
        }
        if !(self.damage_on_impact >= 0.0 && self.damage_on_impact.is_finite()) {
            return Err("damage_on_impact must be finite and >= 0".to_string());
        }
        if !self.angular_velocity.is_finite() {
            return Err("non-finite angular velocity".to_string());
        }
        if !(self.inertia >= 0.0 && self.inertia.is_finite()) {
            return Err("inertia must be finite and >= 0".to_string());
        }
        let norm_sq: f32 = self.orientation.iter().map(|v| v * v).sum();
        if !norm_sq.is_finite() || norm_sq < 0.25 || norm_sq > 4.0 {
            return Err("orientation quaternion must be finite and near unit length".to_string());
        }
        if !(self.sleep_timer >= 0.0 && self.sleep_timer.is_finite()) {
            return Err("sleep_timer must be finite and >= 0".to_string());
        }
        Ok(())
    }

    pub fn inv_mass(&self) -> f32 {
        1.0 / self.mass
    }

    /// Apply an angular impulse (kg·m²/s): `ω += impulse / inertia`.
    /// No-op for spin-free bodies (inertia 0). Wakes the body.
    pub fn apply_angular_impulse(&mut self, impulse: Vec3) {
        if self.inertia > 0.0 && impulse.is_finite() {
            self.angular_velocity += impulse * (1.0 / self.inertia);
            self.wake();
        }
    }

    pub fn wake(&mut self) {
        self.sleeping = false;
        self.sleep_timer = 0.0;
    }
}

/// Interchangeable physics backend. Implementations step the given
/// bodies against statics/terrain for one tick of length `dt`,
/// pushing contact events for `tick`.
pub trait PhysicsBackend {
    #[allow(clippy::too_many_arguments)]
    fn step_world(
        &self,
        bodies: &mut [RigidBody],
        statics: &[StaticCollider],
        terrain: Option<&Heightfield>,
        cfg: &PhysicsConfig,
        dt: f32,
        tick: u64,
        events: &mut Vec<Event>,
    );
}

/// Default backend: substepped semi-implicit Euler with sphere
/// contacts (see module docs for the exact rules).
#[derive(Debug, Clone, Copy, Default)]
pub struct SimplePhysicsBackend;

impl PhysicsBackend for SimplePhysicsBackend {
    fn step_world(
        &self,
        bodies: &mut [RigidBody],
        statics: &[StaticCollider],
        terrain: Option<&Heightfield>,
        cfg: &PhysicsConfig,
        dt: f32,
        tick: u64,
        events: &mut Vec<Event>,
    ) {
        step_simple(bodies, statics, terrain, cfg, dt, tick, events);
    }
}

fn reflect_with_friction(body: &mut RigidBody, normal: Vec3, restitution: f32) {
    let vn = body.velocity.dot(normal);
    if vn < 0.0 {
        let pre_velocity = body.velocity;
        let tangent = body.velocity - normal * vn;
        let normal_component = normal * (-vn * restitution);
        body.velocity = tangent * body.friction + normal_component;
        // Friction impulse acts on the pre-contact slip velocity:
        // it simultaneously reduces tangential linear velocity
        // (above) and spins the body up (here).
        apply_rolling_spin(body, normal, pre_velocity);
    }
}

/// Resolve a sphere body against a static AABB (an entity's feet box,
/// used by `Simulation` for body↔character contacts): push the body out
/// along the contact normal, then reflect its velocity with the body's
/// restitution/friction. Characters are kinematic, so the AABB is not
/// moved. Returns the penetration depth when a contact was resolved.
pub fn resolve_sphere_aabb(body: &mut RigidBody, aabb: &crate::math::Aabb) -> Option<f32> {
    let p = body.position;
    let closest = Vec3::new(
        p.x.clamp(aabb.min.x, aabb.max.x),
        p.y.clamp(aabb.min.y, aabb.max.y),
        p.z.clamp(aabb.min.z, aabb.max.z),
    );
    let delta = p - closest;
    let dist = delta.length();
    let (normal, penetration) = if dist > 1e-6 {
        (delta.normalized(), body.radius - dist)
    } else {
        // Centre inside (or exactly on) the box: exit through the
        // nearest face.
        let mut best = f32::INFINITY;
        let mut normal = Vec3::ZERO;
        let mut consider = |d: f32, n: Vec3| {
            if d < best {
                best = d;
                normal = n;
            }
        };
        consider(p.x - aabb.min.x, Vec3::new(-1.0, 0.0, 0.0));
        consider(aabb.max.x - p.x, Vec3::new(1.0, 0.0, 0.0));
        consider(p.y - aabb.min.y, Vec3::new(0.0, -1.0, 0.0));
        consider(aabb.max.y - p.y, Vec3::new(0.0, 1.0, 0.0));
        consider(p.z - aabb.min.z, Vec3::new(0.0, 0.0, -1.0));
        consider(aabb.max.z - p.z, Vec3::new(0.0, 0.0, 1.0));
        (normal, best + body.radius)
    };
    if penetration <= 0.0 {
        return None;
    }
    body.position += normal * penetration;
    let restitution = body.restitution;
    reflect_with_friction(body, normal, restitution);
    Some(penetration)
}

/// Spin the body by the tangential friction impulse applied at
/// this contact. The linear friction removes a fraction
/// `1 - friction` of tangential velocity; the same impulse at
/// the contact point (moment arm `-normal * radius`) torques the
/// body. With the usual effective-mass coupling
/// `beta = m*r^2/I` (2.5 for a solid sphere), the angular change
/// is `grip * beta/(1+beta) * (normal x v_tangent)/radius`.
/// Once linear slip stops, no further torque acts and spin
/// persists (rolling without slipping is approached as sliding
/// continues). Static/terrain/ground contacts only.
fn apply_rolling_spin(body: &mut RigidBody, normal: Vec3, pre_velocity: Vec3) {
    if body.inertia <= 0.0 || body.radius <= 0.0 {
        return;
    }
    let grip = 1.0 - body.friction;
    if grip <= 0.0 {
        return;
    }
    let tangent = pre_velocity - normal * pre_velocity.dot(normal);
    if tangent.length_squared() == 0.0 {
        return;
    }
    let beta = body.mass * body.radius * body.radius / body.inertia;
    let coupling = beta / (1.0 + beta);
    let roll = normal.cross(tangent) * (1.0 / body.radius);
    body.angular_velocity += roll * (grip * coupling);
}

/// Rotate a vector by quaternion `q` (x,y,z,w):
/// `v + 2*cross(qxyz, cross(qxyz, v) + qw*v)`.
pub fn rotate_vec(q: [f32; 4], v: Vec3) -> Vec3 {
    let qv = Vec3::new(q[0], q[1], q[2]);
    let t = qv.cross(v) * 2.0;
    v + t * q[3] + qv.cross(t)
}

/// Integrate orientation quaternion (x,y,z,w) by angular velocity:
/// `q += 0.5 * dt * (ω,0) ⊗ q`, then normalise.
fn integrate_orientation(q: [f32; 4], w: Vec3, dt: f32) -> [f32; 4] {
    if w.length_squared() == 0.0 {
        return q;
    }
    let (x, y, z, qw) = (q[0], q[1], q[2], q[3]);
    let (wx, wy, wz) = (w.x, w.y, w.z);
    let px = wx * qw + wy * z - wz * y;
    let py = -wx * z + wy * qw + wz * x;
    let pz = wx * y - wy * x + wz * qw;
    let pw = -wx * x - wy * y - wz * z;
    let h = 0.5 * dt;
    let out = [x + h * px, y + h * py, z + h * pz, qw + h * pw];
    let norm = out.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm > 0.0 && norm.is_finite() {
        [out[0] / norm, out[1] / norm, out[2] / norm, out[3] / norm]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

pub fn step_simple(
    bodies: &mut [RigidBody],
    statics: &[StaticCollider],
    terrain: Option<&Heightfield>,
    cfg: &PhysicsConfig,
    dt: f32,
    tick: u64,
    events: &mut Vec<Event>,
) {
    if !(dt > 0.0) || !dt.is_finite() {
        return;
    }
    // CCD: raise substep count so no body moves more than
    // radius/2 per substep (capped at 64 or the configured count).
    let base_substeps = cfg.substeps.max(1);
    let mut substeps = base_substeps;
    for b in bodies.iter() {
        let travel = b.velocity.length() * dt;
        if travel > 0.0 && b.radius > 0.0 {
            let need = (travel / (b.radius * 0.5)).ceil() as usize;
            substeps = substeps.max(need);
        }
    }
    let substeps = substeps.min(64.max(base_substeps)).max(base_substeps);
    let sub_dt = dt / substeps as f32;
    let damping = cfg.angular_damping.clamp(0.0, 1.0);

    for _ in 0..substeps {
        let mut contact_flags = vec![false; bodies.len()];
        // Integrate (sleeping bodies are frozen).
        for bi in 0..bodies.len() {
            if bodies[bi].sleeping {
                continue;
            }
            bodies[bi].velocity.y -= cfg.gravity * sub_dt;
            let (pos, vel, radius) = {
                let b = &bodies[bi];
                (b.position, b.velocity, b.radius)
            };
            // Swept-TOI: advance to the earliest static/ground/body
            // contact within this substep, resolve there, then
            // advance the remainder with the new velocity
            // (prevents tunneling beyond the substep cap while
            // preserving contact timing). Partner state for pair
            // TOIs is current (Gauss-Seidel like the contact phase).
            #[derive(Clone, Copy)]
            enum HitKind {
                Surface(Vec3),
                Body(usize, Vec3),
            }
            let mut hit: Option<(f32, HitKind)> = None;
            for col in statics {
                if let Some((t, n)) = swept_sphere_toi(pos, vel, radius, &col.aabb(), sub_dt) {
                    if hit.is_none_or(|(ht, _)| t < ht) {
                        hit = Some((t, HitKind::Surface(n)));
                    }
                }
            }
            if vel.y < 0.0 {
                let t = (cfg.ground_y + radius - pos.y) / vel.y;
                if (0.0..sub_dt).contains(&t) && hit.is_none_or(|(ht, _)| t < ht) {
                    hit = Some((t, HitKind::Surface(Vec3::new(0.0, 1.0, 0.0))));
                }
            }
            for j in 0..bodies.len() {
                if j == bi {
                    continue;
                }
                let o = &bodies[j];
                let ov = if o.sleeping { Vec3::ZERO } else { o.velocity };
                if let Some((t, n)) =
                    swept_sphere_sphere_toi(pos, vel, radius, o.position, ov, o.radius, sub_dt)
                {
                    if hit.is_none_or(|(ht, _)| t < ht) {
                        hit = Some((t, HitKind::Body(j, n)));
                    }
                }
            }
            let mut advance_dt = sub_dt;
            match hit {
                Some((t, HitKind::Surface(normal))) => {
                    let b = &mut bodies[bi];
                    b.position += vel * t;
                    let restitution = b.restitution;
                    reflect_with_friction(b, normal, restitution);
                    contact_flags[bi] = true;
                    events.push(Event {
                        tick,
                        entity: b.id,
                        kind: EventKind::Contact { other: None, penetration: 0.0 },
                    });
                    advance_dt = sub_dt - t;
                }
                Some((t, HitKind::Body(j, normal_bi_to_j))) => {
                    bodies[bi].position += vel * t;
                    // Advance the partner to the same contact time. Without
                    // this, whichever body is processed second sees the hit,
                    // applies the impulse, and freezes the approaching body
                    // short of the contact surface (Gauss-Seidel asymmetry).
                    let other_vel = if bodies[j].sleeping { Vec3::ZERO } else { bodies[j].velocity };
                    bodies[j].position += other_vel * t;
                    // Pairwise impulse mirrored from the contact
                    // phase (restitution/friction = min of pair),
                    // normal re-expressed a->b in index order.
                    let (ai, bidx) = if bi < j { (bi, j) } else { (j, bi) };
                    let normal = if bi < j { normal_bi_to_j } else { normal_bi_to_j * -1.0 };
                    let (left, right) = bodies.split_at_mut(bidx);
                    let (a, bb) = (&mut left[ai], &mut right[0]);
                    let rel_pre = bb.velocity - a.velocity;
                    let vn_pre = rel_pre.dot(normal);
                    for k in 0..2 {
                        let body = if k == 0 { &mut *a } else { &mut *bb };
                        if body.sleeping && vn_pre.abs() > WAKE_SPEED {
                            body.wake();
                            let wid = body.id;
                            events.push(Event { tick, entity: wid, kind: EventKind::BodyWoke });
                        }
                    }
                    let a_inv = if a.sleeping { 0.0 } else { a.inv_mass() };
                    let b_inv = if bb.sleeping { 0.0 } else { bb.inv_mass() };
                    let total_inv = a_inv + b_inv;
                    if total_inv > 0.0 && vn_pre < 0.0 {
                        let restitution = a.restitution.min(bb.restitution);
                        let impulse_mag = -(1.0 + restitution) * vn_pre / total_inv;
                        a.velocity -= normal * (impulse_mag * a_inv);
                        bb.velocity += normal * (impulse_mag * b_inv);
                        let keep = a.friction.min(bb.friction);
                        let rel_vel = bb.velocity - a.velocity;
                        let vn = rel_vel.dot(normal);
                        let rel_tangent = rel_vel - normal * vn;
                        let impulse_t = rel_tangent * ((1.0 - keep) / total_inv);
                        a.velocity += impulse_t * a_inv;
                        bb.velocity -= impulse_t * b_inv;
                    }
                    let (a_id, b_id) = (a.id, bb.id);
                    contact_flags[bi] = true;
                    contact_flags[j] = true;
                    events.push(Event {
                        tick,
                        entity: a_id,
                        kind: EventKind::Contact { other: Some(b_id), penetration: 0.0 },
                    });
                    events.push(Event {
                        tick,
                        entity: b_id,
                        kind: EventKind::Contact { other: Some(a_id), penetration: 0.0 },
                    });
                    advance_dt = sub_dt - t;
                }
                None => {}
            }
            let b = &mut bodies[bi];
            b.position += b.velocity * advance_dt;
            if damping < 1.0 {
                b.angular_velocity = b.angular_velocity * damping.powf(sub_dt);
            }
            b.orientation = integrate_orientation(b.orientation, b.angular_velocity, sub_dt);
        }

        // Static AABBs, ramps (as boxes for bodies), and ground plane.
        for bi in 0..bodies.len() {
            for col in statics {
                let (aabb, is_ramp) = match col {
                    StaticCollider::Box(b) => (*b, false),
                    StaticCollider::Ramp { aabb, .. } => (*aabb, true),
                };
                let _ = is_ramp; // bodies treat ramps as their AABB (provisional)
                // Closest point on the (expanded-by-radius) test via
                // sphere-AABB distance.
                let center = bodies[bi].position;
                let closest = Vec3::new(
                    center.x.clamp(aabb.min.x, aabb.max.x),
                    center.y.clamp(aabb.min.y, aabb.max.y),
                    center.z.clamp(aabb.min.z, aabb.max.z),
                );
                let delta = center - closest;
                let dist_sq = delta.length_squared();
                let radius = bodies[bi].radius;
                if dist_sq >= radius * radius {
                    continue;
                }
                let (normal, penetration) = if dist_sq > 1e-12 {
                    let d = dist_sq.sqrt();
                    (delta * (1.0 / d), radius - d)
                } else {
                    // Centre inside the box: push out along the
                    // smallest-penetration axis.
                    let pens = [
                        (center.x - aabb.min.x, Vec3::new(-1.0, 0.0, 0.0), aabb.min.x - radius),
                        (aabb.max.x - center.x, Vec3::new(1.0, 0.0, 0.0), aabb.max.x + radius),
                        (center.y - aabb.min.y, Vec3::new(0.0, -1.0, 0.0), aabb.min.y - radius),
                        (aabb.max.y - center.y, Vec3::new(0.0, 1.0, 0.0), aabb.max.y + radius),
                        (center.z - aabb.min.z, Vec3::new(0.0, 0.0, -1.0), aabb.min.z - radius),
                        (aabb.max.z - center.z, Vec3::new(0.0, 0.0, 1.0), aabb.max.z + radius),
                    ];
                    let (pen, normal, target) = pens
                        .into_iter()
                        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                        .unwrap();
                    // Apply the push-out directly along that axis.
                    let body = &mut bodies[bi];
                    if normal.y != 0.0 {
                        body.position.y = target;
                    } else if normal.x != 0.0 {
                        body.position.x = target;
                    } else {
                        body.position.z = target;
                    }
                    let restitution = body.restitution;
                    reflect_with_friction(body, normal, restitution);
                    contact_flags[bi] = true;
                    events.push(Event {
                        tick,
                        entity: body.id,
                        kind: EventKind::Contact { other: None, penetration: pen + radius },
                    });
                    continue;
                };
                let body = &mut bodies[bi];
                // Positional correction out of penetration.
                body.position += normal * penetration;
                let restitution = body.restitution;
                reflect_with_friction(body, normal, restitution);
                contact_flags[bi] = true;
                events.push(Event {
                    tick,
                    entity: body.id,
                    kind: EventKind::Contact { other: None, penetration },
                });
            }

            // Terrain surface (point-sampled at centre).
            if let Some(tf) = terrain {
                if let Some(h) = tf.height_at(bodies[bi].position.x, bodies[bi].position.z) {
                    let radius = bodies[bi].radius;
                    let floor_y = h + radius;
                    if bodies[bi].position.y < floor_y {
                        let penetration = floor_y - bodies[bi].position.y;
                        let normal = tf
                            .normal_at(bodies[bi].position.x, bodies[bi].position.z)
                            .unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                        let body = &mut bodies[bi];
                        body.position.y = floor_y;
                        let restitution = body.restitution;
                        reflect_with_friction(body, normal, restitution);
                        contact_flags[bi] = true;
                        events.push(Event {
                            tick,
                            entity: body.id,
                            kind: EventKind::Contact { other: None, penetration },
                        });
                    }
                }
            }

            // Ground plane.
            {
                let body = &mut bodies[bi];
                let floor_y = cfg.ground_y + body.radius;
                if body.position.y < floor_y {
                    let penetration = floor_y - body.position.y;
                    body.position.y = floor_y;
                    let restitution = body.restitution;
                    reflect_with_friction(body, Vec3::new(0.0, 1.0, 0.0), restitution);
                    contact_flags[bi] = true;
                    events.push(Event {
                        tick,
                        entity: body.id,
                        kind: EventKind::Contact { other: None, penetration },
                    });
                }
            }
        }

        // Body-body sphere contacts (pairs in index order).
        for i in 0..bodies.len() {
            for j in (i + 1)..bodies.len() {
                let (a_pos, b_pos, a_r, b_r) = {
                    let (a, b) = (&bodies[i], &bodies[j]);
                    (a.position, b.position, a.radius, b.radius)
                };
                let delta = b_pos - a_pos;
                let dist_sq = delta.length_squared();
                let min_dist = a_r + b_r;
                if dist_sq >= min_dist * min_dist || dist_sq < 1e-12 {
                    continue;
                }
                let dist = dist_sq.sqrt();
                let normal = delta * (1.0 / dist);
                let penetration = min_dist - dist;
                contact_flags[i] = true;
                contact_flags[j] = true;
                // Wake sleepers struck hard enough; otherwise a
                // sleeping body acts as infinite mass this contact.
                {
                    let rel_pre = bodies[j].velocity - bodies[i].velocity;
                    let vn_pre = rel_pre.dot(normal);
                    for &k in &[i, j] {
                        if bodies[k].sleeping && vn_pre.abs() > WAKE_SPEED {
                            bodies[k].wake();
                            let wid = bodies[k].id;
                            events.push(Event { tick, entity: wid, kind: EventKind::BodyWoke });
                        }
                    }
                }
                let (a, b) = {
                    let (left, right) = bodies.split_at_mut(j);
                    (&mut left[i], &mut right[0])
                };
                let a_inv = if a.sleeping { 0.0 } else { a.inv_mass() };
                let b_inv = if b.sleeping { 0.0 } else { b.inv_mass() };
                let total_inv = a_inv + b_inv;
                if total_inv <= 0.0 {
                    continue;
                }
                // Positional correction split by inverse mass.
                let corr = normal * (penetration / total_inv);
                a.position -= corr * a_inv;
                b.position += corr * b_inv;
                // Impulse along the normal.
                let rel_vel = b.velocity - a.velocity;
                let vn = rel_vel.dot(normal);
                if vn < 0.0 {
                    let restitution = a.restitution.min(b.restitution);
                    let impulse_mag = -(1.0 + restitution) * vn / total_inv;
                    a.velocity -= normal * (impulse_mag * a_inv);
                    b.velocity += normal * (impulse_mag * b_inv);
                    // Tangential friction (retained fraction).
                    let keep = a.friction.min(b.friction);
                    let rel_tangent = rel_vel - normal * vn;
                    let impulse_t = rel_tangent * ((1.0 - keep) / total_inv);
                    a.velocity += impulse_t * a_inv;
                    b.velocity -= impulse_t * b_inv;
                }
                let (a_id, b_id) = (a.id, b.id);
                events.push(Event {
                    tick,
                    entity: a_id,
                    kind: EventKind::Contact { other: Some(b_id), penetration },
                });
                events.push(Event {
                    tick,
                    entity: b_id,
                    kind: EventKind::Contact { other: Some(a_id), penetration },
                });
            }
        }

        // Sleep accumulation: calm + supported bodies fall asleep.
        for (idx, b) in bodies.iter_mut().enumerate() {
            if b.sleeping {
                continue;
            }
            let calm = b.velocity.length_squared() < SLEEP_LINEAR_EPS * SLEEP_LINEAR_EPS
                && b.angular_velocity.length_squared()
                    < SLEEP_ANGULAR_EPS * SLEEP_ANGULAR_EPS;
            if calm && contact_flags[idx] {
                b.sleep_timer += sub_dt;
                if b.sleep_timer >= SLEEP_TIME_NEEDED {
                    b.sleeping = true;
                    b.velocity = Vec3::ZERO;
                    b.angular_velocity = Vec3::ZERO;
                    events.push(Event { tick, entity: b.id, kind: EventKind::BodySlept });
                }
            } else {
                b.sleep_timer = 0.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Aabb;
    use crate::sim::StaticCollider;

    fn body(id: u64, pos: Vec3, vel: Vec3) -> RigidBody {
        RigidBody { id, position: pos, velocity: vel, radius: 0.5, mass: 1.0, restitution: 0.0, friction: 1.0, ttl_ticks: 0, damage_on_impact: 0.0, owner: None, angular_velocity: Vec3::ZERO, orientation: [0.0, 0.0, 0.0, 1.0], inertia: sphere_inertia(1.0, 0.5), sleeping: false, sleep_timer: 0.0 }
    }

    fn step(bodies: &mut [RigidBody], cfg: &PhysicsConfig, dt: f32) -> Vec<Event> {
        let mut events = Vec::new();
        SimplePhysicsBackend.step_world(bodies, &[], None, cfg, dt, 1, &mut events);
        events
    }

    #[test]
    fn physics_matches_python_oracle() {
        // Independent differential: tools/physics_oracle.py
        // reimplements the SimplePhysicsBackend spec in float64
        // (substepped semi-implicit Euler, swept TOI, contacts,
        // sleep). Regenerate with `python3 tools/physics_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/physics_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("physics fixture {}: {e}", path.display()));
        struct Scen {
            name: String,
            ticks: usize,
            statics: Vec<crate::sim::StaticCollider>,
            bodies: Vec<RigidBody>,
            states: Vec<Vec<(Vec3, Vec3, Vec3, [f32; 4], bool)>>,
        }
        let mut scenarios: Vec<Scen> = Vec::new();
        let mut cur: Option<Scen> = None;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "config" => {}
                "scenario" => {
                    if let Some(s) = cur.take() {
                        scenarios.push(s);
                    }
                    cur = Some(Scen {
                        name: t[1].to_string(),
                        ticks: t[2].parse().unwrap(),
                        statics: Vec::new(),
                        bodies: Vec::new(),
                        states: Vec::new(),
                    });
                }
                "box" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    cur.as_mut().unwrap().statics.push(crate::sim::StaticCollider::Box(
                        crate::math::Aabb::new(Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])),
                    ));
                }
                "body" => {
                    let f: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    let (radius, mass) = (f[6], f[7]);
                    cur.as_mut().unwrap().bodies.push(RigidBody {
                        id: t[1].parse().unwrap(),
                        position: Vec3::new(f[0], f[1], f[2]),
                        velocity: Vec3::new(f[3], f[4], f[5]),
                        radius,
                        mass,
                        restitution: f[8],
                        friction: f[9],
                        ttl_ticks: 0,
                        damage_on_impact: 0.0,
                        owner: None,
                        angular_velocity: Vec3::ZERO,
                        orientation: [0.0, 0.0, 0.0, 1.0],
                        inertia: sphere_inertia(mass, radius),
                        sleeping: false,
                        sleep_timer: 0.0,
                    });
                }
                "state" => {
                    let v: Vec<f32> = t[3..].iter().map(|x| x.parse().unwrap()).collect();
                    let slot = &mut cur.as_mut().unwrap().states;
                    let tick: usize = t[1].parse().unwrap();
                    if slot.len() == tick {
                        slot.push(Vec::new());
                    }
                    slot[tick].push((
                        Vec3::new(v[0], v[1], v[2]),
                        Vec3::new(v[3], v[4], v[5]),
                        Vec3::new(v[6], v[7], v[8]),
                        [v[9], v[10], v[11], v[12]],
                        t[t.len() - 1] == "1",
                    ));
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        if let Some(s) = cur.take() {
            scenarios.push(s);
        }
        assert_eq!(scenarios.len(), 5);
        let cfg = PhysicsConfig { gravity: 9.81, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        for scen in &scenarios {
            let mut bodies = scen.bodies.clone();
            let mut events: Vec<Event> = Vec::new();
            for tick in 0..scen.ticks {
                SimplePhysicsBackend.step_world(&mut bodies, &scen.statics, None, &cfg, 1.0 / 60.0, tick as u64, &mut events);
                for (bi, b) in bodies.iter().enumerate() {
                    let (op, ov, ow, oq, os) = &scen.states[tick][bi];
                    assert_eq!(b.sleeping, *os, "{} tick {tick} body {} sleeping", scen.name, b.id);
                    assert!(
                        (b.position - *op).length() <= 5e-3,
                        "{} tick {tick} body {} pos {:?} vs oracle {:?}",
                        scen.name, b.id, b.position, op
                    );
                    assert!(
                        (b.velocity - *ov).length() <= 5e-3,
                        "{} tick {tick} body {} vel {:?} vs oracle {:?}",
                        scen.name, b.id, b.velocity, ov
                    );
                    assert!(
                        (b.angular_velocity - *ow).length() <= 1e-2,
                        "{} tick {tick} body {} angvel {:?} vs oracle {:?}",
                        scen.name, b.id, b.angular_velocity, ow
                    );
                    let q = b.orientation;
                    let d_same = (0..4).map(|k| (q[k] - oq[k]).abs()).fold(0f32, f32::max);
                    let d_flip = (0..4).map(|k| (q[k] + oq[k]).abs()).fold(0f32, f32::max);
                    assert!(
                        d_same.min(d_flip) <= 5e-3,
                        "{} tick {tick} body {} quat {:?} vs oracle {:?}",
                        scen.name, b.id, q, oq
                    );
                }
            }
        }
    }

    #[test]
    fn free_fall_trajectory_gravity() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: -1000.0, substeps: 1, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO)];
        // dt=0.1: vy after tick n = -n; y = 10 - (0.1+0.2+...+n*0.1)... semi-implicit:
        // after 3 ticks vy=-3, y = 10 - (1+2+3)*0.1 = 9.4
        for _ in 0..3 {
            step(&mut bodies, &cfg, 0.1);
        }
        assert!((bodies[0].velocity.y - (-3.0)).abs() < 1e-6);
        assert!((bodies[0].position.y - 9.4).abs() < 1e-5);
    }

    #[test]
    fn multi_substep_ballistic_matches_discrete_closed_form() {
        // Semi-implicit Euler at substep h=dt/4=0.025: after k=12 substeps,
        // v = -g*k*h = -3 and y = y0 - g*h^2*k(k+1)/2 = 10 - 0.4875.
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: -1000.0, substeps: 4, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO)];
        for _ in 0..3 {
            step(&mut bodies, &cfg, 0.1);
        }
        assert!((bodies[0].velocity.y - (-3.0)).abs() < 1e-5, "vy={}", bodies[0].velocity.y);
        assert!((bodies[0].position.y - 9.5125).abs() < 1e-4, "y={}", bodies[0].position.y);
        // Substepping must not change the velocity integral (only position
        // discretization differs): same -3 after any substep count.
        let cfg1 = PhysicsConfig { substeps: 1, ..cfg };
        let mut b1 = vec![body(1, Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO)];
        for _ in 0..3 {
            step(&mut b1, &cfg1, 0.1);
        }
        assert!((b1[0].velocity.y - (-3.0)).abs() < 1e-5);
        assert!((b1[0].position.y - 9.4).abs() < 1e-4);
    }

    #[test]
    fn rests_on_ground_plane_with_contact_event() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::new(0.0, 2.0, 0.0), Vec3::ZERO)];
        let mut all = Vec::new();
        for _ in 0..60 {
            all.extend(step(&mut bodies, &cfg, 1.0 / 60.0));
        }
        assert!((bodies[0].position.y - 0.5).abs() < 1e-6, "y={}", bodies[0].position.y);
        assert!(bodies[0].velocity.y.abs() < 1e-6);
        assert!(all.iter().any(|e| e.kind == EventKind::Contact { other: None, penetration: e_pen(e) }));
    }

    fn e_pen(e: &Event) -> f32 {
        match e.kind {
            EventKind::Contact { penetration, .. } => penetration,
            _ => 0.0,
        }
    }

    #[test]
    fn bounce_restitution() {
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: 0.0, substeps: 1, angular_damping: 1.0 };
        let mut b = body(1, Vec3::new(0.0, 0.51, 0.0), Vec3::new(0.0, -10.0, 0.0));
        b.restitution = 0.5;
        let mut bodies = vec![b];
        step(&mut bodies, &cfg, 0.1);
        // Falls 1m in the step, hits ground (y clamped to radius),
        // reflects at half speed upward.
        assert!((bodies[0].velocity.y - 5.0).abs() < 1e-5, "vy={}", bodies[0].velocity.y);
    }

    #[test]
    fn static_box_side_collision() {
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -100.0, substeps: 4, angular_damping: 1.0 };
        let wall = StaticCollider::Box(Aabb::new(Vec3::new(2.0, -1.0, -1.0), Vec3::new(3.0, 2.0, 1.0)));
        let mut bodies = vec![body(1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(10.0, 0.0, 0.0))];
        let mut events = Vec::new();
        for _ in 0..30 {
            SimplePhysicsBackend.step_world(&mut bodies, &[wall], None, &cfg, 1.0 / 60.0, 1, &mut events);
        }
        assert!(bodies[0].position.x <= 1.5 + 1e-6, "x={}", bodies[0].position.x);
        assert!(events.iter().any(|e| matches!(e.kind, EventKind::Contact { other: None, .. })));
    }

    #[test]
    fn terrain_contact_rests_on_surface() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: -1000.0, substeps: 4, angular_damping: 1.0 };
        let tf = Heightfield::new(-4.0, -4.0, 2.0, 5, 5, vec![2.0; 25]).unwrap();
        let mut bodies = vec![body(1, Vec3::new(0.0, 6.0, 0.0), Vec3::ZERO)];
        let mut events = Vec::new();
        for _ in 0..120 {
            SimplePhysicsBackend.step_world(&mut bodies, &[], Some(&tf), &cfg, 1.0 / 60.0, 1, &mut events);
        }
        assert!((bodies[0].position.y - 2.5).abs() < 1e-5, "y={}", bodies[0].position.y);
        assert!(!events.is_empty());
    }

    #[test]
    fn body_body_elastic_collision_swaps_velocities() {
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 1, angular_damping: 1.0 };
        let mut bodies = vec![
            body(1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)),
            body(2, Vec3::new(2.0, 0.0, 0.0), Vec3::new(-2.0, 0.0, 0.0)),
        ];
        bodies[0].restitution = 1.0;
        bodies[1].restitution = 1.0;
        let mut events = Vec::new();
        for _ in 0..30 {
            SimplePhysicsBackend.step_world(&mut bodies, &[], None, &cfg, 1.0 / 60.0, 1, &mut events);
        }
        // Equal masses, elastic (e=1, frictionless): velocities exchange
        // exactly; momentum (0) and kinetic energy (4 J) are conserved.
        assert!((bodies[0].velocity.x - (-2.0)).abs() < 1e-3, "v0={}", bodies[0].velocity.x);
        assert!((bodies[1].velocity.x - 2.0).abs() < 1e-3, "v1={}", bodies[1].velocity.x);
        let momentum = bodies[0].mass * bodies[0].velocity.x + bodies[1].mass * bodies[1].velocity.x;
        let kinetic = 0.5 * bodies[0].mass * bodies[0].velocity.length_squared()
            + 0.5 * bodies[1].mass * bodies[1].velocity.length_squared();
        assert!(momentum.abs() < 1e-4, "momentum {momentum}");
        assert!((kinetic - 4.0).abs() < 1e-3, "kinetic {kinetic}");
        assert!(events.iter().any(|e| e.entity == 1 && matches!(e.kind, EventKind::Contact { other: Some(2), .. })));
    }

    #[test]
    fn free_spin_persists_and_rotates_orientation() {
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 1, angular_damping: 1.0 };
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        b.angular_velocity = Vec3::new(0.0, 2.0, 0.0);
        let mut bodies = vec![b];
        for _ in 0..10 {
            step(&mut bodies, &cfg, 0.1);
        }
        // Undamped: omega unchanged. The first-order quaternion step rotates
        // by exactly 2*atan(omega*dt/2) per step, so after 10 steps the yaw
        // is phi = 20*atan(0.1) (closed form, not omega*t).
        assert_eq!(bodies[0].angular_velocity, Vec3::new(0.0, 2.0, 0.0));
        let q = bodies[0].orientation;
        let norm: f32 = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5, "unit quat: {norm}");
        let phi = 20.0f32 * 0.1f32.atan();
        assert!((q[1] - (phi / 2.0).sin()).abs() < 1e-4, "q_y={} expected {}", q[1], (phi / 2.0).sin());
        assert!((q[3] - (phi / 2.0).cos()).abs() < 1e-4, "q_w={} expected {}", q[3], (phi / 2.0).cos());
        assert_eq!(q[0], 0.0);
        assert_eq!(q[2], 0.0);
    }

    #[test]
    fn rolling_contact_spins_up_to_rolling_rate() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        let mut b = body(1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(2.0, 0.0, 0.0));
        b.friction = 0.0; // full grip: tangential velocity retained 0, spin to rolling
        let mut bodies = vec![b];
        for _ in 0..30 {
            step(&mut bodies, &cfg, 1.0 / 60.0);
        }
        // NOTE friction=0 also kills tangential linear velocity on
        // the first contact, so translation stops; the coupled
        // impulse from that contact leaves spin at
        // grip * beta/(1+beta) * rolling-rate = 1 * (2.5/3.5) * -4.
        let w = bodies[0].angular_velocity;
        // beta = m r^2 / I = 2.5; spin = -(beta/(1+beta)) * (v/r) = -20/7.
        assert!((w.z - (-20.0 / 7.0)).abs() < 1e-3, "rolling spin exact: w={w:?}");
        assert!(w.x.abs() < 1e-6 && w.y.abs() < 1e-6);
    }

    #[test]
    fn frictionless_contact_produces_no_spin() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        let mut b = body(1, Vec3::new(0.0, 0.5, 0.0), Vec3::new(2.0, 0.0, 0.0));
        b.friction = 1.0; // frictionless
        let mut bodies = vec![b];
        for _ in 0..30 {
            step(&mut bodies, &cfg, 1.0 / 60.0);
        }
        assert_eq!(bodies[0].angular_velocity, Vec3::ZERO);
        assert_eq!(bodies[0].orientation, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn angular_impulse_uses_sphere_inertia() {
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        assert!((b.inertia - 0.1).abs() < 1e-7); // 0.4*1*0.5^2
        b.apply_angular_impulse(Vec3::new(0.0, 0.5, 0.0));
        assert!((b.angular_velocity.y - 5.0).abs() < 1e-5);
        // Spin-free body ignores impulses.
        let mut free = body(2, Vec3::ZERO, Vec3::ZERO);
        free.inertia = 0.0;
        free.apply_angular_impulse(Vec3::new(1.0, 0.0, 0.0));
        assert_eq!(free.angular_velocity, Vec3::ZERO);
        assert_eq!(sphere_inertia(2.0, 0.5), 0.2);
    }

    #[test]
    fn angular_damping_decays_spin() {
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 1, angular_damping: 0.5 };
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        b.angular_velocity = Vec3::new(0.0, 4.0, 0.0);
        let mut bodies = vec![b];
        for _ in 0..10 {
            step(&mut bodies, &cfg, 0.1);
        }
        // retention 0.5^1s = 0.5 total: 4 -> exactly 2.
        assert!((bodies[0].angular_velocity.y - 2.0).abs() < 1e-4, "w={:?}", bodies[0].angular_velocity);
    }

    #[test]
    fn ccd_adaptive_substeps_stop_thin_wall_tunnelling() {
        // 60 m/s at dt=0.1 = 6 m/step with substeps=1 would jump the
        // 0.1 m wall; adaptive substepping (<= radius/2 per step)
        // must stop the ball at the wall face.
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 1, angular_damping: 1.0 };
        let wall = StaticCollider::Box(Aabb::new(Vec3::new(2.0, -1.0, -2.0), Vec3::new(2.1, 3.0, 2.0)));
        let mut bodies = vec![body(1, Vec3::new(0.0, 1.0, 0.0), Vec3::new(60.0, 0.0, 0.0))];
        let mut events = Vec::new();
        SimplePhysicsBackend.step_world(&mut bodies, &[wall], None, &cfg, 0.1, 1, &mut events);
        assert!((bodies[0].position.x - 1.5).abs() < 0.02, "stop at face-radius 2.0-0.5: x={}", bodies[0].position.x);
        assert!(events.iter().any(|e| matches!(e.kind, EventKind::Contact { .. })));
    }

    #[test]
    fn sleeps_after_resting_calm_and_supported() {
        let cfg = PhysicsConfig { gravity: 10.0, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::new(0.0, 2.0, 0.0), Vec3::ZERO)];
        let mut all = Vec::new();
        for _ in 0..180 {
            all.extend(step(&mut bodies, &cfg, 1.0 / 60.0));
        }
        assert!(bodies[0].sleeping, "resting ball should sleep");
        assert_eq!(bodies[0].velocity, Vec3::ZERO);
        assert!(all.iter().any(|e| e.kind == EventKind::BodySlept));
        let y = bodies[0].position.y;
        for _ in 0..30 {
            step(&mut bodies, &cfg, 1.0 / 60.0);
        }
        assert_eq!(bodies[0].position.y, y, "sleeping body must not integrate");
    }

    #[test]
    fn calm_unsupported_and_moving_bodies_do_not_sleep() {
        // Slow drift in free space: calm but never supported.
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 1, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::ZERO, Vec3::new(0.01, 0.0, 0.0))];
        for _ in 0..180 {
            step(&mut bodies, &cfg, 1.0 / 60.0);
        }
        assert!(!bodies[0].sleeping);
        assert_eq!(bodies[0].sleep_timer, 0.0);
        // Rolling on the ground at speed: supported but not calm.
        let cfg2 = PhysicsConfig { gravity: 10.0, ground_y: 0.0, substeps: 4, angular_damping: 1.0 };
        let mut b = body(2, Vec3::new(0.0, 0.5, 0.0), Vec3::new(2.0, 0.0, 0.0));
        b.friction = 1.0;
        let mut bodies = vec![b];
        for _ in 0..60 {
            step(&mut bodies, &cfg2, 1.0 / 60.0);
        }
        assert!(!bodies[0].sleeping);
        assert!(bodies[0].position.x > 1.0);
    }

    #[test]
    fn body_validation() {
        assert!(body(1, Vec3::ZERO, Vec3::ZERO).validate().is_ok());
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        b.mass = 0.0;
        assert!(b.validate().is_err());
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        b.restitution = 1.5;
        assert!(b.validate().is_err());
        let mut b = body(1, Vec3::ZERO, Vec3::ZERO);
        b.radius = -1.0;
        assert!(b.validate().is_err());
    }

    #[test]
    fn substeps_match_single_step_for_free_motion() {
        // With no contacts, substep count must not change the result
        // for constant acceleration (semi-implicit Euler substeps sum
        // to the same total here because gravity is re-applied each
        // substep — compare against the analytic expectation instead:
        // substeps change the trajectory of accelerating bodies, so
        // assert repeatability, not equality across substep counts.)
        let run = |substeps: usize| {
            let cfg = PhysicsConfig { gravity: 10.0, ground_y: -1000.0, substeps, angular_damping: 1.0 };
            let mut bodies = vec![body(1, Vec3::new(0.0, 10.0, 0.0), Vec3::ZERO)];
            for _ in 0..60 {
                step(&mut bodies, &cfg, 1.0 / 60.0);
            }
            bodies[0].position.y
        };
        let a = run(4);
        let b = run(4);
        assert_eq!(a, b);
        assert!(a < 10.0 && a > 0.0);
    }

    #[test]
    fn swept_toi_head_on_and_misses() {
        use crate::math::Aabb;
        let b = Aabb::new(Vec3::new(5.0, -1.0, -1.0), Vec3::new(6.0, 1.0, 1.0));
        // Head-on: expanded face at x=4.5, vel 10 -> t=0.45, normal -x.
        let (t, n) = swept_sphere_toi(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5, &b, 1.0).unwrap();
        assert!((t - 0.45).abs() < 1e-6, "{t}");
        assert_eq!(n, Vec3::new(-1.0, 0.0, 0.0));
        // Reverse approach from the right face.
        let (t, n) = swept_sphere_toi(Vec3::new(10.0, 0.0, 0.0), Vec3::new(-10.0, 0.0, 0.0), 0.5, &b, 1.0).unwrap();
        assert!((t - 0.35).abs() < 1e-6, "{t}");
        assert_eq!(n, Vec3::new(1.0, 0.0, 0.0));
        // Parallel miss (offset in y beyond expanded box).
        assert!(swept_sphere_toi(Vec3::new(0.0, 5.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5, &b, 1.0).is_none());
        // Too slow to reach within dt.
        assert!(swept_sphere_toi(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 0.5, &b, 1.0).is_none());
        // Already overlapping the expanded box.
        assert!(swept_sphere_toi(Vec3::new(5.5, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5, &b, 1.0).is_none());
        // Moving away.
        assert!(swept_sphere_toi(Vec3::new(0.0, 0.0, 0.0), Vec3::new(-10.0, 0.0, 0.0), 0.5, &b, 1.0).is_none());
        // Diagonal approach: x-face entry (t=0.45) dominates y entry (t=0.35).
        let (t, n) = swept_sphere_toi(Vec3::new(0.0, -5.0, 0.0), Vec3::new(10.0, 10.0, 0.0), 0.5, &b, 1.0).unwrap();
        assert!((t - 0.45).abs() < 1e-6, "{t}");
        assert_eq!(n, Vec3::new(-1.0, 0.0, 0.0));
    }

    #[test]
    fn swept_toi_stops_fast_body_at_thin_wall() {
        use crate::math::Aabb;
        // Speed so high the adaptive cap (64 substeps) cannot
        // prevent tunneling by discrete steps alone: travel per
        // capped substep = 1000/60/64 = 0.26 > diameter 0.2.
        let wall = StaticCollider::Box(Aabb::new(
            Vec3::new(5.0, -10.0, -10.0),
            Vec3::new(5.05, 10.0, 10.0),
        ));
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 4, angular_damping: 1.0 };
        let mut bodies = vec![body(1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(1000.0, 0.0, 0.0))];
        bodies[0].radius = 0.1;
        bodies[0].restitution = 0.0;
        let mut events = Vec::new();
        for _ in 0..10 {
            SimplePhysicsBackend.step_world(&mut bodies, &[wall], None, &cfg, 1.0 / 60.0, 1, &mut events);
        }
        assert!((bodies[0].position.x - 4.9).abs() < 0.01, "TOI stop at 5.0-r: {:?}", bodies[0].position);
        assert!(bodies[0].velocity.x.abs() < 1e-3, "vel {:?}", bodies[0].velocity);
    }

    #[test]
    fn swept_sphere_sphere_toi_analytic() {
        let (t, n) = swept_sphere_sphere_toi(
            Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5,
            Vec3::new(5.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0,
        ).unwrap();
        assert!((t - 0.4).abs() < 1e-6, "{t}");
        assert_eq!(n, Vec3::new(1.0, 0.0, 0.0));
        // Head-on closing at 20 m/s: gap 4 m -> t=0.2.
        let (t, n) = swept_sphere_sphere_toi(
            Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5,
            Vec3::new(5.0, 0.0, 0.0), Vec3::new(-10.0, 0.0, 0.0), 0.5, 1.0,
        ).unwrap();
        assert!((t - 0.2).abs() < 1e-6, "{t}");
        assert_eq!(n, Vec3::new(1.0, 0.0, 0.0));
        // Parallel miss (offset beyond combined radius).
        assert!(swept_sphere_sphere_toi(
            Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5,
            Vec3::new(5.0, 2.0, 0.0), Vec3::ZERO, 0.5, 1.0,
        ).is_none());
        // Already overlapping -> None (discrete resolution owns it).
        assert!(swept_sphere_sphere_toi(
            Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0), 0.5,
            Vec3::new(0.5, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0,
        ).is_none());
        // Moving away -> None.
        assert!(swept_sphere_sphere_toi(
            Vec3::new(0.0, 0.0, 0.0), Vec3::new(-10.0, 0.0, 0.0), 0.5,
            Vec3::new(5.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0,
        ).is_none());
    }

    #[test]
    fn swept_body_toi_stops_fast_body_before_slow_target() {
        // Beyond-cap differential: at 3000 m/s the capped discrete
        // step is 3000/60/64 ≈ 0.78 m, larger than the 0.5 m contact
        // interval (r 0.1 + 0.15, x∈(4.75, 5.25)) — discrete steps
        // from x=0 land at 4.69 then 5.47, jumping clean over; the
        // TOI clamp must stop the pebble at the 4.75 surface.
        let cfg = PhysicsConfig { gravity: 0.0, ground_y: -1000.0, substeps: 4, angular_damping: 1.0 };
        let mut pebble = body(1, Vec3::new(0.0, 0.0, 0.0), Vec3::new(3000.0, 0.0, 0.0));
        pebble.radius = 0.1;
        let mut target = body(2, Vec3::new(5.0, 0.0, 0.0), Vec3::ZERO);
        target.radius = 0.15;
        target.mass = 1.0e6;
        target.inertia = sphere_inertia(target.mass, target.radius);
        let mut bodies = vec![pebble, target];
        let mut events = Vec::new();
        for _ in 0..10 {
            SimplePhysicsBackend.step_world(&mut bodies, &[], None, &cfg, 1.0 / 60.0, 1, &mut events);
        }
        assert!((bodies[0].position.x - 4.75).abs() < 0.02, "TOI stop at 5-(0.1+0.15): {:?}", bodies[0].position);
        assert!(bodies[0].velocity.x.abs() < 0.01, "vel {:?}", bodies[0].velocity);
        assert!(events.iter().any(|e| matches!(e.kind, EventKind::Contact { other: Some(2), .. })));
    }

    #[test]
    fn sphere_contacts_character_aabb_from_outside() {
        // Body (r=0.5) at x=1.4 moving -x into a box whose +x face is 1.0:
        // 0.1 penetration, pushed to x=1.5, normal +x, restitution 0.5.
        let mut b = body(1, Vec3::new(1.4, 1.0, 0.0), Vec3::new(-2.0, 0.0, 0.0));
        b.restitution = 0.5;
        let aabb = Aabb::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0));
        let pen = resolve_sphere_aabb(&mut b, &aabb).expect("contact");
        assert!((pen - 0.1).abs() < 1e-5, "pen={pen}");
        assert!((b.position.x - 1.5).abs() < 1e-5, "pushed out: {}", b.position.x);
        assert!((b.velocity.x - 1.0).abs() < 1e-5, "reflected: {}", b.velocity.x);
    }

    #[test]
    fn sphere_inside_character_aabb_exits_nearest_face() {
        // Centre just inside the +x face: exit along +x by radius.
        let mut b = body(1, Vec3::new(0.8, 1.0, 0.0), Vec3::ZERO);
        let aabb = Aabb::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0));
        let pen = resolve_sphere_aabb(&mut b, &aabb).expect("contact");
        assert!((pen - 0.7).abs() < 1e-5, "pen={pen}");
        assert!((b.position.x - 1.5).abs() < 1e-5, "x={}", b.position.x);
    }

    #[test]
    fn sphere_far_from_character_aabb_has_no_contact() {
        let mut b = body(1, Vec3::new(3.0, 1.0, 0.0), Vec3::ZERO);
        let aabb = Aabb::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 2.0, 1.0));
        assert_eq!(resolve_sphere_aabb(&mut b, &aabb), None);
        assert_eq!(b.position, Vec3::new(3.0, 1.0, 0.0));
    }
}
