#!/usr/bin/env python3
"""Generate FIDELITY.md + fidelity.json from evidence-backed items.

Single source of truth: ITEMS below. Each item carries the highest
evidence level actually reached (missing < inferred < implemented
< tested < verified), per AGENTS.md. Percentages are computed from
item counts only -- never from raw test counts and never counting
unknown/untested behavior as matched. Mutation score is null until
a mutation run exists. Re-run after every mini-goal; snapshots in
the JSON are appended by hand (see SNAPSHOT_NOTE in the output).
"""
import json
import os
import re
import subprocess

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# level -> rank
LEVELS = {"missing": 0, "inferred": 1, "implemented": 2, "tested": 3, "verified": 4}

# Acceptance-criteria version. Version 2 (2026-12-14) separates HOW a
# "verified" item was verified: against our own outputs, against a C
# reconstruction we wrote, against an independent runtime, or formally.
# Historical snapshots without the field are version 1 and are NOT
# comparable on the independent metric (the denominator/classes changed).
CRITERIA_VERSION = 3

# Non-compensatory dimension model (criteria v3, 2026-12-15). A
# subsystem's accepted fidelity is its LOWEST applicable dimension; the
# project's is the lowest required subsystem. Unknown behavior earns
# zero credit, so an unmeasured applicable dimension caps acceptance at
# 0 until it is measured. The four dimensions below are the only ones
# currently measured by this generator (from per-item evidence); the
# rest are listed in UNMEASURED_DIMENSIONS and reported as zero credit.
MEASURED_DIMENSIONS = (
    "implementation_completeness",  # items >= implemented
    "test_coverage",                # items >= tested
    "behavioral_fidelity",          # items >= verified (differential)
    "independent_verification",     # INDEPENDENT_RUNTIME/FORMAL items
)
UNMEASURED_DIMENSIONS = (
    "decompilation_analysis",
    "structural_understanding",
    "visual_fidelity",
    "audio_fidelity",
    "asset_compatibility",
    "numerical_fidelity",
    "physics_fidelity",
    "temporal_fidelity",
    "animation_fidelity",
    "runtime_integration",
    "gameplay_completeness",
    "mutation_testing",
    "edge_cases",
    "quirks",
    "performance",
    "stability",
)
THRESHOLDS = (0, 10, 25, 50, 75, 90, 95, 100)
# Subsystems that consume real game assets (so asset compatibility from
# the real-file differentials is applicable to them). Pure-math
# subsystems (camera, controller, combat, AI, vehicle, environment,
# physics) are driven by synthetic scenarios, and the decompilation
# targets are binary-semantics only - asset compatibility is not
# applicable there.
# Documented-quirk ownership by ID prefix (QUIRKS.md). "Reproduced" and
# "Corrected" count as handled (matched or deliberately diverged and
# documented); "Documented-only"/"Unresolved" earn no verified credit.
QUIRK_SUBSYSTEM = {
    "CPU": "decompilation-targets",
    "SWAP": "decompilation-targets",
    "DDS": "rendering-presentation",
    "HM": "terrain-heightmap",
    "CGF": "legacy-assets",
    "BAI": "ai-navigation",
    "CAF": "animation-data",
}


def quirk_scores(text):
    """Per-subsystem percentage of documented quirks that are handled."""
    out = {}
    for line in text.splitlines():
        m = re.match(r"\|\s*Q-([A-Z]+)-\d+\s*\|.*\|\s*([^|]+?)\s*\|\s*$", line)
        if not m:
            continue
        sub = QUIRK_SUBSYSTEM.get(m.group(1))
        if not sub:
            continue
        status = m.group(2).strip().lower()
        d = out.setdefault(sub, {"handled": 0, "total": 0})
        d["total"] += 1
        if status.startswith("reproduced") or status.startswith("corrected"):
            d["handled"] += 1
    return {k: round(100.0 * v["handled"] / v["total"], 1) for k, v in out.items()}


# Subsystems exercised by the recorded gameplay session
# (tools/integration_audit.py: move/jump/grenade/save/load).
GAMEPLAY_SUBSYSTEMS = {
    "simulation-core", "combat-interaction", "ai-navigation",
    "vehicles", "environment", "app-executable",
}
ASSET_COMPAT_SUBSYSTEMS = {
    "simulation-core", "terrain-heightmap", "rendering-presentation",
    "animation-data", "legacy-assets", "audio", "app-executable",
}

EVIDENCE_CLASSES = ("SELF_ORACLE", "RECONSTRUCTED_PARITY",
                    "INDEPENDENT_RUNTIME", "FORMAL")
