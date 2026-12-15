//! Authoritative fixed-step simulation.
//!
//! State advances only via `step` (one fixed tick) driven by
//! `FixedClock` from external frame times. The same
//! (`EngineConfig`, initial state, input sequence) always produces the
//! same trajectory, snapshots, and telemetry.

use crate::ai::{perceive, AiAgent, AiConfig, AiState, NavGrid};
use crate::combat::{raycast, Pickup, PickupKind, RayHit};
use crate::config::EngineConfig;
use crate::inventory::{
    AbilityKind, ItemKind, InventoryStack, DASH_SPEED, GRENADE_DAMAGE, GRENADE_SPEED,
    GRENADE_TTL_TICKS, MAX_STACK, MEDKIT_HEAL, SURGE_HEAL,
};
use crate::math::{Aabb, Vec3};
use crate::physics::{PhysicsBackend, PhysicsConfig, RigidBody, SimplePhysicsBackend};
use crate::rng::Rng;
use crate::telemetry::{Event, EventKind};
use crate::terrain::Heightfield;
use crate::vehicle::{Vehicle, VehicleConfig, VehicleInput};
use std::fmt;

pub type EntityId = u64;

/// Integer-exact fixed-timestep accumulator.
///
/// Frame times arrive as whole microseconds; the tick count is computed
/// with scaled integer arithmetic (`micros * tick_rate_hz / 1_000_000`
/// with a carried remainder), so partitioning a total elapsed time
/// into frames in any way yields exactly the same ticks as long as
/// each individual frame time is whole microseconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixedClock {
    tick_rate_hz: u64,
    remainder_scaled: u64, // in units of microseconds * tz numerator
}

impl FixedClock {
    pub fn new(tick_rate_hz: u64) -> Self {
        debug_assert!(tick_rate_hz > 0);
        Self { tick_rate_hz: tick_rate_hz.max(1), remainder_scaled: 0 }
    }

    /// Feed one frame duration; returns how many fixed ticks to run.
    pub fn advance(&mut self, frame_micros: u64) -> u64 {
        let total = self.remainder_scaled + frame_micros * self.tick_rate_hz;
        let ticks = total / 1_000_000;
        self.remainder_scaled = total % 1_000_000;
        ticks
    }

    pub fn tick_rate_hz(&self) -> u64 {
        self.tick_rate_hz
    }
}

pub const DEFAULT_RADIUS: f32 = 0.4;
pub const DEFAULT_HEIGHT: f32 = 1.8;

#[derive(Debug, Clone, PartialEq)]
pub struct Entity {
    pub id: EntityId,
    /// Feet position (bottom-centre of the entity capsule box).
    pub position: Vec3,
    pub velocity: Vec3,
    pub health: f32,
    pub max_health: f32,
    pub radius: f32,
    pub height: f32,
    pub alive: bool,
    pub grounded: bool,
    /// Inventory stacks (ordered by insertion, one per kind).
    pub inventory: Vec<InventoryStack>,
    /// Per-ability ready-at ticks, ordered by ability kind.
    pub ability_ready_at: Vec<(AbilityKind, u64)>,
    /// Last supplied aim direction (world space, not necessarily unit
    /// length; zero = never aimed). Lets grenade/dash/fire keep their
    /// direction while the player stands still (no velocity) and no
    /// fresh aim is supplied this tick. Snapshotted (v17).
    pub facing: Vec3,
}

impl Entity {
    pub fn new(id: EntityId, position: Vec3, health: f32) -> Self {
        Self {
            id,
            position,
            velocity: Vec3::ZERO,
            health,
            max_health: health.max(0.0),
            radius: DEFAULT_RADIUS,
            height: DEFAULT_HEIGHT,
            alive: health > 0.0,
            grounded: false,
            inventory: Vec::new(),
            ability_ready_at: Vec::new(),
            facing: Vec3::ZERO,
        }
    }

    /// Add up to `count` units of `kind` (capped at `MAX_STACK` per
    /// kind). Returns how many were actually added.
    pub fn add_item(&mut self, kind: ItemKind, count: u32) -> u32 {
        let existing = self.item_count(kind);
        let added = count.min(MAX_STACK - existing);
        if added == 0 {
            return 0;
        }
        if let Some(stack) = self.inventory.iter_mut().find(|s| s.kind == kind) {
            stack.count += added;
        } else {
            self.inventory.push(InventoryStack { kind, count: added });
        }
        added
    }

    pub fn item_count(&self, kind: ItemKind) -> u32 {
        self.inventory.iter().filter(|s| s.kind == kind).map(|s| s.count).sum()
    }

    /// Remove one unit of `kind`; false when none held.
    pub fn consume_item(&mut self, kind: ItemKind) -> bool {
        let Some(pos) = self.inventory.iter().position(|s| s.kind == kind && s.count > 0) else {
            return false;
        };
        self.inventory[pos].count -= 1;
        if self.inventory[pos].count == 0 {
            self.inventory.remove(pos);
        }
        true
    }

    pub fn ability_remaining(&self, kind: AbilityKind, tick: u64) -> u64 {
        self.ability_ready_at
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, ready_at)| ready_at.saturating_sub(tick))
            .unwrap_or(0)
    }

    pub fn set_ability_ready(&mut self, kind: AbilityKind, ready_at: u64) {
        if let Some(slot) = self.ability_ready_at.iter_mut().find(|(k, _)| *k == kind) {
            slot.1 = ready_at;
            return;
        }
        let pos = self
            .ability_ready_at
            .iter()
            .position(|(k, _)| *k > kind)
            .unwrap_or(self.ability_ready_at.len());
        self.ability_ready_at.insert(pos, (kind, ready_at));
    }

    /// World-space box occupied by this entity (feet + height).
    pub fn aabb(&self) -> Aabb {
        Aabb::new(
            Vec3::new(self.position.x - self.radius, self.position.y, self.position.z - self.radius),
            Vec3::new(self.position.x + self.radius, self.position.y + self.height, self.position.z + self.radius),
        )
    }
}

/// Vegetation instance (bush/tree). Centre at `position` (base).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vegetation {
    pub id: u64,
    pub position: Vec3,
    pub kind: VegetationKind,
    pub radius: f32,
    pub health: f32,
    pub max_health: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VegetationKind {
    Bush = 0,
    Tree = 1,
}

impl VegetationKind {
    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(Self::Bush),
            1 => Some(Self::Tree),
            _ => None,
        }
    }
}

/// AABB water volume; surface is `aabb.max.y`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaterRegion {
    pub aabb: Aabb,
}

/// Static world geometry the character controller collides with.
///
/// `Ramp` is a solid whose walkable top surface rises/falls along one
/// horizontal axis across its AABB (provisional point-sampled ground:
/// the surface height is sampled at the entity centre; grounded
/// entities get surface-plane velocity projection + tangential
/// gravity, but slopes have no side collision yet — see
/// `KNOWN_ISSUES.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StaticCollider {
    Box(Aabb),
    Ramp { aabb: Aabb, rise_axis: u8, rising_positive: bool },
}

impl StaticCollider {
    pub fn aabb(&self) -> Aabb {
        match self {
            Self::Box(b) => *b,
            Self::Ramp { aabb, .. } => *aabb,
        }
    }

    /// Walkable surface height at `(x, z)` for ramps; `None` outside
    /// the ramp footprint or for boxes.
    pub fn surface_height_at(&self, x: f32, z: f32) -> Option<f32> {
        let Self::Ramp { aabb, rise_axis, rising_positive } = self else {
            return None;
        };
        if x < aabb.min.x || x > aabb.max.x || z < aabb.min.z || z > aabb.max.z {
            return None;
        }
        let (coord, lo, hi) = if *rise_axis == 0 {
            (x, aabb.min.x, aabb.max.x)
        } else {
            (z, aabb.min.z, aabb.max.z)
        };
        let t = if hi > lo { ((coord - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let span = aabb.max.y - aabb.min.y;
        Some(if *rising_positive {
            aabb.min.y + t * span
        } else {
            aabb.max.y - t * span
        })
    }

    /// Analytic surface normal for ramps (constant along the
    /// footprint); `None` for boxes or degenerate ramps.
    pub fn surface_normal_at(&self, x: f32, z: f32) -> Option<Vec3> {
        let Self::Ramp { aabb, rise_axis, rising_positive } = self else {
            return None;
        };
        if x < aabb.min.x || x > aabb.max.x || z < aabb.min.z || z > aabb.max.z {
            return None;
        }
        let (lo, hi) = if *rise_axis == 0 {
            (aabb.min.x, aabb.max.x)
        } else {
            (aabb.min.z, aabb.max.z)
        };
        let extent = hi - lo;
        if extent <= 0.0 {
            return None;
        }
        let span = aabb.max.y - aabb.min.y;
        let slope = (if *rising_positive { span } else { -span }) / extent;
        let n = if *rise_axis == 0 {
            Vec3::new(-slope, 1.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, -slope)
        };
        let len = n.length();
        if len > 0.0 && len.is_finite() {
            Some(n * (1.0 / len))
        } else {
            None
        }
    }
}

fn axis_get(v: Vec3, axis: usize) -> f32 {
    match axis {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    }
}

fn vehicle_collides(colliders: &[StaticCollider], pos: Vec3, radius: f32) -> bool {
    colliders.iter().any(|c| {
        let StaticCollider::Box(b) = c else { return false };
        pos.x - radius < b.max.x
            && pos.x + radius > b.min.x
            && pos.z - radius < b.max.z
            && pos.z + radius > b.min.z
            && pos.y < b.max.y
            && pos.y + VEHICLE_HEIGHT > b.min.y
    })
}

fn axis_set(v: &mut Vec3, axis: usize, val: f32) {
    match axis {
        0 => v.x = val,
        1 => v.y = val,
        _ => v.z = val,
    }
}

/// One tick of player input. `damage` is applied to the player entity
/// (test/debug hook for exercising the death transition). The
/// equipment flags request medkit/grenade use and dash/surge
/// activation for the player this tick; failures (empty stack,
/// cooldown, dead, no aim direction) are silent no-ops so input
/// replay never errors mid-stream. `aim` is a world-space direction
/// supplied by the caller (camera forward); when zero, grenade/dash
/// fall back to horizontal accel and then horizontal velocity
/// (provisional fallback for callers without a facing).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct InputFrame {
    pub accel: Vec3,
    pub jump: bool,
    pub damage: f32,
    /// Primary fire this tick. Edge-triggered by the caller: one shot
    /// per true frame, so no cooldown state is needed in the sim.
    pub fire: bool,
    /// World-space aim direction for fire/grenades (not required to be
    /// unit length; zero means "no aim supplied").
    pub aim: Vec3,
    pub use_medkit: bool,
    pub throw_grenade: bool,
    pub dash: bool,
    pub surge: bool,
    /// Vehicle controls for the player while driving (ignored
    /// otherwise): throttle/steer in [-1, 1] (clamped in use).
    pub vehicle_throttle: f32,
    pub vehicle_steer: f32,
    pub vehicle_brake: bool,
    /// Enter the nearest driverless vehicle in range (player).
    pub enter_vehicle: bool,
    /// Exit the vehicle the player is driving.
    pub exit_vehicle: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemUseOutcome {
    Consumed,
    NotConsumedFullHealth,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimError {
    UnknownEntity(EntityId),
    EntityLimitReached,
    NonFiniteInput,
    InvalidCollider,
    InvalidBody(String),
    InvalidPickup(String),
    EntityDead(EntityId),
    OnCooldown { ability: AbilityKind, remaining_ticks: u64 },
    InvalidUse(String),
    InvalidAi(String),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownEntity(id) => write!(f, "unknown entity {id}"),
            Self::EntityLimitReached => write!(f, "entity limit reached"),
            Self::NonFiniteInput => write!(f, "non-finite input"),
            Self::InvalidCollider => write!(f, "invalid collider (non-finite or min > max)"),
            Self::InvalidBody(m) => write!(f, "invalid rigid body: {m}"),
            Self::InvalidPickup(m) => write!(f, "invalid pickup: {m}"),
            Self::EntityDead(id) => write!(f, "entity {id} is dead"),
            Self::OnCooldown { ability, remaining_ticks } => {
                write!(f, "ability {ability:?} on cooldown for {remaining_ticks} more ticks")
            }
            Self::InvalidUse(m) => write!(f, "invalid item/ability use: {m}"),
            Self::InvalidAi(m) => write!(f, "invalid AI agent: {m}"),
        }
    }
}

impl std::error::Error for SimError {}

#[derive(Debug, Clone)]
pub struct Simulation {
    pub(crate) config: EngineConfig,
    pub(crate) rng: Rng,
    pub(crate) tick: u64,
    pub(crate) entities: Vec<Entity>,
    pub(crate) colliders: Vec<StaticCollider>,
    /// Shared so the per-tick borrow workaround clone is O(1)
    /// (a 4096² island heightfield is 67 MB; cloning it every tick
    /// cost ~38 ms/tick = 4 fps gameplay).
    pub(crate) terrain: Option<std::sync::Arc<Heightfield>>,
    pub(crate) bodies: Vec<RigidBody>,
    pub(crate) pickups: Vec<Pickup>,
    pub(crate) next_pickup_id: u64,
    pub(crate) next_body_id: u64,
    pub(crate) next_id: EntityId,
    pub(crate) events: Vec<Event>,
    pub(crate) nav_grid: Option<NavGrid>,
    pub(crate) agents: Vec<AiAgent>,
    pub(crate) vehicles: Vec<Vehicle>,
    pub(crate) next_vehicle_id: u64,
    /// Per-collider health, parallel to `colliders` (INFINITY =
    /// indestructible).
    pub(crate) collider_health: Vec<f32>,
    pub(crate) waters: Vec<WaterRegion>,
    pub(crate) vegetation: Vec<Vegetation>,
    pub(crate) next_vegetation_id: u64,
    pub(crate) joints: Vec<DistanceJoint>,
    pub(crate) next_joint_id: u64,
    pub(crate) ball_sockets: Vec<BallSocketJoint>,
    pub(crate) springs: Vec<SpringJoint>,
    pub(crate) hinges: Vec<HingeJoint>,
    /// Opaque scene identifier owned by the presentation layer
    /// (0 = default/first scene). Carried in snapshots so a
    /// load can deterministic-restore into the right scene;
    /// core physics/collision treats it as inert data.
    pub(crate) scene_id: u32,
}

/// Net sink acceleration factor in water (fraction of gravity
/// remaining after buoyancy) and per-tick velocity drag.
/// Provisional static-friction coefficient for grounded slope
/// stick (see slope physics in entity integration).
pub const SLOPE_STATIC_FRICTION: f32 = 0.4;
/// Tangential speed below which the slope stick test applies (m/s).
pub const SLOPE_STICK_SPEED: f32 = 0.25;
pub const WATER_SINK_FACTOR: f32 = 0.15;
pub const WATER_DRAG: f32 = 0.92;
pub const WATER_MAX_SINK_SPEED: f32 = 2.0;
pub const SWIM_UP_SPEED: f32 = 2.5;
pub const ENTITY_TRAMPLE_PER_SEC: f32 = 10.0;
pub const VEHICLE_TRAMPLE_PER_SEC: f32 = 50.0;

/// Horizontal distance within which `enter_vehicle` succeeds.
pub const ENTER_VEHICLE_RANGE: f32 = 3.0;
/// Assumed vehicle body height for static-collision overlap tests.
pub const VEHICLE_HEIGHT: f32 = 1.6;
/// Eye height above an entity's feet for hitscan origin (matches the
/// first-person camera offset used by the app).
pub const EYE_HEIGHT: f32 = 1.6;
/// Provisional primary-weapon hitscan range (metres) and damage.
pub const WEAPON_RANGE: f32 = 100.0;
/// AI ranged engagement distance (m) and projectile speed (m/s):
/// an agent whose target is beyond melee range but inside this
/// distance fires a damaging projectile every attack cooldown.
/// Top fraction of a target AABB that counts as a headshot and its
/// damage multiplier.
pub const HEADSHOT_FRACTION: f32 = 0.2;
pub const HEADSHOT_MULTIPLIER: f32 = 2.0;

pub const AI_RANGED_RANGE: f32 = 25.0;
pub const AI_RANGED_SPEED: f32 = 40.0;
/// Ticks between ranged shots per agent (2 s at 60 Hz): the melee
/// cooldown (~0.17 s) made ranged AI lethal within seconds at spawn.
pub const AI_RANGED_COOLDOWN_TICKS: u64 = 120;
/// Radius (m) and minimum impact damage for explosive splash: impacts at
/// or above the threshold damage every other entity within the radius
/// with linear falloff.
pub const EXPLOSION_RADIUS: f32 = 4.0;
pub const EXPLOSION_MIN_DAMAGE: f32 = 20.0;
pub const WEAPON_DAMAGE: f32 = 25.0;
/// Centre-to-centre radius (metres, inclusive) for destruction splash:
/// a destroyed collider splashes every other destructible collider whose
/// AABB centre is within this distance of its own centre.
pub const DESTRUCTION_SPLASH_RADIUS: f32 = 4.0;
/// Flat component of destruction splash damage. Splash from a destroyed
/// collider is `overkill + DESTRUCTION_SPLASH_FLAT_DAMAGE`, where
/// `overkill = max(incoming_damage - health_before, 0)` for the killing
/// blow (see `damage_collider`).
pub const DESTRUCTION_SPLASH_FLAT_DAMAGE: f32 = 10.0;

/// Distance constraint between two rigid bodies, solved
/// positionally (plus radial velocity projection) each tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DistanceJoint {
    pub id: u64,
    pub a: u64,
    pub b: u64,
    pub rest_length: f32,
    /// Positional/velocity correction fraction per iteration (0, 1].
    pub stiffness: f32,
    /// Optional break force (N): when the impulse required to
    /// enforce the constraint this tick exceeds it, the joint
    /// breaks (`JointBroken`) instead of correcting.
    pub max_force: Option<f32>,
}

/// Ball-and-socket joint: local anchor points on both bodies
/// must coincide in world space (solved positionally + anchor
/// velocity projection; torque from offset anchors is not
/// modelled — centres carry the correction).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BallSocketJoint {
    pub id: u64,
    pub a: u64,
    pub b: u64,
    pub anchor_a: Vec3,
    pub anchor_b: Vec3,
    pub stiffness: f32,
}

/// Spring-damper along the line between two body centres:
/// force `k*(dist-rest) + c*separation_rate` applied as impulse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringJoint {
    pub id: u64,
    pub a: u64,
    pub b: u64,
    pub rest_length: f32,
    pub spring_k: f32,
    pub damping: f32,
}

/// Hinge joint: ball-socket anchor coincidence plus removal of
/// relative angular velocity perpendicular to `axis` (the hinge
/// axis, normalised on creation; treated as world-fixed).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HingeJoint {
    pub id: u64,
    pub a: u64,
    pub b: u64,
    pub anchor_a: Vec3,
    pub anchor_b: Vec3,
    pub axis: Vec3,
    pub stiffness: f32,
    /// Optional motor target: relative angular speed (rad/s)
    /// about `axis` that the hinge drives toward each tick.
    pub motor_target_rate: Option<f32>,
}

impl Simulation {
    pub fn new(config: EngineConfig) -> Self {
        Self {
            rng: Rng::new(config.seed),
            tick: 0,
            entities: Vec::new(),
            colliders: Vec::new(),
            terrain: None,
            bodies: Vec::new(),
            pickups: Vec::new(),
            next_pickup_id: 1,
            next_body_id: 1,
            next_id: 1,
            events: Vec::new(),
            nav_grid: None,
            agents: Vec::new(),
            vehicles: Vec::new(),
            next_vehicle_id: 1,
            collider_health: Vec::new(),
            waters: Vec::new(),
            vegetation: Vec::new(),
            next_vegetation_id: 1,
            joints: Vec::new(),
            next_joint_id: 1,
            ball_sockets: Vec::new(),
            springs: Vec::new(),
            hinges: Vec::new(),
            scene_id: 0,
            config,
        }
    }

    /// Opaque scene identifier (see field docs); 0 = default.
    pub fn scene_id(&self) -> u32 {
        self.scene_id
    }

    /// Set the opaque scene identifier (app-owned semantics).
    pub fn set_scene_id(&mut self, scene_id: u32) {
        self.scene_id = scene_id;
    }

    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn rng(&self) -> &Rng {
        &self.rng
    }

    pub fn rng_mut(&mut self) -> &mut Rng {
        &mut self.rng
    }

    pub fn entities(&self) -> &[Entity] {
        &self.entities
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    pub fn entity(&self, id: EntityId) -> Option<&Entity> {
        self.entities.iter().find(|e| e.id == id)
    }

    pub fn colliders(&self) -> &[StaticCollider] {
        &self.colliders
    }

    pub fn terrain(&self) -> Option<&Heightfield> {
        self.terrain.as_deref()
    }

    pub fn set_terrain(&mut self, terrain: Heightfield) {
        self.terrain = Some(std::sync::Arc::new(terrain));
    }

    /// Register a static box collider. Returns its index.
    pub fn add_collider(&mut self, aabb: Aabb) -> Result<usize, SimError> {
        Self::validate_aabb(&aabb)?;
        self.colliders.push(StaticCollider::Box(aabb));
        self.collider_health.push(f32::INFINITY);
        Ok(self.colliders.len() - 1)
    }

    /// Register a ramp collider rising along `rise_axis` (0 = X, 2 = Z).
    /// Returns its index.
    pub fn add_ramp(
        &mut self,
        aabb: Aabb,
        rise_axis: u8,
        rising_positive: bool,
    ) -> Result<usize, SimError> {
        Self::validate_aabb(&aabb)?;
        if rise_axis != 0 && rise_axis != 2 {
            return Err(SimError::InvalidCollider);
        }
        let axis_extent = if rise_axis == 0 {
            aabb.max.x - aabb.min.x
        } else {
            aabb.max.z - aabb.min.z
        };
        if !(axis_extent > 0.0) {
            return Err(SimError::InvalidCollider);
        }
        self.colliders.push(StaticCollider::Ramp { aabb, rise_axis, rising_positive });
        self.collider_health.push(f32::INFINITY);
        Ok(self.colliders.len() - 1)
    }

    /// Health of a collider (`INFINITY` when indestructible).
    pub fn collider_health(&self, index: usize) -> Option<f32> {
        self.collider_health.get(index).copied()
    }

    /// Make a collider destructible with finite health.
    pub fn set_collider_health(&mut self, index: usize, health: f32) -> Result<(), SimError> {
        if index >= self.colliders.len() {
            return Err(SimError::InvalidCollider);
        }
        if !(health > 0.0 && health.is_finite()) {
            return Err(SimError::InvalidCollider);
        }
        self.collider_health[index] = health;
        Ok(())
    }

    /// Damage a collider. At zero health it is removed and spawns
    /// deterministic debris bodies. Returns true if the *target*
    /// collider was destroyed (chain victims do not affect the result).
    ///
    /// Destruction propagation (deterministic): when a collider is
    /// destroyed, it emits splash damage
    /// `overkill + DESTRUCTION_SPLASH_FLAT_DAMAGE`, where
    /// `overkill = max(incoming_damage - health_before, 0)` is the
    /// excess of the killing blow over the health it had just before
    /// that blow. Splash applies to every *other* destructible
    /// collider whose AABB centre is within
    /// `DESTRUCTION_SPLASH_RADIUS` metres (Euclidean, centre-to-centre,
    /// inclusive) of the destroyed collider's centre. A survivor takes
    /// the splash damage (stacking once per destroyed neighbour) but
    /// does not propagate further; a victim destroyed by splash
    /// propagates onward with splash recomputed from its own overkill
    /// (its incoming splash minus its health before that splash).
    /// Indestructible colliders (`INFINITY` health) are immune: they
    /// take no splash and never propagate. Propagation is purely
    /// centre-distance based, so an indestructible collider neither
    /// blocks splash to a collider behind it (no occlusion) nor
    /// conducts it (a collider only in range of the indestructible
    /// one is unaffected).
    ///
    /// Index stability: the whole chain is first resolved by BFS over
    /// the pre-call collider array (neighbours visited in
    /// collider-index order, queue FIFO), mutating only a working copy
    /// of the healths. Events (one `ColliderDestroyed` per victim, in
    /// BFS order) and debris index-derived offsets therefore use each
    /// victim's index in that pre-removal array — the same index the
    /// single-destruction path always used. Only after the BFS does
    /// this method rebuild `colliders`/`collider_health` without the
    /// destroyed entries (survivors keep their BFS-reduced health and
    /// relative order).
    pub fn damage_collider(&mut self, index: usize, amount: f32) -> Result<bool, SimError> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(SimError::NonFiniteInput);
        }
        if index >= self.colliders.len() {
            return Err(SimError::InvalidCollider);
        }
        if !self.collider_health[index].is_finite() {
            return Ok(false);
        }
        let health_before = self.collider_health[index];
        let remaining = (health_before - amount).max(0.0);
        if remaining > 0.0 {
            self.collider_health[index] = remaining;
            return Ok(false);
        }

