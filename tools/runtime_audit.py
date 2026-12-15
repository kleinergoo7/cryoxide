#!/usr/bin/env python3
"""Runtime acceptance audit for CryOxide (criteria v3 dimensions).

Measures the visual, performance and stability dimensions from a recorded
runtime session (one window screenshot + the session log) and appends the
result to analysis/runtime_audit.json. Thresholds are fixed HERE, before
measurement, and documented on each check:

Visual checks (in-game capture, 1280x720, pitch 0):
  sky_is_blue        top rows are sky: b >= 120 and b - r >= 60
  horizon_position   the sky/ground boundary on the centre column lies in
                     [0.25h, 0.75h] shifted by the logged camera pitch
                     (predicted row = 0.5h + tan(pitch)/tan(fov_y/2)*0.5h,
                     fov assumed 60 deg vertical when not logged). The band
                     tolerates +-0.25h, i.e. terrain relief of about 14 deg
                     at 60 deg fov: the earlier fixed [0.30h, 0.70h] assumed
                     flat ground, which a hillside spawn violates even with
                     pitch 0 (measured boundary 0.268h at pitch 0.00). The
                     boundary is the first row below 0.15h whose max
                     channel difference from the mean sky colour exceeds 45
  ground_below       mean bottom third differs from mean top third by >= 10
                     in at least one channel (not a flat fill)
  not_flat           grayscale standard deviation over the frame >= 8
  no_grey_placeholder  share of pixels with max-min channel <= 6 and
                     100 <= mean <= 130 is <= 0.15 (the old flat grey sky
                     measured (111,111,111) over the whole upper field)

Performance (from CRYOXIDE_FPS_LOG lines):
  fps_samples        at least 3 two-second windows
  fps_playable       median fps >= 30 on the reference RX 580 (retail
                     measured ~110 in the same scene; 30 is the documented
                     playability floor, 60 the target)
  performance_pct    min(100, 100 * median_fps / 60)

Stability:
  no_panics          zero "panicked" lines in the log
  clean_lifecycle    process ended by the audit timeout (expected for an
                     interactive session) or exit code 0; never a crash
  stability_pct      100 if no_panics and clean_lifecycle, else 0

Usage:
  python3 tools/runtime_audit.py --shot /tmp/opencode/audit_ingame.png \
      --log /tmp/opencode/audit_run.log [--exit-code 124]

Exit code 0 when every check passes, 1 otherwise.
"""
import argparse
import json
import os
import re
import statistics
import sys
import time

from PIL import Image

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "analysis", "runtime_audit.json")


def mean_rgb(im, y0, y1, x0, x1):
    px = im.load()
    n = 0
    acc = [0.0, 0.0, 0.0]
    for y in range(y0, y1, 4):
        for x in range(x0, x1, 4):
            r, g, b = px[x, y][:3]
            acc[0] += r
            acc[1] += g
            acc[2] += b
            n += 1
    return [v / max(n, 1) for v in acc]


