//! Deterministic first-person camera math (presentation-side, but
//! fully specified and replayable from an input stream).
//!
//! The rig keeps *target* yaw/pitch (from mouse input) and *smoothed*
//! yaw/pitch (used for rendering). Movement direction in the app uses
//! the target yaw for responsiveness; the camera view uses the
//! smoothed angles. All updates are plain `f32` arithmetic on explicit
//! `dt` inputs — no wall clock — so identical input sequences produce
//! identical trajectories, covered by the tests below.
//!
//! On top of the base smoothing the rig carries two transient view
//! offsets, both part of the rig state (hence of `PartialEq` and of
//! any trajectory comparison) and both zero unless driven:
//!
//! - **Recoil** (`add_recoil` / `recoil`): an impulse added to the
//!   pitch/yaw view offsets, decaying exponentially with a
//!   configurable half-life via `0.5.powf(dt / half_life)`, so the
//!   decay depends only on total elapsed `dt`, not on the tick rate.
//! - **Trauma shake** (`add_trauma` / `shake_offset` / `trauma`):
//!   trauma accumulates in `[0, 1]` and decays linearly per second.
//!   The shake offset is `trauma²` times a per-axis maximum times
//!   noise in `[-1, 1)` drawn from the rig's own seeded SplitMix64
//!   (`crate::rng::Rng`) — never wall-clock or thread RNG. Same seed
//!   plus same call sequence reproduces identical offsets.
//!
//! [`CameraRig::yaw`] / [`CameraRig::pitch`] remain the smoothed base
//! angles (no recoil/shake); [`CameraRig::view_yaw`] /
//! [`CameraRig::view_pitch`] and [`CameraRig::forward`] include the
//! offsets, so rendering that uses `forward()` picks them up with no
//! change, while movement/body code reading `yaw()` is unaffected.
//!
//! [`CameraStepInput`] bundles one tick's inputs (mouse, recoil and
//! trauma impulses, `dt`, speed, grounded) for [`CameraRig::step`];
//! [`CameraRecorder`] appends those per tick and replays them into a
//! fresh rig constructed with the same config and seed, reproducing
//! the exact output trajectory.

use crate::math::Vec3;
use crate::rng::Rng;
use std::f32::consts::{PI, TAU};

/// Default recoil half-life in seconds (see
/// [`CameraConfig::recoil_half_life_secs`]).
const DEFAULT_RECOIL_HALF_LIFE_SECS: f32 = 0.15;
/// Default linear trauma decay per second (see
/// [`CameraConfig::trauma_decay_per_sec`]).
const DEFAULT_TRAUMA_DECAY_PER_SEC: f32 = 0.8;
/// Default landing dip in radians (see
/// [`CameraConfig::landing_dip_rad`]).
const DEFAULT_LANDING_DIP_RAD: f32 = 0.035;
/// Default maximum pitch shake in radians at trauma 1 (see
/// [`CameraConfig::shake_max_pitch_rad`]).
const DEFAULT_SHAKE_MAX_PITCH_RAD: f32 = 0.06;
/// Default maximum yaw shake in radians at trauma 1 (see
/// [`CameraConfig::shake_max_yaw_rad`]).
const DEFAULT_SHAKE_MAX_YAW_RAD: f32 = 0.06;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraConfig {
    /// Radians per mouse count.
    pub sensitivity: f32,
    /// Absolute pitch limit in radians.
    pub pitch_limit: f32,
    /// Exponential smoothing time constant in seconds (> 0).
    pub smoothing_tau: f32,
    /// Eye height above the entity feet position.
    pub eye_height: f32,
    /// Base vertical FOV in degrees.
    pub base_fov_deg: f32,
    /// Extra FOV at/above the reference speed, in degrees.
    pub fov_speed_bonus_deg: f32,
    /// Horizontal speed (m/s) at which the full FOV bonus applies.
    pub fov_reference_speed: f32,
    /// Vertical head-bob amplitude in metres at full speed factor.
    pub bob_amplitude: f32,
    /// Bob phase advance per metre travelled (rad/m).
    pub bob_frequency: f32,
    /// Recoil half-life in seconds (> 0): every `recoil_half_life_secs`
    /// of simulated time the recoil offset halves, via
    /// `0.5.powf(dt / half_life)` in `update` (tick-rate independent).
    /// Non-positive or non-finite values fall back to the default
    /// (0.15 s) when the rig samples the config.
    pub recoil_half_life_secs: f32,
    /// Linear trauma decay per second: `trauma -= rate * dt`, clamped
    /// at 0, so trauma 1.0 reaches 0 after `1 / rate` seconds of
    /// simulated time. `0.0` disables decay; negative values clamp to
    /// 0; non-finite values fall back to the default (0.8/s).
    pub trauma_decay_per_sec: f32,
    /// Maximum pitch shake offset in radians at trauma 1 (the actual
    /// offset is `trauma² * this * noise`, noise in `[-1, 1)`).
    /// Negative values clamp to 0; non-finite values disable shake
    /// on that axis.
    pub shake_max_pitch_rad: f32,
    /// Maximum yaw shake offset in radians at trauma 1 (see
    /// `shake_max_pitch_rad`).
    pub shake_max_yaw_rad: f32,
    /// Landing dip magnitude in radians: on a grounded
    /// transition (airborne -> grounded) the rendered pitch is
    /// pushed down by this amount, decaying with the recoil
    /// half-life. Negative values clamp to 0; non-finite
    /// values disable the dip.
    pub landing_dip_rad: f32,
}

impl Default for CameraConfig {
    fn default() -> Self {
        Self {
            sensitivity: 0.0025,
            pitch_limit: 1.4,
            smoothing_tau: 0.08,
            eye_height: 1.6,
            base_fov_deg: 75.0,
            fov_speed_bonus_deg: 6.0,
            fov_reference_speed: 8.0,
            bob_amplitude: 0.05,
            bob_frequency: 1.2,
            recoil_half_life_secs: DEFAULT_RECOIL_HALF_LIFE_SECS,
            trauma_decay_per_sec: DEFAULT_TRAUMA_DECAY_PER_SEC,
            shake_max_pitch_rad: DEFAULT_SHAKE_MAX_PITCH_RAD,
            shake_max_yaw_rad: DEFAULT_SHAKE_MAX_YAW_RAD,
            landing_dip_rad: DEFAULT_LANDING_DIP_RAD,
        }
    }
}

/// Attachment sockets on the first-person viewmodel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewmodelSocket {
    /// Barrel tip.
    Muzzle,
    /// Under-receiver grip/hand position.
    Grip,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CameraRig {
    config: CameraConfig,
    target_yaw: f32,
    target_pitch: f32,
    yaw: f32,
    pitch: f32,
    fov_deg: f32,
    bob_phase: f32,
    bob_strength: f32,
    recoil_pitch: f32,
    recoil_yaw: f32,
    trauma: f32,
    shake_pitch: f32,
    shake_yaw: f32,
    /// Current landing-dip offset (radians, >= 0; subtracted from
    /// the rendered pitch). Set on airborne->grounded transitions.
    land_dip: f32,
    prev_grounded: bool,
    rng: Rng,
}