# Only non-default entries are listed. Everything else is SELF_ORACLE,
# or NONE when the level is missing/inferred.
CLASS_OVERRIDES = {
    ("simulation-core", "seeded RNG vectors"): "INDEPENDENT_RUNTIME",
    ("simulation-core", "mission entity list + archetype resolution"): "INDEPENDENT_RUNTIME",
    ("rendering-presentation", "DDS texture decode (DXT1/3/5 all mips)"): "INDEPENDENT_RUNTIME",
    ("audio", "WAV PCM 8/16/24 decode"): "INDEPENDENT_RUNTIME",
    ("audio", "MP2 synthesis filterbank"): "INDEPENDENT_RUNTIME",
    ("audio", "Ogg container + Vorbis ID/setup headers"): "INDEPENDENT_RUNTIME",
    ("audio", "Vorbis audio decode"): "INDEPENDENT_RUNTIME",
    ("legacy-assets", ".pak ZIP/ZIP64 reader (memory + streaming)"): "INDEPENDENT_RUNTIME",
    ("legacy-assets", "DEFLATE inflate (stored/fixed/dynamic)"): "INDEPENDENT_RUNTIME",
    ("decompilation-targets", "CrySystem CPU detection"): "INDEPENDENT_RUNTIME",
    ("decompilation-targets", "CryRenderD3D10 swapchain planning"): "RECONSTRUCTED_PARITY",
    ("decompilation-targets", "CryRenderD3D10 device creation planning"): "RECONSTRUCTED_PARITY",
    ("decompilation-targets", "CrySystem CVar groups"): "RECONSTRUCTED_PARITY",
    ("combat-interaction", "raycasts (statics/ramps/terrain/bodies/entities)"): "INDEPENDENT_RUNTIME",
    ("character-controller", "AABB collision + step-up + ramps"): "INDEPENDENT_RUNTIME",
    ("character-controller", "terrain heightfield collision"): "INDEPENDENT_RUNTIME",
    ("character-controller", "slope velocity projection + tangential gravity"): "INDEPENDENT_RUNTIME",
    ("camera", "CameraRig smoothing/FOV/bob"): "INDEPENDENT_RUNTIME",
    ("camera", "recoil + trauma shake + landing dip"): "INDEPENDENT_RUNTIME",
    ("vehicles", "planar bicycle model"): "INDEPENDENT_RUNTIME",
    ("vehicles", "surface snap"): "INDEPENDENT_RUNTIME",
    ("physics-rigid-bodies", "integration + contacts vs statics/terrain/bodies"): "INDEPENDENT_RUNTIME",
    ("physics-rigid-bodies", "rotation + contact-friction spin-up"): "INDEPENDENT_RUNTIME",
    ("physics-rigid-bodies", "sleeping/wake"): "INDEPENDENT_RUNTIME",
    ("physics-rigid-bodies", "swept-TOI CCD vs statics/ground"): "INDEPENDENT_RUNTIME",
    ("physics-rigid-bodies", "body-body swept CCD"): "INDEPENDENT_RUNTIME",
    ("ai-navigation", "perception/memory/investigate"): "INDEPENDENT_RUNTIME",
    ("ai-navigation", "NavGrid + A* + waypoint steering"): "INDEPENDENT_RUNTIME",
    ("environment", "destructible colliders + debris"): "INDEPENDENT_RUNTIME",
    ("environment", "water buoyancy"): "INDEPENDENT_RUNTIME",
    ("environment", "vegetation trampling"): "INDEPENDENT_RUNTIME",
    ("rendering-presentation", "FULL island map in app (4096² terrain + 103 placed brushes)"): "INDEPENDENT_RUNTIME",
    ("rendering-presentation", "Bevy wgpu world presentation (ash archived)"): "INDEPENDENT_RUNTIME",
    ("app-executable", "settings screen (FOV/sensitivity/volume)"): "INDEPENDENT_RUNTIME",
    ("app-executable", "equipment keys + HUD line"): "INDEPENDENT_RUNTIME",
    ("animation-data", "CAF rotation/translation sampling"): "INDEPENDENT_RUNTIME",
    ("animation-data", "CHR skeleton + rest matrices + FK locals"): "INDEPENDENT_RUNTIME",
    ("terrain-heightmap", "afterB quadtree nodes + height_at (island/core)"): "INDEPENDENT_RUNTIME",
    ("terrain-heightmap", "fleet afterB node walk"): "INDEPENDENT_RUNTIME",
}

def evidence_class(subsystem, item, level):
    if level in ("missing", "inferred"):
        return "NONE"
    return CLASS_OVERRIDES.get((subsystem, item), "SELF_ORACLE")

