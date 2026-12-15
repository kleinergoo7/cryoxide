//! Versioned, checksummed binary snapshots, recordings, and diffs.
//!
//! Snapshot format v15 (all integers little-endian). Recordings
//! additionally store per-input equipment flags (medkit, grenade,
//! dash, surge as u8 each, added in v8) and vehicle fields
//! (throttle f32, steer f32, brake/enter/exit u8 each, added in
//! v10). v9 appended nav-grid and AI-agent sections after pickups;
//! v10 appends the vehicle section after agents; v11 appends
//! collider-health (f32 per collider), water regions (AABBs), and
//! vegetation after vehicles; v12 appends per-body angular
//! velocity/orientation/inertia after owner:
//! ```text
//! magic "FPS1" | version u32 | tick u64 | tick_rate_hz u64 | rng_state u64
//! config: seed u64, gravity f32, ground_y f32, max_entities u32,
//!         player_accel f32, jump_velocity f32, friction f32, step_height f32
//! entity_count u32
//! per entity: id u64, position xyz f32, velocity xyz f32, health f32,
//!             max_health f32, radius f32, height f32, alive u8,
//!             grounded u8, facing xyz f32, inventory_count u32 +
//! per entity: id u64, pos xyz f32, vel xyz f32, health f32, max_health f32,
//!             radius f32, height f32, alive u8, grounded u8,
//!             inventory: count u32, per stack kind u8 (0=medkit, 1=grenade)
//!               count u32; abilities: count u32, per entry kind u8
//!               (0=dash, 1=surge) ready_at u64
//! collider_count u32
//! per collider: kind u8 (0=box, 1=ramp), min xyz f32, max xyz f32,
//!               rise_axis u8, rising_positive u8
//! terrain: present u8; if 1: origin_x f32, origin_z f32, cell f32,
//!          width u32, depth u32, heights f32 * (width*depth)
//! body_count u32
//! per body: id u64, pos xyz f32, vel xyz f32, radius f32, mass f32,
//!           restitution f32, friction f32, ttl_ticks u32,
//!           damage_on_impact f32, owner_present u8, owner u64,
//!           angular_velocity xyz f32, orientation xyzw f32, inertia f32
//! pickup_count u32
//! per pickup: id u64, pos xyz f32, kind u8 (0=health), amount f32,
//!             radius f32, taken u8
//! nav_grid: present u8; if 1: origin_x f32, origin_z f32, cell f32,
//!           width u32, depth u32, blocked u8 * (width*depth)
//! agent_count u32
//! per agent: entity_id u64, state u8, target_present u8 + target u64,
//!            has_last_seen u8, last_seen xyz f32, last_seen_tick u64,
//!            facing xyz f32, path_count u32 + points xyz f32,
//!            path_index u32, patrol_index u32, next_attack_tick u64,
//!            next_repath_tick u64, config: perception_range f32,
//!            fov_cos f32, close_range f32, memory_ticks u64,
//!            move_speed f32, attack_range f32, attack_damage f32,
//!            attack_cooldown_ticks u64, repath_interval_ticks u64,
//!            patrol_count u32 + points xyz f32
//! vehicle_count u32
//! per vehicle: id u64, pos xyz f32, yaw f32, speed f32, steering f32,
//!              driver_present u8 + driver u64, config f32 x9
//!              (max_speed, reverse_max_speed, engine_accel, brake_decel,
//!               drag, wheelbase, max_steer_angle, steer_rate, radius)
//! crc32 u32 (over all preceding bytes)
//! ```

use crate::config::EngineConfig;
use crate::hash::{crc32, fnv1a64};
use crate::math::{Aabb, Vec3};
use crate::ai::{AiAgent, AiConfig, AiState, NavGrid};
use crate::combat::{Pickup, PickupKind};
use crate::inventory::{AbilityKind, ItemKind, InventoryStack};
use crate::physics::RigidBody;
use crate::sim::{BallSocketJoint, DistanceJoint, Entity, HingeJoint, InputFrame, Simulation, SpringJoint, StaticCollider, Vegetation, VegetationKind, WaterRegion};
use crate::terrain::Heightfield;
use crate::vehicle::{Vehicle, VehicleConfig};
use std::collections::BTreeMap;
use std::fmt;

/// Snapshot format version. v16 adds the `scene_id` word after
/// `rng_state` (deterministic cross-scene restore: a load must
/// land in the scene the snapshot was taken in). Old snapshots
/// are rejected with `UnsupportedVersion` (regenerate fixtures
/// with `cryoxide-headless scenario`).
pub const SNAPSHOT_VERSION: u32 = 17;
const SNAPSHOT_MAGIC: &[u8; 4] = b"FPS1";
const RECORDING_MAGIC: &[u8; 4] = b"FPSR";
/// Recording wrapper version. Bumped independently of
/// [`SNAPSHOT_VERSION`] when the per-tick input record gains fields:
/// v16 appends `fire` + `aim` to each input. Old recordings are
/// rejected with `UnsupportedVersion` (regenerate with
/// `cryoxide_tools scenario`).
pub const RECORDING_VERSION: u32 = 16;

/// Minimum prefix length needed to read the snapshot header fields
/// returned by [`probe_header`], from the `to_bytes`/`from_bytes`
/// layout: magic `FPS1` (4) + version u32 (4) + tick u64 (8) +
/// tick_rate_hz u64 (8) + rng_state u64 (8) + scene_id u32 (4)
/// (the v16 `scene_id` word added after `rng_state`).
pub const HEADER_PROBE_LEN: usize = 4 + 4 + 8 + 8 + 8 + 4;

/// Probe only the fixed-size snapshot header, without reading or
/// parsing the (potentially ~67 MB) body, e.g. to list save slots.
///
/// Returns `Some((tick, scene_id))` when `bytes` holds at least
/// [`HEADER_PROBE_LEN`] bytes with the `FPS1` magic and the current
/// [`SNAPSHOT_VERSION`] (validated exactly as in
/// `Snapshot::from_bytes`), and `None` on truncation, bad magic, or
/// unsupported version. Never panics on arbitrary input.
///
/// Header-only: the trailing CRC, `tick_rate_hz` validity, config,
/// and body are intentionally not validated, so a `Some` result does
/// not guarantee `Snapshot::from_bytes` would succeed.
pub fn probe_header(bytes: &[u8]) -> Option<(u64, u32)> {
    if bytes.len() < HEADER_PROBE_LEN {
        return None;
    }
    if &bytes[0..4] != SNAPSHOT_MAGIC {
        return None;
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    if version != SNAPSHOT_VERSION {
        return None;
    }
    let tick = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    // Bytes 16..24 are tick_rate_hz and 24..32 are rng_state; both
    // are skipped (not validated) by this header-only probe.
    let scene_id = u32::from_le_bytes(bytes[32..36].try_into().ok()?);
    Some((tick, scene_id))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotError {
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    BadCrc { expected: u32, actual: u32 },
    TrailingBytes(usize),
    InvalidData(String),
}

impl fmt::Display for SnapshotError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadMagic => write!(f, "bad magic"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported version {v}"),
            Self::Truncated => write!(f, "truncated data"),
            Self::BadCrc { expected, actual } => {
                write!(f, "crc mismatch (stored {expected:#010x}, computed {actual:#010x})")
            }
            Self::TrailingBytes(n) => write!(f, "{n} trailing bytes"),
            Self::InvalidData(m) => write!(f, "invalid data: {m}"),
        }
    }
}

impl std::error::Error for SnapshotError {}

