#!/usr/bin/env python3
"""Independent rigid-body oracle for cryoxide_core::physics.

Reimplements the documented SimplePhysicsBackend spec in
float64 (substepped semi-implicit Euler, swept-TOI clamping
vs statics/ground/spheres, reflect-with-friction + rolling
spin, discrete sphere-AABB/ground/body contacts, sleep/wake),
sharing no code with the Rust implementation. Emits per-tick
body states for five scenarios; the Rust differential test
`physics_matches_python_oracle` replays them through
SimplePhysicsBackend::step_world.

Regenerate with: python3 tools/physics_oracle.py
"""
import math

GRAVITY = 9.81
GROUND_Y = 0.0
BASE_SUBSTEPS = 4
DT = 1.0 / 60.0
SLEEP_LIN = 0.08
SLEEP_ANG = 0.15
SLEEP_TIME = 0.5
WAKE_SPEED = 0.5


def dot(a, b):
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def cross(a, b):
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def vadd(a, b):
    return [a[0] + b[0], a[1] + b[1], a[2] + b[2]]


def vsub(a, b):
    return [a[0] - b[0], a[1] - b[1], a[2] - b[2]]


def vmul(a, s):
    return [a[0] * s, a[1] * s, a[2] * s]


def vlen(a):
    return math.sqrt(dot(a, a))


class Body:
    def __init__(self, bid, pos, vel, radius, mass, restitution, friction):
        self.id = bid
        self.pos = list(pos)
        self.vel = list(vel)
        self.radius = radius
        self.mass = mass
        self.restitution = restitution
        self.friction = friction
        self.angvel = [0.0, 0.0, 0.0]
        self.quat = [0.0, 0.0, 0.0, 1.0]
        self.inertia = 0.4 * mass * radius * radius
        self.sleeping = False
        self.sleep_timer = 0.0

    def inv_mass(self):
        return 1.0 / self.mass

    def wake(self):
        self.sleeping = False
        self.sleep_timer = 0.0


def apply_rolling_spin(body, normal, pre_velocity):
    if body.inertia <= 0.0 or body.radius <= 0.0:
        return
    grip = 1.0 - body.friction
    if grip <= 0.0:
        return
    tangent = vsub(pre_velocity, vmul(normal, dot(pre_velocity, normal)))
    if dot(tangent, tangent) == 0.0:
        return
    beta = body.mass * body.radius * body.radius / body.inertia
    coupling = beta / (1.0 + beta)
    roll = vmul(cross(normal, tangent), 1.0 / body.radius)
    body.angvel = vadd(body.angvel, vmul(roll, grip * coupling))


def reflect_with_friction(body, normal, restitution):
    vn = dot(body.vel, normal)
    if vn < 0.0:
        pre = list(body.vel)
        tangent = vsub(body.vel, vmul(normal, vn))
        normal_component = vmul(normal, -vn * restitution)
        body.vel = vadd(vmul(tangent, body.friction), normal_component)
        apply_rolling_spin(body, normal, pre)


def integrate_orientation(q, w, dt):
    if dot(w, w) == 0.0:
        return list(q)
    x, y, z, qw = q
    wx, wy, wz = w
    px = wx * qw + wy * z - wz * y
    py = -wx * z + wy * qw + wz * x
    pz = wx * y - wy * x + wz * qw
    pw = -wx * x - wy * y - wz * z
    h = 0.5 * dt
    out = [x + h * px, y + h * py, z + h * pz, qw + h * pw]
    norm = math.sqrt(sum(c * c for c in out))
    if norm > 0.0 and math.isfinite(norm):
        return [c / norm for c in out]
    return [0.0, 0.0, 0.0, 1.0]


def swept_sphere_toi(pos, vel, radius, bmin, bmax, dt):
    lo = [bmin[i] - radius for i in range(3)]
    hi = [bmax[i] + radius for i in range(3)]
    if all(lo[i] <= pos[i] <= hi[i] for i in range(3)):
        return None
    t_enter = -math.inf
    t_exit = math.inf
    axis = 0
    for k in range(3):
        if abs(vel[k]) < 1e-12:
            if pos[k] < lo[k] or pos[k] > hi[k]:
                return None
            continue
        t1 = (lo[k] - pos[k]) / vel[k]
        t2 = (hi[k] - pos[k]) / vel[k]
        if t1 > t2:
            t1, t2 = t2, t1
        if t1 > t_enter:
            t_enter = t1
            axis = k
        t_exit = min(t_exit, t2)
        if t_enter > t_exit:
            return None
    if t_enter < 0.0 or t_enter > dt or t_exit < 0.0:
        return None
    n = [0.0, 0.0, 0.0]
    n[axis] = -1.0 if vel[axis] > 0.0 else 1.0
    return (t_enter, n)


