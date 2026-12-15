#!/usr/bin/env python3
"""Scoped scripted mutation sample for cryoxide_core.

Applies each textual mutation in turn, runs the targeted tests, records
detected/survived, and always restores the original files (hash
verified). This is a bounded *sample* (not cargo-mutants): score =
detected/total attempted over the listed mutations.
Usage: python3 tools/mutation_sample.py [anim|physics|all]
"""
import hashlib
import json
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

# (scope, file, name, old, new, test filter)
MUTATIONS = [
    ("anim", "crates/cryoxide_core/src/anim.rs", "phase stride divide->multiply",
     "self.phase += speed * dt / self.config.stride_length * TAU;",
     "self.phase += speed * dt * self.config.stride_length * TAU;",
     "phase_advances_by_distance_over_stride"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "lip jaw target zeroed",
     "let target_jaw = (amp * self.config.jaw_gain).clamp(0.0, 1.0);",
     "let target_jaw = (amp * 0.0).clamp(0.0, 1.0);",
     "lip_sync_envelope_weights"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "blend approach sign flip",
     "self.blend += (target - self.blend) * alpha;",
     "self.blend += (target + self.blend) * alpha;",
     "swing_and_bob_scale_with_blend"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "bob abs removed",
     "bob: s.abs() * self.config.bob_amplitude * self.blend,",
     "bob: s * self.config.bob_amplitude * self.blend,",
     "swing_and_bob_scale_with_blend"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "walk blend inverted",
     "let t = ((speed - ANIM_WALK_MIN_SPEED) / (ANIM_RUN_MIN_SPEED - ANIM_WALK_MIN_SPEED)).clamp(0.0, 1.0);",
     "let t = ((ANIM_RUN_MIN_SPEED - speed) / (ANIM_RUN_MIN_SPEED - ANIM_WALK_MIN_SPEED)).clamp(0.0, 1.0);",
     "clip_blend_weights_sum_and_boundaries"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "idle threshold widened",
     "if speed < ANIM_WALK_MIN_SPEED {",
     "if speed < ANIM_RUN_MIN_SPEED {",
     "anim_state_machine_transitions_and_hysteresis"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "airborne does not freeze blend",
     "let target = if grounded {",
     "let target = if true {",
     "airborne_decays_blend_and_freezes_phase"),
    ("anim", "crates/cryoxide_core/src/anim.rs", "rms squared dropped",
     "let sum: f32 = samples.iter().map(|s| if s.is_finite() { s * s } else { 0.0 }).sum();",
     "let sum: f32 = samples.iter().map(|s| if s.is_finite() { s.abs() } else { 0.0 }).sum();",
     "lip_sync_envelope_weights"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "gravity sign flip",
     "bodies[bi].velocity.y -= cfg.gravity * sub_dt;",
     "bodies[bi].velocity.y += cfg.gravity * sub_dt;",
     "free_fall_trajectory_gravity"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "TOI wrong quadratic root",
     "let t = (-b - disc.sqrt()) / (2.0 * a);",
     "let t = (-b + disc.sqrt()) / (2.0 * a);",
     "swept_sphere_sphere_toi_analytic"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "restitution sign flip",
     "let normal_component = normal * (-vn * restitution);",
     "let normal_component = normal * (vn * restitution);",
     "bounce_restitution"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "friction retention inverted",
     "body.velocity = tangent * body.friction + normal_component;",
     "body.velocity = tangent * (1.0 - body.friction) + normal_component;",
     "rolling_contact_spins_up_to_rolling_rate"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "CCD substep cap removed",
     "let substeps = substeps.min(64.max(base_substeps)).max(base_substeps);",
     "let substeps = substeps.min(1.max(base_substeps)).max(base_substeps);",
     "ccd_adaptive_substeps_stop_thin_wall_tunnelling"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "sleep time inflated",
     "pub const SLEEP_TIME_NEEDED: f32 = 0.5;",
     "pub const SLEEP_TIME_NEEDED: f32 = 50.0;",
     "sleeps_after_resting_calm_and_supported"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "rolling coupling sign",
     "let coupling = beta / (1.0 + beta);",
     "let coupling = beta / (1.0 - beta);",
     "rolling_contact_spins_up_to_rolling_rate"),
    ("physics", "crates/cryoxide_core/src/physics.rs", "swept impulse sign flip",
     "let impulse_mag = -(1.0 + restitution) * vn_pre / total_inv;",
     "let impulse_mag = (1.0 + restitution) * vn_pre / total_inv;",
     "body_body_elastic_collision_swaps_velocities"),
]


def main() -> int:
    scope = sys.argv[1] if len(sys.argv) > 1 else "all"
    selected = [m for m in MUTATIONS if scope == "all" or m[0] == scope]
    originals = {}
    digests = {}
    for _, rel, *_ in selected:
        path = ROOT / rel
        if rel not in originals:
            originals[rel] = path.read_text()
            digests[rel] = hashlib.sha256(path.read_bytes()).hexdigest()
    results = []
    try:
        for mscope, rel, name, old, new, test in selected:
            path = ROOT / rel
            original = originals[rel]
            if original.count(old) != 1:
                print(f"SKIP (pattern not unique/found): {name}")
                results.append((mscope, name, "skip"))
                continue
            path.write_text(original.replace(old, new, 1))
            proc = subprocess.run(
                ["cargo", "test", "-p", "cryoxide_core", "--lib", test],
                cwd=ROOT, capture_output=True, text=True, timeout=600,
            )
            detected = proc.returncode != 0
            results.append((mscope, name, "detected" if detected else "SURVIVED"))
            print(f"{'DETECTED' if detected else 'SURVIVED'}: [{mscope}] {name} (exit={proc.returncode})")
            path.write_text(original)
    finally:
        for rel, original in originals.items():
            path = ROOT / rel
            path.write_text(original)
            assert hashlib.sha256(path.read_bytes()).hexdigest() == digests[rel], f"restore failed: {rel}"
    attempted = [r for r in results if r[2] != "skip"]
    detected = sum(1 for *_, r in attempted if r == "detected")
    print(f"\nmutation sample ({scope}): {detected}/{len(attempted)} detected "
          f"({100.0 * detected / max(1, len(attempted)):.1f}%)")
    # Machine-readable result for tools/fidelity.py (criteria v3
    # mutation_testing dimension).
    per_scope = {}
    for sc, _name, status in results:
        if status == "skip":
            continue
        d = per_scope.setdefault(sc, {"detected": 0, "total": 0})
        d["total"] += 1
        d["detected"] += 1 if status == "detected" else 0
    for d in per_scope.values():
        d["pct"] = round(100.0 * d["detected"] / max(1, d["total"]), 1)
    out = {
        "scope": scope,
        "combined_pct": round(100.0 * detected / max(1, len(attempted)), 1),
        "per_scope": per_scope,
        "note": "Scoped scripted sample (not cargo-mutants). The surviving "
                "physics CCD-cap mutant is documented as equivalent (swept "
                "TOI covers it; see PROGRESS.md).",
    }
    (ROOT / "analysis" / "mutation_audit.json").write_text(json.dumps(out, indent=2) + "\n")
    return 0 if detected == len(attempted) else 1


if __name__ == "__main__":
    sys.exit(main())
