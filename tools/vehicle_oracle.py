#!/usr/bin/env python3
"""Independent vehicle oracle for cryoxide_core::vehicle.

Reimplements the planar bicycle-model spec in float64
(steering slew, brake/engine accel, linear drag, speed clamp,
yaw rate = speed/wheelbase * tan(steer*max_angle), kinematic
integration, surface snap) sharing no code with the Rust
implementation. Emits a scripted input program + per-tick
expected state; the Rust differential test
`vehicle_matches_python_oracle` replays it through Vehicle.

Regenerate with: python3 tools/vehicle_oracle.py
"""
import math

MAX_SPEED = 28.0
REV_MAX = 8.0
ENGINE = 9.0
BRAKE = 18.0
DRAG = 0.35
WHEELBASE = 2.8
MAX_STEER = 0.55
STEER_RATE = 2.5
TAU = 2.0 * math.pi
START_YAW = 0.7


def yaw_norm(y):
    y = math.fmod(y, TAU)
    if y < 0.0:
        y += TAU
    return y


class Vehicle:
    def __init__(self):
        self.x = 0.0
        self.y = 0.0
        self.z = 0.0
        self.yaw = yaw_norm(START_YAW)
        self.speed = 0.0
        self.steering = 0.0

    def step(self, throttle, steer, brake, dt, surface_y):
        steer_target = min(max(steer, -1.0), 1.0)
        max_delta = STEER_RATE * dt
        self.steering += min(max(steer_target - self.steering, -max_delta), max_delta)
        if brake and self.speed != 0.0:
            decel = BRAKE * dt
            if self.speed > 0.0:
                self.speed = max(self.speed - decel, 0.0)
            else:
                self.speed = min(self.speed + decel, 0.0)
        else:
            thr = min(max(throttle, -1.0), 1.0)
            self.speed += thr * ENGINE * dt
        self.speed -= DRAG * self.speed * dt
        self.speed = min(max(self.speed, -REV_MAX), MAX_SPEED)
        steer_angle = self.steering * MAX_STEER
        yaw_rate = self.speed / WHEELBASE * math.tan(steer_angle)
        self.yaw = yaw_norm(self.yaw + yaw_rate * dt)
        fx = math.sin(self.yaw)
        fz = -math.cos(self.yaw)
        self.x += fx * self.speed * dt
        self.z += fz * self.speed * dt
        self.y = surface_y


def program():
    """(segments, surface steps) segment=(from,to,thr,steer,brake,dt)"""
    segs = [
        (0, 200, 1.0, 1.0, False, 1.0 / 60.0),
        (200, 260, 0.0, 0.0, True, 1.0 / 60.0),
        (260, 460, 1.0, -0.6, False, 1.0 / 60.0),
        (460, 560, -1.0, 0.3, False, 1.0 / 30.0),
        (560, 700, 0.3, 0.8, False, 1.0 / 60.0),
        (700, 840, 0.8, -1.0, False, 1.0 / 120.0),
        (840, 960, 0.0, 0.0, True, 1.0 / 60.0),
        (960, 1200, 0.5, 0.2, False, 1.0 / 60.0),
    ]
    surface = [(0, 0.0), (400, 1.5), (800, -0.5), (1200, 0.25)]
    return segs, surface


def main():
    segs, surface = program()
    inputs = {}
    for frm, to, thr, steer, brake, dt in segs:
        for t in range(frm, to):
            inputs[t] = (thr, steer, brake, dt)

    def surf_at(t):
        y = surface[0][1]
        for frm, val in surface:
            if t >= frm:
                y = val
        return y

    v = Vehicle()
    lines = [f"config start_yaw={START_YAW}"]
    for frm, val in surface:
        lines.append(f"surface {frm} {val:.9g}")
    for t in range(1200):
        thr, steer, brake, dt = inputs[t]
        sy = surf_at(t)
        lines.append(
            f"in {t} {thr:.9g} {steer:.9g} {1 if brake else 0} {dt:.9g} {sy:.9g}"
        )
        v.step(thr, steer, brake, dt, sy)
        lines.append(
            f"state {t} {v.x:.9g} {v.y:.9g} {v.z:.9g} {v.yaw:.9g} {v.speed:.9g} {v.steering:.9g}"
        )
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/vehicle_oracle.txt", "w") as f:
        f.write(out)
    print("wrote 1200 ticks")


if __name__ == "__main__":
    main()
