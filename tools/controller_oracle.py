#!/usr/bin/env python3
"""Independent character-controller oracle for cryoxide_core::sim.

Reimplements the documented fixed-step character integrator
(semi-implicit Euler at 60 Hz: jump impulse, clamped accel,
gravity, per-tick friction multiplier, substepped axis-separated
swept-AABB movement, step-up ledges, terrain snap + steep-face
block, slope tangential gravity with static stick, ground
clamp) from the spec in sim.rs/config.rs, in float64, sharing
no code with the Rust implementation. Emits per-tick state
trajectories for four scenarios; the Rust differential test
`controller_matches_python_oracle` replays the same inputs
through the real Simulation and compares.

Regenerate with: python3 tools/controller_oracle.py
"""
import math
import struct

DT = 1.0 / 60.0
GRAVITY = 9.81
FRICTION = 0.98
PLAYER_ACCEL = 30.0
JUMP_VELOCITY = 5.0
STEP_HEIGHT = 0.55
GROUND_Y = 0.0
RADIUS = 0.4
HEIGHT = 1.8
SLOPE_MU = 0.4
SLOPE_STICK_SPEED = 0.25


def f32(v):
    return struct.unpack("<f", struct.pack("<f", v))[0]


class Terrain:
    def __init__(self, w, d, ox, oz, cell, heights):
        self.w, self.d, self.ox, self.oz, self.cell = w, d, ox, oz, cell
        self.h = [f32(v) for v in heights]

    def at(self, ix, iz):
        return self.h[iz * self.w + ix]

    def height_at(self, x, z):
        max_x = self.ox + (self.w - 1) * self.cell
        max_z = self.oz + (self.d - 1) * self.cell
        if x < self.ox or x > max_x or z < self.oz or z > max_z:
            return None
        gx = min(max((x - self.ox) / self.cell, 0.0), self.w - 1.0)
        gz = min(max((z - self.oz) / self.cell, 0.0), self.d - 1.0)
        x0 = int(math.floor(gx))
        z0 = int(math.floor(gz))
        x1 = min(x0 + 1, self.w - 1)
        z1 = min(z0 + 1, self.d - 1)
        tx = gx - x0 if x1 > x0 else 0.0
        tz = gz - z0 if z1 > z0 else 0.0
        top = self.at(x0, z0) + (self.at(x1, z0) - self.at(x0, z0)) * tx
        bot = self.at(x0, z1) + (self.at(x1, z1) - self.at(x0, z1)) * tx
        return top + (bot - top) * tz

    def normal_at(self, x, z):
        if self.height_at(x, z) is None:
            return None
        e = self.cell * 0.5
        max_x = self.ox + (self.w - 1) * self.cell
        max_z = self.oz + (self.d - 1) * self.cell
        xm = max(x - e, self.ox)
        xp = min(x + e, max_x)
        zm = max(z - e, self.oz)
        zp = min(z + e, max_z)
        dx = xp - xm
        dz = zp - zm
        if dx <= 0 or dz <= 0:
            return (0.0, 1.0, 0.0)
        dhdx = (self.height_at(xp, z) - self.height_at(xm, z)) / dx
        dhdz = (self.height_at(x, zp) - self.height_at(x, zm)) / dz
        n = (-dhdx, 1.0, -dhdz)
        l = math.sqrt(sum(c * c for c in n))
        return tuple(c / l for c in n)