fn wrap_angle(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

impl Default for CameraRig {
    fn default() -> Self {
        Self::new(CameraConfig::default())
    }
}

impl CameraRig {
    /// Seed used by [`CameraRig::new`] / [`CameraRig::default`] for the
    /// rig-owned shake RNG. Deterministic replays that use trauma
    /// shake should construct both rigs with the same explicit seed
    /// via [`CameraRig::with_seed`] rather than relying on this.
    pub const DEFAULT_SEED: u64 = 0;

    pub fn new(config: CameraConfig) -> Self {
        Self::with_seed(config, Self::DEFAULT_SEED)
    }

    /// Construct a rig whose trauma-shake RNG (SplitMix64) starts at
    /// `seed`. Same seed + same call sequence => identical shake (and
    /// identical everything else); a different seed diverges as soon
    /// as shake is sampled while trauma > 0.
    pub fn with_seed(config: CameraConfig, seed: u64) -> Self {
        Self {
            fov_deg: config.base_fov_deg,
            config,
            target_yaw: 0.0,
            target_pitch: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            bob_phase: 0.0,
            bob_strength: 0.0,
            recoil_pitch: 0.0,
            recoil_yaw: 0.0,
            trauma: 0.0,
            shake_pitch: 0.0,
            shake_yaw: 0.0,
            land_dip: 0.0,
            // Start grounded so spawning on the ground does not dip.
            prev_grounded: true,
            rng: Rng::new(seed),
        }
    }

    /// Replace the shake RNG stream with a fresh SplitMix64 seeded by
    /// `seed`. Does not reset recoil/trauma/shake offsets: the next
    /// shake sample (next `add_trauma` with a positive amount, or next
    /// valid `update` while trauma > 0) draws from the new stream.
    pub fn reseed(&mut self, seed: u64) {
        self.rng = Rng::new(seed);
    }

    /// Replace the rig configuration (e.g. runtime settings). Current
    /// smoothed state is kept; the new parameters apply from the next
    /// `update`.
    pub fn set_config(&mut self, config: CameraConfig) {
        self.config = config;
    }

    pub fn config(&self) -> &CameraConfig {
        &self.config
    }

    pub fn target_yaw(&self) -> f32 {
        self.target_yaw
    }

    pub fn target_pitch(&self) -> f32 {
        self.target_pitch
    }

    /// Smoothed base yaw in `[-π, π)`, excluding recoil and shake
    /// offsets. Use [`CameraRig::view_yaw`] for the rendered angle.
    pub fn yaw(&self) -> f32 {
        self.yaw
    }

    /// Smoothed base pitch, excluding recoil and shake offsets.
    /// Use [`CameraRig::view_pitch`] for the rendered angle.
    pub fn pitch(&self) -> f32 {
        self.pitch
    }

    /// Current recoil view offset as `(pitch, yaw)` in radians. This
    /// is the unwrapped stored offset (a large yaw impulse may exceed
    /// ±π until it decays); [`CameraRig::view_yaw`] wraps the sum.
    pub fn recoil(&self) -> (f32, f32) {
        (self.recoil_pitch, self.recoil_yaw)
    }

    /// Current trauma level in `[0, 1]`.
    pub fn trauma(&self) -> f32 {
        self.trauma
    }

    /// Current trauma-shake view offset as `(pitch, yaw)` in radians:
    /// the most recent sample, `trauma² * max_axis * noise` with
    /// noise in `[-1, 1)`. Sampled on each valid `update` while
    /// trauma > 0 (and immediately by `add_trauma` with a positive
    /// amount); exactly `(0.0, 0.0)` whenever trauma is 0.
    pub fn shake_offset(&self) -> (f32, f32) {
        (self.shake_pitch, self.shake_yaw)
    }

    /// Rendered yaw: smoothed base yaw + recoil yaw + shake yaw,
    /// wrapped to `[-π, π)`.
    pub fn view_yaw(&self) -> f32 {
        wrap_angle(self.yaw + self.recoil_yaw + self.shake_yaw)
    }

    /// Rendered pitch: smoothed base pitch + recoil pitch + shake
    /// pitch. Not clamped to `pitch_limit` — the transient offsets
    /// are allowed to kick the view past the mouse-target limit
    /// while they decay.
    pub fn view_pitch(&self) -> f32 {
        self.pitch + self.recoil_pitch + self.shake_pitch - self.land_dip
    }

    pub fn fov_deg(&self) -> f32 {
        self.fov_deg
    }

    /// Feed one mouse-motion sample (counts). Yaw wraps to [-π, π);
    /// pitch is clamped to the configured limit.
    pub fn add_mouse(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.target_yaw = wrap_angle(self.target_yaw + dx * self.config.sensitivity);
        self.target_pitch = (self.target_pitch - dy * self.config.sensitivity)
            .clamp(-self.config.pitch_limit, self.config.pitch_limit);
    }

    /// Add a recoil impulse (radians) to the pitch/yaw view offsets.
    /// Impulses accumulate and are visible immediately via
    /// [`CameraRig::recoil`] / [`CameraRig::view_pitch`] /
    /// [`CameraRig::view_yaw`]; `update` decays them exponentially
    /// with the configured half-life (default 0.15 s):
    /// `offset *= 0.5.powf(dt / half_life)` per tick, which depends
    /// only on total elapsed time, not tick rate. A non-finite
    /// component is ignored on its own axis; the other axis still
    /// applies.
    pub fn add_recoil(&mut self, pitch_impulse: f32, yaw_impulse: f32) {
        if pitch_impulse.is_finite() {
            self.recoil_pitch += pitch_impulse;
        }
        if yaw_impulse.is_finite() {
            self.recoil_yaw += yaw_impulse;
        }
    }

    /// Add trauma (clamped to `[0, 1]`). A positive amount also
    /// samples a fresh shake offset immediately (see
    /// [`CameraRig::shake_offset`]), consuming two RNG draws (pitch,
    /// then yaw); `update` resamples on every tick while trauma > 0
    /// and decays trauma linearly (`trauma_decay_per_sec`, default
    /// 0.8/s). A negative amount reduces trauma without resampling —
    /// the stored shake is scaled by `(new/old)²` so it stays within
    /// the `trauma² * max` bound — and reaching 0 zeroes the shake.
    /// Zero and non-finite amounts are no-ops (no RNG draws).
    ///
    /// Deterministic: the shake stream comes solely from the rig's
    /// seeded SplitMix64, so equal seeds and equal call sequences
    /// give identical offsets.
    pub fn add_trauma(&mut self, amount: f32) {
        if !amount.is_finite() || amount == 0.0 {
            return;
        }
        let old = self.trauma;
        let new = (old + amount).clamp(0.0, 1.0);
        self.trauma = new;
        if new == 0.0 {
            self.shake_pitch = 0.0;
            self.shake_yaw = 0.0;
        } else if amount > 0.0 {
            self.sample_shake();
        } else if old > 0.0 {
            let scale = (new / old) * (new / old);
            self.shake_pitch *= scale;
            self.shake_yaw *= scale;
        }
    }

    /// Sanitized recoil half-life actually used for decay.
    fn recoil_half_life_secs(&self) -> f32 {
        let half = self.config.recoil_half_life_secs;
        if half.is_finite() && half > 0.0 {
            half
        } else {
            DEFAULT_RECOIL_HALF_LIFE_SECS
        }
    }

    /// Sanitized linear trauma decay per second actually used.
    fn trauma_decay_per_sec(&self) -> f32 {
        let rate = self.config.trauma_decay_per_sec;
        if rate.is_finite() {
            rate.max(0.0)
        } else {
            DEFAULT_TRAUMA_DECAY_PER_SEC
        }
    }

    fn landing_dip_rad(&self) -> f32 {
        let dip = self.config.landing_dip_rad;
        if dip.is_finite() {
            dip.max(0.0)
        } else {
            0.0
        }
    }

    /// Current landing-dip offset in radians (>= 0); the rendered
    /// pitch is reduced by this amount.
    pub fn land_dip(&self) -> f32 {
        self.land_dip
    }

    /// Sanitized per-axis shake maxima `(pitch, yaw)` actually used.
    fn shake_maxima(&self) -> (f32, f32) {
        let sanitize = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
        (
            sanitize(self.config.shake_max_pitch_rad),
            sanitize(self.config.shake_max_yaw_rad),
        )
    }

    /// Draw one shake sample at the current trauma: pitch then yaw,
    /// each `trauma² * max_axis * noise`, noise in `[-1, 1)` from the
    /// rig RNG. At trauma 0 the offset is exactly zero and no draws
    /// are consumed.
    fn sample_shake(&mut self) {
        if self.trauma <= 0.0 {
            self.shake_pitch = 0.0;
            self.shake_yaw = 0.0;
            return;
        }
        let amp = self.trauma * self.trauma;
        let (max_pitch, max_yaw) = self.shake_maxima();
        self.shake_pitch = amp * max_pitch * self.rng.range_f32(-1.0, 1.0);
        self.shake_yaw = amp * max_yaw * self.rng.range_f32(-1.0, 1.0);
    }

    /// Advance smoothing/FOV/bob by one frame.
    ///
    /// `horizontal_speed` is the entity's horizontal speed in m/s;
    /// `grounded` gates head-bob (and the speed factor feeding FOV/bob,
    /// so airborne time decays the effects instead of sustaining them).
    /// Also decays recoil (exponentially, `0.5.powf(dt / half_life)`)
    /// and trauma (linearly, `trauma_decay_per_sec * dt`), and
    /// resamples the shake offset while trauma > 0. Non-positive or
    /// non-finite `dt` is a complete no-op: no smoothing, no decay,
    /// and no RNG draws.
    pub fn update(&mut self, dt: f32, horizontal_speed: f32, grounded: bool) {
        if !(dt > 0.0) || !dt.is_finite() {
            return;
        }
        let tau = self.config.smoothing_tau.max(1e-4);
        let factor = 1.0 - (-dt / tau).exp();

        // Shortest-path yaw smoothing across the ±π seam.
        let yaw_delta = wrap_angle(self.target_yaw - self.yaw);
        self.yaw = wrap_angle(self.yaw + yaw_delta * factor);
        self.pitch += (self.target_pitch - self.pitch) * factor;

        let speed = if horizontal_speed.is_finite() {
            horizontal_speed.max(0.0)
        } else {
            0.0
        };
        let speed_factor = if grounded && self.config.fov_reference_speed > 0.0 {
            (speed / self.config.fov_reference_speed).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.bob_strength += (speed_factor - self.bob_strength) * factor;
        if grounded && speed > 0.01 {
            self.bob_phase += dt * speed * self.config.bob_frequency;
        }
        let target_fov = self.config.base_fov_deg + self.config.fov_speed_bonus_deg * self.bob_strength;
        self.fov_deg += (target_fov - self.fov_deg) * factor;

        // Recoil: tick-rate-independent exponential decay. Composing
        // per-tick factors `0.5.powf(dt_i / half_life)` multiplies to
        // (up to float rounding) `0.5.powf(total_dt / half_life)`, so
        // any dt partitioning of the same total time agrees.
        let recoil_factor = 0.5f32.powf(dt / self.recoil_half_life_secs());
        self.recoil_pitch *= recoil_factor;
        self.recoil_yaw *= recoil_factor;

        // Landing dip: decay like recoil; a fresh airborne ->
        // grounded transition re-arms it to the configured dip
        // (after decay, so the landing tick shows the full dip).
        self.land_dip *= recoil_factor;
        if grounded && !self.prev_grounded {
            self.land_dip = self.landing_dip_rad();
        }
        self.prev_grounded = grounded;

        // Trauma: linear decay, then resample shake at the decayed
        // trauma so the stored offset always satisfies
        // `|offset| <= trauma² * max_axis` for the current trauma.
        self.trauma = (self.trauma - self.trauma_decay_per_sec() * dt).max(0.0);
        if self.trauma > 0.0 {
            self.sample_shake();
        } else {
            self.shake_pitch = 0.0;
            self.shake_yaw = 0.0;
        }
    }

    /// Apply one recorded tick: mouse motion, then recoil impulse,
    /// then trauma impulse, then [`CameraRig::update`] with the
    /// tick's `dt`/speed/grounded — in that fixed order, which is
    /// part of the replay contract. Note `add_trauma` samples shake
    /// immediately, so a valid `update` in the same step resamples
    /// it once more; with an invalid `dt` the `update` part is a
    /// no-op but the mouse/impulse parts still apply.
    pub fn step(&mut self, input: CameraStepInput) {
        self.add_mouse(input.mouse_dx, input.mouse_dy);
        self.add_recoil(input.recoil_pitch, input.recoil_yaw);
        self.add_trauma(input.trauma_amount);
        self.update(input.dt, input.horizontal_speed, input.grounded);
    }

    /// Rendered forward direction (unit length by construction),
    /// using the view angles (smoothed base + recoil + shake).
    /// Convention: yaw=0, pitch=0 faces -Z; positive yaw turns right
    /// (toward +X); positive pitch looks up.
    pub fn forward(&self) -> Vec3 {
        let yaw = self.view_yaw();
        let pitch = self.view_pitch();
        Vec3::new(
            yaw.sin() * pitch.cos(),
            pitch.sin(),
            -yaw.cos() * pitch.cos(),
        )
    }

    /// Horizontal right direction (for movement basis and side bob).
    pub fn right_xz(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin())
    }

    /// Current bob offset: (side, vertical) in metres.
    pub fn bob_offset(&self) -> (f32, f32) {
        let side = self.bob_phase.cos() * self.config.bob_amplitude * 0.5 * self.bob_strength;
        let vertical = (self.bob_phase * 2.0).sin() * self.config.bob_amplitude * self.bob_strength;
        (side, vertical)
    }

    /// First-person viewmodel anchor offsets (metres, view space):
    /// right, up, forward from the eye.
    pub const VIEWMODEL_OFFSET: (f32, f32, f32) = (0.25, -0.22, 0.45);

    /// Rendered view basis `(forward, right, up)` from view yaw/pitch
    /// (includes recoil + shake through `forward()`/`view_yaw()`).
    fn view_basis(&self) -> (Vec3, Vec3, Vec3) {
        let f = self.forward();
        let vy = self.view_yaw();
        let r = Vec3::new(vy.cos(), 0.0, vy.sin());
        let u = r.cross(f).normalized();
        (f, r, u)
    }

    /// World position of the first-person viewmodel for a given eye
    /// position, following the rendered view angles (smoothed base +
    /// recoil + shake), so the weapon kicks/sways with the camera.
    pub fn viewmodel_position(&self, eye: Vec3) -> Vec3 {
        let (f, r, u) = self.view_basis();
        let (ox, oy, oz) = Self::VIEWMODEL_OFFSET;
        eye + r * ox + u * oy + f * oz
    }

    /// World position of a viewmodel attachment socket (view-space
    /// offset from the eye): the muzzle at the barrel tip and the grip.
    pub fn viewmodel_socket_position(&self, socket: ViewmodelSocket, eye: Vec3) -> Vec3 {
        let (f, r, u) = self.view_basis();
        let (ox, oy, oz) = match socket {
            // Receiver anchor + barrel tip local (0, 0.015, -0.62).
            ViewmodelSocket::Muzzle => (0.25, -0.205, -0.17),
            // Under the receiver.
            ViewmodelSocket::Grip => (0.25, -0.32, 0.30),
        };
        eye + r * ox + u * oy + f * oz
    }

    /// Eye position for a given entity feet position.
    pub fn eye_position(&self, feet: Vec3) -> Vec3 {
        let (side, vertical) = self.bob_offset();
        feet + Vec3::new(0.0, self.config.eye_height + vertical, 0.0) + self.right_xz() * side
    }
}

/// One tick of rig inputs: everything [`CameraRig::step`] needs —
/// the mouse sample and `update` arguments the rig has always taken,
/// plus this tick's recoil and trauma impulses. Plain data: the
/// unit of recording/replay (see [`CameraRecorder`]).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CameraStepInput {
    /// Mouse-motion counts this tick (`dx`).
    pub mouse_dx: f32,
    /// Mouse-motion counts this tick (`dy`).
    pub mouse_dy: f32,
    /// Frame time forwarded to `update` (seconds).
    pub dt: f32,
    /// Entity horizontal speed forwarded to `update` (m/s).
    pub horizontal_speed: f32,
    /// Grounded flag forwarded to `update`.
    pub grounded: bool,
    /// Recoil pitch impulse this tick (radians), via `add_recoil`.
    pub recoil_pitch: f32,
    /// Recoil yaw impulse this tick (radians), via `add_recoil`.
    pub recoil_yaw: f32,
    /// Trauma amount this tick, via `add_trauma`.
    pub trauma_amount: f32,
}