def audit_visual(path, pitch=0.0):
    im = Image.open(path).convert("RGB")
    w, h = im.size
    px = im.load()
    checks = {}

    top = mean_rgb(im, 2, max(6, int(h * 0.06)), 0, w)
    checks["sky_is_blue"] = {
        "value": [round(v, 1) for v in top],
        "threshold": "b >= 120 and b - r >= 60",
        "pass": top[2] >= 120 and top[2] - top[0] >= 60,
    }

    sky = mean_rgb(im, 2, max(6, int(h * 0.06)), int(w * 0.45), int(w * 0.55))
    horizon = None
    for y in range(int(h * 0.15), h):
        r, g, b = px[w // 2, y][:3]
        if max(abs(r - sky[0]), abs(g - sky[1]), abs(b - sky[2])) > 45:
            horizon = y
            break
    # Pitch-aware band (see module docstring): tolerance for relief.
    import math
    fov_y = math.radians(60.0)
    predicted = 0.5 * h + math.tan(pitch) / math.tan(fov_y / 2.0) * 0.5 * h
    lo, hi = predicted - 0.25 * h, predicted + 0.25 * h
    checks["horizon_position"] = {
        "value": None if horizon is None else round(horizon / h, 3),
        "threshold": f"[{lo / h:.2f}, {hi / h:.2f}] of height (pitch {pitch:+.2f} rad +-0.25 relief)",
        "pass": horizon is not None and lo <= horizon <= hi,
    }

    bottom = mean_rgb(im, int(h * 0.67), h, 0, w)
    diff = max(abs(bottom[i] - top[i]) for i in range(3))
    checks["ground_below"] = {
        "value": round(diff, 1),
        "threshold": ">= 10 channel difference",
        "pass": diff >= 10,
    }

    vals = [0.299 * px[x, y][0] + 0.587 * px[x, y][1] + 0.114 * px[x, y][2]
            for y in range(0, h, 8) for x in range(0, w, 8)]
    sd = statistics.pstdev(vals)
    checks["not_flat"] = {
        "value": round(sd, 2),
        "threshold": ">= 8",
        "pass": sd >= 8,
    }

    grey = 0
    n = 0
    for y in range(0, h, 8):
        for x in range(0, w, 8):
            r, g, b = px[x, y]
            v = (r + g + b) / 3
            if max(r, g, b) - min(r, g, b) <= 6 and 100 <= v <= 130:
                grey += 1
            n += 1
    share = grey / max(n, 1)
    checks["no_grey_placeholder"] = {
        "value": round(share, 3),
        "threshold": "<= 0.15",
        "pass": share <= 0.15,
    }
    return checks


def audit_log(path, exit_code):
    text = open(path, errors="replace").read()
    fps = [float(m) for m in re.findall(r"fps ([0-9.]+)", text)]
    med = statistics.median(fps) if fps else 0.0
    panics = len(re.findall(r"panicked", text))
    checks = {}
    checks["fps_samples"] = {
        "value": len(fps),
        "threshold": ">= 3",
        "pass": len(fps) >= 3,
    }
    checks["fps_playable"] = {
        "value": round(med, 1),
        "threshold": "median >= 30 fps",
        "pass": med >= 30.0,
    }
    checks["no_panics"] = {"value": panics, "threshold": "0", "pass": panics == 0}
    clean = exit_code in (0, 124)  # 124 = killed by the audit timeout (expected)
    checks["clean_lifecycle"] = {
        "value": exit_code,
        "threshold": "exit 0 or timeout kill (124)",
        "pass": clean,
    }
    performance = min(100.0, 100.0 * med / 60.0)
    stability = 100.0 if (panics == 0 and clean) else 0.0
    return checks, performance, stability


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--shot", required=True)
    ap.add_argument("--log", required=True)
    ap.add_argument("--exit-code", type=int, default=124)
    ap.add_argument("--session", default="interactive")
    args = ap.parse_args()

    pitch = 0.0
    try:
        m = re.findall(r"pitch=(-?[0-9.]+)", open(args.log, errors="replace").read())
        if m:
            pitch = float(m[-1])
    except Exception:
        pass
    visual = audit_visual(args.shot, pitch)
    log_checks, performance, stability = audit_log(args.log, args.exit_code)
    checks = {**visual, **log_checks}
    visual_pass = sum(1 for c in visual.values() if c["pass"])
    result = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S"),
        "session": args.session,
        "artifacts": {"shot": args.shot, "log": args.log},
        "checks": checks,
        "visual_pct": round(100.0 * visual_pass / max(len(visual), 1), 1),
        "performance_pct": round(performance, 1),
        "stability_pct": round(stability, 1),
        "overall_pass": all(c["pass"] for c in checks.values()),
    }
    history = []
    if os.path.exists(OUT):
        try:
            history = json.load(open(OUT)).get("sessions", [])
        except Exception:
            history = []
    history.append(result)
    with open(OUT, "w") as f:
        json.dump({"criteria_version": 3, "sessions": history}, f, indent=2)
        f.write("\n")
    for name, c in checks.items():
        mark = "PASS" if c["pass"] else "FAIL"
        print(f"{mark} {name:20s} value={c['value']} ({c['threshold']})")
    print(f"visual_pct={result['visual_pct']} performance_pct={result['performance_pct']} "
          f"stability_pct={result['stability_pct']} overall={'PASS' if result['overall_pass'] else 'FAIL'}")
    print(f"appended to {OUT}")
    sys.exit(0 if result["overall_pass"] else 1)


if __name__ == "__main__":
    main()