class Controller:
    def __init__(self, pos, boxes, terrain):
        self.pos = list(pos)
        self.vel = [0.0, 0.0, 0.0]
        self.grounded = False
        self.boxes = boxes  # [(min3, max3)]
        self.terrain = terrain

    def aabb(self):
        return (
            (self.pos[0] - RADIUS, self.pos[1], self.pos[2] - RADIUS),
            (self.pos[0] + RADIUS, self.pos[1] + HEIGHT, self.pos[2] + RADIUS),
        )

    def tick(self, accel, jump):
        if jump and self.grounded:
            self.vel[1] = JUMP_VELOCITY
            self.grounded = False
        alen = math.sqrt(sum(c * c for c in accel))
        a = list(accel)
        if alen > PLAYER_ACCEL:
            a = [c * PLAYER_ACCEL / alen for c in a]
        for i in range(3):
            self.vel[i] += a[i] * DT
        self.vel[1] -= GRAVITY * DT
        self.vel = [v * FRICTION for v in self.vel]
        was_grounded = self.grounded
        tick_start_feet = self.pos[1]
        self.grounded = False
        ground_normal = None
        max_delta = max(abs(v) for v in self.vel) * DT
        if max_delta > 0:
            substeps = min(16, max(1, math.ceil(max_delta / (RADIUS * 0.5))))
        else:
            substeps = 1
        sub_dt = DT / substeps
        for _ in range(substeps):
            for axis in (0, 2, 1):
                delta = self.vel[axis] * sub_dt
                blocked = False
                if delta != 0.0:
                    ea_min, ea_max = self.aabb()
                    for bmin, bmax in self.boxes:
                        if axis != 1 and was_grounded:
                            feet = self.pos[1]
                            if bmax[1] > feet and bmax[1] - feet <= STEP_HEIGHT:
                                continue
                        others = [k for k in range(3) if k != axis]
                        if not all(
                            ea_min[k] < bmax[k] and ea_max[k] > bmin[k] for k in others
                        ):
                            continue
                        if delta > 0:
                            gap = bmin[axis] - ea_max[axis]
                        else:
                            gap = ea_min[axis] - bmax[axis]
                        if 0.0 <= gap < abs(delta):
                            delta = math.copysign(gap, delta)
                            blocked = True
                    prev_axis_pos = self.pos[axis]
                    self.pos[axis] = prev_axis_pos + delta
                    if axis != 1 and self.terrain is not None:
                        surf = self.terrain.height_at(self.pos[0], self.pos[2])
                        if surf is not None and surf > self.pos[1] + STEP_HEIGHT:
                            self.pos[axis] = prev_axis_pos
                            self.vel[axis] = 0.0
                    if blocked:
                        was_downward = axis == 1 and self.vel[axis] < 0.0
                        self.vel[axis] = 0.0
                        if was_downward:
                            self.grounded = True
                # Resolve phase (boxes only; scenarios use no ramps).
                for bmin, bmax in self.boxes:
                    vel_axis = self.vel[axis]
                    ea_min, ea_max = self.aabb()
                    overlap = all(ea_min[k] < bmax[k] and ea_max[k] > bmin[k] for k in range(3))
                    if not overlap:
                        continue
                    if axis == 1:
                        if vel_axis < 0.0:
                            self.pos[1] = bmax[1]
                            self.vel[1] = 0.0
                            self.grounded = True
                        elif vel_axis > 0.0:
                            self.pos[1] = bmin[1] - HEIGHT
                            self.vel[1] = 0.0
                    else:
                        feet = self.pos[1]
                        top = bmax[1]
                        if (
                            was_grounded
                            and vel_axis != 0.0
                            and top > feet
                            and top - feet <= STEP_HEIGHT
                        ):
                            smin = (self.pos[0] - RADIUS, top, self.pos[2] - RADIUS)
                            smax = (self.pos[0] + RADIUS, top + HEIGHT, self.pos[2] + RADIUS)
                            step_blocked = False
                            for obmin, obmax in self.boxes:
                                if all(
                                    smin[k] < obmax[k] and smax[k] > obmin[k] for k in range(3)
                                ):
                                    # The ledge box itself overlaps in
                                    # y only if stepped AABB dips below
                                    # its top — it starts AT top, and
                                    # overlap test is strict (<), so
                                    # the ledge does not block itself.
                                    if (obmin, obmax) != (bmin, bmax):
                                        step_blocked = True
                            if not step_blocked:
                                self.pos[1] = top
                                self.grounded = True
                                continue
                        if vel_axis > 0.0:
                            self.pos[axis] = bmin[axis] - RADIUS
                            self.vel[axis] = 0.0
                        elif vel_axis < 0.0:
                            self.pos[axis] = bmax[axis] + RADIUS
                            self.vel[axis] = 0.0
        # Terrain surface resolution (point-sampled at centre).
        if self.terrain is not None:
            surf = self.terrain.height_at(self.pos[0], self.pos[2])
            if surf is not None:
                feet = self.pos[1]
                vy_before = self.vel[1]
                snap_up = feet < surf and tick_start_feet >= surf - STEP_HEIGHT
                snap_down = (
                    was_grounded
                    and vy_before <= 0.0
                    and feet >= surf
                    and feet - surf <= STEP_HEIGHT
                )
                if snap_up or snap_down:
                    self.pos[1] = surf
                    if vy_before < 0.0:
                        self.vel[1] = 0.0
                    self.grounded = True
                    ground_normal = self.terrain.normal_at(self.pos[0], self.pos[2])
        # Slope physics (grounded on a slope with normal.y >= 0.5).
        if self.grounded and ground_normal is not None:
            n = ground_normal
            if n[1] >= 0.5:
                vn = sum(self.vel[i] * n[i] for i in range(3))
                if vn < 0.0:
                    self.vel = [self.vel[i] - n[i] * vn for i in range(3)]
                gvec = (0.0, -GRAVITY, 0.0)
                gd = sum(gvec[i] * n[i] for i in range(3))
                a_t = [gvec[i] - n[i] * gd for i in range(3)]
                vt = [self.vel[i] - n[i] * sum(self.vel[j] * n[j] for j in range(3)) for i in range(3)]
                vt_speed = math.sqrt(sum(c * c for c in vt))
                sticks = (
                    math.sqrt(sum(c * c for c in a_t)) <= SLOPE_MU * GRAVITY * n[1]
                    and vt_speed < SLOPE_STICK_SPEED
                )
                if not sticks:
                    self.vel = [self.vel[i] + a_t[i] * DT for i in range(3)]
        # Ground plane.
        if self.pos[1] <= GROUND_Y:
            self.pos[1] = GROUND_Y
            if self.vel[1] < 0.0:
                self.vel[1] = 0.0
            self.grounded = True