impl CameraStepInput {
    /// Input with only `dt`/speed/grounded set (no mouse motion, no
    /// recoil or trauma impulse).
    pub fn new(dt: f32, horizontal_speed: f32, grounded: bool) -> Self {
        Self {
            dt,
            horizontal_speed,
            grounded,
            ..Default::default()
        }
    }
}

/// One recorded tick: its sequential `tick` index (starting at 0)
/// plus the input applied on that tick.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraFrame {
    /// Sequential tick index assigned by [`CameraRecorder::record`].
    pub tick: u64,
    /// Input applied on this tick.
    pub input: CameraStepInput,
}

/// Minimal append-only recorder for camera replay. Record the
/// [`CameraStepInput`] of every tick (e.g. alongside the live
/// `rig.step(input)` call), then [`CameraRecorder::replay_into`]
/// reapplies the sequence to a fresh rig built with the same config
/// and seed, reproducing the identical output trajectory. The
/// recorder itself holds no rig state and does no I/O.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CameraRecorder {
    frames: Vec<CameraFrame>,
}

impl CameraRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Append one tick's input, assigning it the next sequential tick
    /// (0, 1, 2, …). Returns the assigned tick.
    pub fn record(&mut self, input: CameraStepInput) -> u64 {
        let tick = self.frames.len() as u64;
        self.frames.push(CameraFrame { tick, input });
        tick
    }

    /// Number of recorded frames.
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// Whether no frames have been recorded (or after `clear`).
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// All recorded frames, in tick order.
    pub fn frames(&self) -> &[CameraFrame] {
        &self.frames
    }

    /// Iterate recorded frames in tick order.
    pub fn iter(&self) -> impl Iterator<Item = &CameraFrame> {
        self.frames.iter()
    }

    /// Drop all frames; tick numbering restarts at 0.
    pub fn clear(&mut self) {
        self.frames.clear();
    }

    /// Replay every recorded input, in tick order, into `rig` via
    /// [`CameraRig::step`]. `rig` should be freshly constructed with
    /// the same config and seed as the rig that was recorded;
    /// replaying into a rig that has already advanced will generally
    /// not reproduce the original trajectory. Replaying an empty
    /// recorder is a no-op.
    pub fn replay_into(&self, rig: &mut CameraRig) {
        for frame in &self.frames {
            rig.step(frame.input);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    #[test]
    fn mouse_targets_and_pitch_clamp() {
        let mut rig = CameraRig::default();
        rig.add_mouse(400.0, -200.0); // 400*0.0025 = 1.0 rad right, 0.5 up
        assert!((rig.target_yaw() - 1.0).abs() < 1e-6);
        assert!((rig.target_pitch() - 0.5).abs() < 1e-6);
        rig.add_mouse(0.0, -100_000.0);
        assert_eq!(rig.target_pitch(), rig.config.pitch_limit);
        rig.add_mouse(0.0, 200_000.0);
        assert_eq!(rig.target_pitch(), -rig.config.pitch_limit);
        // Non-finite input is ignored.
        let (y, p) = (rig.target_yaw(), rig.target_pitch());
        rig.add_mouse(f32::INFINITY, f32::NAN);
        assert_eq!((rig.target_yaw(), rig.target_pitch()), (y, p));
    }

    #[test]
    fn yaw_wraps_to_pi_range() {
        let mut rig = CameraRig::default();
        for _ in 0..100 {
            rig.add_mouse(1000.0, 0.0);
        }
        assert!(rig.target_yaw() >= -PI && rig.target_yaw() < PI);
        rig.update(10.0, 0.0, true);
        assert!(rig.yaw() >= -PI && rig.yaw() < PI);
        assert!((rig.yaw() - rig.target_yaw()).abs() < 1e-4);
    }

    #[test]
    fn smoothing_monotonic_no_overshoot_and_converges() {
        let mut rig = CameraRig::default();
        rig.add_mouse(400.0, -200.0); // targets: yaw 1.0, pitch 0.5
        let mut prev_yaw = rig.yaw();
        for _ in 0..240 {
            rig.update(1.0 / 60.0, 0.0, true);
            // Monotonic approach, never overshoots the target.
            assert!(rig.yaw() >= prev_yaw - 1e-7, "yaw non-monotonic: {} -> {}", prev_yaw, rig.yaw());
            assert!(rig.yaw() <= 1.0 + 1e-7, "yaw overshot: {}", rig.yaw());
            assert!(rig.pitch() <= 0.5 + 1e-7);
            prev_yaw = rig.yaw();
        }
        assert!((rig.yaw() - 1.0).abs() < 1e-3);
        assert!((rig.pitch() - 0.5).abs() < 1e-3);
    }

    #[test]
    fn fov_speed_bonus_and_decay() {
        let mut rig = CameraRig::default();
        assert_eq!(rig.fov_deg(), 75.0);
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 8.0, true); // reference speed, grounded
        }
        assert!((rig.fov_deg() - 81.0).abs() < 0.1, "fov={}", rig.fov_deg());
        // Beyond reference speed: still clamped at base + bonus.
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 100.0, true);
        }
        assert!((rig.fov_deg() - 81.0).abs() < 0.1);
        // Standing still decays back toward base.
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 0.0, true);
        }
        assert!((rig.fov_deg() - 75.0).abs() < 0.1);
        // Airborne: no speed bonus sustained.
        let mut air = CameraRig::default();
        for _ in 0..600 {
            air.update(1.0 / 60.0, 100.0, false);
        }
        assert!((air.fov_deg() - 75.0).abs() < 0.1);
    }

    #[test]
    fn bob_gated_by_ground_and_bounded() {
        let mut rig = CameraRig::default();
        let cfg_amp = rig.config.bob_amplitude;
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 8.0, true);
            let (side, vert) = rig.bob_offset();
            assert!(side.abs() <= cfg_amp * 0.5 + 1e-6);
            assert!(vert.abs() <= cfg_amp + 1e-6);
        }
        assert!(rig.bob_phase > 10.0, "phase should advance while moving grounded");
        let eye = rig.eye_position(Vec3::new(1.0, 0.0, 2.0));
        assert!((eye.y - 1.6).abs() <= cfg_amp + 1e-6);

        let mut air = CameraRig::default();
        for _ in 0..600 {
            air.update(1.0 / 60.0, 8.0, false);
        }
        assert_eq!(air.bob_phase, 0.0);
        assert_eq!(air.bob_offset(), (0.0, 0.0));
    }

    #[test]
    fn forward_cardinal_directions_and_unit_length() {
        let mut rig = CameraRig::default();
        assert_eq!(rig.forward(), Vec3::new(0.0, 0.0, -1.0));
        // Turn right by ~90 degrees: forward becomes +X.
        rig.yaw = PI / 2.0;
        let f = rig.forward();
        assert!(f.x > 0.999 && f.z.abs() < 1e-6 && f.y.abs() < 1e-6);
        let r = rig.right_xz();
        assert!(r.x.abs() < 1e-6 && r.y == 0.0 && (r.z - 1.0).abs() < 1e-6, "right={r:?}");

        // Pseudo-random orientations: forward stays unit length.
        let mut rng = Rng::new(5);
        for _ in 0..1000 {
            let mut r = CameraRig::default();
            r.yaw = rng.range_f32(-4.0, 4.0);
            r.pitch = rng.range_f32(-1.4, 1.4);
            let len = r.forward().length();
            assert!((len - 1.0).abs() < 1e-5, "len={len}");
        }
    }

    #[test]
    fn update_is_deterministic_and_zero_dt_is_noop() {
        let run = || {
            let mut rig = CameraRig::default();
            rig.add_mouse(120.0, -40.0);
            for i in 0..120 {
                rig.update(1.0 / 60.0, (i % 7) as f32, i % 5 != 0);
            }
            rig
        };
        assert_eq!(run(), run());
        let mut rig = CameraRig::default();
        rig.add_mouse(100.0, 0.0);
        let before = rig.clone();
        rig.update(0.0, 10.0, true);
        rig.update(-1.0, 10.0, true);
        rig.update(f32::NAN, 10.0, true);
        assert_eq!(rig, before);
    }

    #[test]
    fn recoil_decays_monotonically_to_zero() {
        let mut rig = CameraRig::default();
        assert_eq!(rig.recoil(), (0.0, 0.0));
        rig.add_recoil(0.10, -0.05);
        // Impulses accumulate and are visible immediately.
        rig.add_recoil(0.02, 0.01);
        assert!((rig.recoil().0 - 0.12).abs() < 1e-7);
        assert!((rig.recoil().1 + 0.04).abs() < 1e-7);
        // Non-finite components are ignored per-axis.
        rig.add_recoil(f32::NAN, 0.01);
        assert!((rig.recoil().0 - 0.12).abs() < 1e-7);
        assert!((rig.recoil().1 + 0.03).abs() < 1e-7);

        let mut prev = rig.recoil();
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 0.0, true);
            let cur = rig.recoil();
            // Monotonic approach to zero, sign preserved.
            assert!(cur.0.abs() <= prev.0.abs() + 1e-9, "pitch {} -> {}", prev.0, cur.0);
            assert!(cur.1.abs() <= prev.1.abs() + 1e-9, "yaw {} -> {}", prev.1, cur.1);
            assert!(cur.0.signum() == prev.0.signum() || cur.0 == 0.0);
            assert!(cur.1.signum() == prev.1.signum() || cur.1 == 0.0);
            prev = cur;
        }
        // ~67 half-lives in: effectively zero.
        assert!(rig.recoil().0.abs() < 1e-6, "recoil={:?}", rig.recoil());
        assert!(rig.recoil().1.abs() < 1e-6, "recoil={:?}", rig.recoil());
    }

    #[test]
    fn recoil_decay_is_tick_rate_independent() {
        let run = |dts: &[f32]| {
            let mut rig = CameraRig::default();
            rig.add_recoil(0.20, -0.10);
            for &dt in dts {
                rig.update(dt, 0.0, true);
            }
            rig.recoil()
        };
        let fine = run(&[1.0 / 60.0; 60]); // 1.0 s at 60 Hz
        let coarse = run(&[0.25; 4]); // 1.0 s at 4 Hz
        let irregular = run(&[0.3, 0.05, 0.25, 0.15, 0.25]); // 1.0 s mixed
        for got in [coarse, irregular] {
            assert!((got.0 - fine.0).abs() < 1e-6, "pitch {} vs {}", got.0, fine.0);
            assert!((got.1 - fine.1).abs() < 1e-6, "yaw {} vs {}", got.1, fine.1);
        }
        // And matches the analytic half-life decay over the same span.
        let half = CameraConfig::default().recoil_half_life_secs;
        let expect_pitch = 0.20 * 0.5f32.powf(1.0 / half);
        let expect_yaw = -0.10 * 0.5f32.powf(1.0 / half);
        assert!((fine.0 - expect_pitch).abs() < 1e-6);
        assert!((fine.1 - expect_yaw).abs() < 1e-6);
    }

    #[test]
    fn recoil_and_trauma_respect_config_rates() {
        let mut cfg = CameraConfig::default();
        cfg.recoil_half_life_secs = 0.5; // halves twice in 1 s -> x0.25
        cfg.trauma_decay_per_sec = 0.5; // 1.0 -> 0.5 in 1 s
        let mut rig = CameraRig::with_seed(cfg, 7);
        rig.add_recoil(0.4, -0.2);
        rig.add_trauma(1.0);
        for _ in 0..60 {
            rig.update(1.0 / 60.0, 0.0, true);
        }
        assert!((rig.recoil().0 - 0.1).abs() < 1e-5, "recoil={:?}", rig.recoil());
        assert!((rig.recoil().1 + 0.05).abs() < 1e-5, "recoil={:?}", rig.recoil());
        assert!((rig.trauma() - 0.5).abs() < 1e-5, "trauma={}", rig.trauma());
    }

    #[test]
    fn view_angles_include_recoil_and_shake_and_forward_uses_them() {
        let mut rig = CameraRig::with_seed(CameraConfig::default(), 11);
        rig.add_recoil(0.1, 0.2);
        // Base angles untouched; view angles carry the offset.
        assert_eq!((rig.yaw(), rig.pitch()), (0.0, 0.0));
        assert!((rig.view_pitch() - 0.1).abs() < 1e-7);
        assert!((rig.view_yaw() - 0.2).abs() < 1e-7);
        let f = rig.forward();
        assert!((f.y - 0.1f32.sin()).abs() < 1e-6, "forward.y={}", f.y);
        assert!((f.x - 0.2f32.sin() * 0.1f32.cos()).abs() < 1e-6, "forward={f:?}");

        // View yaw wraps across the ±π seam.
        rig.yaw = PI - 0.05;
        assert!(rig.view_yaw() >= -PI && rig.view_yaw() < PI);
        assert!((rig.view_yaw() - (PI - 0.05 + 0.2 - TAU)).abs() < 1e-6);

        // Shake is added on top, exactly as exposed.
        rig.yaw = 0.0;
        rig.pitch = 0.0;
        rig.add_trauma(0.5);
        let (rp, ry) = rig.recoil();
        let (sp, sy) = rig.shake_offset();
        assert!((rig.view_pitch() - (rp + sp)).abs() < 1e-7);
        // view_yaw passes through wrap_angle, hence the looser bound.
        assert!((rig.view_yaw() - (ry + sy)).abs() < 1e-6);
    }

    #[test]
    fn trauma_shake_bounded_and_decays_to_zero() {
        let mut rig = CameraRig::with_seed(CameraConfig::default(), 42);
        assert_eq!(rig.trauma(), 0.0);
        assert_eq!(rig.shake_offset(), (0.0, 0.0));
        rig.add_trauma(0.8);
        assert!((rig.trauma() - 0.8).abs() < 1e-7);
        // Accumulates, clamped to 1.
        rig.add_trauma(0.8);
        assert_eq!(rig.trauma(), 1.0);
        // Non-finite and zero amounts are ignored entirely (no RNG draws:
        // rig equality includes the SplitMix64 state).
        let before = rig.clone();
        rig.add_trauma(f32::NAN);
        rig.add_trauma(f32::INFINITY);
        rig.add_trauma(0.0);
        assert_eq!(rig, before);
        // Default trauma decay is linear at 0.8/s: 1.0 -> 0.5 in 0.625 s,
        // exactly 0 at 1.25 s.
        let mut decay_rig = CameraRig::with_seed(CameraConfig::default(), 7);
        decay_rig.add_trauma(1.0);
        for _ in 0..75 {
            decay_rig.update(1.0 / 120.0, 0.0, true); // 0.625 s
        }
        assert!((decay_rig.trauma() - 0.5).abs() < 1e-4, "trauma={}", decay_rig.trauma());
        for _ in 0..75 {
            decay_rig.update(1.0 / 120.0, 0.0, true); // +0.625 s = 1.25 s total
        }
        assert!(decay_rig.trauma().abs() < 1e-5, "trauma={}", decay_rig.trauma());
        let (sp, sy) = decay_rig.shake_offset();
        assert!(sp.abs() < 1e-9 && sy.abs() < 1e-9, "shake=({sp},{sy})");
        // Invalid dt is a full no-op even with trauma > 0 (no RNG draws).
        let mut rig2 = CameraRig::with_seed(CameraConfig::default(), 99);
        rig2.add_trauma(0.7);
        let before2 = rig2.clone();
        rig2.update(0.0, 0.0, true);
        rig2.update(-1.0, 0.0, true);
        rig2.update(f32::NAN, 0.0, true);
        assert_eq!(rig2, before2);

        let (max_pitch, max_yaw) = (
            rig.config().shake_max_pitch_rad,
            rig.config().shake_max_yaw_rad,
        );
        let check_bound = |rig: &CameraRig| {
            let amp = rig.trauma() * rig.trauma();
            let (sp, sy) = rig.shake_offset();
            assert!(sp.abs() <= amp * max_pitch + 1e-9, "shake_pitch={sp} trauma={}", rig.trauma());
            assert!(sy.abs() <= amp * max_yaw + 1e-9, "shake_yaw={sy} trauma={}", rig.trauma());
        };
        check_bound(&rig);
        let mut prev_trauma = rig.trauma();
        for _ in 0..600 {
            rig.update(1.0 / 60.0, 0.0, true);
            assert!(rig.trauma() <= prev_trauma + 1e-9);
            prev_trauma = rig.trauma();
            check_bound(&rig);
        }
        // Linear decay at 0.8/s empties trauma 1.0 well within 10 s,
        // and the shake offset is then exactly zero.
        assert_eq!(rig.trauma(), 0.0);
        assert_eq!(rig.shake_offset(), (0.0, 0.0));
    }

    #[test]
    fn landing_dip_triggers_on_landing_and_decays() {
        let mut rig = CameraRig::default();
        // Spawning grounded: no dip.
        rig.update(1.0 / 60.0, 0.0, true);
        assert_eq!(rig.land_dip(), 0.0);
        // Airborne ticks: no dip.
        for _ in 0..10 {
            rig.update(1.0 / 60.0, 0.0, false);
        }
        assert_eq!(rig.land_dip(), 0.0);
        // Landing tick: full configured dip, view pitch reduced by it.
        let base_pitch = rig.pitch();
        rig.update(1.0 / 60.0, 0.0, true);
        assert!((rig.land_dip() - 0.035).abs() < 1e-9, "dip={}", rig.land_dip());
        assert!((rig.view_pitch() - (base_pitch - 0.035)).abs() < 1e-4,
            "view={} base={base_pitch}", rig.view_pitch());
        // Staying grounded does not re-trigger; dip decays (half-life 0.15 s).
        let d0 = rig.land_dip();
        rig.update(1.0 / 60.0, 0.0, true);
        assert!(rig.land_dip() < d0 && rig.land_dip() > 0.0);
        // Half-life midpoint: after +0.15 s more (total 0.15 s from
        // trigger at 60 Hz ≈ 9 ticks) dip ≈ 0.035 * 0.5 = 0.0175.
        for _ in 0..8 {
            rig.update(1.0 / 60.0, 0.0, true);
        }
        assert!((rig.land_dip() - 0.0175).abs() < 1e-3, "midpoint dip={}", rig.land_dip());
        for _ in 0..120 {
            rig.update(1.0 / 60.0, 0.0, true);
        }
        assert!(rig.land_dip() < 1e-4, "decayed dip={}", rig.land_dip());
        // Invalid dt during airborne->grounded transition does not
        // trigger (no-op update keeps prev_grounded).
        let mut rig2 = CameraRig::default();
        rig2.update(1.0 / 60.0, 0.0, false);
        rig2.update(f32::NAN, 0.0, true);
        assert_eq!(rig2.land_dip(), 0.0);
        rig2.update(1.0 / 60.0, 0.0, true);
        assert!((rig2.land_dip() - 0.035).abs() < 1e-9);
        // Configured zero dip disables.
        let mut rig3 = CameraRig::new(CameraConfig { landing_dip_rad: 0.0, ..Default::default() });
        rig3.update(1.0 / 60.0, 0.0, false);
        rig3.update(1.0 / 60.0, 0.0, true);
        assert_eq!(rig3.land_dip(), 0.0);
    }

    #[test]
    fn trauma_shake_deterministic_for_equal_seeds_and_diverges_for_different() {
        let run = |seed: u64| {
            let mut rig = CameraRig::with_seed(CameraConfig::default(), seed);
            let mut out = Vec::new();
            for i in 0..120 {
                if i == 10 {
                    rig.add_trauma(0.7);
                }
                if i == 40 {
                    rig.add_trauma(0.5);
                }
                if i == 20 {
                    rig.add_recoil(0.05, -0.03);
                }
                rig.update(1.0 / 60.0, 3.0, true);
                out.push((rig.trauma(), rig.shake_offset(), rig.recoil(), rig.view_yaw(), rig.view_pitch()));
            }
            out
        };
        let a = run(1234);
        let b = run(1234);
        assert_eq!(a, b, "same seed + same calls must be identical");
        let c = run(9999);
        assert_ne!(a, c, "different seeds must diverge");
        assert!(
            a.iter().zip(&c).any(|(x, y)| x.1 != y.1),
            "shake sequences for different seeds should differ somewhere"
        );
        // Sanity: the run actually shakes at some point.
        assert!(a.iter().any(|(_, s, _, _, _)| *s != (0.0, 0.0)));
    }

    #[test]
    fn recorder_round_trip_reproduces_output_sequence() {
        // Scripted, deterministic per-tick inputs exercising mouse,
        // recoil, trauma, speed-FOV/bob and grounded gating.
        let mut inputs = Vec::new();
        for i in 0..120u32 {
            inputs.push(CameraStepInput {
                mouse_dx: ((i * 37) % 11) as f32 * 10.0 - 50.0,
                mouse_dy: ((i * 53) % 7) as f32 * 8.0 - 24.0,
                dt: if i % 3 == 0 { 1.0 / 30.0 } else { 1.0 / 60.0 },
                horizontal_speed: (i % 7) as f32,
                grounded: i % 5 != 0,
                recoil_pitch: if i == 10 { 0.06 } else if i == 50 { -0.03 } else { 0.0 },
                recoil_yaw: if i == 10 { -0.04 } else if i == 50 { 0.02 } else { 0.0 },
                trauma_amount: if i == 20 { 0.6 } else if i == 70 { 0.4 } else { 0.0 },
            });
        }

        type Snapshot = (f32, f32, f32, f32, f32, (f32, f32), (f32, f32), f32);
        let snapshot = |rig: &CameraRig| -> Snapshot {
            (
                rig.yaw(),
                rig.pitch(),
                rig.view_yaw(),
                rig.view_pitch(),
                rig.fov_deg(),
                rig.recoil(),
                rig.shake_offset(),
                rig.trauma(),
            )
        };

        // Live run, recording alongside.
        let mut live = CameraRig::with_seed(CameraConfig::default(), 1234);
        let mut recorder = CameraRecorder::new();
        assert!(recorder.is_empty() && recorder.len() == 0);
        let mut live_out = Vec::new();
        for (i, &input) in inputs.iter().enumerate() {
            assert_eq!(recorder.record(input), i as u64);
            live.step(input);
            live_out.push(snapshot(&live));
        }
        assert_eq!(recorder.len(), inputs.len());
        assert!(!recorder.is_empty());
        for (frame, &input) in recorder.iter().zip(&inputs) {
            assert_eq!(frame.input, input);
        }
        for (idx, frame) in recorder.frames().iter().enumerate() {
            assert_eq!(frame.tick, idx as u64);
        }

        // Per-tick replay into a fresh rig (same config + seed)
        // reproduces the exact output sequence.
        let mut replayed = CameraRig::with_seed(CameraConfig::default(), 1234);
        let mut replay_out = Vec::new();
        for frame in recorder.iter() {
            replayed.step(frame.input);
            replay_out.push(snapshot(&replayed));
        }
        assert_eq!(live_out, replay_out);

        // Bulk replay_into lands on the identical final rig state
        // (including RNG stream position), bitwise.
        let mut bulk = CameraRig::with_seed(CameraConfig::default(), 1234);
        recorder.replay_into(&mut bulk);
        assert_eq!(bulk, live);

        // Empty recorder replays as a no-op; clear resets numbering.
        let mut fresh = CameraRig::with_seed(CameraConfig::default(), 5);
        let pristine = fresh.clone();
        CameraRecorder::new().replay_into(&mut fresh);
        assert_eq!(fresh, pristine);
        recorder.clear();
        assert!(recorder.is_empty() && recorder.len() == 0);
        assert_eq!(recorder.record(inputs[0]), 0);
    }

    #[test]
    fn viewmodel_position_follows_view_angles() {
        let eye = Vec3::new(10.0, 20.0, -5.0);
        let mut rig = CameraRig::default();
        // yaw 0, pitch 0: forward -Z, right +X, up +Y.
        let p = rig.viewmodel_position(eye);
        assert!((p.x - 10.25).abs() < 1e-5 && (p.y - 19.78).abs() < 1e-5 && (p.z + 5.45).abs() < 1e-5, "p={p:?}");
        // Yaw +90 degrees (mouse right): forward +X, right +Z.
        rig.add_mouse((std::f32::consts::FRAC_PI_2) / 0.0025, 0.0);
        rig.update(10.0, 0.0, true);
        let p = rig.viewmodel_position(eye);
        assert!((p.x - 10.45).abs() < 1e-4 && (p.y - 19.78).abs() < 1e-4 && (p.z + 4.75).abs() < 1e-4, "yaw90 p={p:?}");
        // Pitch up 45 degrees: offset rotates with the view direction.
        let mut rig2 = CameraRig::default();
        rig2.add_mouse(0.0, -(std::f32::consts::FRAC_PI_4) / 0.0025);
        rig2.update(10.0, 0.0, true);
        let (s, c) = (std::f32::consts::FRAC_PI_4.sin(), std::f32::consts::FRAC_PI_4.cos());
        let f = rig2.forward();
        assert!((f.y - s).abs() < 1e-5 && (f.z + c).abs() < 1e-5, "forward pitched: {f:?}");
        let p = rig2.viewmodel_position(eye);
        // up = right x forward = (0, c, s) at yaw 0.
        let expected = Vec3::new(10.0 + 0.25, 20.0 - 0.22 * c + 0.45 * s, -5.0 - 0.22 * s - 0.45 * c);
        assert!((p.x - expected.x).abs() < 1e-4 && (p.y - expected.y).abs() < 1e-4 && (p.z - expected.z).abs() < 1e-4,
            "pitched p={p:?} expected {expected:?}");
        // Recoil pitches the viewmodel with the view.
        rig2.add_recoil(0.1, 0.0);
        let kicked = rig2.viewmodel_position(eye);
        assert!((kicked.y - p.y).abs() > 0.01, "recoil moves viewmodel: {kicked:?} vs {p:?}");
    }

    #[test]
    fn viewmodel_sockets_follow_view_angles() {
        let eye = Vec3::new(10.0, 20.0, -5.0);
        let rig = CameraRig::default();
        // yaw 0 pitch 0: muzzle = eye + (0.25, -0.205, -0.17)
        let m = rig.viewmodel_socket_position(ViewmodelSocket::Muzzle, eye);
        assert!((m.x - 10.25).abs() < 1e-5 && (m.y - 19.795).abs() < 1e-5 && (m.z + 4.83).abs() < 1e-5, "muzzle {m:?}");
        let g = rig.viewmodel_socket_position(ViewmodelSocket::Grip, eye);
        assert!((g.x - 10.25).abs() < 1e-5 && (g.y - 19.68).abs() < 1e-5 && (g.z + 5.30).abs() < 1e-5, "grip {g:?}");
        // Sockets stay rigidly attached to the viewmodel anchor.
        let anchor = rig.viewmodel_position(eye);
        let rel = m - anchor;
        // Barrel tip is 0.62 m along forward (-Z world at yaw 0).
        assert!((rel - Vec3::new(0.0, 0.015, 0.62)).length() < 1e-5, "muzzle rel {rel:?}");
        // Recoil pitches sockets with the view.
        let mut kicked = CameraRig::default();
        kicked.add_recoil(0.1, 0.0);
        let m2 = kicked.viewmodel_socket_position(ViewmodelSocket::Muzzle, eye);
        assert!((m2.y - m.y).abs() > 0.005, "recoil moves muzzle: {m2:?} vs {m:?}");
    }

    #[test]
    fn camera_matches_python_oracle() {
        // Independent differential: tools/camera_oracle.py
        // reimplements the rig spec in float64 (incl. published
        // SplitMix64). Regenerate with
        // `python3 tools/camera_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/camera_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("camera fixture {}: {e}", path.display()));
        let ang_diff = |a: f32, b: f32| (a - b + PI).rem_euclid(TAU) - PI;
        let mut rig: Option<CameraRig> = None;
        let mut ticks = 0usize;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() {
                continue;
            }
            match t[0] {
                "config" => {
                    let seed: u64 = t[1].strip_prefix("seed=").unwrap().parse().unwrap();
                    rig = Some(CameraRig::with_seed(CameraConfig::default(), seed));
                }
                "in" => {
                    let v: Vec<f32> = t[2..6].iter().map(|x| x.parse().unwrap()).collect();
                    let inp = CameraStepInput {
                        mouse_dx: v[0],
                        mouse_dy: v[1],
                        dt: v[2],
                        horizontal_speed: v[3],
                        grounded: t[6] == "1",
                        recoil_pitch: t[7].parse().unwrap(),
                        recoil_yaw: t[8].parse().unwrap(),
                        trauma_amount: t[9].parse().unwrap(),
                    };
                    rig.as_mut().unwrap().step(inp);
                }
                "state" => {
                    let rig = rig.as_ref().unwrap();
                    let e: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    let tick: usize = t[1].parse().unwrap();
                    let chk = |name: &str, got: f32, want: f32, tol: f32| {
                        assert!(
                            (got - want).abs() <= tol,
                            "tick {tick} {name}: got {got} want {want}"
                        );
                    };
                    assert!(ang_diff(rig.yaw(), e[0]).abs() <= 2e-4, "tick {tick} yaw {} vs {}", rig.yaw(), e[0]);
                    chk("pitch", rig.pitch(), e[1], 2e-4);
                    assert!(
                        ang_diff(rig.view_yaw(), e[2]).abs() <= 2e-4,
                        "tick {tick} view_yaw {} vs {}",
                        rig.view_yaw(),
                        e[2]
                    );
                    chk("view_pitch", rig.view_pitch(), e[3], 2e-4);
                    chk("fov", rig.fov_deg(), e[4], 2e-3);
                    let (rp, ry) = rig.recoil();
                    chk("recoil_pitch", rp, e[5], 1e-5);
                    chk("recoil_yaw", ry, e[6], 1e-5);
                    let (sp, sy) = rig.shake_offset();
                    chk("shake_pitch", sp, e[7], 1e-5);
                    chk("shake_yaw", sy, e[8], 1e-5);
                    chk("trauma", rig.trauma(), e[9], 1e-6);
                    let (side, vert) = rig.bob_offset();
                    chk("bob_side", side, e[10], 1e-4);
                    chk("bob_vert", vert, e[11], 1e-4);
                    let f = rig.forward();
                    chk("fwd_x", f.x, e[12], 2e-4);
                    chk("fwd_y", f.y, e[13], 2e-4);
                    chk("fwd_z", f.z, e[14], 2e-4);
                    let eye = rig.eye_position(Vec3::new(1.0, 0.0, 2.0));
                    chk("eye_x", eye.x, e[15], 2e-3);
                    chk("eye_y", eye.y, e[16], 2e-3);
                    chk("eye_z", eye.z, e[17], 2e-3);
                    ticks += 1;
                }
                other => panic!("unknown fixture line {other}"),
            }
        }
        assert_eq!(ticks, 600, "oracle tick count");
    }

    #[test]
    fn smoothing_matches_exponential_closed_form() {
        // Independent oracle: y_n = T + (y_0 - T) * exp(-n*dt/tau), with the
        // per-tick factor recomputed here from the documented recurrence.
        let mut rig = CameraRig::default();
        rig.add_mouse(400.0, -200.0); // targets yaw 1.0, pitch 0.5
        let (dt, tau) = (1.0f32 / 60.0, 0.08f32);
        let factor = 1.0 - (-dt / tau).exp();
        let (mut ey, mut ep) = (0.0f32, 0.0f32);
        for n in 1..=120u32 {
            rig.update(dt, 0.0, true);
            ey += (1.0 - ey) * factor;
            ep += (0.5 - ep) * factor;
            assert!((rig.yaw() - ey).abs() < 1e-5, "n={n} yaw {} vs {ey}", rig.yaw());
            assert!((rig.pitch() - ep).abs() < 1e-5, "n={n} pitch {} vs {ep}", rig.pitch());
            // Closed form agrees with the iterated recurrence.
            let decay = (-(n as f32) * dt / tau).exp();
            assert!((ey - (1.0 - decay)).abs() < 1e-4, "n={n} closed form");
        }
    }

    #[test]
    fn bob_strength_and_fov_match_recurrence() {
        // Bob strength: s_n = 1 - (1-factor)^n at full speed_factor.
        // FOV follows target = base + bonus*s_n with the same factor.
        let mut rig = CameraRig::default();
        let (dt, tau) = (1.0f32 / 60.0, 0.08f32);
        let factor = 1.0 - (-dt / tau).exp();
        let (mut es, mut efov) = (0.0f32, 75.0f32);
        for _ in 0..60 {
            rig.update(dt, 8.0, true);
            es += (1.0 - es) * factor;
            let target = 75.0 + 6.0 * es;
            efov += (target - efov) * factor;
            assert!((rig.bob_strength - es).abs() < 1e-6, "bob {} vs {es}", rig.bob_strength);
            assert!((rig.fov_deg() - efov).abs() < 1e-4, "fov {} vs {efov}", rig.fov_deg());
        }
        // Airborne: speed_factor forced to 0, strength decays by the same law.
        for _ in 0..30 {
            rig.update(dt, 8.0, false);
            es += (0.0 - es) * factor;
            assert!((rig.bob_strength - es).abs() < 1e-6, "air decay {} vs {es}", rig.bob_strength);
        }
    }

    #[test]
    fn shake_stream_matches_independent_splitmix64() {
        // Independent reimplementation of SplitMix64 + range_f32 from the
        // published algorithm (top-24-bits unit), written here from the
        // spec constants rather than calling crate::rng.
        struct SpecRng(u64);
        impl SpecRng {
            fn next_u64(&mut self) -> u64 {
                self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
                let mut z = self.0;
                z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
                z ^ (z >> 31)
            }
            fn range(&mut self) -> f32 {
                -1.0 + 2.0 * (((self.next_u64() >> 40) as f32) / (1u64 << 24) as f32)
            }
        }
        let mut rig = CameraRig::with_seed(CameraConfig::default(), 42);
        let mut spec = SpecRng(42);
        // add_trauma(0.5) samples immediately at trauma 0.5: amp = 0.25.
        rig.add_trauma(0.5);
        let (ep, ey) = (0.25 * 0.06 * spec.range(), 0.25 * 0.06 * spec.range());
        let (sp, sy) = rig.shake_offset();
        assert!((sp - ep).abs() < 1e-7 && (sy - ey).abs() < 1e-7, "immediate {sp},{sy} vs {ep},{ey}");
        // One update: trauma decays 0.5 - 0.8*dt; shake resamples (2 draws).
        let dt = 1.0f32 / 60.0;
        rig.update(dt, 0.0, true);
        let t = 0.5f32 - 0.8 * dt;
        let amp = t * t;
        let (ep, ey) = (amp * 0.06 * spec.range(), amp * 0.06 * spec.range());
        let (sp, sy) = rig.shake_offset();
        assert!((sp - ep).abs() < 1e-7 && (sy - ey).abs() < 1e-7, "resample {sp},{sy} vs {ep},{ey}");
        assert!((rig.trauma() - t).abs() < 1e-7);
    }
}
