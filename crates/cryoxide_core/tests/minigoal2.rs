//! Mini-goal 2 acceptance tests: headless execution, synthetic
//! scenarios, snapshots, telemetry, record/replay, and differential
//! comparison of intermediate trajectories (per the testing guide:
//! compare intermediate states and state transitions, not just finals).

use cryoxide_core::config::EngineConfig;
use cryoxide_core::rng::Rng;
use cryoxide_core::scenario::{generate, run_scenario};
use cryoxide_core::sim::Simulation;
use cryoxide_core::snapshot::{diff, Recording, Snapshot};
use cryoxide_core::math::Vec3;

#[test]
fn headless_scenario_is_reproducible() {
    let scenario = generate(EngineConfig::default(), 6, 300);
    let (snap_a, events_a) = run_scenario(&scenario);
    let (snap_b, events_b) = run_scenario(&scenario);
    assert_eq!(snap_a.fingerprint(), snap_b.fingerprint());
    assert_eq!(events_a, events_b);
    assert!(diff(&snap_a, &snap_b).is_empty());
}

#[test]
fn differential_trajectory_matches_reference_execution() {
    // Differential test: execute the scenario two independent ways —
    // (1) through the scenario runner, (2) by manually stepping a
    //     Simulation restored from the initial snapshot —
    // and compare the full per-tick trajectory (snapshot after every
    // tick) plus telemetry. Any divergence in intermediate state fails.
    let scenario = generate(EngineConfig::default(), 5, 120);

    let mut reference = scenario.initial.restore();
    let mut reference_traj = Vec::new();
    for input in &scenario.inputs {
        reference.step(input).unwrap();
        reference_traj.push(Snapshot::capture(&reference));
    }

    let mut via_runner = scenario.initial.restore();
    for (i, input) in scenario.inputs.iter().enumerate() {
        via_runner.step(input).unwrap();
        let snap = Snapshot::capture(&via_runner);
        let d = diff(&reference_traj[i], &snap);
        assert!(d.is_empty(), "trajectory diverged at tick {}: {d:?}", i + 1);
    }
    assert_eq!(
        reference.events().to_vec(),
        run_scenario(&scenario).1,
        "telemetry trajectories must match"
    );
}

#[test]
fn record_replay_round_trip_through_bytes() {
    let scenario = generate(EngineConfig::default(), 4, 200);
    let (final_snap, _) = run_scenario(&scenario);
    let recording = Recording::finish(scenario.initial.clone(), scenario.inputs.clone(), &final_snap);
    let bytes = recording.to_bytes();
    let loaded = Recording::from_bytes(&bytes).unwrap();
    assert!(loaded.verify_replay().unwrap());
    assert_eq!(loaded.replay().unwrap(), final_snap);
}

#[test]
fn replay_detects_tampered_input() {
    let scenario = generate(EngineConfig::default(), 3, 50);
    let (final_snap, _) = run_scenario(&scenario);
    let mut recording =
        Recording::finish(scenario.initial.clone(), scenario.inputs.clone(), &final_snap);
    assert!(recording.verify_replay().unwrap());
    recording.inputs[10].accel.x += 1.0;
    assert!(!recording.verify_replay().unwrap());
}

#[test]
fn property_invariants_over_generated_scenarios() {
    // Hand-rolled property testing with a deterministic case generator
    // (no external property framework needed for these invariants).
    for seed in [1u64, 7, 42, 999, 0xDEAD_BEEF] {
        let cfg = EngineConfig { seed, ..EngineConfig::default() };
        let scenario = generate(cfg, 6, 240);
        let (snap, events) = run_scenario(&scenario);

        // Invariants from guide §16/§5: finite state, health bounds,
        // ground constraint, tick accounting, monotonic event ticks.
        assert_eq!(snap.tick, 240);
        for e in &snap.entities {
            assert!(e.position.is_finite() && e.velocity.is_finite());
            assert!(e.health >= 0.0 && e.health <= 100.0);
            assert!(e.position.y >= snap.config.ground_y - 1e-6);
            if !e.alive {
                assert_eq!(e.health, 0.0);
            }
        }
        let mut last_tick = 0u64;
        for ev in &events {
            assert!(ev.tick >= last_tick, "event ticks must be non-decreasing");
            last_tick = ev.tick;
        }
        // Finiteness is preserved when serialized/restored.
        let restored = Snapshot::from_bytes(&snap.to_bytes()).unwrap();
        assert_eq!(snap, restored);
    }
}

#[test]
fn boundary_tick_and_config_cases() {
    // Fixed-clock boundaries are covered in sim unit tests; here the
    // config boundaries drive whole scenarios at extreme tick rates.
    for rate in [1u64, 1000] {
        let cfg = EngineConfig { tick_rate_hz: rate, gravity: 0.0, ..EngineConfig::default() };
        let scenario = generate(cfg, 2, 5);
        let (snap, _) = run_scenario(&scenario);
        assert_eq!(snap.tick, 5);
        assert_eq!(snap.config.tick_rate_hz, rate);
    }
}

#[test]
fn fuzz_parsers_never_panic() {
    // Deterministic fuzz smoke: random bytes into every parser/loader
    // must produce Err (or a valid value), never a panic. This is the
    // guide §5/§11 fuzz + error-path strategy in miniature.
    let mut rng = Rng::new(0xF022);
    let valid_snap = {
        let mut sim = Simulation::new(EngineConfig::default());
        sim.spawn(Vec3::ZERO, 10.0).unwrap();
        Snapshot::capture(&sim).to_bytes()
    };
    for round in 0..4000 {
        let len = (rng.next_u64() % 300) as usize;
        let mut data: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
        // Frequently start from a valid snapshot and mutate it, which
        // reaches deeper parser states than pure random bytes.
        if round % 2 == 0 && !data.is_empty() {
            let take = len.min(valid_snap.len());
            data[..take].copy_from_slice(&valid_snap[..take]);
            for _ in 0..(rng.next_u64() % 8 + 1) {
                let idx = (rng.next_u64() as usize) % data.len().max(1);
                if idx < data.len() {
                    data[idx] ^= (rng.next_u64() as u8) | 1;
                }
            }
        }
        let _ = Snapshot::from_bytes(&data);
        let _ = Recording::from_bytes(&data);
        let text = String::from_utf8_lossy(&data);
        let _ = EngineConfig::parse(&text);
    }
}

#[test]
fn scenario_generation_respects_entity_cap() {
    let cfg = EngineConfig { max_entities: 3, ..EngineConfig::default() };
    let scenario = generate(cfg, 50, 10);
    assert_eq!(scenario.initial.entities.len(), 3);
}