def scenario_inputs(name, n):
    """(runs, ) run = (from_tick, to_tick_exclusive, accel, jump)"""
    if name == "flat":
        return [
            (0, 60, (30.0, 0.0, 0.0), False),
            (60, 61, (30.0, 0.0, 0.0), True),
            (61, 180, (30.0, 0.0, 0.0), False),
            (180, 240, (0.0, 0.0, 0.0), False),
        ]
    if name == "wall":
        return [(0, 240, (30.0, 0.0, 0.0), False)]
    if name == "step":
        return [(0, 300, (30.0, 0.0, 0.0), False)]
    if name == "slope":
        return [
            (0, 60, (0.0, 0.0, 0.0), False),
            (60, 240, (-30.0, 0.0, 0.0), False),
        ]
    raise ValueError(name)


SCENARIOS = {
    "flat": dict(boxes=[], terrain=None, start=(0.0, 0.0, 0.0)),
    "wall": dict(
        boxes=[((2.0, 0.0, -5.0), (3.0, 3.0, 5.0))], terrain=None, start=(0.0, 0.0, 0.0)
    ),
    "step": dict(
        boxes=[((2.0, 0.0, -5.0), (4.0, 0.4, 5.0))], terrain=None, start=(0.0, 0.0, 0.0)
    ),
    "slope": dict(
        boxes=[],
        terrain="slope",
        start=(-4.0, 4.0 + 0.35 * -4.0, 0.0),
    ),
}


def slope_terrain():
    w = d = 9
    cell = 2.0
    ox = oz = -8.0
    heights = []
    for iz in range(d):
        for ix in range(w):
            x = ox + ix * cell
            heights.append(4.0 + 0.35 * x)
    return Terrain(w, d, ox, oz, cell, heights)


def main():
    lines = []
    lines.append(
        f"config dt={DT:.9g} gravity={GRAVITY} friction={FRICTION} accel={PLAYER_ACCEL} "
        f"jumpv={JUMP_VELOCITY} step={STEP_HEIGHT} ground={GROUND_Y}"
    )
    for name, spec in SCENARIOS.items():
        terrain = slope_terrain() if spec["terrain"] == "slope" else None
        lines.append(f"scenario {name}")
        if terrain is not None:
            lines.append(
                f"terrain {terrain.w} {terrain.d} {terrain.ox} {terrain.oz} {terrain.cell}"
            )
            lines.append("heights " + " ".join(f"{h:.9g}" for h in terrain.h))
        for mn, mx in spec["boxes"]:
            lines.append("box " + " ".join(f"{v:.9g}" for v in (*mn, *mx)))
        lines.append("start " + " ".join(f"{v:.9g}" for v in spec["start"]))
        runs = scenario_inputs(name, 0)
        for frm, to, acc, jmp in runs:
            lines.append(
                f"in {frm} {to} {acc[0]:.9g} {acc[1]:.9g} {acc[2]:.9g} {1 if jmp else 0}"
            )
        n_ticks = runs[-1][1]
        c = Controller(spec["start"], spec["boxes"], terrain)
        run_map = {}
        for frm, to, acc, jmp in runs:
            for t in range(frm, to):
                run_map[t] = (acc, jmp)
        for t in range(n_ticks):
            acc, jmp = run_map[t]
            c.tick(acc, jmp)
            g = 1 if c.grounded else 0
            lines.append(
                f"state {t} "
                + " ".join(f"{v:.9g}" for v in (*c.pos, *c.vel))
                + f" {g}"
            )
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/controller_oracle.txt", "w") as f:
        f.write(out)
    print("wrote analysis/fixtures/controller_oracle.txt")


if __name__ == "__main__":
    main()
