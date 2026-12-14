#!/usr/bin/env python3
"""Independent environment oracle for cryoxide_core::sim.

Reimplements from spec (float64, no shared code with sim.rs):
- vegetation trampling (per-second damage from overlapping
  entities, vertical-span + 2D distance tests, removal at 0),
- water buoyancy (reduced sink gravity, drag, sink clamp,
  swim-up impulse, then friction multiplier),
- collider destruction (health subtraction, removal at 0,
  deterministic 3-chunk debris spawn) with debris trajectories
  stepped by the physics spec (tools/physics_oracle.py).

Regenerate with: python3 tools/environment_oracle.py
"""
import math
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import physics_oracle as phys

DT = 1.0 / 60.0


def f32(v):
    import struct as _s

    return _s.unpack("<f", _s.pack("<f", v))[0]
ENTITY_TRAMPLE = 10.0
WATER_SINK = 0.15
WATER_DRAG = 0.92
WATER_MAX_SINK = 2.0
SWIM_UP = 2.5
E_RADIUS = 0.4
E_HEIGHT = 1.8


def clamp_len(a, maxlen):
    l = math.sqrt(sum(c * c for c in a))
    if l > maxlen:
        return [c * maxlen / l for c in a]
    return list(a)


# ---------------- trampling ----------------

def trample_scenario():
    plants = [
        # id, pos, radius, health
        (1, (0.0, 0.0, 0.0), 1.0, 10.0),      # walker1 stands inside
        (2, (6.0, 0.0, 0.0), 0.8, 15.0),      # walker2 walks through
        (3, (20.0, 0.0, 0.0), 0.5, 30.0),     # tree, never reached
        (4, (-3.0, 3.0, 0.0), 1.0, 10.0),     # elevated: vertical fail
        (5, (3.0, 0.0, 0.0), 0.6, 5.0),       # edge: dist == sum at t0 (no damage)
    ]
    walker_programs = {
        1: [(0, 300, (0.0, 0.0, 0.0))],                    # stands at origin
        2: [(0, 60, (8.0, 0.0, 0.0)), (60, 120, (-8.0, 0.0, 0.0)), (120, 300, (0.0, 0.0, 0.0))],  # walks +x through plant2, stops before plant3
    }
    starts = {1: (0.0, 0.0, 0.0), 2: (2.0, 0.0, 0.0)}  # w2 starts 1.0 from plant5 centre: dist=1.0 == 0.6+0.4 -> no trample until closer
    ticks = 300

    def inputs_at(wid, t):
        for frm, to, acc in walker_programs[wid]:
            if frm <= t < to:
                return acc
        return (0.0, 0.0, 0.0)

    walkers = {wid: [list(starts[wid]), [0.0, 0.0, 0.0]] for wid in starts}
    health = {pid: f32(h) for pid, _p, _r, h in plants}
    lines = ["scenario trample 300"]
    for pid, pos, r, h in plants:
        lines.append(f"plant {pid} {pos[0]:.9g} {pos[1]:.9g} {pos[2]:.9g} {r:.9g} {h:.9g}")
    for wid, st in starts.items():
        lines.append(f"walker {wid} {st[0]:.9g} {st[1]:.9g} {st[2]:.9g}")
    for wid, runs in walker_programs.items():
        for frm, to, acc in runs:
            lines.append(
                f"run {wid} {frm} {to} {acc[0]:.9g} {acc[1]:.9g} {acc[2]:.9g}"
            )
    for t in range(ticks):
        for wid, (pos, vel) in walkers.items():
            a = clamp_len(inputs_at(wid, t), 30.0)
            for i in range(3):
                vel[i] += a[i] * DT
            for i in range(3):
                pos[i] += vel[i] * DT
            if pos[1] < 0.0:
                pos[1] = 0.0
        for pid, ppos, pr, _h in plants:
            if health[pid] <= 0.0:
                lines.append(f"state {t} {pid} 0 0")
                continue
            amt = 0.0
            for wid, (pos, _vel) in walkers.items():
                dx = pos[0] - ppos[0]
                dz = pos[2] - ppos[2]
                vert = pos[1] <= ppos[1] + pr and pos[1] + E_HEIGHT >= ppos[1]
                if vert and math.hypot(dx, dz) < pr + E_RADIUS:
                    amt += ENTITY_TRAMPLE * DT
            if amt > 0.0:
                # Match Rust f32 arithmetic for health/damage.
                health[pid] = f32(max(f32(health[pid] - f32(amt)), 0.0))
            lines.append(f"state {t} {pid} {health[pid]:.9g} {1 if health[pid] > 0 else 0}")
    return lines


