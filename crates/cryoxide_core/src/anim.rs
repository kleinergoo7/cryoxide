//! Procedural animation sampling (presentation-side, deterministic).
//!
//! A small locomotion model driven by horizontal speed/grounded:
//! phase advances by distance travelled (`speed*dt/stride`), the
//! walk blend eases toward a speed-derived target while grounded
//! and decays in the air. Outputs (limb swing, bob, lean) are pure
//! functions of the stepping history — identical input sequences
//! produce identical samples, so presentation animation is
//! replay-testable without any rendering.

use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimConfig {
    /// Metres travelled per full gait cycle.
    pub stride_length: f32,
    /// Blend approach rate (1/s).
    pub blend_rate: f32,
    /// Speed (m/s) at which blend/lean reach full.
    pub reference_speed: f32,
    pub bob_amplitude: f32,
    pub lean_max: f32,
}

impl Default for AnimConfig {
    fn default() -> Self {
        Self {
            stride_length: 2.0,
            blend_rate: 6.0,
            reference_speed: 4.0,
            bob_amplitude: 0.05,
            lean_max: 0.12,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimSample {
    /// Limb swing in [-1, 1] (sin of gait phase times blend).
    pub swing: f32,
    /// Vertical bob offset in metres (>= 0).
    pub bob: f32,
    /// Forward lean in radians.
    pub lean: f32,
    pub blend: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProceduralAnim {
    pub config: AnimConfig,
    pub phase: f32,
    pub blend: f32,
}

impl ProceduralAnim {
    pub fn new(config: AnimConfig) -> Self {
        Self { config, phase: 0.0, blend: 0.0 }
    }

    pub fn sample(&self) -> AnimSample {
        let s = self.phase.sin();
        AnimSample {
            swing: s * self.blend,
            bob: s.abs() * self.config.bob_amplitude * self.blend,
            lean: self.blend * self.config.lean_max,
            blend: self.blend,
        }
    }

    /// Step by `dt` seconds at horizontal `speed` (m/s). Returns the
    /// sample after the step. Non-positive/non-finite dt or speed
    /// leaves the state unchanged (sample of current state).
    pub fn step(&mut self, dt: f32, speed: f32, grounded: bool) -> AnimSample {
        if !(dt > 0.0) || !dt.is_finite() || !speed.is_finite() {
            return self.sample();
        }
        let speed = speed.max(0.0);
        let target = if grounded {
            (speed / self.config.reference_speed).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let alpha = (self.config.blend_rate * dt).clamp(0.0, 1.0);
        self.blend += (target - self.blend) * alpha;
        if grounded && self.config.stride_length > 0.0 {
            self.phase += speed * dt / self.config.stride_length * TAU;
            self.phase %= TAU;
        }
        self.sample()
    }
}

/// Discrete locomotion states for posed/procedural characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimState {
    Idle,
    Walk,
    Run,
    Airborne,
}

/// Speed (m/s) at/above which the walk state engages.
pub const ANIM_WALK_MIN_SPEED: f32 = 0.25;
/// Speed (m/s) at/above which the run state engages (matches the
/// default `AnimConfig::reference_speed`).
pub const ANIM_RUN_MIN_SPEED: f32 = 4.0;

/// Stateless state mapping: airborne wins; otherwise speed bands.
/// Non-finite speed is treated as 0.
pub fn anim_state_for(speed: f32, grounded: bool) -> AnimState {
    if !grounded {
        return AnimState::Airborne;
    }
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    if speed < ANIM_WALK_MIN_SPEED {
        AnimState::Idle
    } else if speed < ANIM_RUN_MIN_SPEED {
        AnimState::Walk
    } else {
        AnimState::Run
    }
}

/// Stateful locomotion state machine with hysteresis on downshifts
/// (default band 20%) so a speed hovering at a threshold does not flap.
/// Upshifts and airborne transitions are immediate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimStateMachine {
    state: AnimState,
    hysteresis: f32,
}

impl Default for AnimStateMachine {
    fn default() -> Self {
        Self { state: AnimState::Idle, hysteresis: 0.2 }
    }
}

impl AnimStateMachine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> AnimState {
        self.state
    }

    /// Feed one sample; returns the (possibly unchanged) state.
    pub fn update(&mut self, speed: f32, grounded: bool) -> AnimState {
        if !grounded {
            self.state = AnimState::Airborne;
            return self.state;
        }
        let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
        let h = self.hysteresis;
        self.state = match self.state {
            AnimState::Run => {
                if speed >= ANIM_RUN_MIN_SPEED * (1.0 - h) {
                    AnimState::Run
                } else if speed >= ANIM_WALK_MIN_SPEED * (1.0 - h) {
                    AnimState::Walk
                } else {
                    AnimState::Idle
                }
            }
            AnimState::Walk => {
                if speed >= ANIM_RUN_MIN_SPEED {
                    AnimState::Run
                } else if speed >= ANIM_WALK_MIN_SPEED * (1.0 - h) {
                    AnimState::Walk
                } else {
                    AnimState::Idle
                }
            }
            _ => anim_state_for(speed, true),
        };
        self.state
    }
}

/// RMS amplitude of a PCM chunk (0 for empty/non-finite input).
pub fn rms_amplitude(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let sum: f32 = samples.iter().map(|s| if s.is_finite() { s * s } else { 0.0 }).sum();
    (sum / samples.len() as f32).sqrt()
}

/// Audio-driven facial weights (jaw openness + lip pucker), smoothed
/// toward amplitude-derived targets. Provenance: presentation-side
/// driver over decoded audio envelopes; weights feed morph targets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LipSyncConfig {
    /// Amplitude multiplier for the jaw target.
    pub jaw_gain: f32,
    /// Lip-pucker weight as a fraction of the jaw target.
    pub pucker_mix: f32,
    /// Per-update approach factor in [0, 1].
    pub smoothing: f32,
    /// Amplitudes below this count as silence.
    pub silence_gate: f32,
}

impl Default for LipSyncConfig {
    fn default() -> Self {
        Self { jaw_gain: 2.0, pucker_mix: 0.35, smoothing: 0.35, silence_gate: 0.02 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LipSync {
    pub config: LipSyncConfig,
    jaw: f32,
    lip: f32,
}

impl Default for LipSync {
    fn default() -> Self {
        Self { config: LipSyncConfig::default(), jaw: 0.0, lip: 0.0 }
    }
}

impl LipSync {
    pub fn new(config: LipSyncConfig) -> Self {
        Self { config, jaw: 0.0, lip: 0.0 }
    }

    pub fn weights(&self) -> (f32, f32) {
        (self.jaw, self.lip)
    }

    /// Feed one envelope amplitude (RMS, typically [0, 1]); returns
    /// the updated `(jaw, lip_pucker)` weights.
    pub fn update(&mut self, amplitude: f32) -> (f32, f32) {
        let gate = self.config.silence_gate.clamp(0.0, 0.99);
        let amp = if amplitude.is_finite() {
            ((amplitude - gate) / (1.0 - gate)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let target_jaw = (amp * self.config.jaw_gain).clamp(0.0, 1.0);
        let target_lip = (target_jaw * self.config.pucker_mix).clamp(0.0, 1.0);
        let k = self.config.smoothing.clamp(0.0, 1.0);
        self.jaw += (target_jaw - self.jaw) * k;
        self.lip += (target_lip - self.lip) * k;
        (self.jaw, self.lip)
    }
}

/// Blend weights `[idle, walk, run]` for a locomotion state/speed.
/// Piecewise-linear between the walk/run anchors; weights sum to 1.
/// Airborne uses a fixed idle/run mix (no dedicated fall clip here).
pub fn clip_blend_weights(state: AnimState, speed: f32) -> [f32; 3] {
    let speed = if speed.is_finite() { speed.max(0.0) } else { 0.0 };
    match state {
        AnimState::Idle => [1.0, 0.0, 0.0],
        AnimState::Airborne => [0.65, 0.0, 0.35],
        AnimState::Walk => {
            let t = ((speed - ANIM_WALK_MIN_SPEED) / (ANIM_RUN_MIN_SPEED - ANIM_WALK_MIN_SPEED)).clamp(0.0, 1.0);
            [1.0 - t, t, 0.0]
        }
        AnimState::Run => {
            let u = ((speed - ANIM_RUN_MIN_SPEED) / ANIM_RUN_MIN_SPEED).clamp(0.0, 1.0);
            [0.0, 1.0 - u, u]
        }
    }
}

/// Linearly blend two posed vertex sets: `w` is the weight of `b`
/// (0 = pure `a`, 1 = pure `b`). Lengths are zipped to the shorter
/// input; documented approximation of joint-space blending.
pub fn blend_pose_positions(a: &[[f32; 3]], b: &[[f32; 3]], w: f32) -> Vec<[f32; 3]> {
    let w = if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 };
    a.iter()
        .zip(b.iter())
        .map(|(pa, pb)| [
            pa[0] + (pb[0] - pa[0]) * w,
            pa[1] + (pb[1] - pa[1]) * w,
            pa[2] + (pb[2] - pa[2]) * w,
        ])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anim_state_machine_transitions_and_hysteresis() {
        // Stateless mapping boundaries.
        assert_eq!(anim_state_for(0.0, true), AnimState::Idle);
        assert_eq!(anim_state_for(0.24, true), AnimState::Idle);
        assert_eq!(anim_state_for(0.25, true), AnimState::Walk);
        assert_eq!(anim_state_for(3.99, true), AnimState::Walk);
        assert_eq!(anim_state_for(4.0, true), AnimState::Run);
        assert_eq!(anim_state_for(10.0, false), AnimState::Airborne);
        assert_eq!(anim_state_for(f32::NAN, true), AnimState::Idle);
        assert_eq!(anim_state_for(-3.0, true), AnimState::Idle);

        let mut m = AnimStateMachine::new();
        assert_eq!(m.state(), AnimState::Idle);
        assert_eq!(m.update(1.0, true), AnimState::Walk);
        assert_eq!(m.update(5.0, true), AnimState::Run);
        // Hysteresis: 3.5 is below run threshold but above 4.0*0.8=3.2.
        assert_eq!(m.update(3.5, true), AnimState::Run);
        assert_eq!(m.update(3.19, true), AnimState::Walk);
        // Walk holds until below 0.25*0.8=0.2.
        assert_eq!(m.update(0.21, true), AnimState::Walk);
        assert_eq!(m.update(0.19, true), AnimState::Idle);
        // Airborne overrides immediately, landing re-derives from speed.
        assert_eq!(m.update(6.0, false), AnimState::Airborne);
        assert_eq!(m.update(6.0, true), AnimState::Run);
        assert_eq!(m.update(0.0, false), AnimState::Airborne);
        assert_eq!(m.update(0.0, true), AnimState::Idle);
    }

    #[test]
    fn clip_blend_weights_sum_and_boundaries() {
        let cases: &[(AnimState, f32, [f32; 3])] = &[
            (AnimState::Idle, 0.0, [1.0, 0.0, 0.0]),
            (AnimState::Walk, ANIM_WALK_MIN_SPEED, [1.0, 0.0, 0.0]),
            (AnimState::Walk, (ANIM_WALK_MIN_SPEED + ANIM_RUN_MIN_SPEED) / 2.0, [0.5, 0.5, 0.0]),
            (AnimState::Walk, ANIM_RUN_MIN_SPEED, [0.0, 1.0, 0.0]),
            (AnimState::Run, ANIM_RUN_MIN_SPEED, [0.0, 1.0, 0.0]),
            (AnimState::Run, ANIM_RUN_MIN_SPEED * 2.0, [0.0, 0.0, 1.0]),
            (AnimState::Run, ANIM_RUN_MIN_SPEED * 3.0, [0.0, 0.0, 1.0]),
            (AnimState::Airborne, 3.0, [0.65, 0.0, 0.35]),
        ];
        for &(state, speed, want) in cases {
            let w = clip_blend_weights(state, speed);
            assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-6, "weights sum: {w:?}");
            for k in 0..3 {
                assert!((w[k] - want[k]).abs() < 1e-6, "{state:?}@{speed} w[{k}]={} want {}", w[k], want[k]);
            }
        }
        // Pose blending endpoints and midpoint.
        let a = vec![[0.0, 0.0, 0.0], [2.0, 4.0, 6.0]];
        let b = vec![[2.0, 2.0, 2.0], [4.0, 8.0, 10.0]];
        assert_eq!(blend_pose_positions(&a, &b, 0.0), a);
        assert_eq!(blend_pose_positions(&a, &b, 1.0), b);
        assert_eq!(blend_pose_positions(&a, &b, 0.5), vec![[1.0, 1.0, 1.0], [3.0, 6.0, 8.0]]);
        assert_eq!(blend_pose_positions(&a, &b, f32::NAN), a, "non-finite w -> 0");
    }

    #[test]
    fn lip_sync_envelope_weights() {
        // RMS known values.
        assert_eq!(rms_amplitude(&[]), 0.0);
        assert!((rms_amplitude(&[0.5, 0.5, 0.5, 0.5]) - 0.5).abs() < 1e-6);
        assert!((rms_amplitude(&[1.0, -1.0, 1.0, -1.0]) - 1.0).abs() < 1e-6);
        assert_eq!(rms_amplitude(&[f32::NAN]), 0.0);

        let mut lip = LipSync::default();
        // Silence: stays closed.
        for _ in 0..10 {
            assert_eq!(lip.update(0.0), (0.0, 0.0));
        }
        // Constant loud amplitude converges to jaw=1, lip=pucker_mix.
        let mut w = (0.0, 0.0);
        for _ in 0..60 {
            w = lip.update(1.0);
        }
        assert!((w.0 - 1.0).abs() < 1e-3, "jaw converged {w:?}");
        assert!((w.1 - 0.35).abs() < 1e-3, "lip converged {w:?}");
        // Silence decays back toward closed.
        for _ in 0..60 {
            w = lip.update(0.0);
        }
        assert!(w.0 < 1e-3 && w.1 < 1e-3, "decayed {w:?}");
        // Below the gate counts as silence; non-finite decays.
        let mut lip2 = LipSync::default();
        assert_eq!(lip2.update(0.01), (0.0, 0.0));
        lip2.update(1.0);
        let before = lip2.weights().0;
        assert!(before > 0.0);
        let after = lip2.update(f32::NAN).0;
        assert!(after < before, "non-finite decays: {after} < {before}");
    }

    #[test]
    fn phase_advances_by_distance_over_stride() {
        let mut anim = ProceduralAnim::new(AnimConfig::default());
        // Walk 2 m/s for 0.5 s = 1 m = half stride -> phase pi.
        for _ in 0..5 {
            anim.step(0.1, 2.0, true);
        }
        assert!((anim.phase - std::f32::consts::PI).abs() < 1e-4, "phase={}", anim.phase);
        // Another 1 m completes the cycle.
        for _ in 0..5 {
            anim.step(0.1, 2.0, true);
        }
        assert!(anim.phase.abs() < 1e-3 || (TAU - anim.phase).abs() < 1e-3, "phase={}", anim.phase);
    }

    #[test]
    fn swing_and_bob_scale_with_blend() {
        let mut anim = ProceduralAnim::new(AnimConfig::default());
        let mut sample = anim.step(0.1, 4.0, true);
        // Quarter stride = 0.5 m at 4 m/s in 0.125 s; use dt steps to reach near pi/2.
        for _ in 0..4 {
            sample = anim.step(0.1, 4.0, true);
        }
        assert!(sample.blend > 0.9, "blend={}", sample.blend);
        assert!(sample.bob >= 0.0 && sample.bob <= 0.05);
        assert!(sample.swing.abs() <= 1.0);
        assert!(sample.lean > 0.0 && sample.lean <= anim.config.lean_max);
        // Bob is |sin(phase)|-shaped: never negative over a full cycle,
        // and peaks near the amplitude in both half-cycles (kills the
        // dropped-abs mutation the 2026-12-14 sample found surviving).
        let mut max_bob = 0.0f32;
        for _ in 0..40 {
            let s = anim.step(0.1, 4.0, true);
            assert!(s.bob >= 0.0, "bob negative at phase: {}", anim.phase);
            max_bob = max_bob.max(s.bob);
        }
        assert!(max_bob > 0.04, "bob peaks in both half-cycles: {max_bob}");
    }

    #[test]
    fn airborne_decays_blend_and_freezes_phase() {
        let mut anim = ProceduralAnim::new(AnimConfig::default());
        for _ in 0..20 {
            anim.step(0.1, 4.0, true);
        }
        let phase_at_jump = anim.phase;
        assert!(anim.blend > 0.9);
        let mut sample = anim.sample();
        for _ in 0..40 {
            sample = anim.step(0.1, 4.0, false);
        }
        assert_eq!(anim.phase, phase_at_jump);
        assert!(sample.blend < 0.01, "blend decayed: {}", sample.blend);
        assert!(sample.swing.abs() < 0.02);
    }

    #[test]
    fn stationary_and_bad_dt_are_noops() {
        let mut anim = ProceduralAnim::new(AnimConfig::default());
        let s0 = anim.step(0.0, 5.0, true);
        assert_eq!(s0.blend, 0.0);
        assert_eq!(anim.phase, 0.0);
        let sn = anim.step(f32::NAN, 5.0, true);
        assert_eq!(sn.swing, 0.0);
        assert_eq!(anim.phase, 0.0);
        for _ in 0..10 {
            anim.step(0.1, 0.0, true);
        }
        assert_eq!(anim.phase, 0.0);
        assert_eq!(anim.blend, 0.0);
    }

    #[test]
    fn deterministic_replay() {
        let run = || {
            let mut a = ProceduralAnim::new(AnimConfig::default());
            let mut out = Vec::new();
            for i in 0..60 {
                let speed = ((i * 37) % 50) as f32 / 10.0;
                let grounded = i % 9 != 8;
                out.push(a.step(1.0 / 60.0, speed, grounded));
            }
            out
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn anim_oracle_fixture_matches() {
        // Independent differential: tools/anim_oracle.py
        // reimplements these APIs in float64 from the spec.
        // Regenerate with `python3 tools/anim_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/anim_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("anim fixture {}: {e}", path.display()));
        let fv = |t: &[&str]| -> Vec<f32> { t.iter().map(|x| x.parse().unwrap()).collect() };
        let close = |got: f32, want: f32, tol: f32, ctx: &str| {
            assert!((got - want).abs() <= tol, "{ctx}: {got} vs {want}");
        };
        let mut checked = 0usize;
        let mut anim = ProceduralAnim::new(AnimConfig::default());
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || t[0].starts_with('#') {
                continue;
            }
            match t[0] {
                "clipblend" => {
                    let state = match t[2] {
                        "idle" => AnimState::Idle,
                        "walk" => AnimState::Walk,
                        "run" => AnimState::Run,
                        "airborne" => AnimState::Airborne,
                        other => panic!("clipblend state {other}"),
                    };
                    let speed: f32 = t[3].parse().unwrap();
                    let want = fv(&t[4..7]);
                    let got = clip_blend_weights(state, speed);
                    for k in 0..3 {
                        close(got[k], want[k], 1e-6, t[1]);
                    }
                    close(got.iter().sum(), 1.0, 1e-6, "clipblend sum");
                    checked += 1;
                }
                "animstate" => {
                    let speed: f32 = t[2].parse().unwrap();
                    let got = anim_state_for(speed, t[3] == "1");
                    let want = match t[4] {
                        "idle" => AnimState::Idle,
                        "walk" => AnimState::Walk,
                        "run" => AnimState::Run,
                        "airborne" => AnimState::Airborne,
                        other => panic!("animstate want {other}"),
                    };
                    assert_eq!(got, want, "animstate {}", t[1]);
                    checked += 1;
                }
                "blendpose" => {
                    // blendpose <name> <w> <na> <a:3*na> <nb> <b:3*nb> <exp:3*min>
                    let w: f32 = t[2].parse().unwrap();
                    let na: usize = t[3].parse().unwrap();
                    let a_flat = fv(&t[4..4 + 3 * na]);
                    let nb_idx = 4 + 3 * na;
                    let nb: usize = t[nb_idx].parse().unwrap();
                    let b_flat = fv(&t[nb_idx + 1..nb_idx + 1 + 3 * nb]);
                    let exp_flat = fv(&t[nb_idx + 1 + 3 * nb..]);
                    let pts = |f: &[f32]| -> Vec<[f32; 3]> {
                        f.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()
                    };
                    let got = blend_pose_positions(&pts(&a_flat), &pts(&b_flat), w);
                    let want = pts(&exp_flat);
                    assert_eq!(got.len(), want.len(), "blendpose {} len", t[1]);
                    for (g, wp) in got.iter().zip(want.iter()) {
                        for k in 0..3 {
                            close(g[k], wp[k], 2e-6, t[1]);
                        }
                    }
                    checked += 1;
                }
                "procconfig" => {
                    let want = fv(&t[1..6]);
                    let d = AnimConfig::default();
                    close(d.stride_length, want[0], 0.0, "procconfig stride");
                    close(d.blend_rate, want[1], 0.0, "procconfig blend_rate");
                    close(d.reference_speed, want[2], 0.0, "procconfig ref_speed");
                    close(d.bob_amplitude, want[3], 0.0, "procconfig bob");
                    close(d.lean_max, want[4], 0.0, "procconfig lean");
                    checked += 1;
                }
                "procin" => {
                    let v = fv(&t[2..]);
                    anim.step(v[0], v[1], t[4] == "1");
                }
                "procout" => {
                    // procout <i> <phase> <blend> <swing> <bob> <lean>
                    // Tolerances per oracle header (f32 phase error,
                    // incl. the dt=10 step).
                    let v = fv(&t[2..7]);
                    close(anim.phase, v[0], 1e-4, "procout phase");
                    close(anim.blend, v[1], 1e-5, "procout blend");
                    let s = anim.sample();
                    close(s.swing, v[2], 1e-4, "procout swing");
                    close(s.bob, v[3], 5e-5, "procout bob");
                    close(s.lean, v[4], 1e-5, "procout lean");
                    checked += 1;
                }
                _ => {}
            }
        }
        assert!(checked > 120, "oracle records checked: {checked}");
    }
}