fn write_config(buf: &mut Vec<u8>, c: &EngineConfig) {
    buf.extend_from_slice(&c.seed.to_le_bytes());
    buf.extend_from_slice(&c.gravity.to_bits().to_le_bytes());
    buf.extend_from_slice(&c.ground_y.to_bits().to_le_bytes());
    buf.extend_from_slice(&c.max_entities.to_le_bytes());
    buf.extend_from_slice(&c.player_accel.to_bits().to_le_bytes());
    buf.extend_from_slice(&c.jump_velocity.to_bits().to_le_bytes());
    buf.extend_from_slice(&c.friction.to_bits().to_le_bytes());
    buf.extend_from_slice(&c.step_height.to_bits().to_le_bytes());
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], SnapshotError> {
        let end = self.pos.checked_add(n).ok_or(SnapshotError::Truncated)?;
        if end > self.data.len() {
            return Err(SnapshotError::Truncated);
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, SnapshotError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, SnapshotError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, SnapshotError> {
        Ok(f32::from_bits(self.u32()?))
    }
    fn u8(&mut self) -> Result<u8, SnapshotError> {
        Ok(self.take(1)?[0])
    }
    fn finish(&self) -> Result<(), SnapshotError> {
        if self.pos != self.data.len() {
            return Err(SnapshotError::TrailingBytes(self.data.len() - self.pos));
        }
        Ok(())
    }
}

fn read_config(r: &mut Reader) -> Result<EngineConfig, SnapshotError> {
    let seed = r.u64()?;
    let gravity = r.f32()?;
    let ground_y = r.f32()?;
    let max_entities = r.u32()?;
    let player_accel = r.f32()?;
    let jump_velocity = r.f32()?;
    let friction = r.f32()?;
    let step_height = r.f32()?;
    // tick_rate_hz is read by the caller before config; placeholder replaced there.
    Ok(EngineConfig {
        tick_rate_hz: 60,
        seed,
        gravity,
        ground_y,
        max_entities,
        player_accel,
        jump_velocity,
        friction,
        step_height,
        // Presentation fields are not serialized in snapshots
        // (see write_config); restore them to their defaults.
        window_width: 1280,
        window_height: 720,
        vsync: true,
        shadows: true,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub tick: u64,
    pub rng_state: u64,
    /// Opaque scene identifier from `Simulation::scene_id`.
    pub scene_id: u32,
    pub config: EngineConfig,
    pub entities: Vec<Entity>,
    pub colliders: Vec<StaticCollider>,
    pub terrain: Option<Heightfield>,
    pub bodies: Vec<RigidBody>,
    pub pickups: Vec<Pickup>,
    pub nav_grid: Option<NavGrid>,
    pub agents: Vec<AiAgent>,
    pub vehicles: Vec<Vehicle>,
    pub collider_health: Vec<f32>,
    pub waters: Vec<WaterRegion>,
    pub vegetation: Vec<Vegetation>,
    pub joints: Vec<DistanceJoint>,
    pub ball_sockets: Vec<BallSocketJoint>,
    pub springs: Vec<SpringJoint>,
    pub hinges: Vec<HingeJoint>,
}

impl Snapshot {
    pub fn capture(sim: &Simulation) -> Self {
        Self {
            tick: sim.tick,
            rng_state: sim.rng.state(),
            scene_id: sim.scene_id,
            config: sim.config,
            entities: sim.entities.clone(),
            colliders: sim.colliders.clone(),
            terrain: sim.terrain.as_deref().cloned(),
            bodies: sim.bodies.clone(),
            pickups: sim.pickups.clone(),
            nav_grid: sim.nav_grid.clone(),
            agents: sim.agents.clone(),
            vehicles: sim.vehicles.clone(),
            collider_health: sim.collider_health.clone(),
            waters: sim.waters.clone(),
            vegetation: sim.vegetation.clone(),
            joints: sim.joints.clone(),
            ball_sockets: sim.ball_sockets.clone(),
            springs: sim.springs.clone(),
            hinges: sim.hinges.clone(),
        }
    }

    pub fn restore(&self) -> Simulation {
        let mut sim = Simulation::new(self.config);
        sim.tick = self.tick;
        sim.scene_id = self.scene_id;
        sim.rng = crate::rng::Rng::from_state(self.rng_state);
        sim.entities = self.entities.clone();
        sim.colliders = self.colliders.clone();
        sim.terrain = self.terrain.clone().map(std::sync::Arc::new);
        sim.bodies = self.bodies.clone();
        sim.pickups = self.pickups.clone();
        sim.next_pickup_id = self.pickups.iter().map(|p| p.id).max().map(|m| m + 1).unwrap_or(1);
        sim.next_body_id = self.bodies.iter().map(|b| b.id).max().map(|m| m + 1).unwrap_or(1);
        sim.next_id = self.entities.iter().map(|e| e.id).max().map(|m| m + 1).unwrap_or(1);
        sim.nav_grid = self.nav_grid.clone();
        sim.agents = self.agents.clone();
        sim.vehicles = self.vehicles.clone();
        sim.next_vehicle_id =
            self.vehicles.iter().map(|v| v.id).max().map(|m| m + 1).unwrap_or(1);
        sim.collider_health = self.collider_health.clone();
        sim.waters = self.waters.clone();
        sim.vegetation = self.vegetation.clone();
        sim.next_vegetation_id =
            self.vegetation.iter().map(|v| v.id).max().map(|m| m + 1).unwrap_or(1);
        sim.joints = self.joints.clone();
        sim.ball_sockets = self.ball_sockets.clone();
        sim.springs = self.springs.clone();
        sim.hinges = self.hinges.clone();
        sim.next_joint_id = [self.joints.iter().map(|j| j.id).max(), self.ball_sockets.iter().map(|j| j.id).max(), self.springs.iter().map(|j| j.id).max(), self.hinges.iter().map(|j| j.id).max()]
            .into_iter()
            .flatten()
            .max()
            .map(|m| m + 1)
            .unwrap_or(1);
        sim
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::with_capacity(64 + self.entities.len() * 50 + self.colliders.len() * 26 + self.bodies.len() * 52 + self.pickups.len() * 29);
        buf.extend_from_slice(SNAPSHOT_MAGIC);
        buf.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        buf.extend_from_slice(&self.tick.to_le_bytes());
        buf.extend_from_slice(&self.config.tick_rate_hz.to_le_bytes());
        buf.extend_from_slice(&self.rng_state.to_le_bytes());
        buf.extend_from_slice(&self.scene_id.to_le_bytes());
        write_config(&mut buf, &self.config);
        buf.extend_from_slice(&(self.entities.len() as u32).to_le_bytes());
        for e in &self.entities {
            buf.extend_from_slice(&e.id.to_le_bytes());
            for v in [e.position, e.velocity] {
                buf.extend_from_slice(&v.x.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.y.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.z.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&e.health.to_bits().to_le_bytes());
            buf.extend_from_slice(&e.max_health.to_bits().to_le_bytes());
            buf.extend_from_slice(&e.radius.to_bits().to_le_bytes());
            buf.extend_from_slice(&e.height.to_bits().to_le_bytes());
            buf.push(e.alive as u8);
            buf.push(e.grounded as u8);
            for v in [e.facing] {
                buf.extend_from_slice(&v.x.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.y.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.z.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&(e.inventory.len() as u32).to_le_bytes());
            for stack in &e.inventory {
                buf.push(stack.kind as u8);
                buf.extend_from_slice(&stack.count.to_le_bytes());
            }
            buf.extend_from_slice(&(e.ability_ready_at.len() as u32).to_le_bytes());
            for (kind, ready_at) in &e.ability_ready_at {
                buf.push(*kind as u8);
                buf.extend_from_slice(&ready_at.to_le_bytes());
            }
        }
        buf.extend_from_slice(&(self.colliders.len() as u32).to_le_bytes());
        for c in &self.colliders {
            let (kind, aabb, rise_axis, rising) = match c {
                StaticCollider::Box(b) => (0u8, *b, 0u8, 0u8),
                StaticCollider::Ramp { aabb, rise_axis, rising_positive } => {
                    (1u8, *aabb, *rise_axis, *rising_positive as u8)
                }
            };
            buf.push(kind);
            for v in [aabb.min.x, aabb.min.y, aabb.min.z, aabb.max.x, aabb.max.y, aabb.max.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.push(rise_axis);
            buf.push(rising);
        }
        match &self.terrain {
            None => buf.push(0),
            Some(tf) => {
                buf.push(1);
                buf.extend_from_slice(&tf.origin_x.to_bits().to_le_bytes());
                buf.extend_from_slice(&tf.origin_z.to_bits().to_le_bytes());
                buf.extend_from_slice(&tf.cell_size.to_bits().to_le_bytes());
                buf.extend_from_slice(&tf.width.to_le_bytes());
                buf.extend_from_slice(&tf.depth.to_le_bytes());
                for h in &tf.heights {
                    buf.extend_from_slice(&h.to_bits().to_le_bytes());
                }
            }
        }
        buf.extend_from_slice(&(self.bodies.len() as u32).to_le_bytes());
        for b in &self.bodies {
            buf.extend_from_slice(&b.id.to_le_bytes());
            for v in [b.position, b.velocity] {
                buf.extend_from_slice(&v.x.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.y.to_bits().to_le_bytes());
                buf.extend_from_slice(&v.z.to_bits().to_le_bytes());
            }
            for v in [b.radius, b.mass, b.restitution, b.friction] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&b.ttl_ticks.to_le_bytes());
            buf.extend_from_slice(&b.damage_on_impact.to_bits().to_le_bytes());
            match b.owner {
                Some(owner) => {
                    buf.push(1);
                    buf.extend_from_slice(&owner.to_le_bytes());
                }
                None => {
                    buf.push(0);
                    buf.extend_from_slice(&0u64.to_le_bytes());
                }
            }
            for v in [b.angular_velocity.x, b.angular_velocity.y, b.angular_velocity.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            for v in b.orientation {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&b.inertia.to_bits().to_le_bytes());
            buf.push(b.sleeping as u8);
            buf.extend_from_slice(&b.sleep_timer.to_bits().to_le_bytes());
        }
        buf.extend_from_slice(&(self.pickups.len() as u32).to_le_bytes());
        for p in &self.pickups {
            buf.extend_from_slice(&p.id.to_le_bytes());
            for v in [p.position.x, p.position.y, p.position.z, p.amount, p.radius] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.push(match p.kind { PickupKind::Health => 0 });
            buf.push(p.taken as u8);
        }
        match &self.nav_grid {
            None => buf.push(0),
            Some(grid) => {
                buf.push(1);
                for v in [grid.origin_x, grid.origin_z, grid.cell_size] {
                    buf.extend_from_slice(&v.to_bits().to_le_bytes());
                }
                buf.extend_from_slice(&grid.width.to_le_bytes());
                buf.extend_from_slice(&grid.depth.to_le_bytes());
                for b in &grid.blocked {
                    buf.push(*b as u8);
                }
            }
        }
        buf.extend_from_slice(&(self.agents.len() as u32).to_le_bytes());
        for a in &self.agents {
            buf.extend_from_slice(&a.entity_id.to_le_bytes());
            buf.push(a.state as u8);
            match a.target {
                Some(t) => {
                    buf.push(1);
                    buf.extend_from_slice(&t.to_le_bytes());
                }
                None => {
                    buf.push(0);
                    buf.extend_from_slice(&0u64.to_le_bytes());
                }
            }
            match a.last_seen {
                Some(p) => {
                    buf.push(1);
                    for v in [p.x, p.y, p.z] {
                        buf.extend_from_slice(&v.to_bits().to_le_bytes());
                    }
                }
                None => {
                    buf.push(0);
                    for _ in 0..3 {
                        buf.extend_from_slice(&0f32.to_bits().to_le_bytes());
                    }
                }
            }
            buf.extend_from_slice(&a.last_seen_tick.to_le_bytes());
            for v in [a.facing.x, a.facing.y, a.facing.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&(a.path.len() as u32).to_le_bytes());
            for p in &a.path {
                for v in [p.x, p.y, p.z] {
                    buf.extend_from_slice(&v.to_bits().to_le_bytes());
                }
            }
            buf.extend_from_slice(&(a.path_index as u32).to_le_bytes());
            buf.extend_from_slice(&(a.patrol_index as u32).to_le_bytes());
            buf.extend_from_slice(&a.next_attack_tick.to_le_bytes());
            buf.extend_from_slice(&a.next_repath_tick.to_le_bytes());
            let c = &a.config;
            for v in [c.perception_range, c.fov_cos, c.close_range] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&c.memory_ticks.to_le_bytes());
            for v in [c.move_speed, c.attack_range, c.attack_damage] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&c.attack_cooldown_ticks.to_le_bytes());
            buf.extend_from_slice(&c.repath_interval_ticks.to_le_bytes());
            buf.extend_from_slice(&(c.patrol_points.len() as u32).to_le_bytes());
            for p in &c.patrol_points {
                for v in [p.x, p.y, p.z] {
                    buf.extend_from_slice(&v.to_bits().to_le_bytes());
                }
            }
        }
        buf.extend_from_slice(&(self.vehicles.len() as u32).to_le_bytes());
        for v in &self.vehicles {
            buf.extend_from_slice(&v.id.to_le_bytes());
            for val in [v.position.x, v.position.y, v.position.z, v.yaw, v.speed, v.steering] {
                buf.extend_from_slice(&val.to_bits().to_le_bytes());
            }
            match v.driver {
                Some(d) => {
                    buf.push(1);
                    buf.extend_from_slice(&d.to_le_bytes());
                }
                None => {
                    buf.push(0);
                    buf.extend_from_slice(&0u64.to_le_bytes());
                }
            }
            let c = &v.config;
            for val in [
                c.max_speed,
                c.reverse_max_speed,
                c.engine_accel,
                c.brake_decel,
                c.drag,
                c.wheelbase,
                c.max_steer_angle,
                c.steer_rate,
                c.radius,
            ] {
                buf.extend_from_slice(&val.to_bits().to_le_bytes());
            }
        }
        buf.extend_from_slice(&(self.collider_health.len() as u32).to_le_bytes());
        for h in &self.collider_health {
            buf.extend_from_slice(&h.to_bits().to_le_bytes());
        }
        buf.extend_from_slice(&(self.waters.len() as u32).to_le_bytes());
        for w in &self.waters {
            for v in [w.aabb.min.x, w.aabb.min.y, w.aabb.min.z, w.aabb.max.x, w.aabb.max.y, w.aabb.max.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
        buf.extend_from_slice(&(self.vegetation.len() as u32).to_le_bytes());
        for v in &self.vegetation {
            buf.extend_from_slice(&v.id.to_le_bytes());
            for val in [v.position.x, v.position.y, v.position.z, v.radius, v.health, v.max_health] {
                buf.extend_from_slice(&val.to_bits().to_le_bytes());
            }
            buf.push(v.kind as u8);
        }
        buf.extend_from_slice(&(self.joints.len() as u32).to_le_bytes());
        for j in &self.joints {
            buf.extend_from_slice(&j.id.to_le_bytes());
            buf.extend_from_slice(&j.a.to_le_bytes());
            buf.extend_from_slice(&j.b.to_le_bytes());
            buf.extend_from_slice(&j.rest_length.to_bits().to_le_bytes());
            buf.extend_from_slice(&j.stiffness.to_bits().to_le_bytes());
            match j.max_force {
                Some(f) => {
                    buf.push(1);
                    buf.extend_from_slice(&f.to_bits().to_le_bytes());
                }
                None => {
                    buf.push(0);
                    buf.extend_from_slice(&0f32.to_bits().to_le_bytes());
                }
            }
        }
        buf.extend_from_slice(&(self.ball_sockets.len() as u32).to_le_bytes());
        for j in &self.ball_sockets {
            buf.extend_from_slice(&j.id.to_le_bytes());
            buf.extend_from_slice(&j.a.to_le_bytes());
            buf.extend_from_slice(&j.b.to_le_bytes());
            for v in [j.anchor_a.x, j.anchor_a.y, j.anchor_a.z, j.anchor_b.x, j.anchor_b.y, j.anchor_b.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&j.stiffness.to_bits().to_le_bytes());
        }
        buf.extend_from_slice(&(self.springs.len() as u32).to_le_bytes());
        for j in &self.springs {
            buf.extend_from_slice(&j.id.to_le_bytes());
            buf.extend_from_slice(&j.a.to_le_bytes());
            buf.extend_from_slice(&j.b.to_le_bytes());
            for v in [j.rest_length, j.spring_k, j.damping] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
        buf.extend_from_slice(&(self.hinges.len() as u32).to_le_bytes());
        for j in &self.hinges {
            buf.extend_from_slice(&j.id.to_le_bytes());
            buf.extend_from_slice(&j.a.to_le_bytes());
            buf.extend_from_slice(&j.b.to_le_bytes());
            for v in [j.anchor_a.x, j.anchor_a.y, j.anchor_a.z, j.anchor_b.x, j.anchor_b.y, j.anchor_b.z, j.axis.x, j.axis.y, j.axis.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.extend_from_slice(&j.stiffness.to_bits().to_le_bytes());
            match j.motor_target_rate {
                Some(r) => {
                    buf.push(1);
                    buf.extend_from_slice(&r.to_bits().to_le_bytes());
                }
                None => {
                    buf.push(0);
                    buf.extend_from_slice(&0f32.to_bits().to_le_bytes());
                }
            }
        }
        let crc = crc32(&buf);
        buf.extend_from_slice(&crc.to_le_bytes());
        buf
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, SnapshotError> {
        if data.len() < 4 || &data[0..4] != SNAPSHOT_MAGIC {
            return Err(SnapshotError::BadMagic);
        }
        if data.len() < 8 {
            return Err(SnapshotError::Truncated);
        }
        // Verify CRC first when present (last 4 bytes).
        if data.len() < 12 {
            return Err(SnapshotError::Truncated);
        }
        let (body, crc_bytes) = data.split_at(data.len() - 4);
        let stored = u32::from_le_bytes(crc_bytes.try_into().unwrap());
        let computed = crc32(body);
        if stored != computed {
            return Err(SnapshotError::BadCrc { expected: stored, actual: computed });
        }
        let mut r = Reader::new(body);
        r.take(4)?; // magic
        let version = r.u32()?;
        if version != SNAPSHOT_VERSION {
            return Err(SnapshotError::UnsupportedVersion(version));
        }
        let tick = r.u64()?;
        let tick_rate_hz = r.u64()?;
        let rng_state = r.u64()?;
        let scene_id = r.u32()?;
        let mut config = read_config(&mut r)?;
        config.tick_rate_hz = tick_rate_hz;
        if tick_rate_hz == 0 || tick_rate_hz > 1000 {
            return Err(SnapshotError::InvalidData(format!("tick_rate_hz={tick_rate_hz}")));
        }
        let count = r.u32()? as usize;
        // Each entity is at least 70 bytes (62 fixed + two count
        // words); guard against absurd counts before allocating
        // based on untrusted input.
        if count > (body.len() / 70) + 1 {
            return Err(SnapshotError::InvalidData(format!("entity_count={count}")));
        }
        let mut entities = Vec::with_capacity(count);
        for _ in 0..count {
            let id = r.u64()?;
            let position = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let velocity = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let health = r.f32()?;
            let max_health = r.f32()?;
            let radius = r.f32()?;
            let height = r.f32()?;
            let alive = r.u8()? != 0;
            let grounded = r.u8()? != 0;
            let facing = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let inv_count = r.u32()? as usize;
            if inv_count > 16 {
                return Err(SnapshotError::InvalidData(format!("inventory_count={inv_count}")));
            }
            let mut inventory = Vec::with_capacity(inv_count);
            for _ in 0..inv_count {
                let kind_byte = r.u8()?;
                let kind = ItemKind::from_byte(kind_byte).ok_or_else(|| {
                    SnapshotError::InvalidData(format!("item_kind={kind_byte}"))
                })?;
                let stack = InventoryStack { kind, count: r.u32()? };
                stack.validate().map_err(SnapshotError::InvalidData)?;
                if inventory.iter().any(|s: &InventoryStack| s.kind == kind) {
                    return Err(SnapshotError::InvalidData(format!("duplicate item_kind={kind_byte}")));
                }
                inventory.push(stack);
            }
            let ability_count = r.u32()? as usize;
            if ability_count > 2 {
                return Err(SnapshotError::InvalidData(format!("ability_count={ability_count}")));
            }
            let mut ability_ready_at = Vec::with_capacity(ability_count);
            for _ in 0..ability_count {
                let kind_byte = r.u8()?;
                let kind = AbilityKind::from_byte(kind_byte).ok_or_else(|| {
                    SnapshotError::InvalidData(format!("ability_kind={kind_byte}"))
                })?;
                let ready_at = r.u64()?;
                if ability_ready_at.iter().any(|(k, _): &(AbilityKind, u64)| *k == kind) {
                    return Err(SnapshotError::InvalidData(format!("duplicate ability_kind={kind_byte}")));
                }
                ability_ready_at.push((kind, ready_at));
            }
            entities.push(Entity { id, position, velocity, health, max_health, radius, height, alive, grounded, inventory, ability_ready_at, facing });
        }
        let collider_count = r.u32()? as usize;
        if collider_count > (body.len() / 26) + 1 {
            return Err(SnapshotError::InvalidData(format!("collider_count={collider_count}")));
        }
        let mut colliders = Vec::with_capacity(collider_count);
        for _ in 0..collider_count {
            let kind = r.u8()?;
            let min = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let max = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let rise_axis = r.u8()?;
            let rising_positive = r.u8()? != 0;
            let aabb = Aabb::new(min, max);
            let collider = match kind {
                0 => StaticCollider::Box(aabb),
                1 => {
                    if rise_axis != 0 && rise_axis != 2 {
                        return Err(SnapshotError::InvalidData(format!("rise_axis={rise_axis}")));
                    }
                    StaticCollider::Ramp { aabb, rise_axis, rising_positive }
                }
                other => {
                    return Err(SnapshotError::InvalidData(format!("collider_kind={other}")));
                }
            };
            colliders.push(collider);
        }
        let terrain_present = r.u8()?;
        let terrain = match terrain_present {
            0 => None,
            1 => {
                let origin_x = r.f32()?;
                let origin_z = r.f32()?;
                let cell_size = r.f32()?;
                let width = r.u32()?;
                let depth = r.u32()?;
                let count = (width as usize).checked_mul(depth as usize).ok_or_else(|| {
                    SnapshotError::InvalidData("terrain size overflow".to_string())
                })?;
                let remaining = body.len() - r.pos;
                if count > remaining / 4 + 1 {
                    return Err(SnapshotError::InvalidData(format!(
                        "terrain height count {count} exceeds remaining bytes"
                    )));
                }
                let mut heights = Vec::with_capacity(count);
                for _ in 0..count {
                    heights.push(r.f32()?);
                }
                Some(Heightfield::new(origin_x, origin_z, cell_size, width, depth, heights)
                    .map_err(SnapshotError::InvalidData)?)
            }
            other => {
                return Err(SnapshotError::InvalidData(format!("terrain_present={other}")));
            }
        };
        let body_count = r.u32()? as usize;
        if body_count > ((body.len() - r.pos) / 102) + 1 {
            return Err(SnapshotError::InvalidData(format!("body_count={body_count}")));
        }
        let mut bodies = Vec::with_capacity(body_count);
        for _ in 0..body_count {
            let id = r.u64()?;
            let position = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let velocity = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let radius = r.f32()?;
            let mass = r.f32()?;
            let restitution = r.f32()?;
            let friction = r.f32()?;
            let ttl_ticks = r.u32()?;
            let damage_on_impact = r.f32()?;
            let owner_present = r.u8()?;
            let owner_raw = r.u64()?;
            let owner = match owner_present {
                0 => None,
                1 => Some(owner_raw),
                other => {
                    return Err(SnapshotError::InvalidData(format!("owner_present={other}")));
                }
            };
            let angular_velocity = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let orientation = [r.f32()?, r.f32()?, r.f32()?, r.f32()?];
            let inertia = r.f32()?;
            let sleeping = r.u8()? != 0;
            let sleep_timer = r.f32()?;
            let body = RigidBody { id, position, velocity, radius, mass, restitution, friction, ttl_ticks, damage_on_impact, owner, angular_velocity, orientation, inertia, sleeping, sleep_timer };
            body.validate().map_err(SnapshotError::InvalidData)?;
            bodies.push(body);
        }
        let pickup_count = r.u32()? as usize;
        if pickup_count > ((body.len() - r.pos) / 30) + 1 {
            return Err(SnapshotError::InvalidData(format!("pickup_count={pickup_count}")));
        }
        let mut pickups = Vec::with_capacity(pickup_count);
        for _ in 0..pickup_count {
            let id = r.u64()?;
            let position = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let amount = r.f32()?;
            let radius = r.f32()?;
            let kind = match r.u8()? {
                0 => PickupKind::Health,
                other => {
                    return Err(SnapshotError::InvalidData(format!("pickup_kind={other}")));
                }
            };
            let taken = r.u8()? != 0;
            let pickup = Pickup { id, position, kind, amount, radius, taken };
            pickup.validate().map_err(SnapshotError::InvalidData)?;
            pickups.push(pickup);
        }
        let nav_present = r.u8()?;
        let nav_grid = match nav_present {
            0 => None,
            1 => {
                let origin_x = r.f32()?;
                let origin_z = r.f32()?;
                let cell_size = r.f32()?;
                let width = r.u32()?;
                let depth = r.u32()?;
                let count = (width as usize).checked_mul(depth as usize).ok_or_else(|| {
                    SnapshotError::InvalidData("nav grid size overflow".to_string())
                })?;
                if count > 1_048_576 {
                    return Err(SnapshotError::InvalidData(format!("nav cells={count}")));
                }
                let mut blocked = Vec::with_capacity(count);
                for _ in 0..count {
                    blocked.push(r.u8()? != 0);
                }
                let grid = NavGrid { origin_x, origin_z, cell_size, width, depth, blocked };
                grid.validate().map_err(SnapshotError::InvalidData)?;
                Some(grid)
            }
            other => {
                return Err(SnapshotError::InvalidData(format!("nav_present={other}")));
            }
        };
        let agent_count = r.u32()? as usize;
        if agent_count > ((body.len() - r.pos) / 16) + 1 {
            return Err(SnapshotError::InvalidData(format!("agent_count={agent_count}")));
        }
        let mut agents = Vec::with_capacity(agent_count);
        for _ in 0..agent_count {
            let entity_id = r.u64()?;
            let state_byte = r.u8()?;
            let state = AiState::from_byte(state_byte).ok_or_else(|| {
                SnapshotError::InvalidData(format!("ai_state={state_byte}"))
            })?;
            let target = match r.u8()? {
                0 => {
                    let _ = r.u64()?;
                    None
                }
                1 => Some(r.u64()?),
                other => {
                    return Err(SnapshotError::InvalidData(format!("ai_target_present={other}")));
                }
            };
            let last_seen = match r.u8()? {
                0 => {
                    for _ in 0..3 {
                        let _ = r.f32()?;
                    }
                    None
                }
                1 => Some(Vec3::new(r.f32()?, r.f32()?, r.f32()?)),
                other => {
                    return Err(SnapshotError::InvalidData(format!("ai_last_seen_present={other}")));
                }
            };
            let last_seen_tick = r.u64()?;
            let facing = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let path_count = r.u32()? as usize;
            if path_count > ((body.len() - r.pos) / 12) + 1 {
                return Err(SnapshotError::InvalidData(format!("ai_path_count={path_count}")));
            }
            let mut path = Vec::with_capacity(path_count);
            for _ in 0..path_count {
                path.push(Vec3::new(r.f32()?, r.f32()?, r.f32()?));
            }
            let path_index = r.u32()? as usize;
            let patrol_index = r.u32()? as usize;
            let next_attack_tick = r.u64()?;
            let next_repath_tick = r.u64()?;
            let perception_range = r.f32()?;
            let fov_cos = r.f32()?;
            let close_range = r.f32()?;
            let memory_ticks = r.u64()?;
            let move_speed = r.f32()?;
            let attack_range = r.f32()?;
            let attack_damage = r.f32()?;
            let attack_cooldown_ticks = r.u64()?;
            let repath_interval_ticks = r.u64()?;
            let patrol_count = r.u32()? as usize;
            if patrol_count > ((body.len() - r.pos) / 12) + 1 {
                return Err(SnapshotError::InvalidData(format!("ai_patrol_count={patrol_count}")));
            }
            let mut patrol_points = Vec::with_capacity(patrol_count);
            for _ in 0..patrol_count {
                patrol_points.push(Vec3::new(r.f32()?, r.f32()?, r.f32()?));
            }
            let config = AiConfig {
                perception_range,
                fov_cos,
                close_range,
                memory_ticks,
                move_speed,
                attack_range,
                attack_damage,
                attack_cooldown_ticks,
                repath_interval_ticks,
                patrol_points,
            };
            config.validate().map_err(SnapshotError::InvalidData)?;
            if !facing.is_finite() {
                return Err(SnapshotError::InvalidData("non-finite ai facing".to_string()));
            }
            agents.push(AiAgent {
                entity_id,
                config,
                state,
                target,
                last_seen,
                last_seen_tick,
                facing,
                path,
                path_index,
                patrol_index,
                next_attack_tick,
                next_repath_tick,
            });
        }
        let vehicle_count = r.u32()? as usize;
        if vehicle_count > ((body.len() - r.pos) / 16) + 1 {
            return Err(SnapshotError::InvalidData(format!("vehicle_count={vehicle_count}")));
        }
        let mut vehicles = Vec::with_capacity(vehicle_count);
        for _ in 0..vehicle_count {
            let id = r.u64()?;
            let position = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let yaw = r.f32()?;
            let speed = r.f32()?;
            let steering = r.f32()?;
            let driver = match r.u8()? {
                0 => {
                    let _ = r.u64()?;
                    None
                }
                1 => Some(r.u64()?),
                other => {
                    return Err(SnapshotError::InvalidData(format!("vehicle_driver_present={other}")));
                }
            };
            let config = VehicleConfig {
                max_speed: r.f32()?,
                reverse_max_speed: r.f32()?,
                engine_accel: r.f32()?,
                brake_decel: r.f32()?,
                drag: r.f32()?,
                wheelbase: r.f32()?,
                max_steer_angle: r.f32()?,
                steer_rate: r.f32()?,
                radius: r.f32()?,
            };
            config.validate().map_err(SnapshotError::InvalidData)?;
            if !position.is_finite() || !yaw.is_finite() || !speed.is_finite() || !steering.is_finite() {
                return Err(SnapshotError::InvalidData("non-finite vehicle state".to_string()));
            }
            vehicles.push(Vehicle { id, position, yaw, speed, steering, driver, config });
        }
        let health_count = r.u32()? as usize;
        if health_count != colliders.len() {
            return Err(SnapshotError::InvalidData(format!(
                "collider_health_count={health_count} colliders={}",
                colliders.len()
            )));
        }
        let mut collider_health = Vec::with_capacity(health_count);
        for _ in 0..health_count {
            let h = r.f32()?;
            if !(h >= 0.0) && !h.is_infinite() {
                return Err(SnapshotError::InvalidData(format!("collider_health={h}")));
            }
            collider_health.push(h);
        }
        let water_count = r.u32()? as usize;
        if water_count > ((body.len() - r.pos) / 24) + 1 {
            return Err(SnapshotError::InvalidData(format!("water_count={water_count}")));
        }
        let mut waters = Vec::with_capacity(water_count);
        for _ in 0..water_count {
            let min = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let max = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let aabb = Aabb::new(min, max);
            if !min.is_finite() || !max.is_finite() || min.x > max.x || min.y > max.y || min.z > max.z {
                return Err(SnapshotError::InvalidData("invalid water aabb".to_string()));
            }
            waters.push(WaterRegion { aabb });
        }
        let veg_count = r.u32()? as usize;
        if veg_count > ((body.len() - r.pos) / 16) + 1 {
            return Err(SnapshotError::InvalidData(format!("vegetation_count={veg_count}")));
        }
        let mut vegetation = Vec::with_capacity(veg_count);
        for _ in 0..veg_count {
            let id = r.u64()?;
            let position = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let radius = r.f32()?;
            let health = r.f32()?;
            let max_health = r.f32()?;
            let kind_byte = r.u8()?;
            let kind = VegetationKind::from_byte(kind_byte).ok_or_else(|| {
                SnapshotError::InvalidData(format!("vegetation_kind={kind_byte}"))
            })?;
            if !position.is_finite() || !(radius > 0.0 && radius.is_finite()) || !(health >= 0.0 && health.is_finite()) || !(max_health > 0.0 && max_health.is_finite()) {
                return Err(SnapshotError::InvalidData("invalid vegetation state".to_string()));
            }
            vegetation.push(Vegetation { id, position, kind, radius, health, max_health });
        }
        let joint_count = r.u32()? as usize;
        if joint_count > ((body.len() - r.pos) / 32) + 1 {
            return Err(SnapshotError::InvalidData(format!("joint_count={joint_count}")));
        }
        let mut joints = Vec::with_capacity(joint_count);
        for _ in 0..joint_count {
            let id = r.u64()?;
            let a = r.u64()?;
            let b = r.u64()?;
            let rest_length = r.f32()?;
            let stiffness = r.f32()?;
            if !(rest_length > 0.0 && rest_length.is_finite()) || !(stiffness > 0.0 && stiffness <= 1.0) {
                return Err(SnapshotError::InvalidData("invalid joint parameters".to_string()));
            }
            let max_force = match r.u8()? {
                0 => {
                    let _ = r.f32()?;
                    None
                }
                1 => {
                    let f = r.f32()?;
                    if !(f > 0.0 && f.is_finite()) {
                        return Err(SnapshotError::InvalidData("invalid joint max_force".to_string()));
                    }
                    Some(f)
                }
                other => {
                    return Err(SnapshotError::InvalidData(format!("joint_max_force_present={other}")));
                }
            };
            joints.push(DistanceJoint { id, a, b, rest_length, stiffness, max_force });
        }
        let bs_count = r.u32()? as usize;
        if bs_count > ((body.len() - r.pos) / 40) + 1 {
            return Err(SnapshotError::InvalidData(format!("ball_socket_count={bs_count}")));
        }
        let mut ball_sockets = Vec::with_capacity(bs_count);
        for _ in 0..bs_count {
            let id = r.u64()?;
            let a = r.u64()?;
            let b = r.u64()?;
            let anchor_a = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let anchor_b = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let stiffness = r.f32()?;
            if !anchor_a.is_finite() || !anchor_b.is_finite() || !(stiffness > 0.0 && stiffness <= 1.0) {
                return Err(SnapshotError::InvalidData("invalid ball-socket joint".to_string()));
            }
            ball_sockets.push(BallSocketJoint { id, a, b, anchor_a, anchor_b, stiffness });
        }
        let spring_count = r.u32()? as usize;
        if spring_count > ((body.len() - r.pos) / 32) + 1 {
            return Err(SnapshotError::InvalidData(format!("spring_count={spring_count}")));
        }
        let mut springs = Vec::with_capacity(spring_count);
        for _ in 0..spring_count {
            let id = r.u64()?;
            let a = r.u64()?;
            let b = r.u64()?;
            let rest_length = r.f32()?;
            let spring_k = r.f32()?;
            let damping = r.f32()?;
            if !(rest_length > 0.0 && rest_length.is_finite()) || !(spring_k > 0.0 && spring_k.is_finite()) || !(damping >= 0.0 && damping.is_finite()) {
                return Err(SnapshotError::InvalidData("invalid spring joint".to_string()));
            }
            springs.push(SpringJoint { id, a, b, rest_length, spring_k, damping });
        }
        let hinge_count = r.u32()? as usize;
        if hinge_count > ((body.len() - r.pos) / 48) + 1 {
            return Err(SnapshotError::InvalidData(format!("hinge_count={hinge_count}")));
        }
        let mut hinges = Vec::with_capacity(hinge_count);
        for _ in 0..hinge_count {
            let id = r.u64()?;
            let a = r.u64()?;
            let b = r.u64()?;
            let anchor_a = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let anchor_b = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let axis_raw = Vec3::new(r.f32()?, r.f32()?, r.f32()?);
            let stiffness = r.f32()?;
            if !anchor_a.is_finite() || !anchor_b.is_finite() || !axis_raw.is_finite() || axis_raw.length_squared() == 0.0 || !(stiffness > 0.0 && stiffness <= 1.0) {
                return Err(SnapshotError::InvalidData("invalid hinge joint".to_string()));
            }
            let motor_target_rate = match r.u8()? {
                0 => {
                    let _ = r.f32()?;
                    None
                }
                1 => {
                    let rate = r.f32()?;
                    if !rate.is_finite() {
                        return Err(SnapshotError::InvalidData("invalid hinge motor rate".to_string()));
                    }
                    Some(rate)
                }
                other => {
                    return Err(SnapshotError::InvalidData(format!("hinge_motor_present={other}")));
                }
            };
            hinges.push(HingeJoint { id, a, b, anchor_a, anchor_b, axis: axis_raw.normalized(), stiffness, motor_target_rate });
        }
        r.finish()?;
        Ok(Self { tick, rng_state, scene_id, config, entities, colliders, terrain, bodies, pickups, nav_grid, agents, vehicles, collider_health, waters, vegetation, joints, ball_sockets, springs, hinges })
    }

    /// Deterministic fingerprint of the serialized state.
    pub fn fingerprint(&self) -> u64 {
        fnv1a64(&self.to_bytes())
    }
}

/// Field-by-field deterministic diff. Empty means identical snapshots.
pub fn diff(a: &Snapshot, b: &Snapshot) -> Vec<String> {
    let mut out = Vec::new();
    if a.tick != b.tick {
        out.push(format!("tick: {} != {}", a.tick, b.tick));
    }
    if a.rng_state != b.rng_state {
        out.push(format!("rng_state: {:#x} != {:#x}", a.rng_state, b.rng_state));
    }
    if a.scene_id != b.scene_id {
        out.push(format!("scene_id: {} != {}", a.scene_id, b.scene_id));
    }
    let cf = |name: &str, x: &str, y: &str, out: &mut Vec<String>| {
        if x != y {
            out.push(format!("config.{name}: {x} != {y}"));
        }
    };
    cf("tick_rate_hz", &a.config.tick_rate_hz.to_string(), &b.config.tick_rate_hz.to_string(), &mut out);
    cf("seed", &a.config.seed.to_string(), &b.config.seed.to_string(), &mut out);
    cf("gravity", &a.config.gravity.to_string(), &b.config.gravity.to_string(), &mut out);
    cf("ground_y", &a.config.ground_y.to_string(), &b.config.ground_y.to_string(), &mut out);
    cf("max_entities", &a.config.max_entities.to_string(), &b.config.max_entities.to_string(), &mut out);
    cf("player_accel", &a.config.player_accel.to_string(), &b.config.player_accel.to_string(), &mut out);
    cf("jump_velocity", &a.config.jump_velocity.to_string(), &b.config.jump_velocity.to_string(), &mut out);
    cf("friction", &a.config.friction.to_string(), &b.config.friction.to_string(), &mut out);
    cf("step_height", &a.config.step_height.to_string(), &b.config.step_height.to_string(), &mut out);

    fn by_id<'a>(s: &'a Snapshot) -> BTreeMap<u64, &'a Entity> {
        s.entities.iter().map(|e| (e.id, e)).collect()
    }
    let (ma, mb) = (by_id(a), by_id(b));
    let ids: std::collections::BTreeSet<u64> = ma.keys().chain(mb.keys()).copied().collect();
    for id in ids {
        match (ma.get(&id), mb.get(&id)) {
            (Some(_), None) => out.push(format!("entity {id}: only in first")),
            (None, Some(_)) => out.push(format!("entity {id}: only in second")),
            (Some(x), Some(y)) => {
                if x.position != y.position {
                    out.push(format!("entity {id}.position: {:?} != {:?}", x.position, y.position));
                }
                if x.velocity != y.velocity {
                    out.push(format!("entity {id}.velocity: {:?} != {:?}", x.velocity, y.velocity));
                }
                if x.health != y.health {
                    out.push(format!("entity {id}.health: {} != {}", x.health, y.health));
                }
                if x.max_health != y.max_health {
                    out.push(format!("entity {id}.max_health: {} != {}", x.max_health, y.max_health));
                }
                if x.radius != y.radius {
                    out.push(format!("entity {id}.radius: {} != {}", x.radius, y.radius));
                }
                if x.height != y.height {
                    out.push(format!("entity {id}.height: {} != {}", x.height, y.height));
                }
                if x.alive != y.alive {
                    out.push(format!("entity {id}.alive: {} != {}", x.alive, y.alive));
                }
                if x.grounded != y.grounded {
                    out.push(format!("entity {id}.grounded: {} != {}", x.grounded, y.grounded));
                }
                if x.inventory != y.inventory {
                    out.push(format!("entity {id}.inventory: {:?} != {:?}", x.inventory, y.inventory));
                }
                if x.ability_ready_at != y.ability_ready_at {
                    out.push(format!(
                        "entity {id}.ability_ready_at: {:?} != {:?}",
                        x.ability_ready_at, y.ability_ready_at
                    ));
                }
            }
            (None, None) => unreachable!(),
        }
    }
    if a.colliders.len() != b.colliders.len() {
        out.push(format!("colliders.len: {} != {}", a.colliders.len(), b.colliders.len()));
    }
    for (i, (x, y)) in a.colliders.iter().zip(b.colliders.iter()).enumerate() {
        if x != y {
            out.push(format!("collider {i}: {x:?} != {y:?}"));
        }
    }
    {
        fn by_body_id<'x>(s: &'x Snapshot) -> BTreeMap<u64, &'x RigidBody> {
            s.bodies.iter().map(|b| (b.id, b)).collect()
        }
        let (ma, mb) = (by_body_id(a), by_body_id(b));
        for id in ma.keys().chain(mb.keys()).collect::<std::collections::BTreeSet<_>>() {
            match (ma.get(id), mb.get(id)) {
                (Some(_), None) => out.push(format!("body {id}: only in first")),
                (None, Some(_)) => out.push(format!("body {id}: only in second")),
                (Some(x), Some(y)) => {
                    if x.position != y.position {
                        out.push(format!("body {id}.position: {:?} != {:?}", x.position, y.position));
                    }
                    if x.velocity != y.velocity {
                        out.push(format!("body {id}.velocity: {:?} != {:?}", x.velocity, y.velocity));
                    }
                    if x.radius != y.radius || x.mass != y.mass || x.restitution != y.restitution || x.friction != y.friction {
                        out.push(format!("body {id}.props: r={} m={} e={} f={} != r={} m={} e={} f={}",
                            x.radius, x.mass, x.restitution, x.friction, y.radius, y.mass, y.restitution, y.friction));
                    }
                    if x.damage_on_impact != y.damage_on_impact || x.owner != y.owner || x.ttl_ticks != y.ttl_ticks {
                        out.push(format!("body {id}.combat: dmg={} owner={:?} ttl={} != dmg={} owner={:?} ttl={}",
                            x.damage_on_impact, x.owner, x.ttl_ticks, y.damage_on_impact, y.owner, y.ttl_ticks));
                    }
                    if x.sleeping != y.sleeping || x.sleep_timer != y.sleep_timer {
                        out.push(format!("body {id}.sleep: {} {} != {} {}", x.sleeping, x.sleep_timer, y.sleeping, y.sleep_timer));
                    }
                    if x.angular_velocity != y.angular_velocity || x.orientation != y.orientation || x.inertia != y.inertia {
                        out.push(format!("body {id}.spin: w={:?} q={:?} I={} != w={:?} q={:?} I={}",
                            x.angular_velocity, x.orientation, x.inertia, y.angular_velocity, y.orientation, y.inertia));
                    }
                }
                (None, None) => unreachable!(),
            }
        }
    }
    {
        fn by_pickup_id<'x>(s: &'x Snapshot) -> BTreeMap<u64, &'x Pickup> {
            s.pickups.iter().map(|p| (p.id, p)).collect()
        }
        let (ma, mb) = (by_pickup_id(a), by_pickup_id(b));
        for id in ma.keys().chain(mb.keys()).collect::<std::collections::BTreeSet<_>>() {
            match (ma.get(id), mb.get(id)) {
                (Some(_), None) => out.push(format!("pickup {id}: only in first")),
                (None, Some(_)) => out.push(format!("pickup {id}: only in second")),
                (Some(x), Some(y)) => {
                    if x.position != y.position || x.kind != y.kind || x.amount != y.amount || x.radius != y.radius || x.taken != y.taken {
                        out.push(format!(
                            "pickup {id}: pos={:?} kind={:?} amount={} radius={} taken={} != pos={:?} kind={:?} amount={} radius={} taken={}",
                            x.position, x.kind, x.amount, x.radius, x.taken,
                            y.position, y.kind, y.amount, y.radius, y.taken
                        ));
                    }
                }
                (None, None) => unreachable!(),
            }
        }
    }
    if a.nav_grid != b.nav_grid {
        out.push(format!("nav_grid: {:?} != {:?}", a.nav_grid, b.nav_grid));
    }
    {
        fn by_agent<'x>(s: &'x Snapshot) -> BTreeMap<u64, &'x AiAgent> {
            s.agents.iter().map(|a| (a.entity_id, a)).collect()
        }
        let (ma, mb) = (by_agent(a), by_agent(b));
        for id in ma.keys().chain(mb.keys()).collect::<std::collections::BTreeSet<_>>() {
            match (ma.get(id), mb.get(id)) {
                (Some(_), None) => out.push(format!("agent {id}: only in first")),
                (None, Some(_)) => out.push(format!("agent {id}: only in second")),
                (Some(x), Some(y)) => {
                    if x != y {
                        out.push(format!("agent {id}: {x:?} != {y:?}"));
                    }
                }
                (None, None) => unreachable!(),
            }
        }
    }
    {
        fn by_vehicle<'x>(s: &'x Snapshot) -> BTreeMap<u64, &'x Vehicle> {
            s.vehicles.iter().map(|v| (v.id, v)).collect()
        }
        let (ma, mb) = (by_vehicle(a), by_vehicle(b));
        for id in ma.keys().chain(mb.keys()).collect::<std::collections::BTreeSet<_>>() {
            match (ma.get(id), mb.get(id)) {
                (Some(_), None) => out.push(format!("vehicle {id}: only in first")),
                (None, Some(_)) => out.push(format!("vehicle {id}: only in second")),
                (Some(x), Some(y)) => {
                    if x != y {
                        out.push(format!("vehicle {id}: {x:?} != {y:?}"));
                    }
                }
                (None, None) => unreachable!(),
            }
        }
    }
    if a.collider_health != b.collider_health {
        out.push(format!("collider_health: {:?} != {:?}", a.collider_health, b.collider_health));
    }
    if a.waters != b.waters {
        out.push(format!("waters: {:?} != {:?}", a.waters, b.waters));
    }
    if a.vegetation != b.vegetation {
        out.push(format!("vegetation: {:?} != {:?}", a.vegetation, b.vegetation));
    }
    if a.joints != b.joints {
        out.push(format!("joints: {:?} != {:?}", a.joints, b.joints));
    }
    if a.ball_sockets != b.ball_sockets {
        out.push(format!("ball_sockets: {:?} != {:?}", a.ball_sockets, b.ball_sockets));
    }
    if a.springs != b.springs {
        out.push(format!("springs: {:?} != {:?}", a.springs, b.springs));
    }
    if a.hinges != b.hinges {
        out.push(format!("hinges: {:?} != {:?}", a.hinges, b.hinges));
    }
    match (&a.terrain, &b.terrain) {
        (None, None) => {}
        (Some(_), None) => out.push("terrain: only in first".to_string()),
        (None, Some(_)) => out.push("terrain: only in second".to_string()),
        (Some(x), Some(y)) => {
            if x != y {
                if x.heights.len() != y.heights.len() {
                    out.push(format!("terrain.heights.len: {} != {}", x.heights.len(), y.heights.len()));
                } else if let Some(i) = x.heights.iter().zip(y.heights.iter()).position(|(p, q)| p != q) {
                    out.push(format!("terrain.height[{i}]: {} != {}", x.heights[i], y.heights[i]));
                } else {
                    out.push("terrain: metadata differs".to_string());
                }
            }
        }
    }
    out
}

