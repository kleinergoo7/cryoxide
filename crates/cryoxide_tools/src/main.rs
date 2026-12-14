//! `cryoxide-headless`: headless scenario execution, replay, diff, and fuzz.
//!
//! Subcommands:
//!   scenario --config FILE --entities N --ticks N --out-prefix PATH
//!       Generate a deterministic synthetic scenario, run it headless,
//!       and write `<prefix>.snapshot.bin`, `<prefix>.recording.bin`,
//!       `<prefix>.telemetry.jsonl`, `<prefix>.summary.json`.
//!   replay --recording FILE [--snapshot OUT]
//!       Replay a recording and verify its final fingerprint.
//!       Exit 0 = match, 1 = mismatch, 2 = error.
//!   diff SNAPSHOT_A SNAPSHOT_B
//!       Print field-level differences. Exit 1 if snapshots differ.
//!   fuzz --seed N --iterations N
//!       Deterministic fuzz smoke over all parsers/loaders.

use cryoxide_core::config::EngineConfig;
use cryoxide_core::rng::Rng;
use cryoxide_core::scenario::{generate, run_scenario};
use cryoxide_core::snapshot::{diff, Recording, Snapshot};
use cryoxide_core::telemetry::json_escape;
use std::path::PathBuf;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!(
        "usage:\n  cryoxide-headless scenario --config FILE --entities N --ticks N --out-prefix PATH\n  \
         cryoxide-headless replay --recording FILE [--snapshot OUT]\n  \
         cryoxide-headless diff SNAPSHOT_A SNAPSHOT_B\n  \
         cryoxide-headless fuzz --seed N --iterations N"
    );
    std::process::exit(2);
}

struct Args {
    map: std::collections::HashMap<String, String>,
    positional: Vec<String>,
}

fn parse_args(args: &[String]) -> Args {
    let mut map = std::collections::HashMap::new();
    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(key) = a.strip_prefix("--") {
            if i + 1 >= args.len() {
                usage();
            }
            map.insert(key.to_string(), args[i + 1].clone());
            i += 2;
        } else {
            positional.push(a.clone());
            i += 1;
        }
    }
    Args { map, positional }
}

fn get<'a>(args: &'a Args, key: &str) -> &'a str {
    match args.map.get(key) {
        Some(v) => v.as_str(),
        None => {
            eprintln!("error: missing required --{key}");
            usage();
        }
    }
}

fn get_usize(args: &Args, key: &str) -> usize {
    get(args, key).parse().unwrap_or_else(|_| {
        eprintln!("error: --{key} must be a number");
        std::process::exit(2);
    })
}

fn cmd_scenario(args: &Args) -> ExitCode {
    let config_path = PathBuf::from(get(args, "config"));
    let text = match std::fs::read_to_string(&config_path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read config {}: {e}", config_path.display());
            return ExitCode::from(2);
        }
    };
    let config = match EngineConfig::parse(&text) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: invalid config: {e}");
            return ExitCode::from(2);
        }
    };
    let entities = get_usize(args, "entities");
    let ticks = get_usize(args, "ticks");
    let prefix = get(args, "out-prefix");

    let scenario = generate(config, entities, ticks);
    let (final_snap, events) = run_scenario(&scenario);
    let recording =
        Recording::finish(scenario.initial.clone(), scenario.inputs.clone(), &final_snap);

    let write = |suffix: &str, bytes: &[u8]| -> Result<(), std::io::Error> {
        std::fs::write(format!("{prefix}{suffix}"), bytes)
    };
    let telemetry: String = events.iter().map(|e| e.to_json_line()).collect();
    let summary = format!(
        "{{\"tick\":{},\"entities\":{},\"events\":{},\"final_fingerprint\":{},\"config\":{}}}\n",
        final_snap.tick,
        final_snap.entities.len(),
        events.len(),
        final_snap.fingerprint(),
        json_escape(&final_snap.config.to_config_string()),
    );
    for (suffix, bytes) in [
        (".snapshot.bin", final_snap.to_bytes()),
        (".recording.bin", recording.to_bytes()),
        (".telemetry.jsonl", telemetry.into_bytes()),
        (".summary.json", summary.into_bytes()),
    ] {
        if let Err(e) = write(suffix, &bytes) {
            eprintln!("error: writing {prefix}{suffix}: {e}");
            return ExitCode::from(2);
        }
    }
    println!(
        "scenario complete: tick={} entities={} events={} fingerprint={} (0x{:016x})",
        final_snap.tick,
        final_snap.entities.len(),
        events.len(),
        final_snap.fingerprint(),
        final_snap.fingerprint()
    );
    ExitCode::SUCCESS
}