# (subsystem, weight, [(item, level, evidence), ...])
SUBSYSTEMS = [
    ("simulation-core", 10, [
        ("fixed-step deterministic clock", "verified", "snapshot/replay fingerprints"),
        ("snapshot v15 + recording round-trip", "verified", "analysis/fixtures, diff IDENTICAL"),
        ("seeded RNG vectors", "verified", "independent Python vectors"),
        ("strict config parser", "tested", "unit tests"),
        ("replay/diff CLI + fuzz smoke", "verified", "record/replay fingerprint identical + diff IDENTICAL on fixtures; fuzz 2000 iters clean"),
        ("mission entity list + archetype resolution", "tested", "3,653 placed entities / 1,561 archetypes vs XML oracle; Props.xml 791 models; 400 props spawned in appParentId-inherited world transforms now resolved: 3,657 entities (all 3,653 authored positions unchanged). "),
        ("FlowGraph parse (nodes/edges/ports)", "tested", "94 graphs / 4,382 nodes / 4,497 edges pinned; execution not implemented"),
        ("game tokens + objective HUD", "tested", "66 tokens pinned; HUD objective derived from executed token state"),
        ("FlowGraph execution (Delay/Any/Set/CheckToken/AreaTrigger/Math/Entity values)", "tested", "deterministic event queue with value propagation; exact-sequence + real-mission edge tests; ~7 of dozens of node classes"),
    ]),
    ("character-controller", 8, [
        ("AABB collision + step-up + ramps", "verified", "1020-tick differential vs independent Python oracle (tools/controller_oracle.py): wall swept-clamp + step-up scenarios match per-tick (ramps unit-tested only)"),
        ("terrain heightfield collision", "verified", "slope scenario vs independent Python oracle: terrain snap/stick/slide trajectories match per-tick"),
        ("water buoyancy / swim-up", "tested", "environment tests"),
        ("slope velocity projection + tangential gravity", "verified", "independent Python oracle slope scenario (stick at rest, downhill slide) matches per-tick + ramp slide/climb-resistance differentials + analytic normals"),
        ("swept capsule (axis swept-AABB clamp)", "tested", "beyond-cap 1000 m/s differentials vs thin wall/floor; step-up exempted"),
    ]),
    ("camera", 4, [
        ("CameraRig smoothing/FOV/bob", "verified", "600-tick differential vs independent float64 Python oracle (tools/camera_oracle.py): smoothing/FOV/bob/eye trajectories match"),
        ("recoil + trauma shake + landing dip", "verified", "same Python oracle (SplitMix64 spec reimplementation): recoil decay, trauma shake, landing dip match per-tick"),
        ("recorded camera input replay", "tested", "CameraRecorder round-trip bitwise reproduction"),
    ]),
    ("physics-rigid-bodies", 10, [
        ("integration + contacts vs statics/terrain/bodies", "verified", "independent float64 Python oracle (tools/physics_oracle.py) 3320 body-states match across drop/wall/pair/ccd/sleepwake scenarios + analytic trajectory oracles + contact telemetry tests (terrain contacts unit-tested; oracle scene uses statics/ground/bodies)"),
        ("rotation + contact-friction spin-up", "verified", "same Python oracle: angular velocity + quaternion trajectories match per-tick"),
        ("sleeping/wake", "verified", "same Python oracle sleepwake scenario: sleep flags match per-tick (rest -> sleep -> hard-hit wake)"),
        ("joints (distance/ball/spring/hinge/motor/breakable)", "tested", "joint solver tests"),
        ("swept-TOI CCD vs statics/ground", "verified", "same Python oracle ccd scenario (300 m/s vs 0.15 m wall beyond substep cap) + beyond-cap thin-wall differential"),
        ("body-body swept CCD", "verified", "same Python oracle pair/sleepwake scenarios + analytic sphere-sphere TOI + beyond-cap pebble differential; impulse mirrored from contact phase"),
    ]),
    ("combat-interaction", 8, [
        ("raycasts (statics/ramps/terrain/bodies/entities)", "verified", "400-ray differential vs independent Python oracle (tools/raycast_oracle.py): slab AABB + bilinear terrain bisection + ground plane all match (statics/terrain/ground in fixture; bodies/entities covered by unit tests)"),
        ("hitscan + projectile entity impacts", "tested", "projectile tests"),
        ("inventory stacks + equipment actions", "tested", "inventory tests"),
        ("dash/surge abilities", "tested", "ability tests"),
    ]),
    ("ai-navigation", 8, [
        ("perception/memory/investigate", "tested", "perception half vs independent Python oracle (tools/ai_oracle.py, 30 cases: range/FOV/close-range/LOS); memory+investigate in sim unit tests"),
        ("NavGrid + A* + waypoint steering", "tested", "grid build + A* vs same Python oracle (52 queries exact waypoint sequences incl. unreachable); steering unit-tested"),
        ("patrol/chase/melee", "tested", "AI tests"),
        (".bai areas/roadnav/fnav parsers", "verified", "exact-EOF walks island/mine/core"),
        (".bai unified nav + tail chain + forcefield/scout", "verified", "exact walks island/core/mine"),
        (".bai hide/net/verts variants", "missing", "KNOWN_ISSUES"),
    ]),
    ("vehicles", 5, [
        ("planar bicycle model", "verified", "1200-tick differential vs independent float64 Python oracle (tools/vehicle_oracle.py): slew/accel/brake/drag/clamp/bicycle yaw match per-tick"),
        ("enter/exit + driver sync", "tested", "vehicle tests"),
        ("surface snap", "verified", "same Python oracle: surface_y steps snap y exactly per-tick"),
        ("full 3D terrain orientation", "missing", "KNOWN_ISSUES"),
    ]),
    ("environment", 5, [
        ("destructible colliders + debris", "verified", "independent Python oracle (tools/environment_oracle.py): damage sequence + index-derived debris spawn + 400-tick debris trajectories match"),
        ("water buoyancy", "verified", "same Python oracle: sink/drag/clamp/swim-up trajectory matches over 600 ticks"),
        ("vegetation trampling", "verified", "same Python oracle: entity trample rates/boundaries/destruction match over 300 ticks (vehicle trample unit-tested)"),
        ("destruction propagation chains", "tested", "BFS splash chains in sim.rs (overkill+10 damage, 4.0 m centre radius, indestructible immune, pre-removal indices); 6 targeted tests incl. simultaneous-impact remapping"),
    ]),
    ("terrain-heightmap", 8, [
        ("text heightfield format + bilinear sampling", "tested", "terrain tests"),
        ("heightmap.dat header (all 11 levels)", "verified", "fleet census vs leveldata.xml"),
        ("S1/A/B named sections (10 standard + fleet variant)", "verified", "exact walks all 11 levels; sections also cross-checked vs independent Python oracle on island/core/fleet (counts + name hashes)"),
        ("afterB quadtree nodes + height_at (island/core)", "verified", "independent Python oracle (tools/heightmap_oracle.py): exact node-stream hash + stream end + 4000 height samples island/core"),
        ("fleet afterB node walk", "tested", "same Python oracle: fleet node count/hash/end + 800 samples match"),
        ("full-map rasterization (rasterize_grid)", "tested", "exact vs height_at on 62,500 real island grid points; first-leaf-wins"),
        ("non-node tail structure (~2.9MB island)", "inferred", "segmented only; semantics unresolved"),
        ("footer-float semantics / world-axis handedness", "inferred", "documented unresolved"),
    ]),
    ("rendering-presentation", 10, [
        ("FULL island map in app (4096² terrain + 103 placed brushes)", "verified", "smoke log: full terrain + 103/103 GUID-matched brushes; placement + mapping tests; terrain patch sampling/UV mapping matched by an independent float64 Python oracle (tools/terrain_patch_oracle.py, 49 records: lattice snap, bilinear clamp, normals, winding, world offset, getWorldUV 0.125)"),
        ("procedural enemy animation sampler", "tested", "app wiring"),
        ("character diffuse DDS textures decoded and applied", "tested", "stream-2 UVs + core DDS decode into Bevy Image; UV convention unverified"),
        ("posed CHR character (unified skin + FK)", "tested", "rest-identity + rigid-shift differentials"),
        ("posed old-CAF chicken (FK)", "tested", "app test; euler convention inferred (see animation-data)"),
        ("HUD + pause menu", "tested", "app tests"),
        ("DDS texture decode (DXT1/3/5 all mips)", "verified", "independent Python decoder FNV-1a checksumsuncompressed surfaces decode all mips; DX10 extension parsed (RGBA8/BGRA8/BC1/BC2/BC3 mapped, others typed UnsupportedDxgiFormat); real-file multi-mip FNV differentials. "),
        ("Bevy wgpu world presentation (ash archived)", "verified", "terrain, brushes, mission props, dynamic content (posed characters, enemies, vehicles, pickups, vegetation, rigid bodies) and translucent water are Bevy Mesh3d/StandardMaterial entities rebuilt from the same builders the ash path used; smoke-verified full island (290k static verts, 504 ranges); ash readback differentials retained under archive/; static mesh builders (box cube, mip chain, tangents, sky dome) matched by an independent float64 Python oracle (tools/presentation_oracle.py, 240 records)"),
        ("CGF material structure (word0 classes, submaterial ids, word34)", "tested", "root count+leaf chunk-id lists verified on Hunter/Harry; colors live only in .mtl (no diffuse/specular in chunk)"),
        (".mtl material application (Bevy materials)", "tested", "brush material editor/objects/grid resolved to defaultnoUVs.dds via its .mtl and bound as the brush StandardMaterial base-color texture; terrain grass DDS likewise; per-vertex UVs from CGF streams"),
    ]),
    ("animation-data", 8, [
        ("new-gen CAF tracks (35,061-track length equation)", "verified", "Animations.pak census"),
        ("CAF rotation/translation sampling", "verified", "independent float64 Python oracle (tools/anim_oracle.py, 401 records: slerp/lerp/multi-key/clamps/None cases matched to 2e-6 in Rust test)"),
        ("CHR skeleton + rest matrices + FK locals", "verified", "573-file stride identities; rest locals + FK globals + end-effector quats matched vs independent anim oracle (expectlocal/expectglobal, 5e-6)"),
        ("old-gen CAF container (71 files, 1552 tracks)", "verified", "fleet walk exact, 1546 CRC-joined"),
        ("old-CAF translation semantics (cm, absolute-local)", "verified", "chicken Spine1 to 0.4mm vs rest locals"),
        ("old-CAF euler rotation convention", "inferred", "72-variant probe, thin jerkiness margin"),
        ("ACDC0002 morph chunks", "tested", "layout recovered by exact walk (89 named targets Harry/Helena heads); deltas applied pre-skin in app; second record group treated as normal deltas (inferred)"),
        ("ACDC0003 bone-local blocks", "inferred", "float point blocks ruled out as palette data"),
    ]),
    ("audio", 8, [
        ("WAV PCM 8/16/24 decode", "verified", "Python wave oracle on reverb_preview.wav"),
        ("FSB3 container + PCM16 decode", "verified", "156 files / 9979 samples census"),
        ("cluster-A IMA decode", "verified", "header-is-sample-0 framing; index oracle 100% on 3391 blocks; stereo word-interleave 1010/1010"),
        ("MP2 frame parse + dequantize (FSB + loose .mp2)", "verified", "exact bit accounting; 207-file speech census"),
        ("MP2 synthesis filterbank", "verified", "bit-exact vs natively executed FMOD synth (RMS 0.03 LSB); formula from disassembly"),
        ("Ogg container + Vorbis ID/setup headers", "verified", "CRC-validated pages + full setup parse (44 codebooks Kraft-complete, 2 floors/residues/mappings/modes) vs independent Python oracle; MDCT/residue decode covered by the Vorbis item"),
        ("Vorbis audio decode", "verified", "PCM matches the GStreamer reference decoder at lag 0 (stream-start priming discarded; cos=1.00000, gain=1.0000, max_diff 1.4e-7 across short/long/hybrid blocks); silence matches by granule length + RMS"),
        ("app spatial cue playback", "tested", "spawns per cue; single attenuation owner (core base_volume + rodio SpatialScale 0.1, no double falloff), ProjectileHit resolved via target entity, audio cursor resynced on load/transition (audit D1/D2/D5 regression tests); audibility unverified headlessly"),
        ("Vorbis playback integration", "tested", "Music.pak Ogg -> verified core decoder -> custom Bevy Decodable source; 5,568 frames @ 44.1 kHz spawned; audibility unverified"),
    ]),
    ("legacy-assets", 12, [
        (".pak ZIP/ZIP64 reader (memory + streaming)", "verified", "GameData.pak 5139 entries, byte-equal modesO(1) entry-name index with first-wins duplicate semantics; 5,139-entry real-pak differential. "),
        ("DEFLATE inflate (stored/fixed/dynamic)", "verified", "CRC-verified against archive entries"),
        ("CGF container + vertex streams + groups", "verified", "oracle walks on Plane/brush/concrete/trooper"),
        ("CGF GlobalRange chunk", "verified", "797-chunk survey identities"),
        ("CGF 0x18 minimal mass properties (inertia/center/volume)", "verified", "103-brush census, rel. err ~1e-7"),
        ("CGF 0x18 embedded/other layout (class word, A/B remaps)", "tested", "any-phase copy census 12974 payloads; postAB 12B records undecoded"),
        ("stream-9 weights + ACDC0005/0006 unified skin", "verified", "palette purity 1.000 per-submesh slot-0 grouping"),
        ("ACDC0004 corner ids", "verified", "2*n_indices census 564/573 + supersets documented"),
        ("level XML subset (levelinfo/leveldata/mission env)", "verified", "island level.pak differential"),
        (".mtl material subset", "tested", "real default_rope.mtl differential"),
        (".cal clip-mapping text", "tested", "parser tests"),
    ]),
    ("decompilation-targets", 6, [
        ("CrySystem CPU detection", "verified", "runtime differential vs Game.log on Ryzen 5800X"),
        ("CryRenderD3D10 swapchain planning", "verified", "Game.log 1920x1080x32 fixed-point check"),
        ("CryRenderD3D10 device creation planning", "tested", "planning-semantics tests"),
        ("CrySystem CVar groups", "tested", "flag/verify-mode tests"),
        ("generic sampled pseudo-C equivalence", "inferred", "inferred only until cross-validated"),
    ]),
    ("app-executable", 6, [
        ("windowed launch + input through authoritative sim", "tested", "timeout smoke runs"),
        ("start menu gating + pause menu", "tested", "structured frontend shell (Main/Pause/Load/Settings/Credits, mouse+keyboard nav, live 3D backdrop); headless scripted-input walk verified from log (New Game->Pause->Save slot 1->Load screen->slot load->Main->Continue->Quit, exit 0)"),
        ("staged-startup loading screen", "tested", "LoadState stages (brushes/props/characters) run one per frame with a LOADING overlay; Enter gated until done"),
        ("settings screen (FOV/sensitivity/volume)", "verified", "frontend Settings screen adjusts clamped FOV/sensitivity/volume/shadow-toggle applied to rig+light; persisted to config/settings.cfg with clamped load; screenshot-verified; adjust/clamp/parse/canonical-text matched by an independent float64 Python oracle (tools/frontend_oracle.py, 77 records incl. menu lists, screen sync, navigation, latest-slot tie rule, script parsing)"),
        ("equipment keys + HUD line", "verified", "app tests; hud_line formatting + EquipmentKeys->InputFrame mapping matched by an independent float64 Python oracle (tools/frontend_oracle.py hud/input records)"),
        ("legacy character spawns (Harry + chicken)", "tested", "app posed-character tests"),
        ("interactive feel verification (human)", "missing", "needs human playthrough"),
        ("coverage measurement (cargo-llvm-cov)", "verified", "core 91.57% lines measured"),
    ]),
]

