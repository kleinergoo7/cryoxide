#!/usr/bin/env python3
"""Runtime-integration and edge-case audit for CryOxide (criteria v3).

Runtime integration (launch the actual executable, scripted flow, no
synthetic X11 input) - each check is 1 point, runtime_integration_pct =
100 * passed / 6:
  window_created    the app starts and the shot is captured (an in-app
                    screenshot file exists after the run)
  assets_loaded     log contains full island terrain AND the mission
                    entity world
  frames_presented  at least 3 FPS windows logged (CRYOXIDE_FPS_LOG=1)
  input_to_sim      the scripted Enter started gameplay and the pause
                    stats/save show a nonzero sim tick
  save_load_round   a checkpoint saved AND reloaded in the same session
  no_panic          no "panicked" in the log

Edge cases - boundary/robustness evidence already in the tree:
  fuzz_parsers       cryoxide-headless fuzz --seed 7 --iterations 2000
                     reports panics=0
  integration_suite  cargo test -p cryoxide_core --test minigoal2
                     (determinism, differential, replay, properties,
                     parser fuzz) all pass
  edge_cases_pct = 100 * passed / 2

Gameplay completeness (second scripted launch of the executable) -
each check is 1 point, gameplay_completeness_pct = 100 * passed / 7:
  moved            the eye position changes by >= 2 m across FPS windows
  jumped           a Jump audio cue (sim Jumped event)
  landed           a Land audio cue (sim Landed event)
  grenade_used     an ItemUse cue after the G token
  checkpoint_saved "saved slot" logged
  checkpoint_loaded "loaded slot" logged
  no_panic         no "panicked" in the log

Writes analysis/integration_audit.json.
"""
import json
import os
import re
import shutil
import subprocess
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "analysis", "integration_audit.json")
BIN = "target/release/cryoxide"
HEADLESS = "target/debug/cryoxide-headless"
SHOT_PREFIX = "/tmp/opencode/integration_audit"
SCRIPT = "enter,enter,enter,tab,down,enter,down,enter,enter"


