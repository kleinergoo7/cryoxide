#!/usr/bin/env python3
"""Temporal and numerical fidelity audit for CryOxide (criteria v3).

Temporal fidelity (deterministic tick ordering / replayability):
  check 1  two identical headless scenario runs produce the same
           fingerprint
  check 2  their snapshots are byte-identical (`diff IDENTICAL`)
  check 3  replaying the committed recording reproduces the reference
           fingerprint (`REPLAY PASS`)
  check 4  the replayed snapshot matches the reference snapshot
           (`diff IDENTICAL`)
  temporal_pct = 100 * passed / 4

Numerical fidelity (agreement with independent implementations):
  runs `cargo test -p cryoxide_core --lib matches_python_oracle` and
  parses its "N passed; M failed" line.
  numerical_pct = 100 * passed / (passed + failed), 0 when none ran.

Both are engine-wide measurements: temporal applies to every subsystem
(the sim is deterministic for all of them), numerical is only credited
to subsystems that already have an INDEPENDENT_RUNTIME item
(tools/fidelity.py).

Writes analysis/determinism_audit.json. Usage:
  python3 tools/determinism_audit.py [--bin target/debug/cryoxide-headless]
"""
import argparse
import json
import os
import re
import subprocess
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "analysis", "determinism_audit.json")


def run(cmd, **kw):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, **kw)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default="target/debug/cryoxide-headless")
    args = ap.parse_args()
    tmp = tempfile.mkdtemp(prefix="cryodet-")
    checks = {}

    fps = []
    for tag in ("a", "b"):
        r = run([args.bin, "scenario", "--config", "config/engine.cfg",
                 "--entities", "6", "--ticks", "300",
                 "--out-prefix", os.path.join(tmp, tag)])
        m = re.search(r"fingerprint=(\d+) \(0x([0-9a-f]+)\)", r.stdout)
        fps.append(m.group(2) if m else None)
    checks["scenario_fingerprint_stable"] = {
        "value": fps,
        "threshold": "two runs equal",
        "pass": fps[0] is not None and fps[0] == fps[1],
    }

    r = run([args.bin, "diff", os.path.join(tmp, "a.snapshot.bin"),
             os.path.join(tmp, "b.snapshot.bin")])
    checks["scenario_snapshots_identical"] = {
        "value": r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr.strip(),
        "threshold": "IDENTICAL",
        "pass": "IDENTICAL" in r.stdout,
    }

    r = run([args.bin, "replay", "--recording", "analysis/fixtures/sample.recording.bin",
             "--snapshot", os.path.join(tmp, "replayed.snapshot.bin")])
    checks["replay_pass"] = {
        "value": r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr.strip(),
        "threshold": "REPLAY PASS",
        "pass": "REPLAY PASS" in r.stdout,
    }
    r = run([args.bin, "diff", os.path.join(tmp, "replayed.snapshot.bin"),
             "analysis/fixtures/sample-replayed.snapshot.bin"])
    checks["replayed_snapshot_identical"] = {
        "value": r.stdout.strip().splitlines()[-1] if r.stdout.strip() else r.stderr.strip(),
        "threshold": "IDENTICAL",
        "pass": "IDENTICAL" in r.stdout,
    }
    temporal = 100.0 * sum(1 for c in checks.values() if c["pass"]) / len(checks)

    r = run(["cargo", "test", "-p", "cryoxide_core", "--lib",
             "matches_python_oracle"])
    m = re.search(r"(\d+) passed; (\d+) failed", r.stdout)
    passed, failed = (int(m.group(1)), int(m.group(2))) if m else (0, 0)
    # Per-subsystem dimensions from the same oracle set.
    def oracle(filter_):
        rr = run(["cargo", "test", "-p", "cryoxide_core", "--lib", filter_])
        mm = re.search(r"(\d+) passed; (\d+) failed", rr.stdout)
        if not mm:
            return 0.0
        ok, bad = int(mm.group(1)), int(mm.group(2))
        return 100.0 * ok / (ok + bad) if ok + bad else 0.0
    anim = oracle("anim_oracle")
    phys = oracle("physics_matches_python_oracle")
    # Asset compatibility: every real-file differential in core
    # (real_* filters: pak/DDS/heightmap/animation/level/CGF/...).
    rr = run(["cargo", "test", "-p", "cryoxide_core", "--lib", "real_"])
    mm = re.search(r"(\d+) passed; (\d+) failed", rr.stdout)
    if mm:
        rok, rbad = int(mm.group(1)), int(mm.group(2))
        asset = 100.0 * rok / (rok + rbad) if rok + rbad else 0.0
    else:
        asset = 0.0
    checks["asset_real_file_differentials"] = {
        "value": f"{rok if mm else 0} passed / {rbad if mm else 0} failed",
        "threshold": "all real-file differentials pass",
        "pass": bool(mm) and rbad == 0 and rok > 0,
    }
    checks["animation_oracle"] = {
        "value": anim, "threshold": "all anim oracle tests pass",
        "pass": anim == 100.0,
    }
    checks["physics_oracle"] = {
        "value": phys, "threshold": "physics oracle passes",
        "pass": phys == 100.0,
    }
    numerical = 100.0 * passed / (passed + failed) if passed + failed else 0.0
    checks["oracle_differentials"] = {
        "value": f"{passed} passed / {failed} failed",
        "threshold": "all applicable oracle differentials pass",
        "pass": passed > 0 and failed == 0,
    }

    result = {
        "timestamp": __import__("time").strftime("%Y-%m-%dT%H:%M:%S"),
        "criteria_version": 3,
        "commands": {
            "scenario": f"{args.bin} scenario --config config/engine.cfg --entities 6 --ticks 300",
            "replay": f"{args.bin} replay --recording analysis/fixtures/sample.recording.bin",
            "numerical": "cargo test -p cryoxide_core --lib matches_python_oracle",
        },
        "checks": checks,
        "temporal_pct": round(temporal, 1),
        "numerical_pct": round(numerical, 1),
        "animation_fidelity_pct": round(anim, 1),
        "physics_fidelity_pct": round(phys, 1),
        "asset_compatibility_pct": round(asset, 1),
    }
    with open(OUT, "w") as f:
        json.dump(result, f, indent=2)
        f.write("\n")
    for name, c in checks.items():
        print(f"{'PASS' if c['pass'] else 'FAIL'} {name:30s} {c['value']}")
    print(f"temporal_pct={result['temporal_pct']} numerical_pct={result['numerical_pct']}")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