        // --- Resolve the propagation chain (BFS, pre-removal indices). ---
        let n = self.colliders.len();
        let centers: Vec<Vec3> = self.colliders.iter().map(|c| c.aabb().center()).collect();
        let radius_sq = DESTRUCTION_SPLASH_RADIUS * DESTRUCTION_SPLASH_RADIUS;
        // Working healths: survivors end with their splash-reduced
        // health; destroyed entries are marked in `destroyed`.
        let mut working_health = self.collider_health.clone();
        let mut destroyed = vec![false; n];
        let mut destroyed_order: Vec<usize> = Vec::new();
        // FIFO queue of (destroyed collider, splash it emits); a head
        // cursor avoids needing a deque import. Neighbours are scanned
        // in collider-index order, so discovery (and thus event/debris)
        // order is index-ordered BFS.
        let mut queue: Vec<(usize, f32)> = Vec::new();
        working_health[index] = 0.0;
        destroyed[index] = true;
        destroyed_order.push(index);
        let overkill = (amount - health_before).max(0.0);
        queue.push((index, overkill + DESTRUCTION_SPLASH_FLAT_DAMAGE));
        let mut head = 0;
        while head < queue.len() {
            let (src, splash) = queue[head];
            head += 1;
            for nb in 0..n {
                if nb == src || destroyed[nb] {
                    continue;
                }
                // Indestructible: immune, never propagates (and, the
                // distance test being centre-to-centre with the source,
                // it also does not occlude splash to farther colliders).
                if !working_health[nb].is_finite() {
                    continue;
                }
                if (centers[nb] - centers[src]).length_squared() > radius_sq {
                    continue;
                }
                let before = working_health[nb];
                let after = (before - splash).max(0.0);
                working_health[nb] = after;
                if after <= 0.0 {
                    // Destroyed by this splash: enqueue its own splash,
                    // recomputed from its own overkill. Already-destroyed
                    // colliders are skipped above, so each collider is
                    // enqueued (and emits events/debris) exactly once.
                    destroyed[nb] = true;
                    destroyed_order.push(nb);
                    let nb_overkill = (splash - before).max(0.0);
                    queue.push((nb, nb_overkill + DESTRUCTION_SPLASH_FLAT_DAMAGE));
                }
            }
        }

        // --- Emit events + debris in BFS order (pre-removal indices). ---
        let tick = self.tick;
        for &victim in &destroyed_order {
            self.events.push(Event {
                tick,
                entity: victim as u64,
                kind: EventKind::ColliderDestroyed { collider_index: victim },
            });
            // Deterministic debris: 3 chunks with index-derived velocities.
            let center = centers[victim];
            for k in 0..3u64 {
                let offset = Vec3::new(
                    ((victim as u64 + k) % 3) as f32 - 1.0,
                    0.0,
                    ((victim as u64 + 2 * k) % 3) as f32 - 1.0,
                );
                let _ = self.spawn_body(
                    center + Vec3::new(offset.x * 0.5, 0.4, offset.z * 0.5),
                    Vec3::new(offset.x * 1.5, 2.5 + k as f32 * 0.5, offset.z * 1.5),
                    0.2,
                    1.0,
                    0.3,
                    0.8,
                );
            }
        }