DIVERGENCES = [
    {"name": "Linux-only host platform", "approved": True,
     "note": "Engine targets Linux; commercial-game Wine/Gamescope setup is separate and not engine evidence."},
    {"name": "x86-64-only", "approved": True,
     "note": "Legacy binaries/asset evidence are x86-64; no ARM/other-arch claims."},
    {"name": "Native Vulkan rendering (Bevy PBR now, direct ash target) instead of D3D10/D3D9", "approved": True,
     "note": "Presentation divergence; device/swapchain planning semantics tracked separately as decompilation targets. Bevy ECS/scheduling retained (ADR-0)."},
    {"name": "Corrected profile: strict CGF header-mismatch rejection (Q-CGF-1)", "approved": True,
     "note": "Deliberate deviation: files with repeated-header mismatches are rejected rather than partially parsed."},
    {"name": "No Wine/D3D translation layer in engine", "approved": True,
     "note": "Original Rust implementation; legacy DLLs are evidence only, never executed by the engine."},
]

UNRESOLVED = [
    "cluster-A IMA exact step/index detail (~2% FS drift)",
    "old-CAF euler rotation convention (parameterized inference)",
    "CGF 0x18 embedded/other-class payload encoding",
    "heightmap non-node tail semantics + footer floats + axis handedness",
    "ACDC0003 block semantics",
    "audio audibility (no output device in headless env)",
    "app windowed-loop coverage (smoke-run only, 26% lines)",
    "mutation score (not yet measured)",
]


