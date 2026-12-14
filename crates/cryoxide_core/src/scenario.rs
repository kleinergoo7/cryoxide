//! Synthetic scenario generation.
//!
//! A scenario is a fully deterministic fixture: engine config, initial
//! snapshot, and a per-tick input script. Generating the same scenario
//! with the same seed always yields byte-identical fixtures, which is
//! what makes headless differential/regression runs reproducible.

use crate::config::EngineConfig;
use crate::math::Vec3;
use crate::rng::Rng;
use crate::sim::{InputFrame, Simulation};
use crate::snapshot::Snapshot;
use crate::telemetry::Event;

#[derive(Debug, Clone, PartialEq)]
pub struct Scenario {
    pub config: EngineConfig,
    pub initial: Snapshot,
    pub inputs: Vec<InputFrame>,
}

pub fn generate(config: EngineConfig, entity_count: usize, ticks: usize) -> Scenario {
    let mut gen_rng = Rng::new(config.seed ^ 0x5CEA_1234_5678_9ABC);
    let mut sim = Simulation::new(config);
    for _ in 0..entity_count.min(config.max_entities as usize) {
        let position = Vec3::new(
            gen_rng.range_f32(-20.0, 20.0),
            gen_rng.range_f32(0.0, 10.0),
            gen_rng.range_f32(-20.0, 20.0),
        );
        let health = if gen_rng.next_bool() { 100.0 } else { 50.0 };
        // Scenario-generated positions/health are finite by construction.
        let _ = sim.spawn(position, health);
    }
    if entity_count == 0 {
        // Still produce a valid empty initial state.
    }
    let initial = Snapshot::capture(&sim);
    let inputs = (0..ticks)
        .map(|_| {
            let accel = Vec3::new(
                gen_rng.range_f32(-1.0, 1.0) * config.player_accel * 0.5,
                0.0,
                gen_rng.range_f32(-1.0, 1.0) * config.player_accel * 0.5,
            );
            let jump = gen_rng.next_u64() % 37 == 0;
            InputFrame { accel, jump, damage: 0.0, ..Default::default() }
        })
        .collect();
    Scenario { config, initial, inputs }
}

pub fn run_scenario(scenario: &Scenario) -> (Snapshot, Vec<Event>) {
    let mut sim = scenario.initial.restore();
    for input in &scenario.inputs {
        // Scenario inputs are finite by construction; a failure here is
        // a bug in generation, so propagate as a panic-free fallback:
        // stop stepping and return the state reached so far.
        if sim.step(input).is_err() {
            break;
        }
    }
    let events = sim.events().to_vec();
    (Snapshot::capture(&sim), events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic() {
        let cfg = EngineConfig::default();
        let a = generate(cfg, 5, 60);
        let b = generate(cfg, 5, 60);
        assert_eq!(a, b);
        let c = generate(EngineConfig { seed: 999, ..cfg }, 5, 60);
        assert_ne!(a, c);
    }

    #[test]
    fn run_is_deterministic_including_telemetry() {
        let s = generate(EngineConfig::default(), 4, 120);
        let (snap_a, events_a) = run_scenario(&s);
        let (snap_b, events_b) = run_scenario(&s);
        assert_eq!(snap_a, snap_b);
        assert_eq!(events_a, events_b);
        assert_eq!(snap_a.tick, 120);
    }

    #[test]
    fn run_invariants_hold() {
        let s = generate(EngineConfig::default(), 8, 300);
        let (snap, _) = run_scenario(&s);
        for e in &snap.entities {
            assert!(e.position.is_finite(), "non-finite position {:?}", e.position);
            assert!(e.position.y >= snap.config.ground_y - 1e-6);
            assert!(e.health >= 0.0);
        }
    }

    #[test]
    fn empty_scenario_runs() {
        let s = generate(EngineConfig::default(), 0, 10);
        let (snap, _) = run_scenario(&s);
        assert_eq!(snap.tick, 10);
        assert!(snap.entities.is_empty());
    }
}