/// A recorded run: initial snapshot + per-tick inputs + expected final
/// fingerprint. `replay` re-executes it from scratch.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    pub initial: Snapshot,
    pub inputs: Vec<InputFrame>,
    pub expected_final_fingerprint: u64,
}

impl Recording {
    pub fn finish(initial: Snapshot, inputs: Vec<InputFrame>, final_snapshot: &Snapshot) -> Self {
        Self {
            initial,
            inputs,
            expected_final_fingerprint: final_snapshot.fingerprint(),
        }
    }

    pub fn replay(&self) -> Result<Snapshot, crate::sim::SimError> {
        let mut sim = self.initial.restore();
        for input in &self.inputs {
            sim.step(input)?;
        }
        Ok(Snapshot::capture(&sim))
    }

    pub fn verify_replay(&self) -> Result<bool, crate::sim::SimError> {
        Ok(self.replay()?.fingerprint() == self.expected_final_fingerprint)
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(RECORDING_MAGIC);
        buf.extend_from_slice(&RECORDING_VERSION.to_le_bytes());
        let initial_bytes = self.initial.to_bytes();
        buf.extend_from_slice(&(initial_bytes.len() as u32).to_le_bytes());
        buf.extend_from_slice(&initial_bytes);
        buf.extend_from_slice(&(self.inputs.len() as u32).to_le_bytes());
        for input in &self.inputs {
            for v in [input.accel.x, input.accel.y, input.accel.z, input.damage] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            buf.push(input.jump as u8);
            buf.push(input.use_medkit as u8);
            buf.push(input.throw_grenade as u8);
            buf.push(input.dash as u8);
            buf.push(input.surge as u8);
            buf.extend_from_slice(&input.vehicle_throttle.to_bits().to_le_bytes());
            buf.extend_from_slice(&input.vehicle_steer.to_bits().to_le_bytes());
            buf.push(input.vehicle_brake as u8);
            buf.push(input.enter_vehicle as u8);
            buf.push(input.exit_vehicle as u8);
            buf.push(input.fire as u8);
            for v in [input.aim.x, input.aim.y, input.aim.z] {
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
        }
        buf.extend_from_slice(&self.expected_final_fingerprint.to_le_bytes());
        let crc = crc32(&buf);
        buf.extend_from_slice(&crc.to_le_bytes());
        buf
    }

    pub fn from_bytes(data: &[u8]) -> Result<Self, SnapshotError> {
        if data.len() < 8 || &data[0..4] != RECORDING_MAGIC {
            return Err(SnapshotError::BadMagic);
        }
        if data.len() < 12 {
            return Err(SnapshotError::Truncated);
        }
        let (body, crc_bytes) = data.split_at(data.len() - 4);
        let stored = u32::from_le_bytes(crc_bytes.try_into().unwrap());
        if stored != crc32(body) {
            return Err(SnapshotError::BadCrc { expected: stored, actual: crc32(body) });
        }
        let mut r = Reader::new(body);
        r.take(4)?;
        let version = r.u32()?;
        if version != RECORDING_VERSION {
            return Err(SnapshotError::UnsupportedVersion(version));
        }
        let initial_len = r.u32()? as usize;
        let initial_bytes = r.take(initial_len)?.to_vec();
        let initial = Snapshot::from_bytes(&initial_bytes)?;
        let count = r.u32()? as usize;
        if count > 10_000_000 {
            return Err(SnapshotError::InvalidData(format!("input_count={count}")));
        }
        let mut inputs = Vec::with_capacity(count);
        for _ in 0..count {
            inputs.push(InputFrame {
                accel: Vec3::new(r.f32()?, r.f32()?, r.f32()?),
                damage: r.f32()?,
                jump: r.u8()? != 0,
                use_medkit: r.u8()? != 0,
                throw_grenade: r.u8()? != 0,
                dash: r.u8()? != 0,
                surge: r.u8()? != 0,
                vehicle_throttle: r.f32()?,
                vehicle_steer: r.f32()?,
                vehicle_brake: r.u8()? != 0,
                enter_vehicle: r.u8()? != 0,
                exit_vehicle: r.u8()? != 0,
                fire: r.u8()? != 0,
                aim: Vec3::new(r.f32()?, r.f32()?, r.f32()?),
            });
        }
        let expected_final_fingerprint = r.u64()?;
        r.finish()?;
        Ok(Self { initial, inputs, expected_final_fingerprint })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::Simulation;

    fn sample_sim() -> Simulation {
        let cfg = EngineConfig { tick_rate_hz: 10, gravity: 10.0, friction: 1.0, ..Default::default() };
        let mut sim = Simulation::new(cfg);
        sim.add_collider(Aabb::new(Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 1.0, 1.0))).unwrap();
        sim.add_ramp(Aabb::new(Vec3::new(3.0, 0.0, -1.0), Vec3::new(7.0, 2.0, 1.0)), 0, true).unwrap();
        sim.set_terrain(Heightfield::new(-4.0, -4.0, 2.0, 3, 3, vec![0.0, 1.0, 0.0, 1.0, 2.0, 1.0, 0.0, 1.0, 0.0]).unwrap());
        sim.spawn_body(Vec3::new(0.0, 4.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 0.5, 2.0, 0.25, 0.9).unwrap();
        sim.spawn_pickup(Vec3::new(1.0, 1.0, 1.0), crate::combat::PickupKind::Health, 25.0, 0.5).unwrap();
        sim.spawn(Vec3::new(0.0, 3.0, 0.0), 100.0).unwrap();
        sim.spawn(Vec3::new(5.0, 1.0, -2.0), 40.0).unwrap();
        for _ in 0..5 {
            sim.step(&InputFrame { accel: Vec3::new(1.0, 0.0, 0.0), ..Default::default() }).unwrap();
        }
        sim
    }

    #[test]
    fn scene_id_roundtrip_and_restore_then_step_determinism() {
        // scene_id survives capture/bytes/restore, and a
        // restored sim stepped with the same inputs lands on
        // the identical fingerprint + events as the
        // uninterrupted run (deterministic scene restoration).
        let mut sim = sample_sim();
        sim.set_scene_id(7);
        // Mixed input program incl. RNG-consuming actions is
        // overkill; accel/jump/fire-off inputs suffice here.
        let inputs: Vec<InputFrame> = (0..60)
            .map(|i| InputFrame {
                accel: Vec3::new(((i % 7) as f32) - 3.0, 0.0, ((i % 5) as f32) - 2.0),
                jump: i % 11 == 0,
                ..Default::default()
            })
            .collect();
        let snap = Snapshot::capture(&sim);
        assert_eq!(snap.scene_id, 7);
        let bytes = snap.to_bytes();
        let decoded = Snapshot::from_bytes(&bytes).unwrap();
        assert_eq!(decoded.scene_id, 7);
        assert_eq!(snap, decoded);
        // Reference continuation.
        let base_events = sim.events().len();
        for inp in &inputs {
            sim.step(inp).unwrap();
        }
        let want = Snapshot::capture(&sim);
        let want_events: Vec<String> = sim.events()[base_events..]
            .iter()
            .map(|e| format!("{:?}", e.kind))
            .collect();
        // Restored continuation from the mid-run snapshot.
        let mut restored = decoded.restore();
        assert_eq!(restored.scene_id(), 7);
        for inp in &inputs {
            restored.step(inp).unwrap();
        }
        let got = Snapshot::capture(&restored);
        assert_eq!(got.fingerprint(), want.fingerprint(), "restore+step fingerprint");
        assert!(diff(&want, &got).is_empty(), "diff: {:?}", diff(&want, &got));
        let got_events: Vec<String> = restored.events().iter().map(|e| format!("{:?}", e.kind)).collect();
        assert_eq!(got_events, want_events, "restore+step event stream");
    }

    #[test]
    fn snapshot_roundtrip() {
        let sim = sample_sim();
        let snap = Snapshot::capture(&sim);
        let bytes = snap.to_bytes();
        let restored = Snapshot::from_bytes(&bytes).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(snap.fingerprint(), restored.fingerprint());
        // Restored sim continues identically.
        let mut a = sim;
        let mut b = restored.restore();
        let input = InputFrame { jump: true, accel: Vec3::new(0.0, 0.0, 2.0), ..Default::default() };
        a.step(&input).unwrap();
        b.step(&input).unwrap();
        assert_eq!(Snapshot::capture(&a), Snapshot::capture(&b));
    }

    #[test]
    fn ai_state_survives_snapshot_roundtrip() {
        use crate::ai::{AiConfig, NavGrid};
        let cfg = EngineConfig { tick_rate_hz: 10, gravity: 0.0, friction: 1.0, ..Default::default() };
        let mut sim = Simulation::new(cfg);
        sim.set_nav_grid(NavGrid::build(-10.0, -10.0, 1.0, 20, 20, &[], 0.4, 0.0, 1.8).unwrap()).unwrap();
        sim.spawn(Vec3::new(10.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.add_ai_agent(
            npc,
            AiConfig {
                perception_range: 30.0,
                fov_cos: -1.0,
                close_range: 0.0,
                memory_ticks: 50,
                move_speed: 3.0,
                attack_range: 1.5,
                attack_damage: 10.0,
                attack_cooldown_ticks: 10,
                repath_interval_ticks: 5,
                patrol_points: vec![Vec3::new(2.0, 0.0, 2.0)],
            },
            Vec3::new(1.0, 0.0, 0.0),
        )
        .unwrap();
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.agents.len(), 1);
        assert_eq!(restored.agents[0].state, crate::ai::AiState::Chase);
        assert!(restored.nav_grid.is_some());
        let mut sim_b = restored.restore();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
    }

    #[test]
    fn corrupted_snapshots_are_rejected() {
        let snap = Snapshot::capture(&sample_sim());
        let mut bytes = snap.to_bytes();
        // Flip a payload byte -> CRC mismatch.
        bytes[20] ^= 0xFF;
        assert!(matches!(Snapshot::from_bytes(&bytes), Err(SnapshotError::BadCrc { .. })));
        // Truncate (fails CRC and/or bounds checks, must error).
        let good = snap.to_bytes();
        assert!(Snapshot::from_bytes(&good[..good.len() - 10]).is_err());
        assert!(Snapshot::from_bytes(&good[..10]).is_err());
        // Bad magic.
        let mut bad = good.clone();
        bad[0] = b'X';
        assert_eq!(Snapshot::from_bytes(&bad), Err(SnapshotError::BadMagic));
        // Garbage inputs must error, never panic.
        for len in [0usize, 1, 3, 7, 11, 12] {
            assert!(Snapshot::from_bytes(&vec![0xABu8; len]).is_err());
        }
    }

    #[test]
    fn diff_reports_field_changes_and_empty_for_identical() {
        let sim = sample_sim();
        let a = Snapshot::capture(&sim);
        assert!(diff(&a, &a).is_empty());
        let mut b_sim = a.restore();
        b_sim.step(&InputFrame::default()).unwrap();
        let b = Snapshot::capture(&b_sim);
        let d = diff(&a, &b);
        assert!(d.iter().any(|s| s.starts_with("tick:")), "{d:?}");
        assert!(d.iter().any(|s| s.contains(".position:")), "{d:?}");
    }

    #[test]
    fn recording_roundtrip_and_replay() {
        let cfg = EngineConfig { tick_rate_hz: 10, gravity: 10.0, friction: 1.0, ..Default::default() };
        let mut sim = Simulation::new(cfg);
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let initial = Snapshot::capture(&sim);
        let inputs: Vec<InputFrame> = (0..20)
            .map(|i| InputFrame {
                accel: Vec3::new(if i % 3 == 0 { 5.0 } else { 0.0 }, 0.0, 0.0),
                jump: i == 5,
                ..Default::default()
            })
            .collect();
        for input in &inputs {
            sim.step(input).unwrap();
        }
        let recording = Recording::finish(initial, inputs, &Snapshot::capture(&sim));
        assert!(recording.verify_replay().unwrap());
        let bytes = recording.to_bytes();
        let loaded = Recording::from_bytes(&bytes).unwrap();
        assert_eq!(recording, loaded);
        assert!(loaded.verify_replay().unwrap());

        // Tampering with an input (and fixing the outer CRC) must make
        // the replay fingerprint diverge.
        let mut bad = loaded.clone();
        bad.inputs[0].accel.x = 999.0;
        assert!(!bad.verify_replay().unwrap());
        // Equipment flags round-trip through recording bytes (v8).
        let mut flagged = loaded.clone();
        flagged.inputs[0].use_medkit = true;
        flagged.inputs[1].throw_grenade = true;
        flagged.inputs[2].dash = true;
        flagged.inputs[3].surge = true;
        let flagged_rt = Recording::from_bytes(&flagged.to_bytes()).unwrap();
        assert_eq!(flagged_rt.inputs[0].use_medkit, true);
        assert_eq!(flagged_rt.inputs[1].throw_grenade, true);
        assert_eq!(flagged_rt.inputs[2].dash, true);
        assert_eq!(flagged_rt.inputs[3].surge, true);
        assert_eq!(flagged_rt.inputs[4], InputFrame::default());
        // Corrupted recording bytes are rejected without panic.
        let mut corrupted = bytes.clone();
        corrupted[30] ^= 0xFF;
        assert!(Recording::from_bytes(&corrupted).is_err());
    }

    fn probe_sample_bytes(tick: u64, scene_id: u32) -> Vec<u8> {
        let mut snap = Snapshot::capture(&sample_sim());
        snap.tick = tick;
        snap.scene_id = scene_id;
        snap.to_bytes()
    }

    #[test]
    fn probe_header_len_matches_layout() {
        // magic(4) + version(4) + tick(8) + tick_rate_hz(8) +
        // rng_state(8) + scene_id(4, v16, after rng_state).
        assert_eq!(HEADER_PROBE_LEN, 36);
    }

    #[test]
    fn probe_header_agrees_with_from_bytes() {
        for (tick, scene_id) in [
            (0u64, 0u32),
            (5, 7),
            (0x1234_5678_9ABC_DEF0, 0xDEAD_BEEF),
            (u64::MAX, u32::MAX),
        ] {
            let bytes = probe_sample_bytes(tick, scene_id);
            let decoded = Snapshot::from_bytes(&bytes).unwrap();
            assert_eq!((decoded.tick, decoded.scene_id), (tick, scene_id));
            // Full bytes and an exact-length prefix both probe the
            // same (tick, scene_id) as a full parse.
            assert_eq!(probe_header(&bytes), Some((tick, scene_id)));
            assert_eq!(
                probe_header(&bytes[..HEADER_PROBE_LEN]),
                Some((tick, scene_id))
            );
            if bytes.len() > HEADER_PROBE_LEN + 10 {
                assert_eq!(
                    probe_header(&bytes[..HEADER_PROBE_LEN + 10]),
                    Some((tick, scene_id))
                );
            }
        }
    }

    #[test]
    fn probe_header_rejects_truncated_empty_bad_magic_bad_version() {
        let bytes = probe_sample_bytes(42, 7);
        // Empty and every truncated prefix below HEADER_PROBE_LEN.
        assert_eq!(probe_header(&[]), None);
        for len in 0..HEADER_PROBE_LEN {
            assert_eq!(probe_header(&bytes[..len]), None, "len={len}");
        }
        assert_eq!(probe_header(&bytes[..HEADER_PROBE_LEN - 1]), None);
        // Bad magic in any of the 4 magic bytes.
        for i in 0..4 {
            let mut bad = bytes.clone();
            bad[i] ^= 0xFF;
            assert_eq!(probe_header(&bad), None, "magic byte {i}");
            assert_eq!(probe_header(&bad[..HEADER_PROBE_LEN]), None, "magic byte {i} prefix");
        }
        // Bad version (from_bytes rejects with UnsupportedVersion).
        for version in [0u32, SNAPSHOT_VERSION - 1, SNAPSHOT_VERSION + 1, u32::MAX] {
            let mut bad = bytes.clone();
            bad[4..8].copy_from_slice(&version.to_le_bytes());
            assert_eq!(probe_header(&bad), None, "version={version}");
            assert_eq!(
                probe_header(&bad[..HEADER_PROBE_LEN]),
                None,
                "version={version} prefix"
            );
        }
    }

    #[test]
    fn probe_header_random_garbage_never_panics() {
        // Deterministic xorshift64 PRNG (no external crates).
        let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut next_byte = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 32) as u8
        };
        for i in 0..512 {
            let len = i % 96;
            let buf: Vec<u8> = (0..len).map(|_| next_byte()).collect();
            // Must not panic; if it somehow probes, the magic and
            // version in the buffer really were valid.
            if let Some(_) = probe_header(&buf) {
                assert_eq!(&buf[0..4], SNAPSHOT_MAGIC);
                assert_eq!(
                    u32::from_le_bytes(buf[4..8].try_into().unwrap()),
                    SNAPSHOT_VERSION
                );
            }
        }
        // Mutated/truncated valid headers: also never panic.
        let good = probe_sample_bytes(99, 3);
        for _ in 0..256 {
            let mut buf = good.clone();
            let pos = (next_byte() as usize) % buf.len();
            buf[pos] ^= next_byte();
            let cut = (next_byte() as usize) % (buf.len() + 1);
            let _ = probe_header(&buf[..cut]);
            let _ = probe_header(&buf);
        }
    }
}