def pct(num, den):
    return round(100.0 * num / den, 1) if den else 0.0


def load_runtime_audit():
    """Latest session from analysis/runtime_audit.json (tools/
    runtime_audit.py) or None: measured visual/performance/stability."""
    path = os.path.join(ROOT, "analysis", "runtime_audit.json")
    if not os.path.exists(path):
        return None
    try:
        sessions = json.load(open(path)).get("sessions", [])
    except Exception:
        return None
    return sessions[-1] if sessions else None


def load_determinism_audit():
    """analysis/determinism_audit.json (tools/determinism_audit.py):
    temporal fidelity (replay/determinism) and numerical fidelity
    (independent oracle differentials), or None."""
    path = os.path.join(ROOT, "analysis", "determinism_audit.json")
    if not os.path.exists(path):
        return None
    try:
        return json.load(open(path))
    except Exception:
        return None


def load_integration_audit():
    """analysis/integration_audit.json (tools/integration_audit.py):
    runtime integration and edge-case measurements, or None."""
    path = os.path.join(ROOT, "analysis", "integration_audit.json")
    if not os.path.exists(path):
        return None
    try:
        return json.load(open(path))
    except Exception:
        return None


def load_mutation_audit():
    """analysis/mutation_audit.json (tools/mutation_sample.py):
    detected/total per scope, or None."""
    path = os.path.join(ROOT, "analysis", "mutation_audit.json")
    if not os.path.exists(path):
        return None
    try:
        return json.load(open(path))
    except Exception:
        return None


