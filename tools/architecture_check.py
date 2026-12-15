#!/usr/bin/env python3
"""Architectural boundary enforcement (ARCHITECTURE.md, Phase 10).

Mechanical checks, exit 1 on any violation:
  1. cryoxide_core has zero external dependencies.
  2. cryoxide_core sources contain no `bevy` usage (code lines only).
  3. Dependency direction: tools depend only on core (+non-bevy
     utility crates already present); bevy plugin depends only on
     core + bevy_*; app must not depend on tools.
  4. reverse-engineering-testing-guide.md unchanged (pinned sha256).
  5. Snapshot magics FPS1/FPSR still present in snapshot code.

Run: python3 tools/architecture_check.py
"""
import hashlib
import json
import os
import re
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GUIDE_SHA256 = "3ead43793ba61433b6f227ec88384a280736cbe0c6d59be07423a2ad80180eaf"

failures = []


def check(cond, msg):
    print(("PASS " if cond else "FAIL ") + msg)
    if not cond:
        failures.append(msg)


def deps(crate):
    with open(os.path.join(ROOT, "crates", crate, "Cargo.toml"), "rb") as f:
        return set(tomllib.load(f).get("dependencies", {}).keys())


def code_lines(path):
    for line in open(path, encoding="utf-8", errors="replace"):
        code = line.split("//", 1)[0]
        yield code


core_deps = deps("cryoxide_core")
check(not core_deps, f"cryoxide_core has zero external deps (got {sorted(core_deps)})")

bevy_hits = []
for dirpath, _dirs, files in os.walk(os.path.join(ROOT, "crates/cryoxide_core/src")):
    for fn in files:
        if fn.endswith(".rs"):
            p = os.path.join(dirpath, fn)
            for i, code in enumerate(code_lines(p), 1):
                if re.search(r"\bbevy\b", code):
                    bevy_hits.append(f"{os.path.relpath(p, ROOT)}:{i}")
check(not bevy_hits, f"cryoxide_core sources free of bevy usage ({bevy_hits[:5]})")

tools_deps = deps("cryoxide_tools")
bad = [d for d in tools_deps if d.startswith("bevy") or d == "cryoxide_app"]
check(not bad, f"cryoxide_tools has no bevy/app deps (got {sorted(tools_deps)})")

bevy_deps = deps("cryoxide_bevy")
bad = [d for d in bevy_deps if d not in ("cryoxide_core",) and not d.startswith("bevy")]
check(not bad, f"cryoxide_bevy depends only on core + bevy_* (got {sorted(bevy_deps)})")

app_deps = deps("cryoxide_app")
check("cryoxide_tools" not in app_deps, "cryoxide_app does not depend on tools")

guide = os.path.join(ROOT, "reverse-engineering-testing-guide.md")
digest = hashlib.sha256(open(guide, "rb").read()).hexdigest()
check(digest == GUIDE_SHA256, "reverse-engineering-testing-guide.md preserved unchanged")

snap = ""
for dirpath, _dirs, files in os.walk(os.path.join(ROOT, "crates/cryoxide_core/src")):
    for fn in files:
        if "snapshot" in fn and fn.endswith(".rs"):
            snap += open(os.path.join(dirpath, fn), encoding="utf-8", errors="replace").read()
check("FPS1" in snap and "FPSR" in snap, "FPS1/FPSR snapshot magics present")


# Source-first map (mandatory since 2026-12-15): SOURCE_MAP.md must
# exist and source_map.json must parse with every listed Rust path
# present on disk.
smap_md = os.path.join(ROOT, "SOURCE_MAP.md")
check(os.path.exists(smap_md), "SOURCE_MAP.md present")
try:
    smap = json.load(open(os.path.join(ROOT, "source_map.json"), encoding="utf-8"))
    missing = [
        rp
        for comp in smap.get("components", [])
        for rp in comp.get("rust", [])
        if not os.path.exists(os.path.join(ROOT, rp))
    ]
    check(not missing, f"source_map.json Rust paths all exist (missing: {missing[:5]})")
except Exception as e:
    check(False, f"source_map.json parses ({e})")

print(f"\n{len(failures)} violation(s)")
sys.exit(1 if failures else 0)