        // --- Apply removals once, preserving survivor order/health. ---
        let mut kept_colliders: Vec<StaticCollider> = Vec::with_capacity(n - destroyed_order.len());
        let mut kept_health: Vec<f32> = Vec::with_capacity(n - destroyed_order.len());
        for i in 0..n {
            if !destroyed[i] {
                kept_colliders.push(self.colliders[i]);
                kept_health.push(working_health[i]);
            }
        }
        self.colliders = kept_colliders;
        self.collider_health = kept_health;
        Ok(true)
    }

    pub fn waters(&self) -> &[WaterRegion] {
        &self.waters
    }

    /// Register a water volume. Returns its index.
    pub fn add_water_region(&mut self, aabb: Aabb) -> Result<usize, SimError> {
        Self::validate_aabb(&aabb)?;
        self.waters.push(WaterRegion { aabb });
        Ok(self.waters.len() - 1)
    }

    /// Surface height of water containing (x,z) at feet height `y`
    /// (the region whose volume contains the point), if any.
    pub fn water_surface_at(&self, x: f32, y: f32, z: f32) -> Option<f32> {
        self.waters
            .iter()
            .filter(|w| {
                x >= w.aabb.min.x && x <= w.aabb.max.x && z >= w.aabb.min.z && z <= w.aabb.max.z
                    && y < w.aabb.max.y && y >= w.aabb.min.y
            })
            .map(|w| w.aabb.max.y)
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
    }

    pub fn vegetation(&self) -> &[Vegetation] {
        &self.vegetation
    }

    pub fn vegetation_item(&self, id: u64) -> Option<&Vegetation> {
        self.vegetation.iter().find(|v| v.id == id)
    }

    /// Spawn vegetation. Returns its id.
    pub fn spawn_vegetation(
        &mut self,
        kind: VegetationKind,
        position: Vec3,
        radius: f32,
        health: f32,
    ) -> Result<u64, SimError> {
        if !position.is_finite() || !(radius > 0.0 && radius.is_finite()) || !(health > 0.0 && health.is_finite()) {
            return Err(SimError::InvalidCollider);
        }
        let id = self.next_vegetation_id;
        self.next_vegetation_id += 1;
        self.vegetation.push(Vegetation { id, position, kind, radius, health, max_health: health });
        Ok(id)
    }

    /// Damage vegetation; removed (with event) at zero health.
    /// Returns true if destroyed.
    pub fn damage_vegetation(&mut self, id: u64, amount: f32) -> Result<bool, SimError> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(SimError::NonFiniteInput);
        }
        let tick = self.tick;
        let Some(pos) = self.vegetation.iter().position(|v| v.id == id) else {
            return Err(SimError::InvalidUse(format!("unknown vegetation {id}")));
        };
        self.vegetation[pos].health = (self.vegetation[pos].health - amount).max(0.0);
        if self.vegetation[pos].health > 0.0 {
            return Ok(false);
        }
        self.vegetation.remove(pos);
        self.events.push(Event { tick, entity: id, kind: EventKind::VegetationDestroyed { id } });
        Ok(true)
    }

    fn validate_aabb(aabb: &Aabb) -> Result<(), SimError> {
        if !aabb.min.is_finite()
            || !aabb.max.is_finite()
            || aabb.min.x > aabb.max.x
            || aabb.min.y > aabb.max.y
            || aabb.min.z > aabb.max.z
        {
            return Err(SimError::InvalidCollider);
        }
        Ok(())
    }

    pub fn spawn(&mut self, position: Vec3, health: f32) -> Result<EntityId, SimError> {
        if !position.is_finite() || !health.is_finite() {
            return Err(SimError::NonFiniteInput);
        }
        if (self.entities.len() as u32) >= self.config.max_entities {
            return Err(SimError::EntityLimitReached);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entities.push(Entity::new(id, position, health.max(0.0)));
        self.events.push(Event { tick: self.tick, entity: id, kind: EventKind::Spawned });
        Ok(id)
    }

    pub fn bodies(&self) -> &[RigidBody] {
        &self.bodies
    }

    pub fn rigid_body(&self, id: u64) -> Option<&RigidBody> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// Spawn a spherical rigid body. Returns its body id.
    pub fn spawn_body(
        &mut self,
        position: Vec3,
        velocity: Vec3,
        radius: f32,
        mass: f32,
        restitution: f32,
        friction: f32,
    ) -> Result<u64, SimError> {
        if (self.entities.len() + self.bodies.len()) as u32 >= self.config.max_entities {
            return Err(SimError::EntityLimitReached);
        }
        let body = RigidBody {
            id: self.next_body_id,
            position,
            velocity,
            radius,
            mass,
            restitution,
            friction,
            ttl_ticks: 0,
            damage_on_impact: 0.0,
            owner: None,
            angular_velocity: Vec3::ZERO,
            orientation: [0.0, 0.0, 0.0, 1.0],
            inertia: crate::physics::sphere_inertia(mass, radius),
            sleeping: false,
            sleep_timer: 0.0,
        };
        body.validate().map_err(SimError::InvalidBody)?;
        self.next_body_id += 1;
        let id = body.id;
        self.bodies.push(body);
        Ok(id)
    }

    /// Apply an angular impulse (kg·m²/s) to a body:
    /// `angular_velocity += impulse / inertia`.
    pub fn apply_angular_impulse(&mut self, id: u64, impulse: Vec3) -> Result<(), SimError> {
        if !impulse.is_finite() {
            return Err(SimError::NonFiniteInput);
        }
        let body = self
            .bodies
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        body.apply_angular_impulse(impulse);
        Ok(())
    }

    /// Apply an impulse (kg·m/s): `velocity += impulse / mass`.
    pub fn apply_impulse(&mut self, id: u64, impulse: Vec3) -> Result<(), SimError> {
        if !impulse.is_finite() {
            return Err(SimError::NonFiniteInput);
        }
        let body = self
            .bodies
            .iter_mut()
            .find(|b| b.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        body.velocity += impulse * body.inv_mass();
        body.wake();
        Ok(())
    }

    pub fn pickups(&self) -> &[Pickup] {
        &self.pickups
    }

    pub fn pickup(&self, id: u64) -> Option<&Pickup> {
        self.pickups.iter().find(|p| p.id == id)
    }

    /// Spawn a pickup item. Returns its pickup id.
    pub fn spawn_pickup(
        &mut self,
        position: Vec3,
        kind: PickupKind,
        amount: f32,
        radius: f32,
    ) -> Result<u64, SimError> {
        let pickup = Pickup {
            id: self.next_pickup_id,
            position,
            kind,
            amount,
            radius,
            taken: false,
        };
        pickup.validate().map_err(SimError::InvalidPickup)?;
        self.next_pickup_id += 1;
        let id = pickup.id;
        self.pickups.push(pickup);
        Ok(id)
    }

    /// Apply damage to an entity (no-op if already dead). Emits
    /// `Damaged`, and `Died` once when health reaches zero.
    pub fn apply_damage(&mut self, id: EntityId, amount: f32) -> Result<(), SimError> {
        if !amount.is_finite() || amount < 0.0 {
            return Err(SimError::NonFiniteInput);
        }
        let tick = self.tick;
        let entity = self
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        if !entity.alive {
            return Ok(());
        }
        entity.health = (entity.health - amount).max(0.0);
        self.events.push(Event {
            tick,
            entity: id,
            kind: EventKind::Damaged { amount, health_after: entity.health },
        });
        if entity.health <= 0.0 {
            entity.alive = false;
            entity.velocity = Vec3::ZERO;
            self.events.push(Event { tick, entity: id, kind: EventKind::Died });
        }
        Ok(())
    }

    /// Hitscan attack: raycast the authoritative world and damage the
    /// hit entity (if any). Returns the hit, if any.
    pub fn fire_hitscan_damage(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        max_dist: f32,
        damage: f32,
    ) -> Option<RayHit> {
        // The shooter (first entity) is never its own target: its
        // capsule AABB contains the eye origin and would otherwise
        // always win at distance 0.
        let player_id = self.entities.first().map(|e| e.id);
        let targets: Vec<Entity> = self
            .entities
            .iter()
            .filter(|e| Some(e.id) != player_id)
            .cloned()
            .collect();
        let hit = raycast(
            origin,
            direction,
            max_dist,
            &self.colliders,
            self.terrain.as_deref(),
            self.config.ground_y,
            &self.bodies,
            &targets,
        )?;
        if hit.kind == crate::combat::RayHitKind::Entity {
            if let Some(entity_id) = hit.entity_id {
                // Head zone: the top HEADSHOT_FRACTION of the target's
                // AABB takes a HEADSHOT_MULTIPLIER damage multiplier.
                let mult = self
                    .entities
                    .iter()
                    .find(|e| e.id == entity_id)
                    .map(|e| {
                        let a = e.aabb();
                        let top = a.max.y;
                        let zone = a.min.y + (top - a.min.y) * (1.0 - HEADSHOT_FRACTION);
                        if hit.point.y >= zone { HEADSHOT_MULTIPLIER } else { 1.0 }
                    })
                    .unwrap_or(1.0);
                let _ = self.apply_damage(entity_id, damage * mult);
            }
        } else if let Some(idx) = hit.collider_index {
            let _ = self.damage_collider(idx, damage);
        }
        Some(hit)
    }

    /// Fire a projectile: a rigid body with velocity along
    /// `direction` (normalised) at `speed`, expiring after
    /// `ttl_ticks` (0 = never). Returns the body id.
    #[allow(clippy::too_many_arguments)]
    pub fn fire_projectile(
        &mut self,
        origin: Vec3,
        direction: Vec3,
        speed: f32,
        radius: f32,
        mass: f32,
        restitution: f32,
        friction: f32,
        ttl_ticks: u32,
    ) -> Result<u64, SimError> {
        if !direction.is_finite() || direction.length_squared() == 0.0 || !speed.is_finite() || speed <= 0.0 {
            return Err(SimError::NonFiniteInput);
        }
        let velocity = direction.normalized() * speed;
        let id = self.spawn_body(origin, velocity, radius, mass, restitution, friction)?;
        if let Some(b) = self.bodies.iter_mut().find(|b| b.id == id) {
            b.ttl_ticks = ttl_ticks;
        }
        Ok(id)
    }

    /// Add items to an entity's inventory (capped per kind).
    /// Returns how many were added.
    pub fn give_item(&mut self, id: EntityId, kind: ItemKind, count: u32) -> Result<u32, SimError> {
        let entity = self
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        Ok(entity.add_item(kind, count))
    }

    pub fn item_count(&self, id: EntityId, kind: ItemKind) -> Result<u32, SimError> {
        let entity = self
            .entities
            .iter()
            .find(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        Ok(entity.item_count(kind))
    }

    fn alive_entity_mut(&mut self, id: EntityId) -> Result<&mut Entity, SimError> {
        let entity = self
            .entities
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        if !entity.alive {
            return Err(SimError::EntityDead(id));
        }
        Ok(entity)
    }

    /// Use one inventory item. `direction` matters only for
    /// grenades (throw direction, normalised internally).
    pub fn use_item(
        &mut self,
        id: EntityId,
        kind: ItemKind,
        direction: Vec3,
    ) -> Result<ItemUseOutcome, SimError> {
        let tick = self.tick;
        match kind {
            ItemKind::Medkit => {
                let entity = self.alive_entity_mut(id)?;
                if entity.item_count(kind) == 0 {
                    return Err(SimError::InvalidUse("no medkit held".to_string()));
                }
                if entity.health >= entity.max_health {
                    return Ok(ItemUseOutcome::NotConsumedFullHealth);
                }
                entity.consume_item(kind);
                entity.health = (entity.health + MEDKIT_HEAL).min(entity.max_health);
                self.events.push(Event { tick, entity: id, kind: EventKind::ItemUsed { kind } });
                Ok(ItemUseOutcome::Consumed)
            }
            ItemKind::Grenade => {
                if !direction.is_finite() || direction.length_squared() == 0.0 {
                    return Err(SimError::NonFiniteInput);
                }
                let (origin, held) = {
                    let entity = self.alive_entity_mut(id)?;
                    (
                        entity.position + Vec3::new(0.0, entity.height * 0.5, 0.0)
                            + direction.normalized() * 0.5,
                        entity.item_count(kind),
                    )
                };
                if held == 0 {
                    return Err(SimError::InvalidUse("no grenade held".to_string()));
                }
                let body_id = self.fire_projectile(
                    origin,
                    direction,
                    GRENADE_SPEED,
                    0.15,
                    1.0,
                    0.2,
                    0.8,
                    GRENADE_TTL_TICKS,
                )?;
                if let Some(b) = self.bodies.iter_mut().find(|b| b.id == body_id) {
                    b.damage_on_impact = GRENADE_DAMAGE;
                    b.owner = Some(id);
                }
                if let Some(entity) = self.entities.iter_mut().find(|e| e.id == id) {
                    entity.consume_item(kind);
                }
                self.events.push(Event { tick, entity: id, kind: EventKind::ItemUsed { kind } });
                Ok(ItemUseOutcome::Consumed)
            }
        }
    }

    pub fn ability_remaining(&self, id: EntityId, kind: AbilityKind) -> Result<u64, SimError> {
        let entity = self
            .entities
            .iter()
            .find(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        Ok(entity.ability_remaining(kind, self.tick))
    }

    /// Activate an ability. Dash uses the horizontal component of
    /// `direction` (falling back to current horizontal velocity);
    /// Surge ignores `direction` and heals (even at full health it
    /// still triggers its cooldown).
    pub fn activate_ability(
        &mut self,
        id: EntityId,
        kind: AbilityKind,
        direction: Vec3,
    ) -> Result<(), SimError> {
        if !direction.is_finite() {
            return Err(SimError::NonFiniteInput);
        }
        let tick = self.tick;
        let entity = self.alive_entity_mut(id)?;
        let remaining = entity.ability_remaining(kind, tick);
        if remaining > 0 {
            return Err(SimError::OnCooldown { ability: kind, remaining_ticks: remaining });
        }
        let health_after = match kind {
            AbilityKind::Dash => {
                let mut dir = Vec3::new(direction.x, 0.0, direction.z);
                if dir.length_squared() == 0.0 {
                    dir = Vec3::new(entity.velocity.x, 0.0, entity.velocity.z);
                }
                if dir.length_squared() == 0.0 {
                    return Err(SimError::InvalidUse(
                        "dash needs a horizontal direction or velocity".to_string(),
                    ));
                }
                let dir = dir.normalized();
                entity.velocity.x = dir.x * DASH_SPEED;
                entity.velocity.z = dir.z * DASH_SPEED;
                entity.health
            }
            AbilityKind::Surge => {
                entity.health = (entity.health + SURGE_HEAL).min(entity.max_health);
                entity.health
            }
        };
        entity.set_ability_ready(kind, tick + kind.cooldown_ticks());
        self.events.push(Event {
            tick,
            entity: id,
            kind: EventKind::AbilityUsed { kind, health_after },
        });
        Ok(())
    }

    pub fn nav_grid(&self) -> Option<&NavGrid> {
        self.nav_grid.as_ref()
    }

    pub fn set_nav_grid(&mut self, grid: NavGrid) -> Result<(), SimError> {
        grid.validate().map_err(SimError::InvalidAi)?;
        self.nav_grid = Some(grid);
        Ok(())
    }

    pub fn agents(&self) -> &[AiAgent] {
        &self.agents
    }

    pub fn ai_agent(&self, entity_id: EntityId) -> Option<&AiAgent> {
        self.agents.iter().find(|a| a.entity_id == entity_id)
    }

    /// Attach an AI agent to an existing entity. One agent per entity.
    pub fn add_ai_agent(
        &mut self,
        entity_id: EntityId,
        config: AiConfig,
        facing: Vec3,
    ) -> Result<(), SimError> {
        if !self.entities.iter().any(|e| e.id == entity_id) {
            return Err(SimError::UnknownEntity(entity_id));
        }
        if self.agents.iter().any(|a| a.entity_id == entity_id) {
            return Err(SimError::InvalidAi(format!("entity {entity_id} already has an agent")));
        }
        config.validate().map_err(SimError::InvalidAi)?;
        if !facing.is_finite() {
            return Err(SimError::InvalidAi("non-finite facing".to_string()));
        }
        self.agents.push(AiAgent::new(entity_id, config, facing));
        Ok(())
    }

    /// Remove an agent (entity keeps simulating without AI).
    pub fn remove_ai_agent(&mut self, entity_id: EntityId) -> Result<(), SimError> {
        let pos = self
            .agents
            .iter()
            .position(|a| a.entity_id == entity_id)
            .ok_or(SimError::InvalidAi(format!("entity {entity_id} has no agent")))?;
        self.agents.remove(pos);
        Ok(())
    }

    pub fn vehicles(&self) -> &[Vehicle] {
        &self.vehicles
    }

    pub fn vehicle(&self, id: u64) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.id == id)
    }

    pub fn vehicle_of_driver(&self, entity_id: EntityId) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.driver == Some(entity_id))
    }

    /// Spawn a driverless vehicle. Returns its vehicle id.
    pub fn spawn_vehicle(
        &mut self,
        position: Vec3,
        yaw: f32,
        config: VehicleConfig,
    ) -> Result<u64, SimError> {
        if !position.is_finite() || !yaw.is_finite() {
            return Err(SimError::NonFiniteInput);
        }
        config.validate().map_err(SimError::InvalidBody)?;
        let id = self.next_vehicle_id;
        self.next_vehicle_id += 1;
        self.vehicles.push(Vehicle::new(id, position, yaw, config));
        Ok(id)
    }

    /// Put `entity_id` into a driverless vehicle within range.
    /// The driver is synced to the vehicle position immediately.
    pub fn enter_vehicle(&mut self, entity_id: EntityId, vehicle_id: u64) -> Result<(), SimError> {
        let tick = self.tick;
        let v_idx = self
            .vehicles
            .iter()
            .position(|v| v.id == vehicle_id)
            .ok_or(SimError::InvalidUse(format!("unknown vehicle {vehicle_id}")))?;
        if self.vehicles[v_idx].driver.is_some() {
            return Err(SimError::InvalidUse(format!("vehicle {vehicle_id} already has a driver")));
        }
        if self.vehicle_of_driver(entity_id).is_some() {
            return Err(SimError::InvalidUse(format!("entity {entity_id} is already driving")));
        }
        let vpos = self.vehicles[v_idx].position;
        let radius = self.vehicles[v_idx].config.radius;
        let entity = self.alive_entity_mut(entity_id)?;
        let dx = entity.position.x - vpos.x;
        let dz = entity.position.z - vpos.z;
        if (dx * dx + dz * dz).sqrt() > ENTER_VEHICLE_RANGE + radius {
            return Err(SimError::InvalidUse(format!(
                "vehicle {vehicle_id} too far to enter"
            )));
        }
        entity.position = vpos;
        entity.velocity = Vec3::ZERO;
        entity.grounded = true;
        self.vehicles[v_idx].driver = Some(entity_id);
        self.events.push(Event { tick, entity: entity_id, kind: EventKind::VehicleEntered { vehicle: vehicle_id } });
        Ok(())
    }

    /// Remove the driver from whichever vehicle `entity_id` drives,
    /// placing them beside the vehicle (right side).
    pub fn exit_vehicle(&mut self, entity_id: EntityId) -> Result<(), SimError> {
        let tick = self.tick;
        let v_idx = self
            .vehicles
            .iter()
            .position(|v| v.driver == Some(entity_id))
            .ok_or(SimError::InvalidUse(format!("entity {entity_id} is not driving")))?;
        let vehicle_id = self.vehicles[v_idx].id;
        let exit_pos = {
            let v = &self.vehicles[v_idx];
            v.position + v.right() * (v.config.radius + 0.3)
        };
        self.vehicles[v_idx].driver = None;
        if let Some(entity) = self.entities.iter_mut().find(|e| e.id == entity_id) {
            entity.position = exit_pos;
            entity.velocity = Vec3::ZERO;
        }
        self.events.push(Event { tick, entity: entity_id, kind: EventKind::VehicleExited { vehicle: vehicle_id } });
        Ok(())
    }

    pub fn joints(&self) -> &[DistanceJoint] {
        &self.joints
    }

    /// Create a distance joint between two bodies. Sleeping
    /// endpoints wake when the constraint actually moves them.
    pub fn add_distance_joint(
        &mut self,
        a: u64,
        b: u64,
        rest_length: f32,
        stiffness: f32,
    ) -> Result<u64, SimError> {
        if a == b {
            return Err(SimError::InvalidBody("joint endpoints must differ".to_string()));
        }
        if !(rest_length > 0.0 && rest_length.is_finite()) || !(stiffness > 0.0 && stiffness <= 1.0) {
            return Err(SimError::InvalidBody("invalid joint rest length/stiffness".to_string()));
        }
        for id in [a, b] {
            if !self.bodies.iter().any(|x| x.id == id) {
                return Err(SimError::UnknownEntity(id));
            }
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.joints.push(DistanceJoint { id, a, b, rest_length, stiffness, max_force: None });
        Ok(id)
    }

    /// Distance joint that breaks when the per-tick enforcement
    /// impulse exceeds `max_force` (newtons).
    pub fn add_breakable_distance_joint(
        &mut self,
        a: u64,
        b: u64,
        rest_length: f32,
        stiffness: f32,
        max_force: f32,
    ) -> Result<u64, SimError> {
        self.validate_joint_endpoints(a, b)?;
        Self::validate_stiffness(stiffness)?;
        if !(rest_length > 0.0 && rest_length.is_finite()) || !(max_force > 0.0 && max_force.is_finite()) {
            return Err(SimError::InvalidBody("invalid breakable joint parameters".to_string()));
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.joints.push(DistanceJoint {
            id,
            a,
            b,
            rest_length,
            stiffness,
            max_force: Some(max_force),
        });
        Ok(id)
    }

    /// Set (or clear, with `None`) a hinge motor target rate
    /// (relative angular speed about the hinge axis, rad/s).
    pub fn set_hinge_motor(&mut self, id: u64, target_rate: Option<f32>) -> Result<(), SimError> {
        if let Some(rate) = target_rate {
            if !rate.is_finite() {
                return Err(SimError::InvalidBody("non-finite motor rate".to_string()));
            }
        }
        let joint = self
            .hinges
            .iter_mut()
            .find(|j| j.id == id)
            .ok_or_else(|| SimError::InvalidBody(format!("unknown hinge joint {id}")))?;
        joint.motor_target_rate = target_rate;
        Ok(())
    }

    pub fn remove_distance_joint(&mut self, id: u64) -> Result<(), SimError> {
        let pos = self
            .joints
            .iter()
            .position(|j| j.id == id)
            .ok_or_else(|| SimError::InvalidBody(format!("unknown joint {id}")))?;
        self.joints.remove(pos);
        Ok(())
    }

    fn validate_joint_endpoints(&self, a: u64, b: u64) -> Result<(), SimError> {
        if a == b {
            return Err(SimError::InvalidBody("joint endpoints must differ".to_string()));
        }
        for id in [a, b] {
            if !self.bodies.iter().any(|x| x.id == id) {
                return Err(SimError::UnknownEntity(id));
            }
        }
        Ok(())
    }

    fn validate_stiffness(stiffness: f32) -> Result<(), SimError> {
        if !(stiffness > 0.0 && stiffness <= 1.0) {
            return Err(SimError::InvalidBody("joint stiffness must be in (0, 1]".to_string()));
        }
        Ok(())
    }

    pub fn add_ball_socket_joint(
        &mut self,
        a: u64,
        b: u64,
        anchor_a: Vec3,
        anchor_b: Vec3,
        stiffness: f32,
    ) -> Result<u64, SimError> {
        self.validate_joint_endpoints(a, b)?;
        Self::validate_stiffness(stiffness)?;
        if !anchor_a.is_finite() || !anchor_b.is_finite() {
            return Err(SimError::InvalidBody("non-finite joint anchor".to_string()));
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.ball_sockets.push(BallSocketJoint { id, a, b, anchor_a, anchor_b, stiffness });
        Ok(id)
    }

    pub fn add_spring_joint(
        &mut self,
        a: u64,
        b: u64,
        rest_length: f32,
        spring_k: f32,
        damping: f32,
    ) -> Result<u64, SimError> {
        self.validate_joint_endpoints(a, b)?;
        if !(rest_length > 0.0 && rest_length.is_finite())
            || !(spring_k > 0.0 && spring_k.is_finite())
            || !(damping >= 0.0 && damping.is_finite())
        {
            return Err(SimError::InvalidBody("invalid spring parameters".to_string()));
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.springs.push(SpringJoint { id, a, b, rest_length, spring_k, damping });
        Ok(id)
    }

    pub fn add_hinge_joint(
        &mut self,
        a: u64,
        b: u64,
        anchor_a: Vec3,
        anchor_b: Vec3,
        axis: Vec3,
        stiffness: f32,
    ) -> Result<u64, SimError> {
        self.validate_joint_endpoints(a, b)?;
        Self::validate_stiffness(stiffness)?;
        if !anchor_a.is_finite() || !anchor_b.is_finite() || !axis.is_finite() || axis.length_squared() == 0.0 {
            return Err(SimError::InvalidBody("invalid hinge anchor/axis".to_string()));
        }
        let id = self.next_joint_id;
        self.next_joint_id += 1;
        self.hinges.push(HingeJoint {
            id,
            a,
            b,
            anchor_a,
            anchor_b,
            axis: axis.normalized(),
            stiffness,
            motor_target_rate: None,
        });
        Ok(id)
    }

    pub fn ball_sockets(&self) -> &[BallSocketJoint] {
        &self.ball_sockets
    }

    pub fn springs(&self) -> &[SpringJoint] {
        &self.springs
    }

    pub fn hinges(&self) -> &[HingeJoint] {
        &self.hinges
    }

    pub fn remove_ball_socket_joint(&mut self, id: u64) -> Result<(), SimError> {
        let pos = self
            .ball_sockets
            .iter()
            .position(|j| j.id == id)
            .ok_or_else(|| SimError::InvalidBody(format!("unknown ball-socket joint {id}")))?;
        self.ball_sockets.remove(pos);
        Ok(())
    }

    pub fn remove_spring_joint(&mut self, id: u64) -> Result<(), SimError> {
        let pos = self
            .springs
            .iter()
            .position(|j| j.id == id)
            .ok_or_else(|| SimError::InvalidBody(format!("unknown spring joint {id}")))?;
        self.springs.remove(pos);
        Ok(())
    }

    pub fn remove_hinge_joint(&mut self, id: u64) -> Result<(), SimError> {
        let pos = self
            .hinges
            .iter()
            .position(|j| j.id == id)
            .ok_or_else(|| SimError::InvalidBody(format!("unknown hinge joint {id}")))?;
        self.hinges.remove(pos);
        Ok(())
    }

    fn wake_body(&mut self, idx: usize, tick: u64, events: &mut Vec<Event>) {
        if self.bodies[idx].sleeping {
            self.bodies[idx].wake();
            let wid = self.bodies[idx].id;
            events.push(Event { tick, entity: wid, kind: EventKind::BodyWoke });
        }
    }

    /// Shared anchor-coincidence solve for ball-sockets/hinges.
    /// Returns false when endpoints are gone.
    fn solve_anchor_pair(
        &mut self,
        ia: usize,
        ib: usize,
        anchor_a: Vec3,
        anchor_b: Vec3,
        stiffness: f32,
        tick: u64,
        events: &mut Vec<Event>,
    ) {
        let world = |idx: usize, anchor: Vec3| -> Vec3 {
            let b = &self.bodies[idx];
            b.position + crate::physics::rotate_vec(b.orientation, anchor)
        };
        let ea = world(ia, anchor_a);
        let eb = world(ib, anchor_b);
        let err = eb - ea;
        if err.length_squared() < 1e-12 {
            return;
        }
        self.wake_body(ia, tick, events);
        self.wake_body(ib, tick, events);
        let wa = if self.bodies[ia].sleeping { 0.0 } else { self.bodies[ia].inv_mass() };
        let wb = if self.bodies[ib].sleeping { 0.0 } else { self.bodies[ib].inv_mass() };
        let total = wa + wb;
        if total <= 0.0 {
            return;
        }
        let corr = err * stiffness;
        self.bodies[ia].position += corr * (wa / total);
        self.bodies[ib].position -= corr * (wb / total);
        // Anchor-point velocity projection (linear part only;
        // anchor offset rotation during the solve is neglected).
        let rel = self.bodies[ib].velocity - self.bodies[ia].velocity;
        self.bodies[ia].velocity += rel * (stiffness * wa / total);
        self.bodies[ib].velocity -= rel * (stiffness * wb / total);
    }

    fn solve_ball_sockets(&mut self, tick: u64, events: &mut Vec<Event>) {
        let joints = self.ball_sockets.clone();
        for j in &joints {
            if let (Some(ia), Some(ib)) = (
                self.bodies.iter().position(|b| b.id == j.a),
                self.bodies.iter().position(|b| b.id == j.b),
            ) {
                self.solve_anchor_pair(ia, ib, j.anchor_a, j.anchor_b, j.stiffness, tick, events);
            }
        }
        self.prune_dead_joints();
    }

    fn solve_springs(&mut self, dt: f32, tick: u64, events: &mut Vec<Event>) {
        let joints = self.springs.clone();
        for j in &joints {
            let (Some(ia), Some(ib)) = (
                self.bodies.iter().position(|b| b.id == j.a),
                self.bodies.iter().position(|b| b.id == j.b),
            ) else {
                continue;
            };
            let delta = self.bodies[ib].position - self.bodies[ia].position;
            let dist = delta.length();
            if dist < 1e-9 {
                continue;
            }
            let dir = delta * (1.0 / dist);
            let rel_vel = (self.bodies[ib].velocity - self.bodies[ia].velocity).dot(dir);
            let force = j.spring_k * (dist - j.rest_length) + j.damping * rel_vel;
            if force == 0.0 {
                continue;
            }
            self.wake_body(ia, tick, events);
            self.wake_body(ib, tick, events);
            let wa = if self.bodies[ia].sleeping { 0.0 } else { self.bodies[ia].inv_mass() };
            let wb = if self.bodies[ib].sleeping { 0.0 } else { self.bodies[ib].inv_mass() };
            if wa + wb <= 0.0 {
                continue;
            }
            let impulse = dir * (force * dt);
            self.bodies[ia].velocity += impulse * wa;
            self.bodies[ib].velocity -= impulse * wb;
        }
        self.prune_dead_joints();
    }

    fn solve_hinges(&mut self, tick: u64, events: &mut Vec<Event>) {
        let joints = self.hinges.clone();
        for j in &joints {
            let (Some(ia), Some(ib)) = (
                self.bodies.iter().position(|b| b.id == j.a),
                self.bodies.iter().position(|b| b.id == j.b),
            ) else {
                continue;
            };
            self.solve_anchor_pair(ia, ib, j.anchor_a, j.anchor_b, j.stiffness, tick, events);
            // Remove relative angular velocity perpendicular to the
            // hinge axis, weighted by inverse inertia.
            let axis = j.axis.normalized();
            let wa_inv = if self.bodies[ia].inertia > 0.0 && !self.bodies[ia].sleeping {
                1.0 / self.bodies[ia].inertia
            } else {
                0.0
            };
            let wb_inv = if self.bodies[ib].inertia > 0.0 && !self.bodies[ib].sleeping {
                1.0 / self.bodies[ib].inertia
            } else {
                0.0
            };
            let total = wa_inv + wb_inv;
            if total <= 0.0 {
                continue;
            }
            let rel_w = self.bodies[ib].angular_velocity - self.bodies[ia].angular_velocity;
            let perp = rel_w - axis * rel_w.dot(axis);
            self.bodies[ia].angular_velocity += perp * (j.stiffness * wa_inv / total);
            self.bodies[ib].angular_velocity -= perp * (j.stiffness * wb_inv / total);
            // Motor: drive relative angular speed about the axis.
            if let Some(target_rate) = j.motor_target_rate {
                let rel_axis =
                    (self.bodies[ib].angular_velocity - self.bodies[ia].angular_velocity).dot(axis);
                let delta_w = axis * ((target_rate - rel_axis) * j.stiffness);
                self.bodies[ia].angular_velocity -= delta_w * (wa_inv / total);
                self.bodies[ib].angular_velocity += delta_w * (wb_inv / total);
            }
        }
        self.prune_dead_joints();
    }

    fn prune_dead_joints(&mut self) {
        let bodies = &self.bodies;
        let alive = |id: u64| bodies.iter().any(|b| b.id == id);
        self.ball_sockets.retain(|j| alive(j.a) && alive(j.b));
        self.springs.retain(|j| alive(j.a) && alive(j.b));
        self.hinges.retain(|j| alive(j.a) && alive(j.b));
    }

    fn solve_joints(&mut self, dt: f32, tick: u64, events: &mut Vec<Event>) {
        if self.joints.is_empty() {
            return;
        }
        let joints = self.joints.clone();
        let mut broken: Vec<u64> = Vec::new();
        for _ in 0..2 {
            for joint in &joints {
                if broken.contains(&joint.id) {
                    continue;
                }
                let (ia, ib) = match (
                    self.bodies.iter().position(|b| b.id == joint.a),
                    self.bodies.iter().position(|b| b.id == joint.b),
                ) {
                    (Some(a), Some(b)) => (a, b),
                    _ => continue,
                };
                // Breakable check (first iteration only): impulse
                // needed ≈ error * stiffness * reduced_mass / dt.
                if let Some(max_force) = joint.max_force {
                    let d = self.bodies[ib].position - self.bodies[ia].position;
                    let dist_now = d.length();
                    let wa0 = if self.bodies[ia].sleeping { 0.0 } else { self.bodies[ia].inv_mass() };
                    let wb0 = if self.bodies[ib].sleeping { 0.0 } else { self.bodies[ib].inv_mass() };
                    let total0 = wa0 + wb0;
                    if total0 > 0.0 && dt > 0.0 {
                        let impulse = (dist_now - joint.rest_length).abs()
                            * joint.stiffness
                            * (1.0 / total0)
                            / dt;
                        if impulse > max_force {
                            broken.push(joint.id);
                            continue;
                        }
                    }
                }
                let delta = self.bodies[ib].position - self.bodies[ia].position;
                let dist = delta.length();
                if dist < 1e-9 {
                    continue;
                }
                let err = (dist - joint.rest_length) / dist;
                if err.abs() < 1e-6 {
                    continue;
                }
                for &k in &[ia, ib] {
                    if self.bodies[k].sleeping {
                        self.bodies[k].wake();
                        let wid = self.bodies[k].id;
                        events.push(Event { tick, entity: wid, kind: EventKind::BodyWoke });
                    }
                }
                let wa = if self.bodies[ia].sleeping { 0.0 } else { self.bodies[ia].inv_mass() };
                let wb = if self.bodies[ib].sleeping { 0.0 } else { self.bodies[ib].inv_mass() };
                let total = wa + wb;
                if total <= 0.0 {
                    continue;
                }
                let corr = delta * (err * joint.stiffness);
                self.bodies[ia].position += corr * (wa / total);
                self.bodies[ib].position -= corr * (wb / total);
                let dir = delta * (1.0 / dist);
                let rv = (self.bodies[ib].velocity - self.bodies[ia].velocity).dot(dir);
                let imp = dir * (rv * joint.stiffness);
                self.bodies[ia].velocity += imp * (wa / total);
                self.bodies[ib].velocity -= imp * (wb / total);
            }
        }
        // Drop joints whose endpoints no longer exist, plus broken ones.
        let bodies = &self.bodies;
        self.joints.retain(|j| {
            bodies.iter().any(|b| b.id == j.a) && bodies.iter().any(|b| b.id == j.b)
        });
        if !broken.is_empty() {
            self.joints.retain(|j| !broken.contains(&j.id));
            for jid in broken {
                events.push(Event { tick, entity: jid, kind: EventKind::JointBroken { joint: jid } });
            }
        }
    }

    pub fn despawn(&mut self, id: EntityId) -> Result<(), SimError> {
        let pos = self
            .entities
            .iter()
            .position(|e| e.id == id)
            .ok_or(SimError::UnknownEntity(id))?;
        self.entities.remove(pos);
        self.agents.retain(|a| a.entity_id != id);
        for v in &mut self.vehicles {
            if v.driver == Some(id) {
                v.driver = None;
            }
        }
        self.events.push(Event { tick: self.tick, entity: id, kind: EventKind::Despawned });
        Ok(())
    }

    /// Advance exactly one fixed tick.
    ///
    /// Order (part of the deterministic contract):
    /// 1. tick counter increments (events from this step carry the new tick)
    /// 2. player input: jump (if grounded), acceleration, damage
    /// 3. player equipment actions (medkit, grenade, dash, surge)
    /// 4. AI sense/act (perception, steering velocity, attacks)
    /// 5. per-entity integration: gravity, friction, axis-separated
    ///    movement vs static AABB colliders (X, then Z, then Y), ground clamp
    /// 6. rigid-body physics step (backend-selected; projectile TTLs)
    /// 7. damaging-projectile entity impacts
    /// 8. player pickup collection
    /// 9. death transition (emitted once, when health crosses to <= 0)
    pub fn step(&mut self, input: &InputFrame) -> Result<(), SimError> {
        self.step_with_physics(input, &mut SimplePhysicsBackend)
    }

    /// Step with an explicit interchangeable physics backend.
    pub fn step_with_physics(
        &mut self,
        input: &InputFrame,
        backend: &mut dyn PhysicsBackend,
    ) -> Result<(), SimError> {
        self.step_inner(input, backend)
    }

    fn step_inner(
        &mut self,
        input: &InputFrame,
        backend: &mut dyn PhysicsBackend,
    ) -> Result<(), SimError> {
        if !input.accel.is_finite()
            || !input.damage.is_finite()
            || !input.aim.is_finite()
            || !input.vehicle_throttle.is_finite()
            || !input.vehicle_steer.is_finite()
        {
            return Err(SimError::NonFiniteInput);
        }
        self.tick += 1;
        let dt = 1.0 / self.config.tick_rate_hz as f32;
        // Remember the aim direction so later ticks can aim without it
        // (grenade/dash/fire while standing still).
        if input.aim.length_squared() > 0.0 {
            let player = self.entities.iter_mut().min_by_key(|e| e.id);
            if let Some(e) = player {
                e.facing = input.aim;
            }
        }
        let tick = self.tick;
        let ground_y = self.config.ground_y;

        // Player = entity with the smallest id still present.
        let player_id = self.entities.first().map(|e| e.id);
        let mut new_events: Vec<Event> = Vec::new();

        if let Some(pid) = player_id {
            if let Some(p) = self.entities.iter_mut().find(|e| e.id == pid) {
                if p.alive {
                    if input.jump && p.grounded {
                        p.velocity.y = self.config.jump_velocity;
                        p.grounded = false;
                        new_events.push(Event { tick, entity: pid, kind: EventKind::Jumped });
                    }
                    let accel = input.accel.clamp_length(self.config.player_accel);
                    p.velocity += accel * dt;
                    if input.damage != 0.0 {
                        p.health = (p.health - input.damage).max(0.0);
                        new_events.push(Event {
                            tick,
                            entity: pid,
                            kind: EventKind::Damaged {
                                amount: input.damage,
                                health_after: p.health,
                            },
                        });
                    }
                }
            }
        }

        // Player equipment actions (input-driven; failures are no-ops).
        if let Some(pid) = player_id {
            if input.use_medkit || input.throw_grenade || input.dash || input.surge {
                // Flush step events so far so API-emitted events
                // (ItemUsed/AbilityUsed) keep tick order.
                self.events.extend(std::mem::take(&mut new_events));
                let aim = {
                    let horiz = Vec3::new(input.accel.x, 0.0, input.accel.z);
                    let stored = self
                        .entities
                        .iter()
                        .find(|e| e.id == pid)
                        .map(|e| e.facing)
                        .unwrap_or(Vec3::ZERO);
                    if input.aim.length_squared() > 0.0 {
                        input.aim
                    } else if stored.length_squared() > 0.0 {
                        stored
                    } else if horiz.length_squared() > 0.0 {
                        horiz
                    } else {
                        self.entities
                            .iter()
                            .find(|e| e.id == pid)
                            .map(|e| Vec3::new(e.velocity.x, 0.0, e.velocity.z))
                            .unwrap_or(Vec3::ZERO)
                    }
                };
                if input.use_medkit {
                    let _ = self.use_item(pid, ItemKind::Medkit, Vec3::ZERO);
                }
                if input.throw_grenade && aim.length_squared() > 0.0 {
                    let _ = self.use_item(pid, ItemKind::Grenade, aim);
                }
                if input.dash {
                    let _ = self.activate_ability(pid, AbilityKind::Dash, aim);
                }
                if input.surge {
                    let _ = self.activate_ability(pid, AbilityKind::Surge, Vec3::ZERO);
                }
            }
            // Primary fire: hitscan from the eye along the aim direction
            // (falling back to horizontal velocity when no aim is given).
            if input.fire {
                self.events.extend(std::mem::take(&mut new_events));
                let (alive, pos, vel) = self
                    .entities
                    .iter()
                    .find(|e| e.id == pid)
                    .map(|e| (e.alive, e.position, e.velocity))
                    .unwrap_or((false, Vec3::ZERO, Vec3::ZERO));
                if alive {
                    let stored = self
                        .entities
                        .iter()
                        .find(|e| e.id == pid)
                        .map(|e| e.facing)
                        .unwrap_or(Vec3::ZERO);
                    let aim = if input.aim.length_squared() > 0.0 {
                        input.aim
                    } else if stored.length_squared() > 0.0 {
                        stored
                    } else {
                        Vec3::new(vel.x, 0.0, vel.z)
                    };
                    if aim.length_squared() > 0.0 {
                        let origin = pos + Vec3::new(0.0, EYE_HEIGHT, 0.0);
                        let _ = self.fire_hitscan_damage(origin, aim.normalized(), WEAPON_RANGE, WEAPON_DAMAGE);
                    }
                }
            }
        }

        // AI sense/act: perception, state transitions, steering
        // (horizontal velocity), and melee attacks for agents.
        if !self.agents.is_empty() {
            let mut ai_events: Vec<Event> = Vec::new();
            for ai_idx in 0..self.agents.len() {
                let mut agent = self.agents[ai_idx].clone();
                let Some(ent_idx) = self.entities.iter().position(|e| e.id == agent.entity_id) else {
                    continue;
                };
                let ent = self.entities[ent_idx].clone();
                if !ent.alive {
                    if agent.state != AiState::Idle {
                        agent.state = AiState::Idle;
                        ai_events.push(Event {
                            tick,
                            entity: agent.entity_id,
                            kind: EventKind::AiStateChanged { state: AiState::Idle },
                        });
                    }
                    agent.target = None;
                    agent.path.clear();
                    self.agents[ai_idx] = agent;
                    continue;
                }
                let cfg = agent.config.clone();
                let seen = perceive(&ent, agent.facing, &self.entities, &self.colliders, self.terrain.as_deref(), &cfg);
                let old_state = agent.state;
                let mut desired: Option<Vec3> = None;
                let mut goal: Option<Vec3> = None;
                let mut attack_target: Option<u64> = None;
                match seen {
                    Some((tid, _target_eye, _dist)) => {
                        let target_pos = self
                            .entities
                            .iter()
                            .find(|e| e.id == tid)
                            .map(|e| e.position)
                            .unwrap_or(ent.position);
                        agent.target = Some(tid);
                        agent.last_seen = Some(target_pos);
                        agent.last_seen_tick = tick;
                        agent.state = AiState::Chase;
                        let to_target = Vec3::new(
                            target_pos.x - ent.position.x,
                            0.0,
                            target_pos.z - ent.position.z,
                        );
                        if to_target.length() <= cfg.attack_range {
                            desired = Some(Vec3::ZERO);
                            if to_target.length_squared() > 0.0 {
                                agent.facing = to_target.normalized();
                            }
                            attack_target = Some(tid);
                        } else {
                            goal = Some(target_pos);
                        }
                    }
                    None => {
                        let memory_valid = agent.target.is_some()
                            && agent.last_seen.is_some()
                            && tick.saturating_sub(agent.last_seen_tick) <= cfg.memory_ticks;
                        if memory_valid {
                            agent.state = AiState::Investigate;
                            goal = agent.last_seen;
                        } else {
                            agent.target = None;
                            agent.last_seen = None;
                            agent.path.clear();
                            agent.path_index = 0;
                            if cfg.patrol_points.is_empty() {
                                agent.state = AiState::Idle;
                                desired = Some(Vec3::ZERO);
                            } else {
                                agent.state = AiState::Patrol;
                                goal = Some(cfg.patrol_points[agent.patrol_index % cfg.patrol_points.len()]);
                            }
                        }
                    }
                }
                if agent.state != old_state {
                    ai_events.push(Event {
                        tick,
                        entity: agent.entity_id,
                        kind: EventKind::AiStateChanged { state: agent.state },
                    });
                }
                if let Some(g) = goal {
                    let need_path = agent.path_index >= agent.path.len() || tick >= agent.next_repath_tick;
                    if need_path {
                        agent.path = self
                            .nav_grid
                            .as_ref()
                            .and_then(|grid| grid.find_path(ent.position, g))
                            .unwrap_or_default();
                        agent.path_index = 0;
                        agent.next_repath_tick = tick + cfg.repath_interval_ticks.max(1);
                    }
                    if agent.path_index < agent.path.len() {
                        let wp = agent.path[agent.path_index];
                        let to = Vec3::new(wp.x - ent.position.x, 0.0, wp.z - ent.position.z);
                        if to.length() <= 0.35 {
                            agent.path_index += 1;
                            desired = Some(Vec3::ZERO);
                        } else {
                            desired = Some(to.normalized() * cfg.move_speed);
                        }
                    } else {
                        desired = Some(Vec3::ZERO);
                        if agent.state == AiState::Patrol && !cfg.patrol_points.is_empty() {
                            let pt = cfg.patrol_points[agent.patrol_index % cfg.patrol_points.len()];
                            let d = Vec3::new(pt.x - ent.position.x, 0.0, pt.z - ent.position.z);
                            if d.length() <= 0.35 {
                                agent.patrol_index =
                                    (agent.patrol_index + 1) % cfg.patrol_points.len();
                                agent.path.clear();
                                agent.path_index = 0;
                                agent.next_repath_tick = 0;
                            }
                        }
                    }
                }
                if let Some(d) = desired {
                    let horiz = Vec3::new(d.x, 0.0, d.z);
                    if horiz.length_squared() > 0.0 {
                        agent.facing = horiz.normalized();
                    }
                    let entity = &mut self.entities[ent_idx];
                    entity.velocity.x = d.x;
                    entity.velocity.z = d.z;
                }
                let entity_id = agent.entity_id;
                self.agents[ai_idx] = agent;
                if let Some(tid) = attack_target {
                    if tick >= self.agents[ai_idx].next_attack_tick {
                        self.agents[ai_idx].next_attack_tick = tick + cfg.attack_cooldown_ticks.max(1);
                        if let Some(target) = self.entities.iter_mut().find(|e| e.id == tid) {
                            if target.alive {
                                target.health = (target.health - cfg.attack_damage).max(0.0);
                                ai_events.push(Event {
                                    tick,
                                    entity: tid,
                                    kind: EventKind::Damaged {
                                        amount: cfg.attack_damage,
                                        health_after: target.health,
                                    },
                                });
                                let _ = entity_id;
                            }
                        }
                    }
                }
                // Ranged engagement: a remembered target further than
                // melee range but within AI_RANGED_RANGE is shot at
                // every cooldown. Reuses the serialized attack fields
                // and the existing projectile body system (damage on
                // impact, owner excluded from hits).
                if let Some(tid) = self.agents[ai_idx].target {
                    if tick >= self.agents[ai_idx].next_attack_tick {
                        let from = self.entities[ent_idx].position;
                        let to = self
                            .entities
                            .iter()
                            .find(|e| e.id == tid && e.alive)
                            .map(|e| e.position);
                        if let Some(to) = to {
                            let delta = to - from;
                            let dist = delta.length();
                            if dist > cfg.attack_range && dist <= AI_RANGED_RANGE {
                                let dir = (delta + Vec3::new(0.0, 0.3, 0.0)).normalized();
                                // Start past the shooter's own AABB (a ray from the
                                // centre hits it at distance 0).
                                let origin = from
                                    + Vec3::new(0.0, EYE_HEIGHT, 0.0)
                                    + dir * (self.entities[ent_idx].radius + 0.1);
                                // No shooting through walls: the ray must reach the
                                // target (it may hit the target itself at ~dist).
                                let blocked = crate::combat::raycast(
                                    origin,
                                    dir,
                                    dist,
                                    &self.colliders,
                                    self.terrain.as_deref(),
                                    self.config.ground_y,
                                    &self.bodies,
                                    &self.entities,
                                )
                                .is_some_and(|h| h.distance < dist - 0.5);
                                if !blocked {
                                    if let Ok(bid) = self.spawn_body(
                                    from + Vec3::new(0.0, EYE_HEIGHT, 0.0),
                                    dir * AI_RANGED_SPEED,
                                    0.12,
                                    0.2,
                                    0.0,
                                    0.0,
                                ) {
                                    if let Some(b) = self.bodies.iter_mut().find(|b| b.id == bid) {
                                        b.damage_on_impact = cfg.attack_damage;
                                        b.owner = Some(entity_id);
                                    }
                                    self.agents[ai_idx].next_attack_tick =
                                        tick + AI_RANGED_COOLDOWN_TICKS.max(cfg.attack_cooldown_ticks);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            new_events.extend(ai_events);
        }

        // Vehicles: player enter/exit, driving step, driver sync.
        if !self.vehicles.is_empty() {
            if let Some(pid) = player_id {
                if input.exit_vehicle {
                    self.events.extend(std::mem::take(&mut new_events));
                    let _ = self.exit_vehicle(pid);
                } else if input.enter_vehicle {
                    self.events.extend(std::mem::take(&mut new_events));
                    let ppos = self.entities.iter().find(|e| e.id == pid).map(|e| e.position);
                    if let Some(ppos) = ppos {
                        let mut best: Option<(u64, f32)> = None;
                        for v in &self.vehicles {
                            if v.driver.is_some() {
                                continue;
                            }
                            let d = Vec3::new(
                                v.position.x - ppos.x,
                                0.0,
                                v.position.z - ppos.z,
                            )
                            .length();
                            if d <= ENTER_VEHICLE_RANGE + v.config.radius
                                && best.as_ref().is_none_or(|(_, bd)| d < *bd)
                            {
                                best = Some((v.id, d));
                            }
                        }
                        if let Some((vid, _)) = best {
                            let _ = self.enter_vehicle(pid, vid);
                        }
                    }
                }
            }
            for vi in 0..self.vehicles.len() {
                let driver = self.vehicles[vi].driver;
                let vinput = if driver.is_some() && driver == player_id {
                    VehicleInput {
                        throttle: input.vehicle_throttle,
                        steer: input.vehicle_steer,
                        brake: input.vehicle_brake,
                    }
                } else {
                    VehicleInput::default()
                };
                let old_pos = self.vehicles[vi].position;
                let surface_y = match self.terrain.as_deref().and_then(|tf| {
                    tf.height_at(old_pos.x, old_pos.z)
                }) {
                    Some(h) => h.max(ground_y),
                    None => ground_y,
                };
                let vehicle = &mut self.vehicles[vi];
                vehicle.step(&vinput, dt, surface_y);
                let radius = vehicle.config.radius;
                let new_pos = vehicle.position;
                if vehicle_collides(&self.colliders, new_pos, radius) {
                    let mut x_only = new_pos;
                    x_only.z = old_pos.z;
                    if !vehicle_collides(&self.colliders, x_only, radius) {
                        vehicle.position = x_only;
                    } else {
                        let mut z_only = new_pos;
                        z_only.x = old_pos.x;
                        if !vehicle_collides(&self.colliders, z_only, radius) {
                            vehicle.position = z_only;
                        } else {
                            vehicle.position = old_pos;
                        }
                    }
                }
                if let Some(did) = vehicle.driver {
                    let vpos = vehicle.position;
                    if let Some(e) = self.entities.iter_mut().find(|e| e.id == did) {
                        e.position = vpos;
                        e.velocity = Vec3::ZERO;
                        e.grounded = true;
                    }
                }
            }
        }

        let colliders = self.colliders.clone();
        let terrain = self.terrain.clone();
        let step_height = self.config.step_height;
        for e in &mut self.entities {
            if !e.alive {
                continue;
            }
            // Drivers are moved by their vehicle (synced in the
            // vehicle stage), not by character integration.
            if self.vehicles.iter().any(|v| v.driver == Some(e.id)) {
                continue;
            }
            // Water: reduced sink gravity + drag while submerged
            // and not grounded; player jump input swims up.
            let in_water = self.waters.iter().any(|w| {
                e.position.x >= w.aabb.min.x
                    && e.position.x <= w.aabb.max.x
                    && e.position.z >= w.aabb.min.z
                    && e.position.z <= w.aabb.max.z
                    && e.position.y < w.aabb.max.y
                    && e.position.y >= w.aabb.min.y
            });
            if in_water && !e.grounded {
                e.velocity.y -= self.config.gravity * WATER_SINK_FACTOR * dt;
                e.velocity = e.velocity * WATER_DRAG;
                if e.velocity.y < -WATER_MAX_SINK_SPEED {
                    e.velocity.y = -WATER_MAX_SINK_SPEED;
                }
                if Some(e.id) == player_id && input.jump {
                    e.velocity.y = SWIM_UP_SPEED;
                }
            } else {
                e.velocity.y -= self.config.gravity * dt;
            }
            e.velocity = e.velocity * self.config.friction;
            let was_grounded = e.grounded;
            let tick_start_feet = e.position.y;
            let mut landed_emitted = false;
            let mut ground_normal: Option<Vec3> = None;
            e.grounded = false;
            // Substep so no substep moves more than radius/2: prevents
            // tunnelling through thin colliders at high velocity.
            let max_delta = e.velocity.x.abs().max(e.velocity.y.abs()).max(e.velocity.z.abs()) * dt;
            let substeps = if max_delta > 0.0 {
                ((max_delta / (e.radius * 0.5)).ceil() as usize).clamp(1, 16)
            } else {
                1
            };
            let sub_dt = dt / substeps as f32;
            for _ in 0..substeps {
                for axis in [0usize, 2, 1] {
                    let prev_feet = e.position.y;
                    let mut delta = axis_get(e.velocity, axis) * sub_dt;
                    if delta != 0.0 {
                        // Swept-AABB clamp: limit travel along this axis
                        // to the nearest Box face (entity AABB vs box,
                        // perpendicular-overlap gated). Prevents
                        // tunnelling when the substep cap is exceeded;
                        // step-up ledges are exempt (resolve phase
                        // lifts the entity onto them). Ramps excluded
                        // (point-sampled surface snap owns them).
                        let ea = e.aabb();
                        let mut blocked = false;
                        for col in &colliders {
                            let StaticCollider::Box(b) = col else { continue };
                            if axis != 1 && was_grounded {
                                let feet = e.position.y;
                                if b.max.y > feet && b.max.y - feet <= step_height {
                                    continue; // step-up ledge: resolve phase handles it
                                }
                            }
                            let others: [usize; 2] = match axis {
                                0 => [1, 2],
                                1 => [0, 2],
                                _ => [0, 1],
                            };
                            let perp_overlap = others
                                .iter()
                                .all(|&k| axis_get(ea.min, k) < axis_get(b.max, k) && axis_get(ea.max, k) > axis_get(b.min, k));
                            if !perp_overlap {
                                continue;
                            }
                            let gap = if delta > 0.0 {
                                axis_get(b.min, axis) - axis_get(ea.max, axis)
                            } else {
                                axis_get(ea.min, axis) - axis_get(b.max, axis)
                            };
                            if gap >= 0.0 && gap < delta.abs() {
                                delta = delta.signum() * gap;
                                blocked = true;
                            }
                        }
                        let prev_axis_pos = axis_get(e.position, axis);
                        let v = prev_axis_pos + delta;
                        axis_set(&mut e.position, axis, v);
                        // Terrain steep-face block (horizontal axes):
                        // if the point-sampled surface at the new
                        // (x,z) rises more than step_height above the
                        // feet within this substep, revert the move
                        // and zero the axis velocity instead of
                        // entering the slope. Gentle slopes never
                        // trigger (rise per substep <= slope*radius/2).
                        if axis != 1 {
                            if let Some(tf) = &terrain {
                                if let Some(surface) = tf.height_at(e.position.x, e.position.z) {
                                    if surface > e.position.y + step_height {
                                        axis_set(&mut e.position, axis, prev_axis_pos);
                                        axis_set(&mut e.velocity, axis, 0.0);
                                    }
                                }
                            }
                        }
                        if blocked {
                            let was_downward = axis == 1 && axis_get(e.velocity, axis) < 0.0;
                            axis_set(&mut e.velocity, axis, 0.0);
                            if was_downward {
                                e.grounded = true;
                                if !was_grounded && !landed_emitted {
                                    new_events.push(Event { tick, entity: e.id, kind: EventKind::Landed });
                                    landed_emitted = true;
                                }
                            }
                        }
                    }
                    for col in &colliders {
                        let vel_axis = axis_get(e.velocity, axis);
                        match col {
                            StaticCollider::Ramp { .. } => {
                                if axis != 1 || vel_axis > 0.0 {
                                    continue;
                                }
                                let Some(surface) = col.surface_height_at(e.position.x, e.position.z) else {
                                    continue;
                                };
                                let feet = e.position.y;
                                let snap_up_ok = surface - prev_feet <= step_height;
                                let snap_down_ok = was_grounded && feet >= surface && feet - surface <= step_height;
                                if (feet < surface && snap_up_ok) || snap_down_ok {
                                    let was_falling = vel_axis < 0.0;
                                    e.position.y = surface;
                                    e.velocity.y = 0.0;
                                    e.grounded = true;
                                    ground_normal = col.surface_normal_at(e.position.x, e.position.z);
                                    if was_falling && !was_grounded && !landed_emitted {
                                        new_events.push(Event { tick, entity: e.id, kind: EventKind::Landed });
                                        landed_emitted = true;
                                    }
                                }
                            }
                            StaticCollider::Box(b) => {
                                let ea = e.aabb();
                                let overlap = ea.min.x < b.max.x && ea.max.x > b.min.x
                                    && ea.min.y < b.max.y && ea.max.y > b.min.y
                                    && ea.min.z < b.max.z && ea.max.z > b.min.z;
                                if !overlap {
                                    continue;
                                }
                                if axis == 1 {
                                    if vel_axis < 0.0 {
                                        e.position.y = b.max.y;
                                        e.velocity.y = 0.0;
                                        e.grounded = true;
                                        if !was_grounded && !landed_emitted {
                                            new_events.push(Event { tick, entity: e.id, kind: EventKind::Landed });
                                            landed_emitted = true;
                                        }
                                    } else if vel_axis > 0.0 {
                                        e.position.y = b.min.y - e.height;
                                        e.velocity.y = 0.0;
                                    }
                                } else {
                                    // Step-up: grounded entity facing a
                                    // ledge no higher than step_height
                                    // steps onto it instead of blocking.
                                    let feet = e.position.y;
                                    let top = b.max.y;
                                    if was_grounded && vel_axis != 0.0 && top > feet && top - feet <= step_height {
                                        let stepped = Aabb::new(
                                            Vec3::new(e.position.x - e.radius, top, e.position.z - e.radius),
                                            Vec3::new(e.position.x + e.radius, top + e.height, e.position.z + e.radius),
                                        );
                                        let blocked = colliders.iter().any(|c| {
                                            let cb = c.aabb();
                                            matches!(c, StaticCollider::Box(_))
                                                && stepped.min.x < cb.max.x && stepped.max.x > cb.min.x
                                                && stepped.min.y < cb.max.y && stepped.max.y > cb.min.y
                                                && stepped.min.z < cb.max.z && stepped.max.z > cb.min.z
                                        });
                                        if !blocked {
                                            e.position.y = top;
                                            e.grounded = true;
                                            continue;
                                        }
                                    }
                                    if vel_axis > 0.0 {
                                        let target = axis_get(b.min, axis) - e.radius;
                                        axis_set(&mut e.position, axis, target);
                                        axis_set(&mut e.velocity, axis, 0.0);
                                    } else if vel_axis < 0.0 {
                                        let target = axis_get(b.max, axis) + e.radius;
                                        axis_set(&mut e.position, axis, target);
                                        axis_set(&mut e.velocity, axis, 0.0);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Heightfield surface resolution (point-sampled at the
            // entity centre): snap up when falling onto the surface
            // or walking uphill within step_height, snap down when
            // walking downhill within step_height. Steep faces are
            // not side-blocked yet (provisional, see KNOWN_ISSUES.md).
            if let Some(tf) = &terrain {
                if let Some(surface) = tf.height_at(e.position.x, e.position.z) {
                    let feet = e.position.y;
                    let vy_before = e.velocity.y;
                    let snap_up = feet < surface && tick_start_feet >= surface - step_height;
                    let snap_down = was_grounded && vy_before <= 0.0
                        && feet >= surface && feet - surface <= step_height;
                    if snap_up || snap_down {
                        e.position.y = surface;
                        if vy_before < 0.0 {
                            e.velocity.y = 0.0;
                        }
                        e.grounded = true;
                        ground_normal = tf.normal_at(e.position.x, e.position.z);
                        if vy_before < 0.0 && !was_grounded && !landed_emitted {
                            new_events.push(Event { tick, entity: e.id, kind: EventKind::Landed });
                            landed_emitted = true;
                        }
                    }
                }
            }
            // Slope physics: when grounded on a ramp/terrain slope
            // (normal.y >= 0.5), remove velocity into the surface and
            // apply gravity's tangential component so entities slide
            // downhill and uphill progress is resisted. Static-friction
            // stick (provisional μ_s = 0.4): tangential gravity is
            // skipped when |a_t| <= μ_s·g·n.y and tangential speed is
            // < 0.25 m/s, so shallow slopes hold resting entities.
            if e.grounded && !in_water {
                if let Some(n) = ground_normal {
                    if n.y >= 0.5 {
                        let vn = e.velocity.dot(n);
                        if vn < 0.0 {
                            e.velocity -= n * vn;
                        }
                        let gvec = Vec3::new(0.0, -self.config.gravity, 0.0);
                        let a_t = gvec - n * gvec.dot(n);
                        let v_tangent_speed = (e.velocity - n * e.velocity.dot(n)).length();
                        let sticks = a_t.length() <= SLOPE_STATIC_FRICTION * self.config.gravity * n.y
                            && v_tangent_speed < SLOPE_STICK_SPEED;
                        if !sticks {
                            e.velocity += a_t * dt;
                        }
                    }
                }
            }
            if e.position.y <= ground_y {
                if !was_grounded && !landed_emitted && e.velocity.y < 0.0 {
                    new_events.push(Event { tick, entity: e.id, kind: EventKind::Landed });
                }
                e.position.y = ground_y;
                if e.velocity.y < 0.0 {
                    e.velocity.y = 0.0;
                }
                e.grounded = true;
            }
        }

        // Rigid-body physics (bodies do not collide with character
        // entities yet; statics/terrain/ground/each other only).
        {
            let pcfg = PhysicsConfig {
                gravity: self.config.gravity,
                ground_y: self.config.ground_y,
                substeps: 4,
                angular_damping: 1.0,
            };
            let mut bodies = std::mem::take(&mut self.bodies);
            backend.step_world(&mut bodies, &self.colliders, self.terrain.as_deref(), &pcfg, dt, tick, &mut new_events);
            // Projectile lifetimes: decrement TTL, expire at zero.
            let mut expired: Vec<u64> = Vec::new();
            for b in bodies.iter_mut() {
                if b.ttl_ticks > 0 {
                    b.ttl_ticks -= 1;
                    if b.ttl_ticks == 0 {
                        expired.push(b.id);
                    }
                }
            }
            if !expired.is_empty() {
                bodies.retain(|b| !expired.contains(&b.id));
                for id in expired {
                    new_events.push(Event { tick, entity: id, kind: EventKind::ProjectileExpired });
                }
            }
            self.bodies = bodies;
        }

        // Distance joints (positional + radial velocity projection),
        // then ball-sockets, springs, and hinges in creation order.
        self.solve_joints(dt, tick, &mut new_events);
        self.solve_ball_sockets(tick, &mut new_events);
        self.solve_springs(dt, tick, &mut new_events);
        self.solve_hinges(tick, &mut new_events);

        // Projectile entity impacts: damaging bodies that overlap a
        // non-owner alive entity AABB (expanded by body radius) deal
        // their damage once and are removed.
        {
            // (body id, target entity, damage, impact position, owner)
            let mut impacts: Vec<(u64, u64, f32, Vec3, Option<u64>)> = Vec::new();
            let mut static_impacts: Vec<(u64, usize, f32)> = Vec::new();
            for b in &self.bodies {
                if !(b.damage_on_impact > 0.0) {
                    continue;
                }
                let mut hit_entity = false;
                for e in &self.entities {
                    if !e.alive || Some(e.id) == b.owner {
                        continue;
                    }
                    let aabb = e.aabb();
                    let closest = Vec3::new(
                        b.position.x.clamp(aabb.min.x, aabb.max.x),
                        b.position.y.clamp(aabb.min.y, aabb.max.y),
                        b.position.z.clamp(aabb.min.z, aabb.max.z),
                    );
                    // +0.05 contact tolerance: the physics backend's
                    // positional correction can leave bodies a hair
                    // beyond exact contact distance.
                    if (b.position - closest).length() <= b.radius + 0.05 {
                        impacts.push((b.id, e.id, b.damage_on_impact, b.position, b.owner));
                        hit_entity = true;
                        break;
                    }
                }
                if hit_entity {
                    continue;
                }
                // Destructible static colliders only.
                for (idx, col) in self.colliders.iter().enumerate() {
                    if !self.collider_health[idx].is_finite() {
                        continue;
                    }
                    let aabb = col.aabb();
                    let closest = Vec3::new(
                        b.position.x.clamp(aabb.min.x, aabb.max.x),
                        b.position.y.clamp(aabb.min.y, aabb.max.y),
                        b.position.z.clamp(aabb.min.z, aabb.max.z),
                    );
                    if (b.position - closest).length() <= b.radius + 0.05 {
                        static_impacts.push((b.id, idx, b.damage_on_impact));
                        break;
                    }
                }
            }
            // Descending collider index for a deterministic processing
            // order. Destruction chains can remove colliders other than
            // the impact target (and several at once), so descending
            // order alone no longer keeps pending indices valid: track
            // a mapping from each pre-impact collider index to its
            // current index, refreshed from the `ColliderDestroyed`
            // events each `damage_collider` call emits (those indices
            // are in the call's pre-removal array). A pending impact
            // whose collider a chain already destroyed is skipped —
            // its body has been consumed (removed above), so it deals
            // no further damage.
            static_impacts.sort_by(|a, b| b.1.cmp(&a.1));
            if !static_impacts.is_empty() {
                let hit_bodies: Vec<u64> = static_impacts.iter().map(|(bid, _, _)| *bid).collect();
                self.bodies.retain(|b| !hit_bodies.contains(&b.id));
                let mut current_index: Vec<Option<usize>> =
                    (0..self.colliders.len()).map(Some).collect();
                for (_, orig_idx, damage) in &static_impacts {
                    let Some(cur_idx) = current_index[*orig_idx] else {
                        continue;
                    };
                    let events_before = self.events.len();
                    let _ = self.damage_collider(cur_idx, *damage);
                    let destroyed_now: Vec<usize> = self.events[events_before..]
                        .iter()
                        .filter_map(|e| match e.kind {
                            EventKind::ColliderDestroyed { collider_index } => {
                                Some(collider_index as usize)
                            }
                            _ => None,
                        })
                        .collect();
                    if !destroyed_now.is_empty() {
                        for slot in current_index.iter_mut() {
                            if let Some(c) = *slot {
                                if destroyed_now.contains(&c) {
                                    *slot = None;
                                }
                            }
                        }
                        // Compact survivors in original order.
                        let mut next = 0usize;
                        for slot in current_index.iter_mut() {
                            if slot.is_some() {
                                *slot = Some(next);
                                next += 1;
                            }
                        }
                    }
                }
            }
            if !impacts.is_empty() {
                let hit_bodies: Vec<u64> = impacts.iter().map(|(bid, _, _, _, _)| *bid).collect();
                self.bodies.retain(|b| !hit_bodies.contains(&b.id));
                for (bid, target, damage, pos, owner) in impacts {
                    if let Some(e) = self.entities.iter_mut().find(|e| e.id == target) {
                        if e.alive {
                            e.health = (e.health - damage).max(0.0);
                            new_events.push(Event {
                                tick,
                                entity: bid,
                                kind: EventKind::ProjectileHit { target },
                            });
                            new_events.push(Event {
                                tick,
                                entity: target,
                                kind: EventKind::Damaged { amount: damage, health_after: e.health },
                            });
                        }
                    }
                    // Explosive splash (grenade-class impacts): every
                    // other alive entity within EXPLOSION_RADIUS takes
                    // linearly-falling damage. The direct target already
                    // took the full impact and the owner is excluded
                    // (same convention as direct impacts); entity order
                    // keeps it deterministic.
                    if damage >= EXPLOSION_MIN_DAMAGE {
                        for e in self.entities.iter_mut() {
                            if !e.alive || e.id == target || Some(e.id) == owner {
                                continue;
                            }
                            let c = Vec3::new(e.position.x, e.position.y + e.height * 0.5, e.position.z);
                            let d = (c - pos).length();
                            if d < EXPLOSION_RADIUS {
                                let amount = damage * (1.0 - d / EXPLOSION_RADIUS);
                                e.health = (e.health - amount).max(0.0);
                                new_events.push(Event {
                                    tick,
                                    entity: e.id,
                                    kind: EventKind::Damaged { amount, health_after: e.health },
                                });
                            }
                        }
                    }
                }
            }
        }

        // Body ↔ character contacts: remaining spheres bounce off alive
        // entity feet-AABBs. Characters are kinematic (the entity is not
        // moved) and a body's owner is excluded. Damaging projectiles
        // were already consumed above.
        for b in self.bodies.iter_mut() {
            for e in &self.entities {
                if !e.alive || Some(e.id) == b.owner {
                    continue;
                }
                if let Some(penetration) = crate::physics::resolve_sphere_aabb(b, &e.aabb()) {
                    new_events.push(Event {
                        tick,
                        entity: b.id,
                        kind: EventKind::Contact { other: Some(e.id), penetration },
                    });
                    break;
                }
            }
        }

        // Vegetation trampling: entities/vehicles overlapping a
        // plant damage it per second; destroyed plants are removed.
        if !self.vegetation.is_empty() {
            let mut amounts = vec![0.0f32; self.vegetation.len()];
            for (vi, veg) in self.vegetation.iter().enumerate() {
                for e in &self.entities {
                    if !e.alive {
                        continue;
                    }
                    let dx = e.position.x - veg.position.x;
                    let dz = e.position.z - veg.position.z;
                    let vertical = e.position.y <= veg.position.y + veg.radius
                        && e.position.y + e.height >= veg.position.y;
                    if vertical && (dx * dx + dz * dz).sqrt() < veg.radius + e.radius {
                        amounts[vi] += ENTITY_TRAMPLE_PER_SEC * dt;
                    }
                }
                for v in &self.vehicles {
                    let dx = v.position.x - veg.position.x;
                    let dz = v.position.z - veg.position.z;
                    let vertical = v.position.y <= veg.position.y + veg.radius
                        && v.position.y + VEHICLE_HEIGHT >= veg.position.y;
                    if vertical && (dx * dx + dz * dz).sqrt() < veg.radius + v.config.radius {
                        amounts[vi] += VEHICLE_TRAMPLE_PER_SEC * dt;
                    }
                }
            }
            let mut destroyed: Vec<u64> = Vec::new();
            for (vi, amt) in amounts.iter().enumerate() {
                if *amt > 0.0 {
                    self.vegetation[vi].health =
                        (self.vegetation[vi].health - amt).max(0.0);
                    if self.vegetation[vi].health <= 0.0 {
                        destroyed.push(self.vegetation[vi].id);
                    }
                }
            }
            if !destroyed.is_empty() {
                self.vegetation.retain(|v| !destroyed.contains(&v.id));
                for id in destroyed {
                    new_events.push(Event {
                        tick,
                        entity: id,
                        kind: EventKind::VegetationDestroyed { id },
                    });
                }
            }
        }

        // Pickups: the player entity collects overlapping untaken
        // pickups (centre-to-centre within summed radii).
        {
            let player_info = self.entities.first().and_then(|e| {
                e.alive.then_some((
                    e.id,
                    e.position + Vec3::new(0.0, e.height * 0.5, 0.0),
                    e.radius,
                ))
            });
            if let Some((pid, center, pradius)) = player_info {
                let mut collected: Vec<(PickupKind, f32)> = Vec::new();
                for p in &mut self.pickups {
                    if !p.taken && (p.position - center).length() < p.radius + pradius {
                        p.taken = true;
                        collected.push((p.kind, p.amount));
                    }
                }
                if !collected.is_empty() {
                    // Entity borrow is separate from pickups borrow by
                    // now: collect first, then apply.
                    let mut pending_events: Vec<Event> = Vec::new();
                    if let Some(e) = self.entities.iter_mut().find(|e| e.id == pid) {
                        for (kind, amount) in &collected {
                            if *kind == PickupKind::Health {
                                e.health = (e.health + amount).min(e.max_health);
                                pending_events.push(Event {
                                    tick,
                                    entity: pid,
                                    kind: EventKind::PickedUp {
                                        amount: *amount,
                                        health_after: e.health,
                                    },
                                });
                            }
                        }
                    }
                    new_events.extend(pending_events);
                }
            }
        }

        for e in &mut self.entities {
            if e.alive && e.health <= 0.0 {
                e.alive = false;
                e.velocity = Vec3::ZERO;
                new_events.push(Event { tick, entity: e.id, kind: EventKind::Died });
            }
        }

        self.events.extend(new_events);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg() -> EngineConfig {
        EngineConfig { tick_rate_hz: 10, gravity: 10.0, friction: 1.0, ..Default::default() }
    }

    #[test]
    fn fixed_clock_partitions_exactly() {
        // 60 Hz clock: any partitioning of 1_000_000 micros into whole
        // microsecond frames must yield exactly 60 ticks.
        let mut a = FixedClock::new(60);
        let mut total = 0u64;
        for _ in 0..60 {
            total += a.advance(16_666);
        }
        total += a.advance(40); // 60*16666 + 40 = 1_000_000
        assert_eq!(total, 60);

        let mut b = FixedClock::new(60);
        assert_eq!(b.advance(1_000_000), 60);
        assert_eq!(b.advance(0), 0);

        let mut c = FixedClock::new(60);
        assert_eq!(c.advance(16_666), 0);
        assert_eq!(c.advance(1), 1); // crosses exactly 1/60s at 100_000 = 1_000_000... 16667*60=1_000_020
    }

    #[test]
    fn fixed_clock_boundary() {
        let mut clock = FixedClock::new(10);
        assert_eq!(clock.advance(99_999), 0);
        assert_eq!(clock.advance(1), 1);
        assert_eq!(clock.advance(100_000), 1);
    }

    #[test]
    fn spawn_despawn_and_limits() {
        let mut sim = Simulation::new(EngineConfig { max_entities: 2, ..cfg() });
        let a = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let b = sim.spawn(Vec3::new(1.0, 0.0, 0.0), 50.0).unwrap();
        assert_eq!((a, b), (1, 2));
        assert_eq!(sim.spawn(Vec3::ZERO, 1.0), Err(SimError::EntityLimitReached));
        sim.despawn(a).unwrap();
        assert_eq!(sim.despawn(a), Err(SimError::UnknownEntity(a)));
        assert_eq!(sim.entities().len(), 1);
        assert_eq!(sim.spawn(Vec3::new(f32::NAN, 0.0, 0.0), 1.0), Err(SimError::NonFiniteInput));
    }

    #[test]
    fn controller_matches_python_oracle() {
        // Independent differential: trajectories generated by
        // tools/controller_oracle.py (float64 first-principles
        // reimplementation of the documented integrator spec).
        // Regenerate with `python3 tools/controller_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/controller_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("controller fixture {}: {e}", path.display()));
        struct Scen {
            boxes: Vec<crate::math::Aabb>,
            terrain: Option<Heightfield>,
            start: Vec3,
            runs: Vec<(usize, usize, Vec3, bool)>,
            states: Vec<(usize, Vec3, Vec3, bool)>,
        }
        let mut scenarios: Vec<(String, Scen)> = Vec::new();
        let mut cur: Option<Scen> = None;
        let mut cur_name = String::new();
        let mut terrain_dims: Option<(u32, u32, f32, f32, f32)> = None;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "heights" => {
                    let hs: Vec<f32> = t[1..].iter().map(|v| v.parse().unwrap()).collect();
                    if let Some((w, d, ox, oz, cell)) = terrain_dims {
                        cur.as_mut().unwrap().terrain =
                            Some(Heightfield::new(ox, oz, cell, w, d, hs).unwrap());
                    }
                }
                "config" => {}
                "scenario" => {
                    if let Some(s) = cur.take() {
                        scenarios.push((cur_name.clone(), s));
                    }
                    cur_name = t[1].to_string();
                    cur = Some(Scen { boxes: Vec::new(), terrain: None, start: Vec3::ZERO, runs: Vec::new(), states: Vec::new() });
                    terrain_dims = None;
                }
                "terrain" => {
                    terrain_dims = Some((
                        t[1].parse().unwrap(),
                        t[2].parse().unwrap(),
                        t[3].parse().unwrap(),
                        t[4].parse().unwrap(),
                        t[5].parse().unwrap(),
                    ));
                }
                "box" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    cur.as_mut().unwrap().boxes.push(crate::math::Aabb::new(
                        Vec3::new(v[0], v[1], v[2]),
                        Vec3::new(v[3], v[4], v[5]),
                    ));
                }
                "start" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    cur.as_mut().unwrap().start = Vec3::new(v[0], v[1], v[2]);
                }
                "in" => {
                    let frm: usize = t[1].parse().unwrap();
                    let to: usize = t[2].parse().unwrap();
                    let acc = Vec3::new(t[3].parse().unwrap(), t[4].parse().unwrap(), t[5].parse().unwrap());
                    cur.as_mut().unwrap().runs.push((frm, to, acc, t[6] == "1"));
                }
                "state" => {
                    let tick: usize = t[1].parse().unwrap();
                    let p = Vec3::new(t[2].parse().unwrap(), t[3].parse().unwrap(), t[4].parse().unwrap());
                    let v = Vec3::new(t[5].parse().unwrap(), t[6].parse().unwrap(), t[7].parse().unwrap());
                    cur.as_mut().unwrap().states.push((tick, p, v, t[8] == "1"));
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        if let Some(s) = cur.take() {
            scenarios.push((cur_name.clone(), s));
        }
        assert_eq!(scenarios.len(), 4);
        for (name, scen) in &scenarios {
            let mut sim = Simulation::new(EngineConfig::default());
            for b in &scen.boxes {
                sim.add_collider(*b).unwrap();
            }
            if let Some(tf) = &scen.terrain {
                sim.set_terrain(tf.clone());
            }
            let id = sim.spawn(scen.start, 100.0).unwrap();
            let mut inputs: Vec<(Vec3, bool)> = vec![(Vec3::ZERO, false); scen.states.len()];
            for (frm, to, acc, jmp) in &scen.runs {
                for slot in inputs.iter_mut().skip(*frm).take(to - frm) {
                    *slot = (*acc, *jmp);
                }
            }
            for (i, (tick, op, ov, og)) in scen.states.iter().enumerate() {
                let (acc, jmp) = inputs[i];
                sim.step(&InputFrame { accel: acc, jump: jmp, ..Default::default() }).unwrap();
                let e = sim.entity(id).unwrap();
                assert_eq!(e.grounded, *og, "{name} tick {tick} grounded");
                assert!(
                    (e.position - *op).length() <= 3e-3,
                    "{name} tick {tick} pos {:?} vs oracle {:?}",
                    e.position,
                    op
                );
                assert!(
                    (e.velocity - *ov).length() <= 3e-3,
                    "{name} tick {tick} vel {:?} vs oracle {:?}",
                    e.velocity,
                    ov
                );
            }
        }
    }

    #[test]
    fn gravity_and_ground_clamp() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::new(0.0, 5.0, 0.0), 100.0).unwrap();
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        // dt=0.1, gravity 10: y after 10 ticks (friction 1) =
        // 5 - sum_{k=1..10} k*1.0*0.1 = 5 - 5.5 -> clamped at 0.
        assert_eq!(e.position.y, 0.0);
        assert!(e.grounded);
        assert!(sim.events.iter().any(|ev| ev.kind == EventKind::Landed && ev.entity == id));
    }

    #[test]
    fn lands_on_collider_top() {
        let mut sim = Simulation::new(cfg());
        sim.add_collider(Aabb::new(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 1.0, 5.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 3.0, 0.0), 100.0).unwrap();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert_eq!(e.position.y, 1.0);
        assert!(e.grounded);
    }

    #[test]
    fn horizontal_wall_blocks_movement() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        // Wall spanning x in [2, 3], tall enough to block.
        sim.add_collider(Aabb::new(Vec3::new(2.0, 0.0, -5.0), Vec3::new(3.0, 3.0, 5.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        for _ in 0..60 {
            sim.step(&InputFrame { accel: Vec3::new(100.0, 0.0, 0.0), ..Default::default() }).unwrap();
        }
        let e = sim.entity(id).unwrap();
        // Blocked at wall.min.x - radius = 2 - 0.4.
        assert!((e.position.x - 1.6).abs() < 1e-6, "x={}", e.position.x);
        assert_eq!(e.velocity.x, 0.0);
    }

    #[test]
    fn invalid_collider_rejected() {
        let mut sim = Simulation::new(cfg());
        assert_eq!(
            sim.add_collider(Aabb::new(Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0))),
            Err(SimError::InvalidCollider)
        );
        assert!(sim.colliders().is_empty());
    }

    #[test]
    fn substepping_prevents_tunnelling_through_thin_wall() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        // Thin wall x in [2.0, 2.1]; entity starts at x=0 moving +30 m/s
        // (3 m per tick at dt=0.1) would jump clean over it without
        // substepping (substep delta = radius/2 = 0.2 m).
        sim.add_collider(Aabb::new(Vec3::new(2.0, -1.0, -2.0), Vec3::new(2.1, 3.0, 2.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.x = 30.0;
        sim.step(&InputFrame::default()).unwrap();
        let e = sim.entity(id).unwrap();
        assert!(e.position.x < 2.0, "tunnelled through wall: x={}", e.position.x);
        assert!((e.position.x - 1.6).abs() < 1e-6); // wall.min.x - radius
    }

    #[test]
    fn swept_axis_prevents_beyond_cap_tunnelling() {
        // Horizontal: 1000 m/s at dt=0.1 travels 100 m/tick; even at
        // the 16-substep cap each substep jumps 6.25 m — far over the
        // 0.1 m wall. The swept clamp must stop at wall.min.x - radius.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.add_collider(Aabb::new(Vec3::new(2.0, -1.0, -2.0), Vec3::new(2.1, 3.0, 2.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.x = 1000.0;
        sim.step(&InputFrame::default()).unwrap();
        let e = sim.entity(id).unwrap();
        assert!((e.position.x - 1.6).abs() < 1e-6, "swept stop expected, x={}", e.position.x);
        assert_eq!(e.velocity.x, 0.0);
        // Vertical: fall at 1000 m/s onto a 0.1 m thick floor slab.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.add_collider(Aabb::new(Vec3::new(-5.0, 1.9, -5.0), Vec3::new(5.0, 2.0, 5.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.y = -1000.0;
        sim.step(&InputFrame::default()).unwrap();
        let e = sim.entity(id).unwrap();
        assert!((e.position.y - 2.0).abs() < 1e-6, "swept landing expected, y={}", e.position.y);
        assert_eq!(e.velocity.y, 0.0);
        assert!(e.grounded);
    }

    #[test]
    fn step_up_onto_low_ledge() {
        let mut sim = Simulation::new(cfg()); // step_height default 0.55
        sim.add_collider(Aabb::new(Vec3::new(2.0, 0.0, -2.0), Vec3::new(4.0, 0.5, 2.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        sim.step(&InputFrame::default()).unwrap(); // settle grounded
        for _ in 0..40 {
            sim.step(&InputFrame { accel: Vec3::new(100.0, 0.0, 0.0), ..Default::default() }).unwrap();
            if sim.entity(id).unwrap().position.x > 3.0 {
                break; // standing on top of the ledge box (x in [2, 4])
            }
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x > 2.5, "did not step up onto ledge: x={}", e.position.x);
        assert_eq!(e.position.y, 0.5);
        assert!(e.grounded);
    }

    #[test]
    fn step_up_refused_above_step_height() {
        let mut sim = Simulation::new(cfg());
        sim.add_collider(Aabb::new(Vec3::new(2.0, 0.0, -2.0), Vec3::new(4.0, 1.0, 2.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        for _ in 0..40 {
            sim.step(&InputFrame { accel: Vec3::new(100.0, 0.0, 0.0), ..Default::default() }).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!((e.position.x - 1.6).abs() < 1e-6, "should be blocked at wall: x={}", e.position.x);
        assert_eq!(e.position.y, 0.0);
    }

    #[test]
    fn ramp_surface_height_and_walk_uphill() {
        let ramp = StaticCollider::Ramp {
            aabb: Aabb::new(Vec3::new(0.0, 0.0, -1.0), Vec3::new(4.0, 2.0, 1.0)),
            rise_axis: 0,
            rising_positive: true,
        };
        assert_eq!(ramp.surface_height_at(0.0, 0.0), Some(0.0));
        assert_eq!(ramp.surface_height_at(2.0, 0.0), Some(1.0));
        assert_eq!(ramp.surface_height_at(4.0, 0.0), Some(2.0));
        assert_eq!(ramp.surface_height_at(5.0, 0.0), None);

        let mut sim = Simulation::new(cfg());
        sim.add_ramp(ramp.aabb(), 0, true).unwrap();
        let id = sim.spawn(Vec3::new(0.2, 0.0, 0.0), 100.0).unwrap();
        // Uphill launch velocity 5 m/s: slope tangential gravity
        // (≈4.5 m/s² on this 2-over-4 ramp) decelerates the climb;
        // still reaches x≈3, y≈1.5 within 1 s and stays grounded.
        sim.entities[0].velocity.x = 5.0;
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x > 1.8, "x={}", e.position.x);
        assert!(e.position.y > 0.8, "did not climb ramp: y={}", e.position.y);
        assert!(e.grounded);
        // Surface normal: slope 0.5 -> n = (-0.5, 1, 0)/|..|.
        let n = ramp.surface_normal_at(2.0, 0.0).unwrap();
        assert!((n.x + 0.44721).abs() < 1e-4 && (n.y - 0.89443).abs() < 1e-4 && n.z == 0.0, "{n:?}");
        assert!(ramp.surface_normal_at(5.0, 0.0).is_none());
    }

    #[test]
    fn ramp_walk_downhill_stays_grounded() {
        let mut sim = Simulation::new(cfg());
        sim.add_ramp(Aabb::new(Vec3::new(0.0, 0.0, -1.0), Vec3::new(4.0, 2.0, 1.0)), 0, true).unwrap();
        let id = sim.spawn(Vec3::new(3.5, 1.75, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.x = -2.0;
        sim.entities[0].grounded = true;
        // 6 ticks: downhill velocity grows under slope gravity but
        // the entity is still on the ramp (x≈1.6, y≈0.8).
        for _ in 0..6 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x < 2.0, "x={}", e.position.x);
        // Descended along the ramp rather than falling to y=0 instantly
        // or staying at the top.
        assert!(e.position.y > 0.3 && e.position.y < 1.4, "y={}", e.position.y);
        assert!(e.grounded);
    }

    #[test]
    fn ramp_slides_downhill_without_input() {
        // Grounded at rest mid-ramp, no input: tangential gravity
        // must accelerate the entity downhill along the slope.
        let mut sim = Simulation::new(cfg());
        sim.add_ramp(Aabb::new(Vec3::new(0.0, 0.0, -1.0), Vec3::new(4.0, 2.0, 1.0)), 0, true).unwrap();
        let id = sim.spawn(Vec3::new(3.0, 1.5, 0.0), 100.0).unwrap();
        sim.entities[0].grounded = true;
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x < 2.0, "slid downhill expected, x={}", e.position.x);
        assert!(e.velocity.x < -1.0, "downhill velocity expected, vx={}", e.velocity.x);
        assert!(e.grounded, "still on ramp");
        assert!(e.position.y > 0.05 && e.position.y < 1.2, "y={}", e.position.y);
    }

    #[test]
    fn ramp_climb_is_resisted_vs_flat() {
        // Same uphill launch on flat box-top vs ramp: the ramp run
        // ends measurably behind (tangential gravity deceleration).
        let run = |on_ramp: bool| -> f32 {
            let mut sim = Simulation::new(cfg());
            if on_ramp {
                sim.add_ramp(Aabb::new(Vec3::new(-10.0, 0.0, -1.0), Vec3::new(10.0, 10.0, 1.0)), 0, true).unwrap();
                // spawn on the surface at x=0.2 (y=5.1 for this tall ramp: t=0.51*10)
                let _id = sim.spawn(Vec3::new(0.2, 0.0, 0.0), 100.0).unwrap();
                sim.entities[0].position.y = 5.1;
            } else {
                sim.add_collider(Aabb::new(Vec3::new(-10.0, -1.0, -1.0), Vec3::new(10.0, 0.0, 1.0))).unwrap();
                let id = sim.spawn(Vec3::new(0.2, 0.0, 0.0), 100.0).unwrap();
                let _ = id;
            }
            sim.entities[0].velocity.x = 5.0;
            sim.entities[0].grounded = true;
            for _ in 0..10 {
                sim.step(&InputFrame::default()).unwrap();
            }
            sim.entities[0].position.x
        };
        let flat_x = run(false);
        let ramp_x = run(true);
        assert!(flat_x > 4.0, "flat_x={flat_x}");
        assert!(ramp_x < flat_x - 1.0, "ramp_x={ramp_x} flat_x={flat_x}");
    }

    #[test]
    fn shallow_ramp_holds_resting_entity() {
        // Slope 0.4/4 = 0.1 (θ≈5.7°): |a_t| = 10·sinθ ≈ 1.0 <=
        // μ_s·g·n.y ≈ 0.4·10·0.995 ≈ 3.98 → stick: no slide.
        // (Steeper 26.6° ramp in ramp_slides_downhill_without_input
        // still slides: |a_t| 4.47 > 0.4·10·0.894 ≈ 3.58.)
        let mut sim = Simulation::new(cfg());
        sim.add_ramp(Aabb::new(Vec3::new(0.0, 0.0, -1.0), Vec3::new(4.0, 0.4, 1.0)), 0, true).unwrap();
        let id = sim.spawn(Vec3::new(2.0, 0.2, 0.0), 100.0).unwrap();
        sim.entities[0].grounded = true;
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!((e.position.x - 2.0).abs() < 0.05, "stuck expected, x={}", e.position.x);
        assert!(e.grounded);
        // Same shallow slope with a push above stick speed slides:
        // tangential gravity then applies (decelerates uphill walks).
        let mut sim2 = Simulation::new(cfg());
        sim2.add_ramp(Aabb::new(Vec3::new(0.0, 0.0, -1.0), Vec3::new(4.0, 0.4, 1.0)), 0, true).unwrap();
        let id2 = sim2.spawn(Vec3::new(2.0, 0.2, 0.0), 100.0).unwrap();
        sim2.entities[0].velocity.x = -3.0; // downhill, above stick speed
        sim2.entities[0].grounded = true;
        for _ in 0..10 {
            sim2.step(&InputFrame::default()).unwrap();
        }
        let e2 = sim2.entity(id2).unwrap();
        assert!(e2.position.x < 0.5, "moving entity should keep descending, x={}", e2.position.x);
    }

    #[test]
    fn invalid_ramp_rejected() {
        let mut sim = Simulation::new(cfg());
        assert_eq!(
            sim.add_ramp(Aabb::new(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)), 1, true),
            Err(SimError::InvalidCollider)
        );
        assert_eq!(
            sim.add_ramp(Aabb::new(Vec3::ZERO, Vec3::new(0.0, 1.0, 1.0)), 0, true),
            Err(SimError::InvalidCollider)
        );
    }

    #[test]
    fn falls_onto_flat_terrain() {
        let mut sim = Simulation::new(cfg());
        sim.set_terrain(Heightfield::new(-4.0, -4.0, 2.0, 5, 5, vec![2.0; 25]).unwrap());
        let id = sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        for _ in 0..30 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert_eq!(e.position.y, 2.0);
        assert!(e.grounded);
    }

    #[test]
    fn walks_uphill_on_terrain() {
        let mut sim = Simulation::new(cfg());
        // Slope rising along +X: heights 0,0.5,1,1.5,2 over x=0..4
        // (26.6° slope; tangential gravity ≈4.5 m/s² resists climb).
        sim.set_terrain(
            Heightfield::new(0.0, -1.0, 1.0, 5, 2, vec![0.0, 0.5, 1.0, 1.5, 2.0, 0.0, 0.5, 1.0, 1.5, 2.0]).unwrap(),
        );
        let id = sim.spawn(Vec3::new(0.2, 0.1, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.x = 8.0;
        sim.entities[0].grounded = true;
        for _ in 0..6 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x > 1.8, "x={}", e.position.x);
        assert!(e.position.y > 1.2, "did not climb terrain: y={}", e.position.y);
        assert!(e.grounded);
    }

    #[test]
    fn walks_downhill_on_terrain_stays_grounded() {
        let mut sim = Simulation::new(cfg());
        sim.set_terrain(
            Heightfield::new(0.0, -1.0, 1.0, 5, 2, vec![0.0, 1.0, 2.0, 3.0, 4.0, 0.0, 1.0, 2.0, 3.0, 4.0]).unwrap(),
        );
        let id = sim.spawn(Vec3::new(3.8, 3.8, 0.0), 100.0).unwrap();
        sim.entities[0].velocity.x = -2.0;
        sim.entities[0].grounded = true;
        // 4 ticks at 10 Hz: slope gravity accelerates the descent
        // (x≈2.4, y≈2.4) while snap-down keeps it grounded.
        for _ in 0..4 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x < 2.9, "x={}", e.position.x);
        assert!(e.position.y > 1.5 && e.position.y < 2.8, "y={}", e.position.y);
        assert!(e.grounded);
    }

    #[test]
    fn steep_terrain_face_blocks_horizontal_walk() {
        // Cliff: heights jump 0 -> 5 between x=2 and x=3 (bilinear
        // ramp over 1 m). Walking right at feet=0 must be blocked
        // where the surface rises more than step_height (0.55)
        // above the feet within a substep — no entering the slope.
        let mut sim = Simulation::new(cfg());
        sim.set_terrain(
            Heightfield::new(0.0, -1.0, 1.0, 5, 2, vec![0.0, 0.0, 0.0, 5.0, 5.0, 0.0, 0.0, 0.0, 5.0, 5.0]).unwrap(),
        );
        let id = sim.spawn(Vec3::new(0.2, 0.0, 0.0), 100.0).unwrap();
        sim.entities[0].grounded = true;
        for _ in 0..20 {
            sim.step(&InputFrame { accel: Vec3::new(100.0, 0.0, 0.0), ..Default::default() }).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert!(e.position.x < 2.5, "blocked at cliff base expected, x={}", e.position.x);
        assert!(e.position.x > 1.5, "should have walked to the cliff, x={}", e.position.x);
        assert!(e.position.y.abs() < 0.01, "y={}", e.position.y);
        assert!(e.grounded);
    }

    #[test]
    fn outside_terrain_falls_to_ground_plane() {
        let mut sim = Simulation::new(cfg());
        sim.set_terrain(Heightfield::new(0.0, 0.0, 1.0, 2, 2, vec![5.0; 4]).unwrap());
        let id = sim.spawn(Vec3::new(100.0, 3.0, 100.0), 100.0).unwrap();
        for _ in 0..30 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let e = sim.entity(id).unwrap();
        assert_eq!(e.position.y, 0.0);
        assert!(e.grounded);
    }

    #[test]
    fn rigid_body_spawn_impulse_and_rest() {
        let mut sim = Simulation::new(cfg());
        let id = sim
            .spawn_body(Vec3::new(0.0, 2.0, 0.0), Vec3::ZERO, 0.5, 2.0, 0.0, 1.0)
            .unwrap();
        assert_eq!(id, 1);
        // Impulse 4 kg·m/s on mass 2 -> Δv = 2 m/s.
        sim.apply_impulse(id, Vec3::new(4.0, 0.0, 0.0)).unwrap();
        assert_eq!(sim.rigid_body(id).unwrap().velocity.x, 2.0);
        assert_eq!(sim.apply_impulse(999, Vec3::ZERO), Err(SimError::UnknownEntity(999)));
        assert!(matches!(
            sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 0.0, 0.0, 1.0),
            Err(SimError::InvalidBody(_))
        ));
        for _ in 0..60 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let b = sim.rigid_body(id).unwrap();
        assert!((b.position.y - 0.5).abs() < 1e-6, "resting y={}", b.position.y);
        assert!(sim
            .events()
            .iter()
            .any(|e| e.entity == id && matches!(e.kind, EventKind::Contact { .. })));
    }

    #[test]
    fn interchangeable_backend_can_be_swapped() {
        struct FrozenBackend;
        impl crate::physics::PhysicsBackend for FrozenBackend {
            fn step_world(
                &self,
                _bodies: &mut [super::RigidBody],
                _statics: &[super::StaticCollider],
                _terrain: Option<&crate::terrain::Heightfield>,
                _cfg: &crate::physics::PhysicsConfig,
                _dt: f32,
                _tick: u64,
                _events: &mut Vec<crate::telemetry::Event>,
            ) {
            }
        }
        let mut sim = Simulation::new(cfg());
        let id = sim
            .spawn_body(Vec3::new(0.0, 5.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0)
            .unwrap();
        let mut frozen = FrozenBackend;
        for _ in 0..10 {
            sim.step_with_physics(&InputFrame::default(), &mut frozen).unwrap();
        }
        // Frozen backend: body does not integrate, but ticks advance.
        assert_eq!(sim.rigid_body(id).unwrap().position.y, 5.0);
        assert_eq!(sim.tick(), 10);
        // Default backend: gravity applies.
        sim.step(&InputFrame::default()).unwrap();
        assert!(sim.rigid_body(id).unwrap().position.y < 5.0);
    }

    #[test]
    fn hitscan_damages_and_kills_entity() {
        let mut sim = Simulation::new(cfg());
        // Shooter (player, first entity) at origin; target second.
        sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        let target = sim.spawn(Vec3::new(4.0, 0.0, 0.0), 30.0).unwrap();
        let hit = sim
            .fire_hitscan_damage(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0, 20.0)
            .unwrap();
        assert_eq!(hit.kind, crate::combat::RayHitKind::Entity);
        assert_eq!(hit.entity_id, Some(target));
        assert_eq!(sim.entity(target).unwrap().health, 10.0);
        // Lethal second shot: Died emitted once, alive=false.
        sim.fire_hitscan_damage(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0, 25.0)
            .unwrap();
        let e = sim.entity(target).unwrap();
        assert!(!e.alive && e.health == 0.0);
        assert_eq!(sim.events().iter().filter(|ev| ev.kind == EventKind::Died).count(), 1);
        // Dead entities are not raycast targets.
        assert!(sim
            .fire_hitscan_damage(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 100.0, 5.0)
            .is_none_or(|h| h.entity_id != Some(target)));
    }

    #[test]
    fn pickup_heals_player_once_and_caps_at_max() {
        let mut sim = Simulation::new(cfg());
        let pid = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.step(&InputFrame { damage: 60.0, ..Default::default() }).unwrap();
        assert_eq!(sim.entity(pid).unwrap().health, 40.0);
        let pickup_id = sim
            .spawn_pickup(Vec3::new(0.0, 0.9, 0.0), crate::combat::PickupKind::Health, 80.0, 0.5)
            .unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let e = sim.entity(pid).unwrap();
        assert_eq!(e.health, 100.0); // capped at max_health
        assert!(sim.pickup(pickup_id).unwrap().taken);
        assert_eq!(
            sim.events().iter().filter(|ev| matches!(ev.kind, EventKind::PickedUp { .. })).count(),
            1
        );
        // Second tick: already taken, no double heal/event.
        sim.step(&InputFrame { damage: 10.0, ..Default::default() }).unwrap();
        assert_eq!(sim.entity(pid).unwrap().health, 90.0);
    }

    #[test]
    fn projectile_flies_and_expires() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let id = sim
            .fire_projectile(
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                10.0,
                0.1,
                1.0,
                0.0,
                1.0,
                3,
            )
            .unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let b = sim.rigid_body(id).unwrap();
        assert!(b.position.x > 0.9, "proj x={}", b.position.x); // 10 m/s * 0.1s
        assert_eq!(b.ttl_ticks, 2);
        sim.step(&InputFrame::default()).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        assert!(sim.rigid_body(id).is_none(), "projectile should expire after TTL");
        assert!(sim
            .events()
            .iter()
            .any(|e| e.entity == id && e.kind == EventKind::ProjectileExpired));
    }

    #[test]
    fn jump_only_when_grounded() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.step(&InputFrame::default()).unwrap(); // settle to ground
        assert!(sim.entity(id).unwrap().grounded);
        sim.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        let e = sim.entity(id).unwrap();
        assert!(e.position.y > 0.0 || e.velocity.y > 0.0);
        assert!(sim.events.iter().any(|ev| ev.kind == EventKind::Jumped));
        // Jump again mid-air: no second Jumped event.
        let jumps = sim.events.iter().filter(|ev| ev.kind == EventKind::Jumped).count();
        sim.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        assert_eq!(sim.events.iter().filter(|ev| ev.kind == EventKind::Jumped).count(), jumps);
    }

    #[test]
    fn death_transition_emitted_once_and_freezes() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 10.0).unwrap();
        sim.step(&InputFrame { damage: 25.0, ..Default::default() }).unwrap();
        let e = sim.entity(id).unwrap();
        assert!(!e.alive);
        assert_eq!(e.health, 0.0);
        assert_eq!(e.velocity, Vec3::ZERO);
        assert_eq!(sim.events.iter().filter(|ev| ev.kind == EventKind::Died).count(), 1);
        // More damage after death: no second Died event, stays frozen.
        sim.step(&InputFrame { damage: 5.0, accel: Vec3::new(100.0, 0.0, 0.0), ..Default::default() }).unwrap();
        assert_eq!(sim.events.iter().filter(|ev| ev.kind == EventKind::Died).count(), 1);
        assert_eq!(sim.entity(id).unwrap().position, Vec3::ZERO);
    }

    #[test]
    fn medkit_give_use_caps_and_full_health_not_consumed() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        // Not owned yet.
        assert!(matches!(
            sim.use_item(id, ItemKind::Medkit, Vec3::ZERO),
            Err(SimError::InvalidUse(_))
        ));
        sim.apply_damage(id, 60.0).unwrap();
        assert_eq!(sim.give_item(id, ItemKind::Medkit, 2).unwrap(), 2);
        assert_eq!(sim.give_item(id, ItemKind::Medkit, 500).unwrap(), 97); // cap 99
        assert_eq!(sim.item_count(id, ItemKind::Medkit).unwrap(), 99);
        assert_eq!(
            sim.use_item(id, ItemKind::Medkit, Vec3::ZERO).unwrap(),
            ItemUseOutcome::Consumed
        );
        assert_eq!(sim.entity(id).unwrap().health, 90.0);
        assert_eq!(sim.item_count(id, ItemKind::Medkit).unwrap(), 98);
        assert_eq!(
            sim.use_item(id, ItemKind::Medkit, Vec3::ZERO).unwrap(),
            ItemUseOutcome::Consumed
        );
        assert_eq!(sim.entity(id).unwrap().health, 100.0); // capped
        assert_eq!(
            sim.use_item(id, ItemKind::Medkit, Vec3::ZERO).unwrap(),
            ItemUseOutcome::NotConsumedFullHealth
        );
        assert_eq!(sim.item_count(id, ItemKind::Medkit).unwrap(), 97);
        assert_eq!(sim.give_item(999, ItemKind::Medkit, 1), Err(SimError::UnknownEntity(999)));
    }

    #[test]
    fn stored_facing_aims_grenade_while_standing_still() {
        // Regression: with no velocity and no aim on the throw tick,
        // the grenade used to fall back to zero and be rejected. The
        // last supplied aim is remembered and used instead.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let pid = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.give_item(pid, ItemKind::Grenade, 2).unwrap();
        // Aim east once (no throw), then throw with zero aim.
        sim.step(&InputFrame { aim: Vec3::new(1.0, 0.0, 0.0), ..Default::default() }).unwrap();
        assert_eq!(sim.entity(pid).unwrap().facing, Vec3::new(1.0, 0.0, 0.0));
        sim.step(&InputFrame { throw_grenade: true, ..Default::default() }).unwrap();
        assert_eq!(sim.item_count(pid, ItemKind::Grenade).unwrap(), 1, "stored facing threw the grenade");
        let b = &sim.bodies()[0];
        assert!(b.velocity.x > 0.0 && b.velocity.z.abs() < 1e-6, "thrown east: {:?}", b.velocity);
        // An explicit aim still wins over the stored one.
        sim.step(&InputFrame { throw_grenade: true, aim: Vec3::new(0.0, 0.0, -1.0), ..Default::default() }).unwrap();
        let b = &sim.bodies()[1];
        assert!(b.velocity.z < 0.0 && b.velocity.x.abs() < 1e-6, "explicit aim wins: {:?}", b.velocity);
    }

    #[test]
    fn grenade_splash_damages_nearby_entities_with_falloff() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let shooter = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let target = sim.spawn(Vec3::new(4.0, 0.0, 0.0), 100.0).unwrap();
        // Bystander 2 m behind the target (inside the 4 m radius) and
        // one far outside it.
        let near = sim.spawn(Vec3::new(6.0, 0.0, 0.0), 100.0).unwrap();
        let far = sim.spawn(Vec3::new(30.0, 0.0, 0.0), 100.0).unwrap();
        sim.give_item(shooter, ItemKind::Grenade, 1).unwrap();
        sim.use_item(shooter, ItemKind::Grenade, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        for _ in 0..3 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let hp = |id| sim.entity(id).unwrap().health;
        assert_eq!(hp(target), 60.0, "direct target keeps the single full impact");
        let near_hp = hp(near);
        assert!(near_hp < 100.0 && near_hp > 60.0, "splash falloff: {near_hp}");
        assert_eq!(hp(far), 100.0, "outside the radius");
        assert_eq!(hp(shooter), 100.0, "owner excluded");
    }

    #[test]
    fn grenade_impact_damages_target_not_owner_and_removes_body() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let shooter = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let target = sim.spawn(Vec3::new(4.0, 0.0, 0.0), 100.0).unwrap();
        sim.give_item(shooter, ItemKind::Grenade, 1).unwrap();
        // Zero direction rejected without consuming.
        assert_eq!(
            sim.use_item(shooter, ItemKind::Grenade, Vec3::ZERO),
            Err(SimError::NonFiniteInput)
        );
        assert_eq!(sim.item_count(shooter, ItemKind::Grenade).unwrap(), 1);
        assert_eq!(
            sim.use_item(shooter, ItemKind::Grenade, Vec3::new(1.0, 0.0, 0.0)).unwrap(),
            ItemUseOutcome::Consumed
        );
        assert_eq!(sim.item_count(shooter, ItemKind::Grenade).unwrap(), 0);
        assert_eq!(sim.bodies().len(), 1);
        assert_eq!(sim.bodies()[0].damage_on_impact, 40.0);
        assert_eq!(sim.bodies()[0].owner, Some(shooter));
        // 12 m/s at dt=0.1: reaches target AABB (x>=3.6) on tick 3.
        for _ in 0..3 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(sim.entity(target).unwrap().health, 60.0);
        assert_eq!(sim.entity(shooter).unwrap().health, 100.0); // owner excluded
        assert!(sim.bodies().is_empty(), "grenade body removed on impact");
        assert!(sim.events.iter().any(|e| matches!(
            e.kind,
            EventKind::ProjectileHit { target: t } if t == target
        )));
        assert!(sim.events.iter().any(|e| e.entity == target
            && matches!(e.kind, EventKind::Damaged { amount, .. } if amount == 40.0)));
    }

    #[test]
    fn dash_and_surge_cooldowns() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.activate_ability(id, AbilityKind::Dash, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert_eq!(sim.entity(id).unwrap().velocity.x, 8.0);
        assert_eq!(sim.ability_remaining(id, AbilityKind::Dash).unwrap(), 30);
        assert_eq!(
            sim.activate_ability(id, AbilityKind::Dash, Vec3::new(1.0, 0.0, 0.0)),
            Err(SimError::OnCooldown { ability: AbilityKind::Dash, remaining_ticks: 30 })
        );
        for _ in 0..30 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(sim.ability_remaining(id, AbilityKind::Dash).unwrap(), 0);
        sim.activate_ability(id, AbilityKind::Dash, Vec3::new(0.0, 0.0, -2.0)).unwrap();
        let e = sim.entity(id).unwrap();
        assert_eq!(e.velocity.x, 0.0);
        assert_eq!(e.velocity.z, -8.0);
        // Surge heals and then cools down for 100 ticks.
        sim.apply_damage(id, 50.0).unwrap();
        sim.activate_ability(id, AbilityKind::Surge, Vec3::ZERO).unwrap();
        assert_eq!(sim.entity(id).unwrap().health, 70.0);
        assert_eq!(sim.ability_remaining(id, AbilityKind::Surge).unwrap(), 100);
        // Dash with no direction and no velocity fails.
        let other = sim.spawn(Vec3::new(10.0, 0.0, 0.0), 50.0).unwrap();
        assert!(matches!(
            sim.activate_ability(other, AbilityKind::Dash, Vec3::ZERO),
            Err(SimError::InvalidUse(_))
        ));
    }

    #[test]
    fn dead_entity_cannot_use_items_or_abilities() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 10.0).unwrap();
        sim.give_item(id, ItemKind::Medkit, 1).unwrap();
        sim.apply_damage(id, 99.0).unwrap();
        assert!(!sim.entity(id).unwrap().alive);
        assert_eq!(
            sim.use_item(id, ItemKind::Medkit, Vec3::ZERO),
            Err(SimError::EntityDead(id))
        );
        assert_eq!(
            sim.activate_ability(id, AbilityKind::Surge, Vec3::ZERO),
            Err(SimError::EntityDead(id))
        );
        // Item was not consumed by the failed use.
        assert_eq!(sim.item_count(id, ItemKind::Medkit).unwrap(), 1);
    }

    #[test]
    fn inventory_and_cooldowns_survive_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let b = sim.spawn(Vec3::new(6.0, 0.0, 0.0), 80.0).unwrap();
        sim.give_item(a, ItemKind::Medkit, 3).unwrap();
        sim.give_item(a, ItemKind::Grenade, 2).unwrap();
        sim.activate_ability(a, AbilityKind::Dash, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        sim.use_item(a, ItemKind::Grenade, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.entities[0].inventory.len(), 2);
        assert_eq!(restored.entities[0].ability_ready_at, vec![(AbilityKind::Dash, 30)]);
        assert_eq!(restored.bodies[0].damage_on_impact, 40.0);
        assert_eq!(restored.bodies[0].owner, Some(a));
        let mut sim_b = restored.restore();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
        assert_eq!(sim.entity(b).unwrap().health, sim_b.entity(b).unwrap().health);
    }

    #[test]
    fn input_frame_equipment_actions_apply_in_step() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.give_item(id, ItemKind::Medkit, 1).unwrap();
        sim.give_item(id, ItemKind::Grenade, 1).unwrap();
        sim.apply_damage(id, 40.0).unwrap();
        // Medkit via input frame.
        sim.step(&InputFrame { use_medkit: true, ..Default::default() }).unwrap();
        assert_eq!(sim.entity(id).unwrap().health, 100.0);
        assert_eq!(sim.item_count(id, ItemKind::Medkit).unwrap(), 0);
        // Grenade via input frame, aimed by accel (+X).
        sim.step(&InputFrame {
            accel: Vec3::new(10.0, 0.0, 0.0),
            throw_grenade: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(sim.item_count(id, ItemKind::Grenade).unwrap(), 0);
        assert!(sim.bodies().iter().any(|b| b.damage_on_impact == 40.0 && b.owner == Some(id)));
        // Dash via input frame (aim from accel), then cooldown no-op.
        sim.step(&InputFrame { accel: Vec3::new(0.0, 0.0, 10.0), dash: true, ..Default::default() })
            .unwrap();
        assert_eq!(sim.entity(id).unwrap().velocity.z, 8.0);
        let v_before = sim.entity(id).unwrap().velocity;
        sim.step(&InputFrame { dash: true, ..Default::default() }).unwrap();
        assert_eq!(sim.entity(id).unwrap().velocity, v_before); // cooldown: no-op, still steps fine
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::ItemUsed { kind: ItemKind::Medkit })));
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::AbilityUsed { kind: AbilityKind::Dash, .. })));
    }

    #[test]
    fn input_equipment_failures_are_noops_not_errors() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        // Nothing held, surge at full health (cooldown still starts),
        // grenade/dash with no aim and no velocity: all no-ops, Ok.
        sim.step(&InputFrame {
            use_medkit: true,
            throw_grenade: true,
            dash: true,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(sim.entity(id).unwrap().health, 100.0);
        assert!(sim.bodies().is_empty());
        sim.step(&InputFrame { surge: true, ..Default::default() }).unwrap();
        assert_eq!(sim.ability_remaining(id, AbilityKind::Surge).unwrap(), 100);
        // Second surge press is a cooldown no-op.
        sim.step(&InputFrame { surge: true, ..Default::default() }).unwrap();
        assert_eq!(sim.ability_remaining(id, AbilityKind::Surge).unwrap(), 99);
    }

    fn ai_cfg() -> AiConfig {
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
            patrol_points: vec![],
        }
    }

    fn flat_nav() -> NavGrid {
        NavGrid::build(-10.0, -10.0, 1.0, 20, 20, &[], 0.4, 0.0, 1.8).unwrap()
    }

    #[test]
    fn ai_chases_and_attacks_player() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        let player = sim.spawn(Vec3::new(8.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.add_ai_agent(npc, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        for _ in 0..80 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let agent = sim.ai_agent(npc).unwrap();
        assert_eq!(agent.state, AiState::Chase);
        assert_eq!(agent.target, Some(player));
        let e = sim.entity(npc).unwrap();
        // Stops at attack range (final waypoint z=0.5 keeps it short of x=8).
        assert!(e.position.x > 6.0, "npc should approach player: x={}", e.position.x);
        assert!(sim.entity(player).unwrap().health < 100.0, "attacks should damage player");
        assert!(sim.events().iter().any(|ev| matches!(ev.kind, EventKind::AiStateChanged { state: AiState::Chase })));
    }

    #[test]
    fn ai_investigates_then_forgets_after_memory() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        let _player = sim.spawn(Vec3::new(5.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let mut config = ai_cfg();
        config.fov_cos = 0.9; // narrow cone ahead (waypoint steering drifts facing off-axis)
        config.memory_ticks = 5;
        sim.add_ai_agent(npc, config, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        for _ in 0..3 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(sim.ai_agent(npc).unwrap().state, AiState::Chase);
        // Teleport player behind the npc (outside FOV).
        sim.entities[0].position = Vec3::new(-5.0, 0.0, 0.0);
        sim.step(&InputFrame::default()).unwrap();
        assert_eq!(sim.ai_agent(npc).unwrap().state, AiState::Investigate);
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let agent = sim.ai_agent(npc).unwrap();
        assert_eq!(agent.state, AiState::Idle);
        assert_eq!(agent.target, None);
        assert_eq!(agent.last_seen, None);
    }

    #[test]
    fn ai_agent_does_not_shoot_through_walls() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        let _player = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::new(12.0, 0.0, 0.0), 100.0).unwrap();
        // Full-height wall between them.
        sim.add_collider(Aabb::new(Vec3::new(5.0, 0.0, -2.0), Vec3::new(6.0, 4.0, 2.0))).unwrap();
        sim.add_ai_agent(npc, ai_cfg(), Vec3::new(-1.0, 0.0, 0.0)).unwrap();
        for _ in 0..60 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert!(
            !sim.bodies().iter().any(|b| b.owner == Some(npc)),
            "no projectile through the wall"
        );
    }

    #[test]
    fn ai_agent_shoots_distant_target_with_projectile() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        let _player = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::new(12.0, 0.0, 0.0), 100.0).unwrap();
        sim.add_ai_agent(npc, ai_cfg(), Vec3::new(-1.0, 0.0, 0.0)).unwrap();
        let mut shot = None;
        for _ in 0..80 {
            sim.step(&InputFrame::default()).unwrap();
            if let Some(b) = sim
                .bodies()
                .iter()
                .find(|b| b.owner == Some(npc) && b.damage_on_impact > 0.0)
            {
                shot = Some(*b);
                break;
            }
        }
        let shot = shot.expect("agent fires at a target beyond melee range");
        assert_eq!(shot.damage_on_impact, 10.0, "agent attack damage carried");
        assert!(shot.velocity.x < 0.0, "projectile flies toward the target: {:?}", shot.velocity);
        // Beyond AI_RANGED_RANGE nothing is fired (agent also moves, so
        // only a short window is checked).
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        let _player = sim.spawn(Vec3::new(0.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::new(AI_RANGED_RANGE + 10.0, 0.0, 0.0), 100.0).unwrap();
        let mut slow = ai_cfg();
        slow.move_speed = 0.01; // effectively stationary for 20 ticks
        sim.add_ai_agent(npc, slow, Vec3::new(-1.0, 0.0, 0.0)).unwrap();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert!(
            !sim.bodies().iter().any(|b| b.owner == Some(npc)),
            "no shot beyond AI_RANGED_RANGE"
        );
    }

    #[test]
    fn ai_patrol_cycles_points() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.set_nav_grid(flat_nav()).unwrap();
        sim.spawn(Vec3::new(100.0, 0.0, 0.0), 100.0).unwrap(); // player far away
        let npc = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let mut config = ai_cfg();
        config.perception_range = 5.0;
        config.patrol_points = vec![Vec3::new(3.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 3.0)];
        sim.add_ai_agent(npc, config, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        let mut saw_patrol = false;
        for _ in 0..80 {
            sim.step(&InputFrame::default()).unwrap();
            if sim.ai_agent(npc).unwrap().state == AiState::Patrol {
                saw_patrol = true;
            }
        }
        assert!(saw_patrol);
        let e = sim.entity(npc).unwrap();
        assert!(e.position.x.abs() > 0.5 || e.position.z.abs() > 0.5, "patrol should move: {:?}", e.position);
    }

    #[test]
    fn ai_without_path_stays_put() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        // Low wall (top 0.5 < eye 0.9): LOS passes, nav grid blocks.
        let wall = Aabb::new(Vec3::new(2.0, 0.0, -10.0), Vec3::new(3.0, 0.5, 10.0));
        sim.add_collider(wall).unwrap();
        let grid = NavGrid::build(-10.0, -10.0, 1.0, 20, 20, sim.colliders(), 0.4, 0.0, 1.8).unwrap();
        sim.set_nav_grid(grid).unwrap();
        sim.spawn(Vec3::new(5.0, 0.0, 0.0), 100.0).unwrap();
        let npc = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.add_ai_agent(npc, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let agent = sim.ai_agent(npc).unwrap();
        assert_eq!(agent.state, AiState::Chase); // sees target over the wall
        assert!(agent.path.is_empty());
        assert!(sim.entity(npc).unwrap().position.x.abs() < 0.01, "no path: npc must not move");
    }

    #[test]
    fn ai_agent_setup_errors() {
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        assert_eq!(
            sim.add_ai_agent(999, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)),
            Err(SimError::UnknownEntity(999))
        );
        let mut bad = ai_cfg();
        bad.move_speed = 0.0;
        assert!(matches!(sim.add_ai_agent(id, bad, Vec3::new(1.0, 0.0, 0.0)), Err(SimError::InvalidAi(_))));
        sim.add_ai_agent(id, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        assert!(matches!(
            sim.add_ai_agent(id, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)),
            Err(SimError::InvalidAi(_))
        ));
        sim.remove_ai_agent(id).unwrap();
        assert!(sim.remove_ai_agent(id).is_err());
        // Despawn removes the agent too.
        sim.add_ai_agent(id, ai_cfg(), Vec3::new(1.0, 0.0, 0.0)).unwrap();
        sim.despawn(id).unwrap();
        assert!(sim.ai_agent(id).is_none());
    }

    #[test]
    fn vehicle_enter_drive_brake_exit_cycle() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::new(0.0, 0.0, 2.0), 100.0).unwrap();
        let vid = sim.spawn_vehicle(Vec3::ZERO, 0.0, VehicleConfig::default()).unwrap();
        // Enter via API: driver synced to vehicle position.
        sim.enter_vehicle(player, vid).unwrap();
        assert_eq!(sim.entity(player).unwrap().position, Vec3::ZERO);
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::VehicleEntered { vehicle } if vehicle == vid)));
        // Drive forward (-Z at yaw 0) via InputFrame.
        for _ in 0..20 {
            sim.step(&InputFrame { vehicle_throttle: 1.0, ..Default::default() }).unwrap();
        }
        let v = sim.vehicle(vid).unwrap();
        assert!(v.speed > 5.0, "speed={}", v.speed);
        assert!(v.position.z < -3.0, "vehicle should move -Z: {:?}", v.position);
        assert_eq!(sim.entity(player).unwrap().position, v.position);
        // Brake via InputFrame stops it.
        for _ in 0..40 {
            sim.step(&InputFrame { vehicle_brake: true, ..Default::default() }).unwrap();
        }
        assert_eq!(sim.vehicle(vid).unwrap().speed, 0.0);
        // Exit via API places the player beside the vehicle.
        let before = sim.vehicle(vid).unwrap().position;
        sim.exit_vehicle(player).unwrap();
        let e = sim.entity(player).unwrap();
        assert_eq!(e.position.y, before.y);
        assert!((e.position - before).length() > 1.0);
        assert_eq!(sim.vehicle(vid).unwrap().driver, None);
    }

    #[test]
    fn vehicle_enter_errors_and_input_enter_exit() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let other = sim.spawn(Vec3::new(0.5, 0.0, 0.0), 100.0).unwrap();
        let vid = sim.spawn_vehicle(Vec3::new(1.0, 0.0, 0.0), 0.0, VehicleConfig::default()).unwrap();
        let far = sim.spawn_vehicle(Vec3::new(50.0, 0.0, 0.0), 0.0, VehicleConfig::default()).unwrap();
        // Far vehicle too distant.
        assert!(sim.enter_vehicle(player, far).is_err());
        // Enter via InputFrame picks the near vehicle.
        sim.step(&InputFrame { enter_vehicle: true, ..Default::default() }).unwrap();
        assert_eq!(sim.vehicle(vid).unwrap().driver, Some(player));
        // Occupied vehicle: second entity cannot enter.
        assert!(sim.enter_vehicle(other, vid).is_err());
        // Already driving: cannot enter another.
        assert!(sim.enter_vehicle(player, far).is_err());
        // Exit via InputFrame.
        sim.step(&InputFrame { exit_vehicle: true, ..Default::default() }).unwrap();
        assert_eq!(sim.vehicle(vid).unwrap().driver, None);
    }

    #[test]
    fn vehicle_blocked_by_wall() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        // Wall ahead (-Z): box z in [-6,-5], wide in x.
        sim.add_collider(Aabb::new(Vec3::new(-5.0, 0.0, -6.0), Vec3::new(5.0, 2.0, -5.0))).unwrap();
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let vid = sim.spawn_vehicle(Vec3::ZERO, 0.0, VehicleConfig::default()).unwrap();
        sim.enter_vehicle(player, vid).unwrap();
        for _ in 0..200 {
            sim.step(&InputFrame { vehicle_throttle: 1.0, ..Default::default() }).unwrap();
        }
        let v = sim.vehicle(vid).unwrap();
        // Radius 1.0 from centre: front stops at z=-4 (wall max z -5 + radius 1).
        assert!(v.position.z > -4.5, "vehicle must not pass wall: z={}", v.position.z);
        assert!(v.position.z < -3.0, "vehicle should reach the wall: z={}", v.position.z);
    }

    #[test]
    fn vehicle_snapshot_roundtrip_continues_identically() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let vid = sim.spawn_vehicle(Vec3::ZERO, 0.3, VehicleConfig::default()).unwrap();
        sim.enter_vehicle(player, vid).unwrap();
        for _ in 0..10 {
            sim.step(&InputFrame { vehicle_throttle: 1.0, vehicle_steer: 0.5, ..Default::default() }).unwrap();
        }
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.vehicles[0].driver, Some(player));
        let mut sim_b = restored.restore();
        for _ in 0..15 {
            let input = InputFrame { vehicle_throttle: 0.5, vehicle_steer: -0.5, ..Default::default() };
            sim.step(&input).unwrap();
            sim_b.step(&input).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
    }

    #[test]
    fn destructible_collider_damage_and_destruction() {
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let idx = sim.add_collider(Aabb::new(Vec3::new(2.0, 0.0, -1.0), Vec3::new(3.0, 2.0, 1.0))).unwrap();
        // Indestructible by default.
        assert!(!sim.damage_collider(idx, 50.0).unwrap());
        assert_eq!(sim.colliders().len(), 1);
        sim.set_collider_health(idx, 30.0).unwrap();
        assert!(!sim.damage_collider(idx, 10.0).unwrap());
        assert_eq!(sim.collider_health(idx), Some(20.0));
        assert!(sim.damage_collider(idx, 25.0).unwrap());
        assert!(sim.colliders().is_empty());
        assert_eq!(sim.collider_health(idx), None);
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::ColliderDestroyed { collider_index } if collider_index == idx)));
        assert_eq!(sim.bodies().len(), 3, "3 debris chunks spawned");
        assert!(sim.damage_collider(9, 1.0).is_err());
        assert!(sim.set_collider_health(0, 10.0).is_err());
    }

    /// Collected `ColliderDestroyed` indices (pre-removal indices, in
    /// event order) for assertions in the chain tests below.
    fn destroyed_collider_events(sim: &Simulation) -> Vec<usize> {
        let mut out = Vec::new();
        for e in sim.events() {
            if let EventKind::ColliderDestroyed { collider_index } = e.kind {
                out.push(collider_index);
            }
        }
        out
    }

    #[test]
    fn destruction_splash_chains_a_to_b_to_c_to_d() {
        // Centres along +X, 3 m apart: A(0) - B(3) - C(6) - D(9).
        // A-C are 6 m apart (> splash radius), so C can only be
        // reached through B, and D only through C.
        let box_at = |cx: f32| Aabb::new(Vec3::new(cx - 0.5, 0.0, -0.5), Vec3::new(cx + 0.5, 1.0, 0.5));
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let a = sim.add_collider(box_at(0.0)).unwrap();
        let b = sim.add_collider(box_at(3.0)).unwrap();
        let c = sim.add_collider(box_at(6.0)).unwrap();
        let d = sim.add_collider(box_at(9.0)).unwrap();
        assert_eq!((a, b, c, d), (0, 1, 2, 3));
        sim.set_collider_health(a, 10.0).unwrap();
        sim.set_collider_health(b, 20.0).unwrap();
        sim.set_collider_health(c, 15.0).unwrap();
        sim.set_collider_health(d, 10.0).unwrap();

        // Killing blow on A: overkill 25-10=15, splash 15+10=25.
        // B: 25 vs 20 -> overkill 5, splash 15.
        // C: 15 vs 15 -> overkill 0, splash 10.
        // D: 10 vs 10 -> destroyed (exact kill still splashes 10).
        assert!(sim.damage_collider(a, 25.0).unwrap(), "target destroyed");
        assert!(sim.colliders().is_empty(), "whole chain destroyed");
        assert_eq!(destroyed_collider_events(&sim), vec![a, b, c, d], "BFS event order");
        assert_eq!(sim.bodies().len(), 12, "3 debris chunks per destroyed collider");
        // Debris offsets/velocities use pre-removal indices, in BFS order:
        // A(k=0): offset (-1,0,-1); B(k=0): offset (0,0,0); C(k=0): offset (1,0,1).
        assert_eq!(sim.bodies()[0].velocity, Vec3::new(-1.5, 2.5, -1.5));
        assert_eq!(sim.bodies()[3].velocity, Vec3::new(0.0, 2.5, 0.0));
        assert_eq!(sim.bodies()[3].position.x, 3.0);
        assert_eq!(sim.bodies()[6].velocity, Vec3::new(1.5, 2.5, 1.5));
    }

    #[test]
    fn destruction_splash_exact_amount_boundary_and_out_of_range() {
        let box_at = |cx: f32| Aabb::new(Vec3::new(cx - 0.5, 0.0, -0.5), Vec3::new(cx + 0.5, 1.0, 0.5));
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let a = sim.add_collider(box_at(0.0)).unwrap(); // centre x=0, hp 10
        let b = sim.add_collider(box_at(-3.0)).unwrap(); // 3 m from A
        let edge = sim.add_collider(box_at(4.0)).unwrap(); // exactly 4 m from A (inclusive)
        let out = sim.add_collider(box_at(5.0)).unwrap(); // 5 m from A (out of range)
        sim.set_collider_health(a, 10.0).unwrap();
        sim.set_collider_health(b, 100.0).unwrap();
        sim.set_collider_health(edge, 100.0).unwrap();
        sim.set_collider_health(out, 100.0).unwrap();

        // Non-lethal hit: no destruction, hence no splash at all.
        assert!(!sim.damage_collider(a, 5.0).unwrap());
        assert_eq!(sim.collider_health(b), Some(100.0));
        assert_eq!(sim.bodies().len(), 0);

        // Killing blow: health_before is now 5, so overkill = 25-5 = 20
        // and splash = 20 + 10 = 30 exactly.
        assert!(sim.damage_collider(a, 25.0).unwrap());
        assert_eq!(destroyed_collider_events(&sim), vec![a]);
        assert_eq!(sim.bodies().len(), 3);
        // A removed; survivors shift down, keeping order and health.
        assert_eq!(sim.colliders().len(), 3);
        assert_eq!(sim.collider_health(0), Some(70.0), "B took exactly 30 splash");
        assert_eq!(sim.collider_health(1), Some(70.0), "boundary collider (4.0 m) splashed");
        assert_eq!(sim.collider_health(2), Some(100.0), "out-of-range neighbour unaffected");
    }

    #[test]
    fn destruction_splash_indestructible_immune_no_block_no_conduction() {
        // A(0) destructible, I(2) indestructible, C(3.5) destructible,
        // D(6) destructible. Propagation is centre-distance based with
        // no occlusion: I does not block A's splash reaching C behind
        // it, and I does not conduct splash to D (only in range of I,
        // out of range of A; C survives so it does not propagate either).
        let box_at = |cx: f32| Aabb::new(Vec3::new(cx - 0.5, 0.0, -0.5), Vec3::new(cx + 0.5, 1.0, 0.5));
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let a = sim.add_collider(box_at(0.0)).unwrap();
        let ind = sim.add_collider(box_at(2.0)).unwrap(); // INFINITY health by default
        let c = sim.add_collider(box_at(3.5)).unwrap();
        let d = sim.add_collider(box_at(6.0)).unwrap();
        sim.set_collider_health(a, 10.0).unwrap();
        sim.set_collider_health(c, 100.0).unwrap();
        sim.set_collider_health(d, 100.0).unwrap();

        // Direct damage to the indestructible collider is a no-op.
        assert!(!sim.damage_collider(ind, 999.0).unwrap());

        // Kill A: overkill 15, splash 25.
        assert!(sim.damage_collider(a, 25.0).unwrap());
        assert_eq!(destroyed_collider_events(&sim), vec![a]);
        assert_eq!(sim.bodies().len(), 3);
        assert_eq!(sim.colliders().len(), 3);
        assert_eq!(sim.collider_health(0), Some(f32::INFINITY), "indestructible immune");
        assert_eq!(sim.collider_health(1), Some(75.0), "C splashed through indestructible");
        assert_eq!(sim.collider_health(2), Some(100.0), "D unaffected: no conduction via I");
    }

    #[test]
    fn destruction_chain_events_are_bfs_order() {
        // A(0,0) hp10; B(3,0) hp20; C(0,3) hp20; D(3,3) hp15.
        // A splashes B and C (both destroyed, splash 25 -> overkill 5,
        // own splash 15). D is 3 m from B and C but ~4.24 m from A.
        // BFS discovers C while processing A, before B is processed,
        // so events are [A,B,C,D]; a depth-first chain would emit
        // [A,B,D,C]. B's splash (15) exactly kills D.
        let box_at = |cx: f32, cz: f32| {
            Aabb::new(Vec3::new(cx - 0.5, 0.0, cz - 0.5), Vec3::new(cx + 0.5, 1.0, cz + 0.5))
        };
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let a = sim.add_collider(box_at(0.0, 0.0)).unwrap();
        let b = sim.add_collider(box_at(3.0, 0.0)).unwrap();
        let c = sim.add_collider(box_at(0.0, 3.0)).unwrap();
        let d = sim.add_collider(box_at(3.0, 3.0)).unwrap();
        sim.set_collider_health(a, 10.0).unwrap();
        sim.set_collider_health(b, 20.0).unwrap();
        sim.set_collider_health(c, 20.0).unwrap();
        sim.set_collider_health(d, 15.0).unwrap();

        assert!(sim.damage_collider(a, 25.0).unwrap());
        assert!(sim.colliders().is_empty());
        assert_eq!(destroyed_collider_events(&sim), vec![a, b, c, d], "BFS, not DFS");
        assert_eq!(sim.bodies().len(), 12);
    }

    #[test]
    fn destruction_splash_stacks_from_multiple_destroyed_neighbours() {
        // Same diamond as the BFS test, but D has 100 hp: B's splash
        // (15) and C's splash (15) each apply to the surviving D,
        // leaving exactly 70 hp. A destroyed collider emits splash
        // exactly once even though D is also reached from C.
        let box_at = |cx: f32, cz: f32| {
            Aabb::new(Vec3::new(cx - 0.5, 0.0, cz - 0.5), Vec3::new(cx + 0.5, 1.0, cz + 0.5))
        };
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let a = sim.add_collider(box_at(0.0, 0.0)).unwrap();
        let b = sim.add_collider(box_at(3.0, 0.0)).unwrap();
        let c = sim.add_collider(box_at(0.0, 3.0)).unwrap();
        let d = sim.add_collider(box_at(3.0, 3.0)).unwrap();
        sim.set_collider_health(a, 10.0).unwrap();
        sim.set_collider_health(b, 20.0).unwrap();
        sim.set_collider_health(c, 20.0).unwrap();
        sim.set_collider_health(d, 100.0).unwrap();

        assert!(sim.damage_collider(a, 25.0).unwrap());
        assert_eq!(destroyed_collider_events(&sim), vec![a, b, c]);
        assert_eq!(sim.bodies().len(), 9);
        assert_eq!(sim.colliders().len(), 1);
        assert_eq!(sim.collider_health(0), Some(70.0), "D took 15 (from B) + 15 (from C)");
    }

    #[test]
    fn simultaneous_impacts_remap_after_destruction_chain() {
        // Three damaging bodies touch three destructible colliders in
        // the same tick. Impacts are processed in descending original
        // index order: T(2) is destroyed by its body (25 dmg, splash
        // 25), the chain destroys V(0) and splashes S(1) for 25. S's
        // own pending body (5 dmg) must then be applied at S's *new*
        // index 0 (not its original index 1, now out of range), and
        // V's pending body is skipped because the chain already
        // destroyed V. Centres: S x=0, V x=3, T x=6.
        let box_at = |cx: f32| Aabb::new(Vec3::new(cx - 0.5, 0.0, -0.5), Vec3::new(cx + 0.5, 1.0, 0.5));
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.spawn(Vec3::new(0.0, 10.0, 0.0), 100.0).unwrap();
        let v = sim.add_collider(box_at(3.0)).unwrap();
        let s = sim.add_collider(box_at(0.0)).unwrap();
        let t = sim.add_collider(box_at(6.0)).unwrap();
        sim.set_collider_health(v, 10.0).unwrap();
        sim.set_collider_health(s, 100.0).unwrap();
        sim.set_collider_health(t, 10.0).unwrap();
        let touch = |sim: &mut Simulation, cx: f32, damage: f32| {
            let id = sim.spawn_body(Vec3::new(cx + 0.7, 0.5, 0.0), Vec3::ZERO, 0.2, 1.0, 0.3, 0.8).unwrap();
            sim.bodies.iter_mut().find(|b| b.id == id).unwrap().damage_on_impact = damage;
        };
        touch(&mut sim, 3.0, 5.0); // V's body (chain-destroyed first)
        touch(&mut sim, 0.0, 5.0); // S's body
        touch(&mut sim, 6.0, 25.0); // T's body, processed first

        sim.step(&InputFrame::default()).unwrap();

        assert_eq!(destroyed_collider_events(&sim), vec![t, v]);
        assert_eq!(sim.colliders().len(), 1, "only S survives");
        assert_eq!(sim.collider_health(0), Some(70.0), "S: 100 - 25 chain splash - 5 own impact");
        assert_eq!(sim.bodies().len(), 6, "impact bodies consumed; 3+3 chain debris remain");
    }

    #[test]
    fn hitscan_and_grenade_destroy_destructible_collider() {
        // Hitscan path.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let idx = sim.add_collider(Aabb::new(Vec3::new(3.0, 0.0, -1.0), Vec3::new(4.0, 2.0, 1.0))).unwrap();
        sim.set_collider_health(idx, 15.0).unwrap();
        let hit = sim.fire_hitscan_damage(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 50.0, 20.0).unwrap();
        assert_eq!(hit.collider_index, Some(idx));
        assert!(sim.colliders().is_empty(), "hitscan damage destroys");

        // Grenade (damaging projectile) path.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let shooter = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let idx = sim.add_collider(Aabb::new(Vec3::new(3.0, 0.0, -1.0), Vec3::new(4.0, 2.0, 1.0))).unwrap();
        sim.set_collider_health(idx, 30.0).unwrap();
        sim.give_item(shooter, ItemKind::Grenade, 1).unwrap();
        sim.use_item(shooter, ItemKind::Grenade, Vec3::new(1.0, 0.0, 0.0)).unwrap();
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert!(sim.colliders().is_empty(), "grenade impact destroys (40 dmg)");
    }

    #[test]
    fn player_fire_input_damages_entity_in_front() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let target = sim.spawn(Vec3::new(0.0, 0.0, -6.0), 100.0).unwrap();
        let hp0 = sim.entity(target).unwrap().health;
        sim.step(&InputFrame { fire: true, aim: Vec3::new(0.0, 0.0, -1.0), ..Default::default() })
            .unwrap();
        let hp1 = sim.entity(target).unwrap().health;
        assert!(hp1 < hp0, "target damaged by fire input: {hp0} -> {hp1}");
        assert_eq!(sim.entity(player).unwrap().health, 100.0, "shooter excluded");
    }

    #[test]
    fn hitscan_headshot_deals_double_damage() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let shooter = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let target = sim.spawn(Vec3::new(6.0, 0.0, 0.0), 100.0).unwrap();
        let e = sim.entity(target).unwrap();
        let (lo, hi) = (e.position.y, e.position.y + e.height);
        let mut aim_at = |sim: &mut Simulation, y: f32| {
            let origin = Vec3::new(0.0, EYE_HEIGHT, 0.0);
            let dir = (Vec3::new(6.0, y, 0.0) - origin).normalized();
            sim.fire_hitscan_damage(origin, dir, WEAPON_RANGE, WEAPON_DAMAGE).unwrap();
        };
        // Body shot (mid AABB) -> base damage.
        aim_at(&mut sim, lo + (hi - lo) * 0.5);
        let after_body = sim.entity(target).unwrap().health;
        assert_eq!(after_body, 100.0 - WEAPON_DAMAGE, "body shot");
        // Head shot (top 20%) -> doubled.
        aim_at(&mut sim, hi - (hi - lo) * 0.05);
        let after_head = sim.entity(target).unwrap().health;
        assert_eq!(after_head, after_body - WEAPON_DAMAGE * HEADSHOT_MULTIPLIER, "headshot");
        let _ = shooter;
    }

    #[test]
    fn player_fire_respects_aim_and_fire_flag() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let target = sim.spawn(Vec3::new(0.0, 0.0, 6.0), 100.0).unwrap();
        // No fire flag: nothing happens even with a valid aim.
        sim.step(&InputFrame { aim: Vec3::new(0.0, 0.0, 1.0), ..Default::default() }).unwrap();
        assert_eq!(sim.entity(target).unwrap().health, 100.0);
        // Firing away from the target misses it.
        sim.step(&InputFrame { fire: true, aim: Vec3::new(0.0, 0.0, -1.0), ..Default::default() }).unwrap();
        assert_eq!(sim.entity(target).unwrap().health, 100.0, "aim direction respected");
        // Firing toward it hits.
        sim.step(&InputFrame { fire: true, aim: Vec3::new(0.0, 0.0, 1.0), ..Default::default() }).unwrap();
        assert!(sim.entity(target).unwrap().health < 100.0);
    }

    #[test]
    fn inert_body_bounces_off_character() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let max_x = sim.entity(player).unwrap().aabb().max.x;
        let body = sim
            .spawn_body(
                Vec3::new(max_x + 0.6, 1.0, 0.0),
                Vec3::new(-6.0, 0.0, 0.0),
                0.3,
                1.0,
                0.5,
                1.0,
            )
            .unwrap();
        for _ in 0..30 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let b = sim.bodies().iter().find(|b| b.id == body).unwrap();
        assert!(b.position.x >= max_x + 0.3 - 1e-3, "pushed outside the character: {}", b.position.x);
        assert!(b.velocity.x >= 0.0, "velocity reflected: {}", b.velocity.x);
        assert!(sim
            .events()
            .iter()
            .any(|e| e.entity == body
                && matches!(e.kind, EventKind::Contact { other: Some(id), .. } if id == player)));
    }

    #[test]
    fn gravity_friction_trajectory_matches_closed_form() {
        // Independent oracle: v_n = f*(v_{n-1} - g*dt), y_n += v_n*dt with
        // f=0.98, g=10, dt=0.1. Closed form v_n = -g*dt*f*(1-f^n)/(1-f),
        // terminal velocity v* = -g*dt*f/(1-f) = -49 m/s.
        let mut sim = Simulation::new(EngineConfig { gravity: 10.0, friction: 0.98, ..cfg() });
        let id = sim.spawn(Vec3::new(0.0, 1000.0, 0.0), 100.0).unwrap();
        let (g, f, dt) = (10.0f32, 0.98f32, 0.1f32);
        let (mut v, mut y) = (0.0f32, 1000.0f32);
        for n in 1..=30u32 {
            sim.step(&InputFrame::default()).unwrap();
            v = f * (v - g * dt);
            y += v * dt;
            let e = sim.entity(id).unwrap();
            assert!((e.velocity.y - v).abs() < 1e-3, "n={n} vy {} vs {v}", e.velocity.y);
            assert!((e.position.y - y).abs() < 0.05, "n={n} y {} vs {y}", e.position.y);
            let closed = -g * dt * f * (1.0 - f.powi(n as i32)) / (1.0 - f);
            assert!((e.velocity.y - closed).abs() < 1e-3, "n={n} closed {closed}");
        }
        // Horizontal friction: same multiplier on x after one accel tick.
        let accel_x = sim.config().player_accel;
        sim.step(&InputFrame { accel: Vec3::new(accel_x, 0.0, 0.0), ..Default::default() }).unwrap();
        let mut vx = sim.entity(id).unwrap().velocity.x;
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
            vx *= 0.98;
            assert!((sim.entity(id).unwrap().velocity.x - vx).abs() < 1e-4, "coast {}", vx);
        }
    }

    #[test]
    fn jump_ballistics_match_closed_form() {
        // friction=1, g=10, dt=0.1, jump velocity 5: after the jump tick
        // v_k = 5-k, y accumulates 0.1*v_k; apex exactly 1.0 m.
        let mut sim = Simulation::new(cfg());
        let id = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        sim.step(&InputFrame::default()).unwrap(); // settle grounded
        let mut apex = 0.0f32;
        for k in 1..=9u32 {
            let input = if k == 1 {
                InputFrame { jump: true, ..Default::default() }
            } else {
                InputFrame::default()
            };
            sim.step(&input).unwrap();
            let e = sim.entity(id).unwrap();
            // k=9 lands exactly (y reaches 0): the ground clamp zeroes vy.
            let expected_v = if k < 9 { 5.0 - k as f32 } else { 0.0 };
            let expected_y = 0.1 * (1..=k).map(|i| 5.0 - i as f32).sum::<f32>();
            assert!((e.velocity.y - expected_v).abs() < 1e-5, "k={k} vy {} vs {expected_v}", e.velocity.y);
            assert!((e.position.y - expected_y.max(0.0)).abs() < 1e-4, "k={k} y {} vs {expected_y}", e.position.y);
            if k == 9 {
                assert!(e.grounded, "lands grounded at tick 9");
            }
            apex = apex.max(e.position.y);
        }
        assert!((apex - 1.0).abs() < 1e-5, "apex {apex} (closed form 1.0 m)");
    }

    #[test]
    fn water_recurrence_matches_closed_form() {
        // Submerged, ungrounded: v = 0.92*(v - g*0.15*dt) per tick
        // (friction 1.0 in cfg), fixed point -1.725 m/s at dt=0.1, g=10.
        let mut sim = Simulation::new(cfg());
        sim.add_water_region(Aabb::new(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 3.0, 5.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 2.0, 0.0), 100.0).unwrap();
        let (mut v, mut y) = (0.0f32, 2.0f32);
        for n in 1..=20u32 {
            sim.step(&InputFrame::default()).unwrap();
            v = 0.92 * (v - 10.0 * 0.15 * 0.1);
            y += v * 0.1;
            let e = sim.entity(id).unwrap();
            assert!((e.velocity.y - v).abs() < 1e-4, "n={n} vy {} vs {v}", e.velocity.y);
            assert!((e.position.y - y).abs() < 1e-3, "n={n} y {} vs {y}", e.position.y);
        }
        // Swim-up tick: drag/gravity applied, then v.y forced to 2.5.
        sim.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        assert!((sim.entity(id).unwrap().velocity.y - 2.5).abs() < 1e-5, "swim-up sets 2.5");
        // Next free tick follows the recurrence again from 2.5.
        sim.step(&InputFrame::default()).unwrap();
        let expected = 0.92 * (2.5 - 10.0 * 0.15 * 0.1);
        assert!((sim.entity(id).unwrap().velocity.y - expected).abs() < 1e-4);
    }

    #[test]
    fn water_slow_sink_and_swim_up() {
        fn falling_sim(with_water: bool) -> (Simulation, EntityId) {
            let mut sim = Simulation::new(EngineConfig { gravity: 10.0, friction: 1.0, ..cfg() });
            if with_water {
                sim.add_water_region(Aabb::new(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 3.0, 5.0))).unwrap();
            }
            let id = sim.spawn(Vec3::new(0.0, 5.0, 0.0), 100.0).unwrap();
            (sim, id)
        }
        let (mut air, air_id) = falling_sim(false);
        let (mut wet, wet_id) = falling_sim(true);
        // 10 ticks: the wet entity enters the surface (y=3) around
        // tick 5 and then sinks slowly; the air entity hits ground.
        for _ in 0..10 {
            air.step(&InputFrame::default()).unwrap();
            wet.step(&InputFrame::default()).unwrap();
        }
        assert!(
            wet.entity(wet_id).unwrap().position.y > air.entity(air_id).unwrap().position.y,
            "water must slow the fall: wet={} air={}",
            wet.entity(wet_id).unwrap().position.y,
            air.entity(air_id).unwrap().position.y
        );
        assert_eq!(wet.water_surface_at(0.0, 1.0, 0.0), Some(3.0));
        assert_eq!(wet.water_surface_at(0.0, 5.0, 0.0), None);
        // Swim up: holding jump while submerged sets upward velocity
        // and gains height over ticks.
        let y_before = wet.entity(wet_id).unwrap().position.y;
        for _ in 0..5 {
            wet.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        }
        assert!(wet.entity(wet_id).unwrap().position.y > y_before, "swim-up should gain height");
        // Shallow bottom: lands and grounds normally.
        let mut sim = Simulation::new(EngineConfig { gravity: 10.0, friction: 1.0, ..cfg() });
        sim.add_water_region(Aabb::new(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 1.0, 5.0))).unwrap();
        let id = sim.spawn(Vec3::new(0.0, 0.5, 0.0), 100.0).unwrap();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(sim.entity(id).unwrap().position.y, 0.0);
        assert!(sim.entity(id).unwrap().grounded);
    }

    #[test]
    fn environment_matches_python_oracle() {
        // Independent differential: tools/environment_oracle.py
        // reimplements trampling, water buoyancy and collider
        // destruction/debris from spec. Regenerate with
        // `python3 tools/environment_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/environment_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("environment fixture {}: {e}", path.display()));
        enum Scen {
            Trample {
                plants: Vec<(u64, Vec3, f32, f32)>,
                walkers: Vec<(u64, Vec3)>,
                runs: Vec<(u64, usize, usize, Vec3)>,
                states: Vec<(usize, u64, f32, bool)>,
            },
            Water {
                region: crate::math::Aabb,
                start: Vec3,
                jumps: std::collections::HashSet<usize>,
                states: Vec<(Vec3, Vec3, bool)>,
            },
            Destroy {
                collider: crate::math::Aabb,
                health: f32,
                damages: Vec<(usize, f32)>,
                dstates: Vec<(usize, f32, usize)>,
                dbodies: std::collections::HashMap<(usize, u64), (Vec3, Vec3)>,
            },
        }
        let mut scenarios: Vec<Scen> = Vec::new();
        let mut cur: Option<Scen> = None;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "scenario" => {
                    if let Some(s) = cur.take() {
                        scenarios.push(s);
                    }
                    cur = Some(match t[1] {
                        "trample" => Scen::Trample { plants: Vec::new(), walkers: Vec::new(), runs: Vec::new(), states: Vec::new() },
                        "water" => Scen::Water {
                            region: crate::math::Aabb::new(Vec3::ZERO, Vec3::ZERO),
                            start: Vec3::ZERO,
                            jumps: std::collections::HashSet::new(),
                            states: Vec::new(),
                        },
                        "destroy" => Scen::Destroy {
                            collider: crate::math::Aabb::new(Vec3::ZERO, Vec3::ZERO),
                            health: 0.0,
                            damages: Vec::new(),
                            dstates: Vec::new(),
                            dbodies: std::collections::HashMap::new(),
                        },
                        other => panic!("unknown scenario {other}"),
                    });
                }
                "plant" => {
                    let v: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Trample { plants, .. }) = &mut cur {
                        plants.push((t[1].parse().unwrap(), Vec3::new(v[0], v[1], v[2]), v[3], v[4]));
                    }
                }
                "walker" => {
                    let v: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Trample { walkers, .. }) = &mut cur {
                        walkers.push((t[1].parse().unwrap(), Vec3::new(v[0], v[1], v[2])));
                    }
                }
                "run" => {
                    if let Some(Scen::Trample { runs, .. }) = &mut cur {
                        runs.push((
                            t[1].parse().unwrap(),
                            t[2].parse().unwrap(),
                            t[3].parse().unwrap(),
                            Vec3::new(t[4].parse().unwrap(), t[5].parse().unwrap(), t[6].parse().unwrap()),
                        ));
                    }
                }
                "region" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Water { region, .. }) = &mut cur {
                        *region = crate::math::Aabb::new(Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]));
                    }
                }
                "collider" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Destroy { collider, health, .. }) = &mut cur {
                        *collider = crate::math::Aabb::new(Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]));
                        *health = v[6];
                    }
                }
                "damage" => {
                    if let Some(Scen::Destroy { damages, .. }) = &mut cur {
                        damages.push((t[1].parse().unwrap(), t[2].parse().unwrap()));
                    }
                }
                "jump" => {
                    if let Some(Scen::Water { jumps, .. }) = &mut cur {
                        jumps.insert(t[1].parse().unwrap());
                    }
                }
                "start" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Water { start, .. }) = &mut cur {
                        *start = Vec3::new(v[0], v[1], v[2]);
                    }
                }
                "state" => match &mut cur {
                    Some(Scen::Trample { states, .. }) => {
                        states.push((
                            t[1].parse().unwrap(),
                            t[2].parse().unwrap(),
                            t[3].parse().unwrap(),
                            t[4] == "1",
                        ));
                    }
                    Some(Scen::Water { states, .. }) => {
                        let v: Vec<f32> = t[2..8].iter().map(|x| x.parse().unwrap()).collect();
                        states.push((Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5]), t[8] == "1"));
                    }
                    _ => panic!("state outside trample/water"),
                },
                "dstate" => {
                    if let Some(Scen::Destroy { dstates, .. }) = &mut cur {
                        dstates.push((t[1].parse().unwrap(), t[2].parse().unwrap(), t[3].parse().unwrap()));
                    }
                }
                "dbody" => {
                    let v: Vec<f32> = t[3..].iter().map(|x| x.parse().unwrap()).collect();
                    if let Some(Scen::Destroy { dbodies, .. }) = &mut cur {
                        dbodies.insert(
                            (t[1].parse().unwrap(), t[2].parse().unwrap()),
                            (Vec3::new(v[0], v[1], v[2]), Vec3::new(v[3], v[4], v[5])),
                        );
                    }
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        if let Some(s) = cur.take() {
            scenarios.push(s);
        }
        assert_eq!(scenarios.len(), 3);

        // --- trampling (walker2 is the player; walker1 stands) ---
        if let Scen::Trample { plants, walkers, runs, states } = &scenarios[0] {
            let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..Default::default() });
            // Spawn fixture-walker2 first so InputFrame accel drives it.
            let w2 = walkers.iter().find(|(id, _)| *id == 2).unwrap().1;
            let w1 = walkers.iter().find(|(id, _)| *id == 1).unwrap().1;
            sim.spawn(w2, 100.0).unwrap();
            sim.spawn(w1, 100.0).unwrap();
            let mut pids = Vec::new();
            for (pid, pos, r, h) in plants {
                let kind = if *pid == 3 { VegetationKind::Tree } else { VegetationKind::Bush };
                pids.push(sim.spawn_vegetation(kind, *pos, *r, *h).unwrap());
            }
            let mut si = 0usize;
            for tick in 0..300usize {
                let mut acc = Vec3::ZERO;
                for (wid, frm, to, a) in runs {
                    if *wid == 2 && tick >= *frm && tick < *to {
                        acc = *a;
                    }
                }
                sim.step(&InputFrame { accel: acc, ..Default::default() }).unwrap();
                for pid in &pids {
                    let (_t, epid, ehealth, ealive) = states[si];
                    si += 1;
                    assert_eq!(*pid, epid);
                    match sim.vegetation_item(*pid) {
                        Some(v) => {
                            assert!(ealive, "tick {tick} plant {pid} should be destroyed");
                            assert!(
                                (v.health - ehealth).abs() <= 1e-4,
                                "tick {tick} plant {pid} health {} vs oracle {}",
                                v.health,
                                ehealth
                            );
                        }
                        None => assert!(!ealive, "tick {tick} plant {pid} should be alive"),
                    }
                }
            }
        }

        // --- water buoyancy ---
        if let Scen::Water { region, start, jumps, states } = &scenarios[1] {
            let mut sim = Simulation::new(EngineConfig {
                gravity: 9.81,
                friction: 1.0,
                ground_y: -100.0,
                ..Default::default()
            });
            sim.add_water_region(*region).unwrap();
            let id = sim.spawn(*start, 100.0).unwrap();
            for (tick, (op, ov, og)) in states.iter().enumerate() {
                sim.step(&InputFrame { jump: jumps.contains(&tick), ..Default::default() }).unwrap();
                let e = sim.entity(id).unwrap();
                assert_eq!(e.grounded, *og, "water tick {tick} grounded");
                assert!(
                    (e.position - *op).length() <= 3e-3,
                    "water tick {tick} pos {:?} vs oracle {:?}",
                    e.position,
                    op
                );
                assert!(
                    (e.velocity - *ov).length() <= 3e-3,
                    "water tick {tick} vel {:?} vs oracle {:?}",
                    e.velocity,
                    ov
                );
            }
        }

        // --- destruction + debris ---
        if let Scen::Destroy { collider, health, damages, dstates, dbodies } = &scenarios[2] {
            let mut sim = Simulation::new(EngineConfig::default());
            let idx = sim.add_collider(*collider).unwrap();
            sim.set_collider_health(idx, *health).unwrap();
            for tick in 0..400usize {
                for (dtick, amt) in damages {
                    if *dtick == tick {
                        sim.damage_collider(idx, *amt).unwrap();
                    }
                }
                sim.step(&InputFrame::default()).unwrap();
                let (etick, ehealth, enb) = dstates[tick];
                assert_eq!(etick, tick);
                let got_health = sim.collider_health(0).unwrap_or(-1.0);
                assert!(
                    (got_health - ehealth).abs() <= 1e-6,
                    "destroy tick {tick} health {got_health} vs oracle {ehealth}"
                );
                assert_eq!(sim.bodies().len(), enb, "destroy tick {tick} debris count");
                for b in sim.bodies() {
                    let (op, ov) = dbodies[&(tick, b.id)];
                    assert!(
                        (b.position - op).length() <= 5e-3 && (b.velocity - ov).length() <= 5e-3,
                        "destroy tick {tick} body {} pos {:?}/{:?} vel {:?}/{:?}",
                        b.id,
                        b.position,
                        op,
                        b.velocity,
                        ov
                    );
                }
            }
        }
    }

    #[test]
    fn vegetation_trample_and_api_damage() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let walker = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let bush = sim.spawn_vegetation(VegetationKind::Bush, Vec3::ZERO, 1.0, 10.0).unwrap();
        let tree = sim.spawn_vegetation(VegetationKind::Tree, Vec3::new(20.0, 0.0, 0.0), 0.5, 30.0).unwrap();
        // Entity standing in the bush tramples it (10/s, dt=0.1 -> 1/tick).
        sim.step(&InputFrame::default()).unwrap();
        assert_eq!(sim.vegetation_item(bush).unwrap().health, 9.0);
        for _ in 0..9 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert!(sim.vegetation_item(bush).is_none());
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::VegetationDestroyed { id } if id == bush)));
        assert!(sim.vegetation_item(tree).is_some());
        // API damage + errors.
        assert!(!sim.damage_vegetation(tree, 10.0).unwrap());
        assert_eq!(sim.vegetation_item(tree).unwrap().health, 20.0);
        assert!(sim.damage_vegetation(tree, 25.0).unwrap());
        assert!(sim.damage_vegetation(999, 1.0).is_err());
        assert!(sim.spawn_vegetation(VegetationKind::Bush, Vec3::ZERO, 0.0, 10.0).is_err());
        let _ = walker;
    }

    #[test]
    fn vehicle_tramples_vegetation_fast() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let player = sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let bush = sim.spawn_vegetation(VegetationKind::Bush, Vec3::new(0.0, 0.0, -3.0), 1.0, 10.0).unwrap();
        let vid = sim.spawn_vehicle(Vec3::ZERO, 0.0, VehicleConfig::default()).unwrap();
        sim.enter_vehicle(player, vid).unwrap();
        // Drive -Z through the bush at z=-3 (50/s trample once overlapping).
        for _ in 0..60 {
            sim.step(&InputFrame { vehicle_throttle: 1.0, ..Default::default() }).unwrap();
        }
        assert!(sim.vegetation_item(bush).is_none(), "vehicle should trample the bush away");
    }

    #[test]
    fn environment_state_survives_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        let idx = sim.add_collider(Aabb::new(Vec3::new(5.0, 0.0, -1.0), Vec3::new(6.0, 2.0, 1.0))).unwrap();
        sim.set_collider_health(idx, 25.0).unwrap();
        sim.damage_collider(idx, 10.0).unwrap();
        sim.add_water_region(Aabb::new(Vec3::new(-5.0, 0.0, -5.0), Vec3::new(5.0, 2.0, 5.0))).unwrap();
        let bush = sim.spawn_vegetation(VegetationKind::Bush, Vec3::new(1.0, 0.0, 1.0), 1.0, 10.0).unwrap();
        sim.damage_vegetation(bush, 3.0).unwrap();
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.collider_health, vec![15.0]);
        assert_eq!(restored.waters.len(), 1);
        assert_eq!(restored.vegetation[0].health, 7.0);
        let mut sim_b = restored.restore();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
    }

    #[test]
    fn spin_state_survives_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let body_id = sim.spawn_body(Vec3::ZERO, Vec3::new(1.0, 0.0, 0.0), 0.5, 1.0, 0.0, 0.5).unwrap();
        sim.apply_angular_impulse(body_id, Vec3::new(0.0, 0.3, 0.0)).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert!(restored.bodies[0].angular_velocity.y > 0.0);
        assert_ne!(restored.bodies[0].orientation, [0.0, 0.0, 0.0, 1.0]);
        let mut sim_b = restored.restore();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
        assert_eq!(
            sim.apply_angular_impulse(999, Vec3::ZERO),
            Err(SimError::UnknownEntity(999))
        );
    }

    #[test]
    fn sleeping_body_wakes_on_impulse_and_fast_collision() {
        let mut sim = Simulation::new(EngineConfig { gravity: 10.0, friction: 1.0, ..cfg() });
        let sleeper = sim.spawn_body(Vec3::new(0.0, 0.5, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.bodies[0].sleeping = true;
        // Angular impulse wakes.
        sim.apply_angular_impulse(sleeper, Vec3::new(0.0, 0.0, 0.1)).unwrap();
        assert!(!sim.rigid_body(sleeper).unwrap().sleeping);
        // Re-sleep manually: linear impulse wakes and moves it next step.
        sim.bodies[0].sleeping = true;
        sim.apply_impulse(sleeper, Vec3::new(2.0, 3.0, 0.0)).unwrap();
        assert!(!sim.rigid_body(sleeper).unwrap().sleeping);
        let y0 = sim.rigid_body(sleeper).unwrap().position.y;
        sim.step(&InputFrame::default()).unwrap();
        assert!(sim.rigid_body(sleeper).unwrap().position.y >= y0);

        // Fast collision wakes the sleeper and shoves it.
        let mut sim = Simulation::new(EngineConfig { gravity: 10.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.9, 1.0).unwrap();
        sim.bodies[0].sleeping = true;
        sim.bodies[0].position = Vec3::new(0.0, 0.5, 0.0);
        let b = sim.spawn_body(Vec3::new(-3.0, 0.5, 0.0), Vec3::new(5.0, 0.0, 0.0), 0.5, 1.0, 0.9, 1.0).unwrap();
        let _ = b;
        for _ in 0..60 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert!(!sim.rigid_body(a).unwrap().sleeping);
        assert!(sim.rigid_body(a).unwrap().position.x > 0.2, "sleeper should be knocked: {:?}", sim.rigid_body(a).unwrap().position);
        assert!(sim.events().iter().any(|e| e.kind == EventKind::BodyWoke));
    }

    #[test]
    fn distance_joint_constrains_and_validates() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        assert!(sim.add_distance_joint(a, a, 2.0, 1.0).is_err());
        assert!(sim.add_distance_joint(a, 999, 2.0, 1.0).is_err());
        assert!(sim.add_distance_joint(a, b, 0.0, 1.0).is_err());
        assert!(sim.add_distance_joint(a, b, 2.0, 1.5).is_err());
        let jid = sim.add_distance_joint(a, b, 2.0, 1.0).unwrap();
        for _ in 0..10 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        let dist = (pb - pa).length();
        assert!((dist - 2.0).abs() < 0.05, "joint should reach rest length: dist={dist}");
        sim.remove_distance_joint(jid).unwrap();
        assert!(sim.remove_distance_joint(jid).is_err());
        // Without the joint, an impulse separates them freely.
        sim.apply_impulse(b, Vec3::new(3.0, 0.0, 0.0)).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        assert!((pb - pa).length() > 2.05);
    }

    #[test]
    fn joint_and_sleep_state_survive_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(3.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_distance_joint(a, b, 2.5, 0.5).unwrap();
        sim.bodies[0].sleeping = true;
        sim.bodies[0].sleep_timer = 0.25;
        sim.step(&InputFrame::default()).unwrap();
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.joints.len(), 1);
        let mut sim_b = restored.restore();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
    }

    #[test]
    fn ball_socket_joint_pulls_anchors_together() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(3.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        // Anchors offset from centres: world anchors start 3 + (0.5) - (-0.5)?? a_anchor=(0.5,0,0) -> (0.5,0,0); b_anchor=(-0.5,0,0) -> (2.5,0,0); gap 2.
        let jid = sim
            .add_ball_socket_joint(a, b, Vec3::new(0.5, 0.0, 0.0), Vec3::new(-0.5, 0.0, 0.0), 1.0)
            .unwrap();
        assert!(sim.add_ball_socket_joint(a, 999, Vec3::ZERO, Vec3::ZERO, 1.0).is_err());
        assert!(sim.add_ball_socket_joint(a, b, Vec3::ZERO, Vec3::ZERO, 0.0).is_err());
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        let gap = (pb + Vec3::new(-0.5, 0.0, 0.0)) - (pa + Vec3::new(0.5, 0.0, 0.0));
        assert!(gap.length() < 0.05, "anchors should coincide: gap={gap:?} pa={pa:?} pb={pb:?}");
        sim.remove_ball_socket_joint(jid).unwrap();
        assert!(sim.remove_ball_socket_joint(jid).is_err());
    }

    #[test]
    fn spring_joint_pulls_and_damps_to_rest() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(6.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_spring_joint(a, b, 2.0, 40.0, 8.0).unwrap();
        assert!(sim.add_spring_joint(a, b, 2.0, 0.0, 1.0).is_err());
        for _ in 0..300 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        let dist = (pb - pa).length();
        assert!((dist - 2.0).abs() < 0.3, "damped spring should settle near rest: dist={dist}");
        // Compressed spring pushes apart.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_spring_joint(a, b, 3.0, 40.0, 8.0).unwrap();
        for _ in 0..20 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        assert!((pb - pa).length() > 1.4, "compressed spring should push apart: {}", (pb - pa).length());
    }

    #[test]
    fn hinge_joint_locks_perpendicular_spin() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        assert!(sim
            .add_hinge_joint(a, b, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 1.0)
            .is_err());
        // Hinge axis = X. Anchor at centres: a at origin, b offset -1 in x local.
        sim.add_hinge_joint(a, b, Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 1.0)
            .unwrap();
        // Spin both about Z (perpendicular to hinge axis X): relative
        // perpendicular angular velocity should be removed.
        sim.apply_angular_impulse(a, Vec3::new(0.0, 0.0, 0.4)).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        let wa = sim.rigid_body(a).unwrap().angular_velocity;
        let wb = sim.rigid_body(b).unwrap().angular_velocity;
        let rel_perp_z = wb.z - wa.z;
        assert!(rel_perp_z.abs() < 0.5, "hinge should lock perpendicular spin: wa={wa:?} wb={wb:?}");
        // World anchors coincide (centres need not).
        let (ba, bb) = (sim.rigid_body(a).unwrap(), sim.rigid_body(b).unwrap());
        let anchor_a_world = ba.position;
        let anchor_b_world =
            bb.position + crate::physics::rotate_vec(bb.orientation, Vec3::new(-1.0, 0.0, 0.0));
        assert!(
            (anchor_a_world - anchor_b_world).length() < 0.05,
            "hinge anchors coincide: {anchor_a_world:?} vs {anchor_b_world:?}"
        );
        assert!(sim.remove_hinge_joint(999).is_err());
    }

    #[test]
    fn new_joint_types_survive_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let c = sim.spawn_body(Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_ball_socket_joint(a, b, Vec3::new(0.5, 0.0, 0.0), Vec3::ZERO, 0.5).unwrap();
        sim.add_spring_joint(b, c, 1.5, 30.0, 4.0).unwrap();
        sim.add_hinge_joint(a, c, Vec3::ZERO, Vec3::new(-2.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0), 0.5)
            .unwrap();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.ball_sockets.len(), 1);
        assert_eq!(restored.springs.len(), 1);
        assert_eq!(restored.hinges.len(), 1);
        // Shared joint id counter must not collide after restore.
        let mut sim_b = restored.restore();
        let new_id = sim_b.add_spring_joint(a, b, 1.0, 10.0, 1.0).unwrap();
        assert!(new_id > 3, "restored joint ids must continue: {new_id}");
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            // sim_b has one extra spring; only compare restored-vs-continuation via fresh restore:
            let _ = sim_b.step(&InputFrame::default());
        }
    }

    #[test]
    fn breakable_distance_joint_breaks_under_load() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(10.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        // Tiny max force: impulse needed (~error 8 * stiff 1 * reduced mass 0.5 / dt 0.1 = 40) breaks it.
        let jid = sim.add_breakable_distance_joint(a, b, 2.0, 1.0, 1.0).unwrap();
        sim.step(&InputFrame::default()).unwrap();
        assert!(sim.joints().is_empty(), "joint should have broken");
        assert!(sim.events().iter().any(|e| matches!(e.kind, EventKind::JointBroken { joint } if joint == jid)));
        // Bodies stay apart (no correction applied on the breaking tick).
        let pa = sim.rigid_body(a).unwrap().position;
        let pb = sim.rigid_body(b).unwrap().position;
        assert!((pb - pa).length() > 9.0);
        // Strong joint holds.
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_breakable_distance_joint(a, b, 2.0, 1.0, 1_000_000.0).unwrap();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(sim.joints().len(), 1);
        assert!(sim.add_breakable_distance_joint(a, b, 2.0, 1.0, 0.0).is_err());
    }

    #[test]
    fn hinge_motor_drives_relative_spin_to_target() {
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(1.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let jid = sim
            .add_hinge_joint(a, b, Vec3::ZERO, Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), 0.5)
            .unwrap();
        assert!(sim.set_hinge_motor(999, Some(1.0)).is_err());
        assert!(sim.set_hinge_motor(jid, Some(f32::NAN)).is_err());
        sim.set_hinge_motor(jid, Some(3.0)).unwrap();
        for _ in 0..30 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let wa = sim.rigid_body(a).unwrap().angular_velocity;
        let wb = sim.rigid_body(b).unwrap().angular_velocity;
        let rel_x = wb.x - wa.x;
        assert!((rel_x - 3.0).abs() < 0.3, "motor should drive rel wx to 3: wa={wa:?} wb={wb:?}");
        // Clearing the motor leaves spin free (no drive back to zero).
        sim.set_hinge_motor(jid, None).unwrap();
        let before = sim.rigid_body(b).unwrap().angular_velocity.x
            - sim.rigid_body(a).unwrap().angular_velocity.x;
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let after = sim.rigid_body(b).unwrap().angular_velocity.x
            - sim.rigid_body(a).unwrap().angular_velocity.x;
        assert!((after - before).abs() < 0.05);
    }

    #[test]
    fn motor_and_breakable_state_survive_snapshot_roundtrip() {
        use crate::snapshot::Snapshot;
        let mut sim = Simulation::new(EngineConfig { gravity: 0.0, friction: 1.0, ..cfg() });
        let a = sim.spawn_body(Vec3::ZERO, Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let b = sim.spawn_body(Vec3::new(2.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        let c = sim.spawn_body(Vec3::new(4.0, 0.0, 0.0), Vec3::ZERO, 0.5, 1.0, 0.0, 1.0).unwrap();
        sim.add_breakable_distance_joint(a, b, 2.0, 0.5, 500.0).unwrap();
        let hj = sim
            .add_hinge_joint(b, c, Vec3::ZERO, Vec3::new(-2.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), 0.5)
            .unwrap();
        sim.set_hinge_motor(hj, Some(2.0)).unwrap();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let snap = Snapshot::capture(&sim);
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
        assert_eq!(restored.joints[0].max_force, Some(500.0));
        assert_eq!(restored.hinges[0].motor_target_rate, Some(2.0));
        let mut sim_b = restored.restore();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
            sim_b.step(&InputFrame::default()).unwrap();
        }
        assert_eq!(Snapshot::capture(&sim), Snapshot::capture(&sim_b));
    }

    #[test]
    fn non_finite_input_rejected_without_advancing_tick() {
        let mut sim = Simulation::new(cfg());
        sim.spawn(Vec3::ZERO, 100.0).unwrap();
        assert_eq!(
            sim.step(&InputFrame { accel: Vec3::new(f32::INFINITY, 0.0, 0.0), ..Default::default() }),
            Err(SimError::NonFiniteInput)
        );
        assert_eq!(sim.tick(), 0);
    }
}