def build():
    quirks_md = open(os.path.join(ROOT, "QUIRKS.md")).read()
    quirk_pct = quirk_scores(quirks_md)
    runtime = load_runtime_audit()
    determinism = load_determinism_audit()
    integration = load_integration_audit()
    mutation = load_mutation_audit()
    subs = []
    wsum = 0.0
    overall_fid = 0.0
    overall_comp = 0.0
    overall_ind = 0.0
    for name, weight, items in SUBSYSTEMS:
        total = len(items)
        ranks = [LEVELS[lvl] for _, lvl, _ in items]
        comp = sum(1 for r in ranks if r >= LEVELS["implemented"])
        tested = sum(1 for r in ranks if r >= LEVELS["tested"])
        ver = sum(1 for r in ranks if r >= LEVELS["verified"])
        indep = sum(1 for n, lvl, _ in items
                    if evidence_class(name, n, lvl) in ("INDEPENDENT_RUNTIME", "FORMAL"))
        sub = {
            "name": name,
            "weight": weight,
            "items": [{"name": n, "level": lvl, "evidence": ev} for n, lvl, ev in items],
            "total_items": total,
            "completeness_pct": pct(comp, total),
            "tested_pct": pct(tested, total),
            "fidelity_pct": pct(ver, total),
            "verified_items": ver,
            "independent_verified_items": indep,
            "independent_pct": pct(indep, total),
            "items_with_class": [
                {"name": n, "level": lvl, "class": evidence_class(name, n, lvl)}
                for n, lvl, _ in items
            ],
        }
        # Runtime-measured dimensions (tools/runtime_audit.py):
        # visually inspected frames, FPS telemetry and lifecycle checks.
        runtime_dims = {}
        if runtime is not None:
            runtime_dims["performance"] = runtime.get("performance_pct", 0.0)
            runtime_dims["stability"] = runtime.get("stability_pct", 0.0)
            if name in ("rendering-presentation", "app-executable"):
                runtime_dims["visual_fidelity"] = runtime.get("visual_pct", 0.0)
        if name in quirk_pct:
            runtime_dims["quirks"] = quirk_pct[name]
        if integration is not None:
            runtime_dims["runtime_integration"] = integration.get("runtime_integration_pct", 0.0)
            runtime_dims["edge_cases"] = integration.get("edge_cases_pct", 0.0)
            if name in GAMEPLAY_SUBSYSTEMS:
                runtime_dims["gameplay_completeness"] = integration.get("gameplay_completeness_pct", 0.0)
        if mutation is not None:
            # Scoped sample: only the mutated scopes get credit.
            scope = {"animation-data": "anim", "physics-rigid-bodies": "physics"}.get(name)
            if scope and scope in mutation.get("per_scope", {}):
                runtime_dims["mutation_testing"] = mutation["per_scope"][scope]["pct"]
        if determinism is not None:
            # Deterministic replay applies engine-wide; numerical
            # agreement only where an independent oracle exists.
            runtime_dims["temporal_fidelity"] = determinism.get("temporal_pct", 0.0)
            if sub["independent_pct"] > 0:
                runtime_dims["numerical_fidelity"] = determinism.get("numerical_pct", 0.0)
            # Per-subsystem dimensions from the same oracle evidence.
            if name == "animation-data":
                runtime_dims["animation_fidelity"] = determinism.get("animation_fidelity_pct", 0.0)
            if name in ("physics-rigid-bodies", "character-controller", "vehicles", "environment"):
                runtime_dims["physics_fidelity"] = determinism.get("physics_fidelity_pct", 0.0)
            if name in ASSET_COMPAT_SUBSYSTEMS:
                runtime_dims["asset_compatibility"] = determinism.get("asset_compatibility_pct", 0.0)
        sub["runtime_dimensions"] = runtime_dims
        # Non-compensatory: the lowest MEASURED dimension. Unmeasured
        # applicable dimensions are zero credit, so this is an upper
        # bound on acceptance, not an accepted score.
        sub["accepted_upper_bound_pct"] = min(
            [sub["completeness_pct"], sub["tested_pct"], sub["fidelity_pct"],
             sub["independent_pct"]]
            + list(runtime_dims.values())
        )
        sub["accepted_pct"] = 0.0
        sub["unmeasured_dimensions"] = [
            d for d in UNMEASURED_DIMENSIONS if d not in runtime_dims
        ]
        subs.append(sub)
        wsum += weight
        overall_fid += weight * sub["fidelity_pct"]
        overall_comp += weight * sub["completeness_pct"]
        overall_ind += weight * sub["independent_pct"]
    # coverage (measured, regenerated by cargo llvm-cov; values as of last run)
    cov = {"tool": "cargo-llvm-cov v0.9.4", "core_lines_pct": 91.57,
           "workspace_lines_pct": 87.85, "app_main_lines_pct": 26.16,
           "measured": "cargo llvm-cov --workspace --summary-only"}
    # quirks: documented IDs (QUIRKS.md read at the top of build()).
    quirk_ids = sorted(set(re.findall(r"Q-[A-Z]+-\d+", quirks_md)))
    data = {
        "schema": 2,
        "criteria_version": CRITERIA_VERSION,
        "generated_by": "tools/fidelity.py",
        "method": ("Percentages derive from per-item evidence levels "
                   "(missing<inferred<implemented<tested<verified); "
                   "fidelity = verified/total per subsystem, weighted overall. "
                   "Unknown/untested behavior is never counted as matched. "
                   "Approved Linux/x86-64/Vulkan divergences are listed "
                   "separately and do not reduce scores. "
                   "criteria_version 2 adds evidence classes: independent_pct "
                   "counts only items whose evidence class is "
                   "INDEPENDENT_RUNTIME or FORMAL; SELF_ORACLE and "
                   "RECONSTRUCTED_PARITY are reported separately and never "
                   "counted as independent. criteria_version 3 (2026-12-15) is "
                   "non-compensatory: a subsystem's accepted fidelity is its "
                   "LOWEST applicable dimension and the project's is the lowest "
                   "required subsystem; unknown/unmeasured dimensions earn zero "
                   "credit; weighted averages are historical only and never "
                   "qualify a milestone. Milestones also require a passing "
                   "runtime acceptance gate."),
        "overall": {
            # HISTORICAL ONLY (criteria v1/v2): weighted averages are
            # kept for continuity but never qualify a milestone under
            # criteria v3.
            "weight_total": wsum,
            "completeness_pct": round(overall_comp / wsum, 1),
            "fidelity_pct": round(overall_fid / wsum, 1),
            "independent_pct": round(overall_ind / wsum, 1),
            "non_compensatory": {
                "accepted_pct": 0.0,
                "accepted_milestone": 0,
                "project_upper_bound_pct": min(x["accepted_upper_bound_pct"] for x in subs),
                "milestone_upper_bound": max(
                    t for t in THRESHOLDS if t <= min(x["accepted_upper_bound_pct"] for x in subs)
                ),
                "unmeasured_dimensions": sorted(
                    {d for x in subs for d in x["unmeasured_dimensions"]}
                ),
                "runtime_measured_dimensions": (
                    subs[0]["runtime_dimensions"] if subs else {}
                ),
                "runtime_gate_required": True,
                "note": ("Accepted fidelity = lowest applicable dimension per "
                         "subsystem, project = lowest required subsystem. "
                         "Unmeasured applicable dimensions are unknown -> zero "
                         "credit, so accepted stays 0 until every dimension is "
                         "measured and all runtime acceptance gates pass; the "
                         "upper bound assumes unmeasured dimensions would pass. "
                         "Milestones additionally require a passing runtime gate "
                         "(launch + inspect the executable), recorded per "
                         "snapshot."),
            },
        },
        "coverage": cov,
        "mutation_score": None,
        "verified_quirks": {"count": len(quirk_ids), "ids": quirk_ids},
        "subsystems": subs,
        "approved_divergences": DIVERGENCES,
        "unresolved_discrepancies": UNRESOLVED,
        "snapshots": [],
        "snapshot_note": ("Append one snapshot per mini-goal: "
                          "{date, criteria_version, overall:{completeness_pct,"
                          "fidelity_pct,independent_pct}, "
                          "per_subsystem_fidelity:{name:pct}}. Never rewrite "
                          "history; snapshots without criteria_version are v1 and "
                          "not comparable on independent_pct."),
    }
    return data