def main():
    # Fresh slot directory so the save check is unambiguous.
    saves = os.path.join(ROOT, "config", "saves")
    shutil.rmtree(saves, ignore_errors=True)
    env = dict(os.environ)
    env.update({
        "CRYOXIDE_FPS_LOG": "1",
        "CRYOXIDE_FRONTEND_DEBUG": "1",
        "CRYOXIDE_FRONTEND_SCRIPT": SCRIPT,
        "CRYOXIDE_SCREENSHOT": SHOT_PREFIX,
        "CRYOXIDE_SCREENSHOT_AT": "6",
    })
    r = subprocess.run(["timeout", "60", BIN], cwd=ROOT, env=env,
                       capture_output=True, text=True)
    log = r.stdout + r.stderr

    checks = {}
    checks["window_created"] = {
        "value": os.path.exists(f"{SHOT_PREFIX}_0.png"),
        "threshold": "in-app screenshot written",
        "pass": os.path.exists(f"{SHOT_PREFIX}_0.png"),
    }
    checks["assets_loaded"] = {
        "value": ("loaded FULL island terrain" in log, "mission flow entity world" in log),
        "threshold": "island terrain and mission entities in the log",
        "pass": "loaded FULL island terrain" in log and "mission flow entity world" in log,
    }
    fps = [float(x) for x in re.findall(r"fps ([0-9.]+)", log)]
    checks["frames_presented"] = {
        "value": len(fps),
        "threshold": ">= 3 FPS windows",
        "pass": len(fps) >= 3,
    }
    m = re.search(r"saved slot (\d+) \(tick (\d+)\)", log)
    saved_tick = int(m.group(2)) if m else 0
    checks["input_to_sim"] = {
        "value": saved_tick,
        "threshold": "sim tick > 0 after scripted Start",
        "pass": saved_tick > 0,
    }
    loaded = re.search(r"loaded slot (\d+) \(tick (\d+)\)", log)
    checks["save_load_round"] = {
        "value": (bool(m), bool(loaded)),
        "threshold": "saved and loaded in-session",
        "pass": bool(m) and bool(loaded),
    }
    checks["no_panic"] = {
        "value": log.count("panicked"),
        "threshold": "0",
        "pass": "panicked" not in log,
    }
    runtime = 100.0 * sum(1 for c in checks.values() if c["pass"]) / len(checks)

    # Edge cases: parser fuzz CLI + integration suite.
    f = subprocess.run([HEADLESS, "fuzz", "--seed", "7", "--iterations", "2000"],
                       cwd=ROOT, capture_output=True, text=True)
    fuzz_ok = "panics=0" in (f.stdout + f.stderr)
    checks["fuzz_parsers"] = {
        "value": (f.stdout + f.stderr).strip().splitlines()[-1] if (f.stdout + f.stderr).strip() else "",
        "threshold": "panics=0",
        "pass": fuzz_ok,
    }
    t = subprocess.run(["cargo", "test", "-p", "cryoxide_core", "--test", "minigoal2"],
                       cwd=ROOT, capture_output=True, text=True)
    mm = re.search(r"(\d+) passed; (\d+) failed", t.stdout)
    passed, failed = (int(mm.group(1)), int(mm.group(2))) if mm else (0, 0)
    checks["integration_suite"] = {
        "value": f"{passed} passed / {failed} failed",
        "threshold": "all pass",
        "pass": passed > 0 and failed == 0,
    }
    edge = 100.0 * (int(fuzz_ok) + int(passed > 0 and failed == 0)) / 2

    # --- Gameplay completeness session ---
    gp_env = dict(os.environ)
    gp_env.update({
        "CRYOXIDE_FRONTEND_SCRIPT": "enter,enter,enter,w*40,space,w*5,g,1,tab,down,enter,down,enter,enter",
        "CRYOXIDE_AUDIO_DEBUG": "1",
        "CRYOXIDE_FPS_LOG": "1",
    })
    g = subprocess.run(["timeout", "75", BIN], cwd=ROOT, env=gp_env,
                       capture_output=True, text=True)
    glog = g.stdout + g.stderr
    eyes = [[float(v) for v in m.split(",")]
            for m in re.findall(r"eye=\(([-0-9.,]+)\)", glog)]
    moved = 0.0
    if len(eyes) >= 2:
        for a, b in zip(eyes, eyes[1:]):
            moved = max(moved, sum((a[k] - b[k]) ** 2 for k in range(3)) ** 0.5)
    gp = {
        "moved": {"value": round(moved, 1), "threshold": ">= 2 m", "pass": moved >= 2.0},
        "jumped": {"value": "Jump" in glog, "threshold": "Jump cue", "pass": "audio cue Jump" in glog},
        "landed": {"value": "Land" in glog, "threshold": "Land cue", "pass": "audio cue Land" in glog},
        "grenade_used": {
            "value": glog.count("audio cue ItemUse"),
            "threshold": ">= 1 ItemUse cue",
            "pass": "audio cue ItemUse" in glog,
        },
        "checkpoint_saved": {
            "value": "saved slot" in glog,
            "threshold": "saved slot logged",
            "pass": "saved slot" in glog,
        },
        "checkpoint_loaded": {
            "value": "loaded slot" in glog,
            "threshold": "loaded slot logged",
            "pass": "loaded slot" in glog,
        },
        "no_panic": {"value": glog.count("panicked"), "threshold": "0", "pass": "panicked" not in glog},
    }
    gameplay = 100.0 * sum(1 for c in gp.values() if c["pass"]) / len(gp)
    checks.update({f"gameplay_{k}": v for k, v in gp.items()})

    result = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S"),
        "criteria_version": 3,
        "script": SCRIPT,
        "checks": checks,
        "runtime_integration_pct": round(runtime, 1),
        "edge_cases_pct": round(edge, 1),
        "gameplay_completeness_pct": round(gameplay, 1),
    }
    with open(OUT, "w") as fh:
        json.dump(result, fh, indent=2)
        fh.write("\n")
    for name, c in checks.items():
        print(f"{'PASS' if c['pass'] else 'FAIL'} {name:20s} {c['value']}")
    print(f"runtime_integration_pct={result['runtime_integration_pct']} edge_cases_pct={result['edge_cases_pct']} "
          f"gameplay_completeness_pct={result['gameplay_completeness_pct']}")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