def swept_sphere_sphere_toi(pa, va, ra, pb, vb, rb, dt):
    p = vsub(pb, pa)
    v = vsub(vb, va)
    r_sum = ra + rb
    c = dot(p, p) - r_sum * r_sum
    if c < 0.0:
        return None
    a = dot(v, v)
    if a < 1e-24:
        return None
    b = 2.0 * dot(p, v)
    disc = b * b - 4.0 * a * c
    if disc < 0.0:
        return None
    t = (-b - math.sqrt(disc)) / (2.0 * a)
    if t < 0.0 or t > dt:
        return None
    n = vmul(vadd(p, vmul(v, t)), 1.0 / r_sum)
    return (t, n)


def clamp(v, lo, hi):
    return min(max(v, lo), hi)


def step_world(bodies, statics, dt):
    if not (dt > 0.0) or not math.isfinite(dt):
        return
    substeps = BASE_SUBSTEPS
    for b in bodies:
        travel = vlen(b.vel) * dt
        if travel > 0.0 and b.radius > 0.0:
            need = math.ceil(travel / (b.radius * 0.5))
            substeps = max(substeps, need)
    substeps = max(BASE_SUBSTEPS, min(64, substeps) if 64 > BASE_SUBSTEPS else substeps)
    sub_dt = dt / substeps

    for _ in range(substeps):
        contact_flags = [False] * len(bodies)
        for bi in range(len(bodies)):
            body = bodies[bi]
            if body.sleeping:
                continue
            body.vel[1] -= GRAVITY * sub_dt
            pos = list(body.pos)
            vel = list(body.vel)
            radius = body.radius
            hit = None  # (t, kind, payload)
            for bmin, bmax in statics:
                r = swept_sphere_toi(pos, vel, radius, bmin, bmax, sub_dt)
                if r is not None and (hit is None or r[0] < hit[0]):
                    hit = (r[0], "surface", r[1])
            if vel[1] < 0.0:
                t = (GROUND_Y + radius - pos[1]) / vel[1]
                if 0.0 <= t < sub_dt and (hit is None or t < hit[0]):
                    hit = (t, "surface", [0.0, 1.0, 0.0])
            for j in range(len(bodies)):
                if j == bi:
                    continue
                o = bodies[j]
                ov = [0.0, 0.0, 0.0] if o.sleeping else list(o.vel)
                r = swept_sphere_sphere_toi(
                    pos, vel, radius, o.pos, ov, o.radius, sub_dt
                )
                if r is not None and (hit is None or r[0] < hit[0]):
                    hit = (r[0], "body", (j, r[1]))
            advance_dt = sub_dt
            if hit is not None and hit[1] == "surface":
                t, normal = hit[0], hit[2]
                body.pos = vadd(body.pos, vmul(vel, t))
                reflect_with_friction(body, normal, body.restitution)
                contact_flags[bi] = True
                advance_dt = sub_dt - t
            elif hit is not None and hit[1] == "body":
                j, normal_bi_to_j = hit[2]
                t = hit[0]
                body.pos = vadd(body.pos, vmul(vel, t))
                other = bodies[j]
                other_vel = [0.0, 0.0, 0.0] if other.sleeping else list(other.vel)
                other.pos = vadd(other.pos, vmul(other_vel, t))
                ai, bidx = (bi, j) if bi < j else (j, bi)
                normal = normal_bi_to_j if bi < j else vmul(normal_bi_to_j, -1.0)
                a = bodies[ai]
                bb = bodies[bidx]
                vn_pre = dot(vsub(bb.vel, a.vel), normal)
                for b_ in (a, bb):
                    if b_.sleeping and abs(vn_pre) > WAKE_SPEED:
                        b_.wake()
                a_inv = 0.0 if a.sleeping else a.inv_mass()
                b_inv = 0.0 if bb.sleeping else bb.inv_mass()
                total_inv = a_inv + b_inv
                if total_inv > 0.0 and vn_pre < 0.0:
                    restitution = min(a.restitution, bb.restitution)
                    impulse_mag = -(1.0 + restitution) * vn_pre / total_inv
                    a.vel = vsub(a.vel, vmul(normal, impulse_mag * a_inv))
                    bb.vel = vadd(bb.vel, vmul(normal, impulse_mag * b_inv))
                    keep = min(a.friction, bb.friction)
                    rel_vel = vsub(bb.vel, a.vel)
                    vn = dot(rel_vel, normal)
                    rel_tangent = vsub(rel_vel, vmul(normal, vn))
                    impulse_t = vmul(rel_tangent, (1.0 - keep) / total_inv)
                    a.vel = vadd(a.vel, vmul(impulse_t, a_inv))
                    bb.vel = vsub(bb.vel, vmul(impulse_t, b_inv))
                contact_flags[bi] = True
                contact_flags[j] = True
                advance_dt = sub_dt - t
            body.pos = vadd(body.pos, vmul(body.vel, advance_dt))
            body.quat = integrate_orientation(body.quat, body.angvel, sub_dt)

        # Static AABB discrete resolution.
        for bi in range(len(bodies)):
            body = bodies[bi]
            for bmin, bmax in statics:
                centre = body.pos
                closest = [clamp(centre[k], bmin[k], bmax[k]) for k in range(3)]
                delta = vsub(centre, closest)
                dist_sq = dot(delta, delta)
                radius = body.radius
                if dist_sq >= radius * radius:
                    continue
                if dist_sq > 1e-12:
                    d = math.sqrt(dist_sq)
                    normal = vmul(delta, 1.0 / d)
                    penetration = radius - d
                    body.pos = vadd(body.pos, vmul(normal, penetration))
                    reflect_with_friction(body, normal, body.restitution)
                    contact_flags[bi] = True
                else:
                    pens = [
                        (centre[0] - bmin[0], [-1.0, 0.0, 0.0], bmin[0] - radius),
                        (bmax[0] - centre[0], [1.0, 0.0, 0.0], bmax[0] + radius),
                        (centre[1] - bmin[1], [0.0, -1.0, 0.0], bmin[1] - radius),
                        (bmax[1] - centre[1], [0.0, 1.0, 0.0], bmax[1] + radius),
                        (centre[2] - bmin[2], [0.0, 0.0, -1.0], bmin[2] - radius),
                        (bmax[2] - centre[2], [0.0, 0.0, 1.0], bmax[2] + radius),
                    ]
                    pen, normal, target = min(pens, key=lambda x: x[0])
                    if normal[1] != 0.0:
                        body.pos[1] = target
                    elif normal[0] != 0.0:
                        body.pos[0] = target
                    else:
                        body.pos[2] = target
                    reflect_with_friction(body, normal, body.restitution)
                    contact_flags[bi] = True
            # Ground plane discrete resolution.
            floor_y = GROUND_Y + body.radius
            if body.pos[1] < floor_y:
                body.pos[1] = floor_y
                reflect_with_friction(body, [0.0, 1.0, 0.0], body.restitution)
                contact_flags[bi] = True

        # Body-body discrete contacts (index order).
        for i in range(len(bodies)):
            for j in range(i + 1, len(bodies)):
                a = bodies[i]
                b = bodies[j]
                delta = vsub(b.pos, a.pos)
                dist_sq = dot(delta, delta)
                min_dist = a.radius + b.radius
                if dist_sq >= min_dist * min_dist or dist_sq < 1e-12:
                    continue
                dist = math.sqrt(dist_sq)
                normal = vmul(delta, 1.0 / dist)
                penetration = min_dist - dist
                contact_flags[i] = True
                contact_flags[j] = True
                vn_pre = dot(vsub(b.vel, a.vel), normal)
                for b_ in (a, b):
                    if b_.sleeping and abs(vn_pre) > WAKE_SPEED:
                        b_.wake()
                a_inv = 0.0 if a.sleeping else a.inv_mass()
                b_inv = 0.0 if b.sleeping else b.inv_mass()
                total_inv = a_inv + b_inv
                if total_inv <= 0.0:
                    continue
                corr = vmul(normal, penetration / total_inv)
                a.pos = vsub(a.pos, vmul(corr, a_inv))
                b.pos = vadd(b.pos, vmul(corr, b_inv))
                rel_vel = vsub(b.vel, a.vel)
                vn = dot(rel_vel, normal)
                if vn < 0.0:
                    restitution = min(a.restitution, b.restitution)
                    impulse_mag = -(1.0 + restitution) * vn / total_inv
                    a.vel = vsub(a.vel, vmul(normal, impulse_mag * a_inv))
                    b.vel = vadd(b.vel, vmul(normal, impulse_mag * b_inv))
                    keep = min(a.friction, b.friction)
                    rel_tangent = vsub(rel_vel, vmul(normal, vn))
                    impulse_t = vmul(rel_tangent, (1.0 - keep) / total_inv)
                    a.vel = vadd(a.vel, vmul(impulse_t, a_inv))
                    b.vel = vsub(b.vel, vmul(impulse_t, b_inv))

        # Sleep accumulation.
        for idx, b in enumerate(bodies):
            if b.sleeping:
                continue
            calm = (
                dot(b.vel, b.vel) < SLEEP_LIN * SLEEP_LIN
                and dot(b.angvel, b.angvel) < SLEEP_ANG * SLEEP_ANG
            )
            if calm and contact_flags[idx]:
                b.sleep_timer += sub_dt
                if b.sleep_timer >= SLEEP_TIME:
                    b.sleeping = True
                    b.vel = [0.0, 0.0, 0.0]
                    b.angvel = [0.0, 0.0, 0.0]
            else:
                b.sleep_timer = 0.0