fn cmd_replay(args: &Args) -> ExitCode {
    let path = PathBuf::from(get(args, "recording"));
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", path.display());
            return ExitCode::from(2);
        }
    };
    let recording = match Recording::from_bytes(&bytes) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: invalid recording: {e}");
            return ExitCode::from(2);
        }
    };
    match recording.verify_replay() {
        Ok(true) => {
            let snap = recording.replay().unwrap();
            if let Some(out) = args.map.get("snapshot") {
                if let Err(e) = std::fs::write(out, snap.to_bytes()) {
                    eprintln!("error: writing snapshot: {e}");
                    return ExitCode::from(2);
                }
            }
            println!(
                "REPLAY PASS: final fingerprint matches (0x{:016x}, {} ticks)",
                recording.expected_final_fingerprint,
                snap.tick
            );
            ExitCode::SUCCESS
        }
        Ok(false) => {
            eprintln!("REPLAY FAIL: final fingerprint mismatch");
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("error: replay failed: {e}");
            ExitCode::from(2)
        }
    }
}

fn cmd_diff(args: &Args) -> ExitCode {
    if args.positional.len() != 2 {
        usage();
    }
    let load = |p: &str| -> Result<Snapshot, String> {
        let bytes = std::fs::read(p).map_err(|e| format!("cannot read {p}: {e}"))?;
        Snapshot::from_bytes(&bytes).map_err(|e| format!("invalid snapshot {p}: {e}"))
    };
    let (a, b) = match (load(&args.positional[0]), load(&args.positional[1])) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let differences = diff(&a, &b);
    if differences.is_empty() {
        println!("IDENTICAL: snapshots match");
        ExitCode::SUCCESS
    } else {
        for d in &differences {
            println!("DIFF {d}");
        }
        ExitCode::from(1)
    }
}

fn cmd_fuzz(args: &Args) -> ExitCode {
    let seed: u64 = get(args, "seed").parse().unwrap_or_else(|_| {
        eprintln!("error: --seed must be a number");
        std::process::exit(2);
    });
    let iterations = get_usize(args, "iterations");
    let mut rng = Rng::new(seed);
    // A valid snapshot to mutate from (deeper parser states).
    let valid_snap = {
        let scenario = generate(EngineConfig::default(), 2, 5);
        let (snap, _) = run_scenario(&scenario);
        snap.to_bytes()
    };
    let mut accepted = 0usize;
    for round in 0..iterations {
        let len = (rng.next_u64() % 512) as usize;
        let mut data: Vec<u8> = (0..len).map(|_| rng.next_u64() as u8).collect();
        if round % 2 == 0 && !data.is_empty() {
            let take = len.min(valid_snap.len());
            data[..take].copy_from_slice(&valid_snap[..take]);
            for _ in 0..(rng.next_u64() % 12 + 1) {
                let idx = (rng.next_u64() as usize) % data.len();
                data[idx] ^= (rng.next_u64() as u8) | 1;
            }
        }
        if Snapshot::from_bytes(&data).is_ok() {
            accepted += 1;
        }
        if Recording::from_bytes(&data).is_ok() {
            accepted += 1;
        }
        let text = String::from_utf8_lossy(&data);
        if EngineConfig::parse(&text).is_ok() {
            accepted += 1;
        }
    }
    println!(
        "fuzz complete: seed={seed} iterations={iterations} accepted_inputs={accepted} panics=0"
    );
    ExitCode::SUCCESS
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() < 2 {
        usage();
    }
    let args = parse_args(&argv[2..]);
    match argv[1].as_str() {
        "scenario" => cmd_scenario(&args),
        "replay" => cmd_replay(&args),
        "diff" => cmd_diff(&args),
        "fuzz" => cmd_fuzz(&args),
        _ => usage(),
    }
}