# ---------------- water buoyancy ----------------

def water_scenario():
    region = ((-5.0, -10.0, -5.0), (5.0, 2.0, 5.0))
    start = (0.0, 3.0, 0.0)
    ticks = 600
    jump_ticks = {200, 201, 400}
    lines = ["scenario water 600"]
    lines.append(
        "region " + " ".join(f"{v:.9g}" for v in (*region[0], *region[1]))
    )
    lines.append("start " + " ".join(f"{v:.9g}" for v in start))
    for t in sorted(jump_ticks):
        lines.append(f"jump {t}")
    pos = list(start)
    vel = [0.0, 0.0, 0.0]
    grounded = False
    for t in range(ticks):
        if jump_ticks and grounded and t in jump_ticks:
            vel[1] = 5.0
            grounded = False
        in_water = (
            region[0][0] <= pos[0] <= region[1][0]
            and region[0][2] <= pos[2] <= region[1][2]
            and pos[1] < region[1][1]
            and pos[1] >= region[0][1]
        )
        if in_water and not grounded:
            vel[1] -= 9.81 * WATER_SINK * DT
            vel = [v * WATER_DRAG for v in vel]
            if vel[1] < -WATER_MAX_SINK:
                vel[1] = -WATER_MAX_SINK
            if t in jump_ticks:
                vel[1] = SWIM_UP
        else:
            vel[1] -= 9.81 * DT
        # friction = 1.0 in this scenario config
        for ax in (0, 2, 1):
            pos[ax] += vel[ax] * DT
        if pos[1] <= -100.0:
            pos[1] = -100.0
            if vel[1] < 0:
                vel[1] = 0.0
            grounded = True
        else:
            grounded = False
        lines.append(
            f"state {t} "
            + " ".join(f"{v:.9g}" for v in (*pos, *vel))
            + f" {1 if grounded else 0}"
        )
    return lines


# ---------------- destruction + debris ----------------

def destroy_scenario():
    collider = ((5.0, 0.0, -1.0), (6.0, 2.0, 1.0))
    health0 = 25.0
    damages = [(10, 10.0), (60, 10.0), (120, 10.0)]  # (tick, amount); destroyed at 120
    ticks = 400
    lines = ["scenario destroy 400"]
    lines.append(
        "collider " + " ".join(f"{v:.9g}" for v in (*collider[0], *collider[1])) + f" {health0:.9g}"
    )
    for t, amt in damages:
        lines.append(f"damage {t} {amt:.9g}")
    health = health0
    destroyed = False
    bodies = []
    next_id = 1
    centre = tuple((collider[0][i] + collider[1][i]) * 0.5 for i in range(3))
    dmg_map = dict(damages)
    for t in range(ticks):
        if t in dmg_map and not destroyed:
            health = max(health - dmg_map[t], 0.0)
            if health <= 0.0:
                destroyed = True
                index = 0
                for k in range(3):
                    ox = ((index + k) % 3) - 1.0
                    oz = ((index + 2 * k) % 3) - 1.0
                    pos = (centre[0] + ox * 0.5, centre[1] + 0.4, centre[2] + oz * 0.5)
                    vel = (ox * 1.5, 2.5 + k * 0.5, oz * 1.5)
                    b = phys.Body(next_id, pos, vel, 0.2, 1.0, 0.3, 0.8)
                    next_id += 1
                    bodies.append(b)
        if bodies:
            phys.step_world(bodies, [], DT)
        hlog = -1.0 if destroyed else health
        lines.append(f"dstate {t} {hlog:.9g} {len(bodies)}")
        for b in bodies:
            lines.append(
                f"dbody {t} {b.id} "
                + " ".join(f"{v:.9g}" for v in (*b.pos, *b.vel))
            )
    return lines


def main():
    lines = []
    lines += trample_scenario()
    lines += water_scenario()
    lines += destroy_scenario()
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/environment_oracle.txt", "w") as f:
        f.write(out)
    print("wrote analysis/fixtures/environment_oracle.txt")


if __name__ == "__main__":
    main()