def main():
    data = build()
    # preserve existing snapshots
    jpath = os.path.join(ROOT, "fidelity.json")
    if os.path.exists(jpath):
        try:
            old = json.load(open(jpath))
            data["snapshots"] = old.get("snapshots", [])
        except Exception:
            pass
    with open(jpath, "w") as f:
        json.dump(data, f, indent=2)
        f.write("\n")
    # FIDELITY.md
    o = data["overall"]
    lines = []
    lines.append("# FIDELITY.md — weighted fidelity matrix (generated)")
    lines.append("")
    lines.append("> Generated by `tools/fidelity.py` — do not hand-edit percentages.")
    lines.append("> Edit the item lists in the generator, re-run it after every")
    lines.append("> mini-goal, and append a snapshot to `fidelity.json`.")
    lines.append("")
    lines.append("## Method")
    lines.append("")
    lines.append(data["method"])
    lines.append("")
    nc = o["non_compensatory"]
    lines.append("## Non-compensatory acceptance (criteria v3, authoritative)")
    lines.append("")
    lines.append(f"- **Accepted project fidelity: {nc['accepted_pct']}% "
                 f"(qualified milestone: {nc['accepted_milestone']}%)**")
    lines.append(f"- Upper bound if every unmeasured dimension passed: "
                 f"{nc['project_upper_bound_pct']}% (provisional milestone "
                 f"{nc['milestone_upper_bound']}%)")
    lines.append(f"- Unmeasured applicable dimensions (zero credit): "
                 f"{', '.join(nc['unmeasured_dimensions'])}")
    lines.append("- Runtime acceptance gate (launch + inspect the executable) is "
                 "mandatory for every milestone and recorded per snapshot.")
    lines.append("")
    lines.append("### Historical metrics (criteria v1/v2; never qualify a milestone)")
    lines.append("")
    lines.append(f"- **Overall completeness (implemented+): {o['completeness_pct']}%**")
    lines.append(f"- **Overall fidelity (verified level, any evidence): {o['fidelity_pct']}%**")
    lines.append(f"- **Overall independent verification: {o['independent_pct']}%**")
    cov = data["coverage"]
    lines.append(f"- **Test coverage (measured):** core {cov['core_lines_pct']}% lines, "
                 f"workspace {cov['workspace_lines_pct']}% (`{cov['measured']}`)")
    lines.append("- **Mutation score:** not yet measured (null — never counted as matched)")
    lines.append(f"- **Verified quirks documented:** {data['verified_quirks']['count']} "
                 f"({', '.join(data['verified_quirks']['ids'])})")
    lines.append("")
    lines.append("## Per-subsystem matrix")
    lines.append("")
    lines.append("| subsystem | weight | items | completeness | tested+ | fidelity (verified level) | independent | accepted upper bound | largest gap |")
    lines.append("|---|---|---|---|---|---|---|---|---|")
    gap_of = {
        "simulation-core": "none major", "character-controller": "slope projection, swept capsule",
        "camera": "recoil/shake, camera replay", "physics-rigid-bodies": "none missing; fidelity limited by self-oracle only",
        "combat-interaction": "none major", "ai-navigation": ".bai hide/net/verts",
        "vehicles": "full 3D orientation", "environment": "destruction propagation",
        "terrain-heightmap": "tail semantics, footer floats", "rendering-presentation": "CGF material params",
        "animation-data": "euler convention, morph chunks", "audio": "Vorbis decode, audibility",
        "legacy-assets": "0x18 other-class internals", "decompilation-targets": "generic pseudo-C equivalence",
        "app-executable": "human feel verification",
    }
    for s in data["subsystems"]:
        lines.append(f"| {s['name']} | {s['weight']} | {s['total_items']} | "
                     f"{s['completeness_pct']}% | {s['tested_pct']}% | {s['fidelity_pct']}% | "
                     f"{s['independent_pct']}% | "
                     f"{s['accepted_upper_bound_pct']}% | {gap_of.get(s['name'],'')} |")
    lines.append("")
    lines.append("## Approved divergences (not penalized)")
    lines.append("")
    for d in DIVERGENCES:
        lines.append(f"- **{d['name']}** — {d['note']}")
    lines.append("")
    lines.append("## Unresolved discrepancies (priority = largest fidelity gaps first)")
    lines.append("")
    for u in UNRESOLVED:
        lines.append(f"- {u}")
    lines.append("")
    lines.append("## Snapshots")
    lines.append("")
    if data["snapshots"]:
        for sn in data["snapshots"]:
            lines.append(f"- {sn.get('date')}: completeness {sn['overall']['completeness_pct']}%, "
                         f"fidelity {sn['overall']['fidelity_pct']}%")
    else:
        lines.append("- (none yet — append after each mini-goal)")
    lines.append("")
    with open(os.path.join(ROOT, "FIDELITY.md"), "w") as f:
        f.write("\n".join(lines))
    print(f"overall completeness={o['completeness_pct']}% fidelity={o['fidelity_pct']}% "
          f"subsystems={len(data['subsystems'])} quirks={data['verified_quirks']['count']}")


if __name__ == "__main__":
    main()
