#!/usr/bin/env python3
"""Independent CameraRig oracle for cryoxide_core::camera.

Reimplements the documented rig spec in float64 (exponential
smoothing with shortest-path yaw wrap, speed-FOV/bob, recoil
half-life decay, linear trauma decay with seeded SplitMix64
shake from the published algorithm spec, landing dip) sharing
no code with the Rust implementation. Emits a scripted input
stream + per-tick expected state; the Rust differential test
`camera_matches_python_oracle` replays it through CameraRig.

Regenerate with: python3 tools/camera_oracle.py
"""
import math
import random

MASK64 = (1 << 64) - 1
SEED = 424242
SENS = 0.0025
PITCH_LIMIT = 1.4
TAU_SMOOTH = 0.08
EYE_HEIGHT = 1.6
BASE_FOV = 75.0
FOV_BONUS = 6.0
FOV_REF_SPEED = 8.0
BOB_AMP = 0.05
BOB_FREQ = 1.2
RECOIL_HALF_LIFE = 0.15
TRAUMA_DECAY = 0.8
SHAKE_MAX_PITCH = 0.06
SHAKE_MAX_YAW = 0.06
LAND_DIP = 0.035


def wrap(a):
    return (a + math.pi) % (2 * math.pi) - math.pi


class SplitMix64:
    def __init__(self, seed):
        self.s = seed & MASK64

    def next_u64(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & MASK64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & MASK64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & MASK64
        return z ^ (z >> 31)

    def range_unit(self):
        # Top 24 bits -> [-1, 1), per published spec formula.
        return -1.0 + 2.0 * ((self.next_u64() >> 40) / float(1 << 24))


class Rig:
    def __init__(self, seed):
        self.tyaw = 0.0
        self.tpitch = 0.0
        self.yaw = 0.0
        self.pitch = 0.0
        self.fov = BASE_FOV
        self.bob_phase = 0.0
        self.bob_strength = 0.0
        self.rec_pitch = 0.0
        self.rec_yaw = 0.0
        self.trauma = 0.0
        self.shake_pitch = 0.0
        self.shake_yaw = 0.0
        self.land_dip = 0.0
        self.prev_grounded = True
        self.rng = SplitMix64(seed)

    def add_mouse(self, dx, dy):
        if not (math.isfinite(dx) and math.isfinite(dy)):
            return
        self.tyaw = wrap(self.tyaw + dx * SENS)
        self.tpitch = min(max(self.tpitch - dy * SENS, -PITCH_LIMIT), PITCH_LIMIT)

    def add_recoil(self, p, y):
        if math.isfinite(p):
            self.rec_pitch += p
        if math.isfinite(y):
            self.rec_yaw += y

    def sample_shake(self):
        if self.trauma <= 0.0:
            self.shake_pitch = 0.0
            self.shake_yaw = 0.0
            return
        amp = self.trauma * self.trauma
        self.shake_pitch = amp * SHAKE_MAX_PITCH * self.rng.range_unit()
        self.shake_yaw = amp * SHAKE_MAX_YAW * self.rng.range_unit()

    def add_trauma(self, amount):
        if not math.isfinite(amount) or amount == 0.0:
            return
        old = self.trauma
        new = min(max(old + amount, 0.0), 1.0)
        self.trauma = new
        if new == 0.0:
            self.shake_pitch = 0.0
            self.shake_yaw = 0.0
        elif amount > 0.0:
            self.sample_shake()
        elif old > 0.0:
            scale = (new / old) ** 2
            self.shake_pitch *= scale
            self.shake_yaw *= scale

    def update(self, dt, speed_in, grounded):
        if not (dt > 0.0) or not math.isfinite(dt):
            return
        tau = max(TAU_SMOOTH, 1e-4)
        factor = 1.0 - math.exp(-dt / tau)
        yaw_delta = wrap(self.tyaw - self.yaw)
        self.yaw = wrap(self.yaw + yaw_delta * factor)
        self.pitch += (self.tpitch - self.pitch) * factor
        speed = max(speed_in, 0.0) if math.isfinite(speed_in) else 0.0
        speed_factor = (
            min(max(speed / FOV_REF_SPEED, 0.0), 1.0)
            if (grounded and FOV_REF_SPEED > 0.0)
            else 0.0
        )
        self.bob_strength += (speed_factor - self.bob_strength) * factor
        if grounded and speed > 0.01:
            self.bob_phase += dt * speed * BOB_FREQ
        target_fov = BASE_FOV + FOV_BONUS * self.bob_strength
        self.fov += (target_fov - self.fov) * factor
        recoil_factor = 0.5 ** (dt / RECOIL_HALF_LIFE)
        self.rec_pitch *= recoil_factor
        self.rec_yaw *= recoil_factor
        self.land_dip *= recoil_factor
        if grounded and not self.prev_grounded:
            self.land_dip = LAND_DIP
        self.prev_grounded = grounded
        self.trauma = max(self.trauma - TRAUMA_DECAY * dt, 0.0)
        if self.trauma > 0.0:
            self.sample_shake()
        else:
            self.shake_pitch = 0.0
            self.shake_yaw = 0.0

    def step(self, inp):
        self.add_mouse(inp[0], inp[1])
        self.add_recoil(inp[5], inp[6])
        self.add_trauma(inp[7])
        self.update(inp[2], inp[3], inp[4])

    def view_yaw(self):
        return wrap(self.yaw + self.rec_yaw + self.shake_yaw)

    def view_pitch(self):
        return self.pitch + self.rec_pitch + self.shake_pitch - self.land_dip

    def forward(self):
        vy = self.view_yaw()
        vp = self.view_pitch()
        return (
            math.sin(vy) * math.cos(vp),
            math.sin(vp),
            -math.cos(vy) * math.cos(vp),
        )

    def bob_offset(self):
        side = math.cos(self.bob_phase) * BOB_AMP * 0.5 * self.bob_strength
        vert = math.sin(self.bob_phase * 2.0) * BOB_AMP * self.bob_strength
        return (side, vert)

    def eye(self):
        side, vert = self.bob_offset()
        # feet = (1, 0, 2); right_xz from smoothed yaw.
        rx, rz = math.cos(self.yaw), math.sin(self.yaw)
        return (1.0 + rx * side, EYE_HEIGHT + vert, 2.0 + rz * side)

    def state(self):
        side, vert = self.bob_offset()
        f = self.forward()
        e = self.eye()
        return (
            self.yaw,
            self.pitch,
            self.view_yaw(),
            self.view_pitch(),
            self.fov,
            self.rec_pitch,
            self.rec_yaw,
            self.shake_pitch,
            self.shake_yaw,
            self.trauma,
            side,
            vert,
            f[0],
            f[1],
            f[2],
            e[0],
            e[1],
            e[2],
        )


def gen_inputs(n=600):
    rng = random.Random(777)
    inputs = []
    for i in range(n):
        mdx = rng.uniform(-300.0, 300.0)
        mdy = rng.uniform(-200.0, 200.0)
        dt = [1.0 / 60.0, 1.0 / 30.0, 1.0 / 120.0][i % 3]
        speed = rng.choice([0.0, 2.0, 5.0, 8.0, 14.0])
        grounded = not (100 <= i < 130 or 300 <= i < 340)
        rp = 0.06 if i == 50 else (-0.03 if i == 200 else 0.0)
        ry = -0.04 if i == 50 else (0.02 if i == 200 else 0.0)
        tr = 0.6 if i == 80 else (0.4 if i == 400 else (-0.2 if i == 500 else 0.0))
        inputs.append((mdx, mdy, dt, speed, grounded, rp, ry, tr))
    return inputs


def main():
    inputs = gen_inputs()
    rig = Rig(SEED)
    lines = [f"config seed={SEED}"]
    for i, inp in enumerate(inputs):
        lines.append(
            f"in {i} "
            + " ".join(f"{v:.9g}" for v in inp[:4])
            + f" {1 if inp[4] else 0} "
            + " ".join(f"{v:.9g}" for v in inp[5:])
        )
        rig.step(inp)
        lines.append(f"state {i} " + " ".join(f"{v:.9g}" for v in rig.state()))
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/camera_oracle.txt", "w") as f:
        f.write(out)
    print(f"wrote {len(inputs)} ticks")


if __name__ == "__main__":
    main()
