//! Interaction queries: raycasts against the authoritative world and
//! pickup definitions. Pure functions over sim state — no side effects
//! except where `Simulation` applies their results (damage/pickup).

use crate::math::{Aabb, Vec3};
use crate::physics::RigidBody;
use crate::sim::{Entity, StaticCollider};
use crate::terrain::Heightfield;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RayHitKind {
    StaticBox,
    Ramp,
    Terrain,
    GroundPlane,
    RigidBody,
    Entity,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RayHit {
    pub kind: RayHitKind,
    /// Distance along the (normalised) ray direction.
    pub distance: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub body_id: Option<u64>,
    pub entity_id: Option<u64>,
    pub collider_index: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickupKind {
    Health,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pickup {
    pub id: u64,
    pub position: Vec3,
    pub kind: PickupKind,
    pub amount: f32,
    pub radius: f32,
    pub taken: bool,
}

impl Pickup {
    pub fn validate(&self) -> Result<(), String> {
        if !self.position.is_finite() {
            return Err("non-finite pickup position".to_string());
        }
        if !(self.radius > 0.0 && self.radius.is_finite()) {
            return Err("pickup radius must be finite and > 0".to_string());
        }
        if !(self.amount > 0.0 && self.amount.is_finite()) {
            return Err("pickup amount must be finite and > 0".to_string());
        }
        Ok(())
    }
}

fn ray_aabb(origin: Vec3, dir: Vec3, aabb: &Aabb) -> Option<(f32, Vec3)> {
    // Slab method. Origin inside the box reports t=0 with normal -dir.
    let mut t_min = 0.0f32;
    let mut t_max = f32::INFINITY;
    let mut hit_normal = Vec3::ZERO;
    let o = [origin.x, origin.y, origin.z];
    let d = [dir.x, dir.y, dir.z];
    let mn = [aabb.min.x, aabb.min.y, aabb.min.z];
    let mx = [aabb.max.x, aabb.max.y, aabb.max.z];
    let mut inside = true;
    for axis in 0..3 {
        if o[axis] < mn[axis] || o[axis] > mx[axis] {
            inside = false;
        }
        if d[axis].abs() < 1e-12 {
            if o[axis] < mn[axis] || o[axis] > mx[axis] {
                return None;
            }
        } else {
            let inv = 1.0 / d[axis];
            let mut t1 = (mn[axis] - o[axis]) * inv;
            let mut t2 = (mx[axis] - o[axis]) * inv;
            let mut n = Vec3::ZERO;
            match axis {
                0 => n.x = -1.0,
                1 => n.y = -1.0,
                _ => n.z = -1.0,
            }
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
                n = n * -1.0;
            }
            if t1 > t_min {
                t_min = t1;
                hit_normal = n;
            }
            t_max = t_max.min(t2);
            if t_min > t_max {
                return None;
            }
        }
    }
    if inside {
        return Some((0.0, dir * -1.0));
    }
    if t_max < 0.0 {
        return None;
    }
    Some((t_min, hit_normal))
}

fn ray_sphere(origin: Vec3, dir: Vec3, center: Vec3, radius: f32) -> Option<f32> {
    let oc = origin - center;
    let b = oc.dot(dir);
    let c = oc.length_squared() - radius * radius;
    if c < 0.0 {
        return Some(0.0); // origin inside the sphere
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t >= 0.0).then_some(t)
}

fn ray_terrain(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    tf: &Heightfield,
) -> Option<(f32, Vec3, Vec3)> {
    // Deterministic marching + bisection against height_at.
    let Some(h0) = tf.height_at(origin.x, origin.z) else {
        return None;
    };
    if origin.y <= h0 {
        let n = tf.normal_at(origin.x, origin.z).unwrap_or(Vec3::new(0.0, 1.0, 0.0));
        return Some((0.0, origin, n));
    }
    let step = tf.cell_size * 0.25;
    let mut t_prev = 0.0f32;
    let mut t = step;
    while t <= max_dist {
        let p = origin + dir * t;
        match tf.height_at(p.x, p.z) {
            Some(h) if p.y <= h => {
                // Bisect between t_prev (above) and t (at/below).
                let (mut lo, mut hi) = (t_prev, t);
                for _ in 0..24 {
                    let mid = 0.5 * (lo + hi);
                    let pm = origin + dir * mid;
                    let hm = tf.height_at(pm.x, pm.z).unwrap_or(f32::INFINITY);
                    if pm.y <= hm {
                        hi = mid;
                    } else {
                        lo = mid;
                    }
                }
                let hit_t = 0.5 * (lo + hi);
                let point = origin + dir * hit_t;
                let n = tf
                    .normal_at(point.x, point.z)
                    .unwrap_or(Vec3::new(0.0, 1.0, 0.0));
                return Some((hit_t, point, n));
            }
            _ => {}
        }
        t_prev = t;
        t += step;
    }
    None
}

/// Cast a ray and return the nearest hit within `max_dist`, if any.
/// `dir` is normalised internally; a zero/non-finite direction or
/// non-positive `max_dist` yields `None`. Tie-breaking is by
/// evaluation order: statics, terrain, ground plane, bodies, entities.
pub fn raycast(
    origin: Vec3,
    dir: Vec3,
    max_dist: f32,
    statics: &[StaticCollider],
    terrain: Option<&Heightfield>,
    ground_y: f32,
    bodies: &[RigidBody],
    entities: &[Entity],
) -> Option<RayHit> {
    if !origin.is_finite() || !dir.is_finite() || !(max_dist > 0.0) || dir.length_squared() == 0.0 {
        return None;
    }
    let dir = dir.normalized();
    let mut best: Option<RayHit> = None;
    let mut consider = |hit: RayHit| {
        if hit.distance <= max_dist && best.as_ref().is_none_or(|b| hit.distance < b.distance) {
            best = Some(hit);
        }
    };

    for (i, col) in statics.iter().enumerate() {
        let (aabb, kind) = match col {
            StaticCollider::Box(b) => (*b, RayHitKind::StaticBox),
            StaticCollider::Ramp { aabb, .. } => (*aabb, RayHitKind::Ramp),
        };
        if let Some((t, normal)) = ray_aabb(origin, dir, &aabb) {
            consider(RayHit {
                kind,
                distance: t,
                point: origin + dir * t,
                normal,
                body_id: None,
                entity_id: None,
                collider_index: Some(i),
            });
        }
    }

    if let Some(tf) = terrain {
        if let Some((t, point, normal)) = ray_terrain(origin, dir, max_dist, tf) {
            consider(RayHit {
                kind: RayHitKind::Terrain,
                distance: t,
                point,
                normal,
                body_id: None,
                entity_id: None,
                collider_index: None,
            });
        }
    }

    if dir.y < -1e-12 {
        let t = (ground_y - origin.y) / dir.y;
        if t >= 0.0 {
            consider(RayHit {
                kind: RayHitKind::GroundPlane,
                distance: t,
                point: origin + dir * t,
                normal: Vec3::new(0.0, 1.0, 0.0),
                body_id: None,
                entity_id: None,
                collider_index: None,
            });
        }
    }

    for b in bodies {
        if let Some(t) = ray_sphere(origin, dir, b.position, b.radius) {
            let point = origin + dir * t;
            let normal = if t == 0.0 {
                dir * -1.0
            } else {
                (point - b.position).normalized()
            };
            consider(RayHit {
                kind: RayHitKind::RigidBody,
                distance: t,
                point,
                normal,
                body_id: Some(b.id),
                entity_id: None,
                collider_index: None,
            });
        }
    }

    for e in entities {
        if !e.alive {
            continue;
        }
        if let Some((t, normal)) = ray_aabb(origin, dir, &e.aabb()) {
            consider(RayHit {
                kind: RayHitKind::Entity,
                distance: t,
                point: origin + dir * t,
                normal,
                body_id: None,
                entity_id: Some(e.id),
                collider_index: None,
            });
        }
    }

    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Aabb;
    use crate::physics::RigidBody;
    use crate::sim::StaticCollider;

    fn test_body(id: u64, pos: Vec3) -> RigidBody {
        RigidBody { id, position: pos, velocity: Vec3::ZERO, radius: 0.5, mass: 1.0, restitution: 0.0, friction: 1.0, ttl_ticks: 0, damage_on_impact: 0.0, owner: None, angular_velocity: Vec3::ZERO, orientation: [0.0, 0.0, 0.0, 1.0], inertia: crate::physics::sphere_inertia(1.0, 0.5), sleeping: false, sleep_timer: 0.0 }
    }

    #[test]
    fn raycast_matches_python_oracle() {
        // Independent differential: fixture generated by
        // tools/raycast_oracle.py (first-principles slab method
        // + dense-march/bisection bilinear terrain raycast).
        // Regenerate with `python3 tools/raycast_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/raycast_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("oracle fixture {}: {e}", path.display()));
        let mut terrain: Option<Heightfield> = None;
        let mut statics: Vec<StaticCollider> = Vec::new();
        let mut ground_y = 0.0f32;
        let mut max_dist = 0.0f32;
        let (mut tw, mut td, mut tox, mut toz, mut tcell) = (0u32, 0u32, 0.0f32, 0.0f32, 0.0f32);
        let mut rays = 0usize;
        let mut kind_counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let close = |a: f32, b: f32, tol: f32| (a - b).abs() <= tol;
        for line in text.lines() {
            let toks: Vec<&str> = line.split_whitespace().collect();
            if toks.is_empty() || toks[0].starts_with('#') {
                continue;
            }
            match toks[0] {
                "terrain" => {
                    let w: u32 = toks[1].parse().unwrap();
                    let d: u32 = toks[2].parse().unwrap();
                    let ox: f32 = toks[3].parse().unwrap();
                    let oz: f32 = toks[4].parse().unwrap();
                    let cell: f32 = toks[5].parse().unwrap();
                    for t in &toks[6..] {
                        if let Some(v) = t.strip_prefix("ground=") {
                            ground_y = v.parse().unwrap();
                        }
                        if let Some(v) = t.strip_prefix("maxdist=") {
                            max_dist = v.parse().unwrap();
                        }
                    }
                    tw = w;
                    td = d;
                    tox = ox;
                    toz = oz;
                    tcell = cell;
                }
                "heights" => {
                    let hs: Vec<f32> = toks[1..].iter().map(|t| t.parse().unwrap()).collect();
                    terrain = Some(Heightfield::new(tox, toz, tcell, tw, td, hs).unwrap());
                }
                "box" | "ramp" => {
                    let v: Vec<f32> = toks[1..].iter().map(|t| t.parse().unwrap()).collect();
                    let aabb = Aabb::new(Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]));
                    if toks[0] == "box" {
                        statics.push(StaticCollider::Box(aabb));
                    } else {
                        statics.push(StaticCollider::Ramp { aabb, rise_axis: 0, rising_positive: true });
                    }
                }
                "ray" => {
                    let f: Vec<f32> = toks[1..7].iter().map(|t| t.parse().unwrap()).collect();
                    let origin = Vec3::new(f[0], f[1], f[2]);
                    let dir = Vec3::new(f[3], f[4], f[5]);
                    assert_eq!(toks[7], "->");
                    let kind = toks[8];
                    *kind_counts.entry(kind.to_string()).or_default() += 1;
                    let hit = raycast(origin, dir, max_dist, &statics, terrain.as_ref(), ground_y, &[], &[]);
                    if kind == "none" {
                        assert!(hit.is_none(), "ray {rays}: oracle none, rust {hit:?}");
                    } else {
                        let e: Vec<f32> = toks[9..].iter().map(|t| t.parse().unwrap()).collect();
                        let hit = hit.unwrap_or_else(|| panic!("ray {rays}: oracle {kind}, rust none"));
                        let want = match kind {
                            "box" => RayHitKind::StaticBox,
                            "ramp" => RayHitKind::Ramp,
                            "terrain" => RayHitKind::Terrain,
                            "ground" => RayHitKind::GroundPlane,
                            other => panic!("unknown kind {other}"),
                        };
                        assert_eq!(hit.kind, want, "ray {rays} kind");
                        assert!(close(hit.distance, e[0], 2e-3), "ray {rays} t {} vs {}", hit.distance, e[0]);
                        let (p, n) = (hit.point, hit.normal);
                        assert!(
                            close(p.x, e[1], 2e-3) && close(p.y, e[2], 2e-3) && close(p.z, e[3], 2e-3),
                            "ray {rays} point {p:?} vs {e:?}"
                        );
                        let ntol = if kind == "terrain" { 2e-3 } else { 1e-4 };
                        assert!(
                            close(n.x, e[4], ntol) && close(n.y, e[5], ntol) && close(n.z, e[6], ntol),
                            "ray {rays} normal {n:?} vs {e:?}"
                        );
                    }
                    rays += 1;
                }
                other => panic!("unknown fixture line kind {other}"),
            }
        }
        assert_eq!(rays, 400, "oracle ray count");
        for (k, min) in [("box", 20usize), ("ramp", 5), ("terrain", 20), ("ground", 20), ("none", 50)] {
            assert!(
                kind_counts.get(k).copied().unwrap_or(0) >= min,
                "kind {k} coverage >= {min}: {kind_counts:?}"
            );
        }
    }

    #[test]
    fn raycast_box_face_exact() {
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(2.0, -1.0, -1.0), Vec3::new(3.0, 2.0, 1.0)))];
        let hit = raycast(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0, &wall, None, -100.0, &[], &[]).unwrap();
        assert_eq!(hit.kind, RayHitKind::StaticBox);
        assert_eq!(hit.distance, 2.0);
        assert_eq!(hit.point, Vec3::new(2.0, 0.5, 0.0));
        assert_eq!(hit.normal, Vec3::new(-1.0, 0.0, 0.0));
        assert_eq!(hit.collider_index, Some(0));
    }

    #[test]
    fn raycast_misses_and_limits() {
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(2.0, -1.0, -1.0), Vec3::new(3.0, 2.0, 1.0)))];
        // Wrong direction.
        assert!(raycast(Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), 100.0, &wall, None, -100.0, &[], &[]).is_none());
        // Beyond max distance.
        assert!(raycast(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 1.0, &wall, None, -100.0, &[], &[]).is_none());
        // Zero direction / non-positive range.
        assert!(raycast(Vec3::ZERO, Vec3::ZERO, 10.0, &wall, None, -100.0, &[], &[]).is_none());
        assert!(raycast(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 0.0, &wall, None, -100.0, &[], &[]).is_none());
    }

    #[test]
    fn raycast_sphere_body_and_nearest_wins() {
        let wall = [StaticCollider::Box(Aabb::new(Vec3::new(5.0, -1.0, -1.0), Vec3::new(6.0, 2.0, 1.0)))];
        let bodies = [test_body(7, Vec3::new(3.0, 0.0, 0.0))];
        let hit = raycast(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0), 100.0, &wall, None, -100.0, &bodies, &[]).unwrap();
        assert_eq!(hit.kind, RayHitKind::RigidBody);
        assert_eq!(hit.body_id, Some(7));
        assert!((hit.distance - 2.5).abs() < 1e-6, "d={}", hit.distance);
        assert!((hit.normal - Vec3::new(-1.0, 0.0, 0.0)).length() < 1e-6);
    }

    #[test]
    fn raycast_terrain_flat_and_ground_plane() {
        let tf = Heightfield::new(-4.0, -4.0, 2.0, 5, 5, vec![2.0; 25]).unwrap();
        let hit = raycast(Vec3::new(0.0, 6.0, 0.0), Vec3::new(0.0, -1.0, 0.0), 100.0, &[], Some(&tf), -100.0, &[], &[]).unwrap();
        assert_eq!(hit.kind, RayHitKind::Terrain);
        assert!((hit.distance - 4.0).abs() < 1e-4, "d={}", hit.distance);
        assert!((hit.point.y - 2.0).abs() < 1e-3);
        assert_eq!(hit.normal, Vec3::new(0.0, 1.0, 0.0));

        // No terrain: ground plane at y=0.
        let hit = raycast(Vec3::new(0.0, 3.0, 0.0), Vec3::new(0.0, -1.0, 0.0), 100.0, &[], None, 0.0, &[], &[]).unwrap();
        assert_eq!(hit.kind, RayHitKind::GroundPlane);
        assert_eq!(hit.distance, 3.0);
    }

    #[test]
    fn raycast_entity_aabb() {
        let entities = [Entity::new(9, Vec3::new(4.0, 0.0, 0.0), 100.0)];
        let hit = raycast(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0, &[], None, -100.0, &[], &entities).unwrap();
        assert_eq!(hit.kind, RayHitKind::Entity);
        assert_eq!(hit.entity_id, Some(9));
        assert!((hit.distance - 3.6).abs() < 1e-6, "d={}", hit.distance); // 4 - radius 0.4
    }

    #[test]
    fn pickup_validation() {
        let ok = Pickup { id: 1, position: Vec3::ZERO, kind: PickupKind::Health, amount: 25.0, radius: 0.5, taken: false };
        assert!(ok.validate().is_ok());
        let mut bad = ok.clone();
        bad.amount = 0.0;
        assert!(bad.validate().is_err());
        let mut bad = ok;
        bad.radius = f32::NAN;
        assert!(bad.validate().is_err());
    }
}