SCENARIOS = [
    # name, statics, bodies (id,pos,vel,r,mass,rest,fric), ticks
    (
        "drop",
        [],
        [(1, (0.0, 5.0, 0.0), (2.0, 0.0, 1.0), 0.5, 1.0, 0.6, 0.8)],
        600,
    ),
    (
        "wall",
        [((3.0, 0.0, -5.0), (3.2, 4.0, 5.0))],
        [(1, (0.0, 1.0, 0.0), (12.0, 2.0, 0.5), 0.5, 2.0, 0.5, 0.7)],
        400,
    ),
    (
        "pair",
        [],
        [
            (1, (-3.0, 3.0, 0.0), (4.0, 0.0, 0.5), 0.5, 1.0, 0.8, 0.9),
            (2, (3.0, 3.4, 0.3), (-3.0, 0.0, -0.2), 0.6, 3.0, 0.8, 0.9),
        ],
        500,
    ),
    (
        "ccd",
        [((2.0, 0.0, -2.0), (2.15, 3.0, 2.0))],
        [(1, (0.0, 1.5, 0.0), (300.0, 0.0, 0.0), 0.1, 0.5, 0.9, 1.0)],
        120,
    ),
    (
        "sleepwake",
        [],
        [
            (1, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), 0.5, 1.0, 0.0, 0.5),
            (2, (0.05, 9.0, 0.02), (0.0, 0.0, 0.0), 0.5, 1.0, 0.3, 0.5),
        ],
        600,
    ),
]


def main():
    lines = [f"config dt={DT:.9g} gravity={GRAVITY} ground={GROUND_Y} substeps={BASE_SUBSTEPS}"]
    for name, statics, body_specs, ticks in SCENARIOS:
        lines.append(f"scenario {name} {ticks}")
        for mn, mx in statics:
            lines.append("box " + " ".join(f"{v:.9g}" for v in (*mn, *mx)))
        bodies = []
        for bid, pos, vel, r, m, rest, fric in body_specs:
            lines.append(
                f"body {bid} "
                + " ".join(f"{v:.9g}" for v in (*pos, *vel))
                + f" {r:.9g} {m:.9g} {rest:.9g} {fric:.9g}"
            )
            bodies.append(Body(bid, pos, vel, r, m, rest, fric))
        for t in range(ticks):
            step_world(bodies, statics, DT)
            for b in bodies:
                lines.append(
                    f"state {t} {b.id} "
                    + " ".join(f"{v:.9g}" for v in (*b.pos, *b.vel, *b.angvel, *b.quat))
                    + f" {1 if b.sleeping else 0}"
                )
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/physics_oracle.txt", "w") as f:
        f.write(out)
    print("wrote analysis/fixtures/physics_oracle.txt")


if __name__ == "__main__":
    main()
