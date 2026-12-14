#!/usr/bin/env python3
"""Independent raycast oracle for cryoxide_core::combat::raycast.

Reimplements slab-method AABB raycasts, bilinear-heightfield
raycasts (dense marching + bisection) and ground-plane hits from
first principles (no shared code with the Rust implementation),
then emits a fixture consumed by the Rust differential test
`raycast_matches_python_oracle`. Regenerate with:

    python3 tools/raycast_oracle.py
"""
import math
import random
import struct

SEED = 20261214
W = D = 17
CELL = 4.0
OX = OZ = -32.0
GROUND_Y = -5.0
MAX_DIST = 120.0
N_RAYS = 400

BOXES = [
    ((2.0, -1.0, -1.0), (3.0, 2.0, 1.0), "box"),
    ((-12.0, 0.0, -8.0), (-6.0, 5.0, -2.0), "box"),
    ((8.0, 1.0, 6.0), (14.0, 4.0, 12.0), "box"),
    ((-4.0, 2.0, 10.0), (1.0, 3.0, 16.0), "ramp"),
    ((16.0, -2.0, -14.0), (20.0, 1.0, -10.0), "box"),
    ((-20.0, 0.5, 4.0), (-15.0, 2.5, 9.0), "ramp"),
    ((0.0, 6.0, -20.0), (6.0, 9.0, -15.0), "box"),
]


def height_raw(ix, iz):
    x = OX + ix * CELL
    z = OZ + iz * CELL
    return 1.8 * math.sin(x * 0.13) * math.cos(z * 0.09) + 0.7 * math.sin((x + z) * 0.21)


HEIGHTS = [height_raw(ix, iz) for iz in range(D) for ix in range(W)]


def f32(v):
    return struct.unpack("<f", struct.pack("<f", v))[0]


# Heights are rounded through f32 like the Rust side will parse.
HEIGHTS = [f32(h) for h in HEIGHTS]


def at(ix, iz):
    return HEIGHTS[iz * W + ix]


def height_at(x, z):
    max_x = OX + (W - 1) * CELL
    max_z = OZ + (D - 1) * CELL
    if x < OX or x > max_x or z < OZ or z > max_z:
        return None
    gx = min(max((x - OX) / CELL, 0.0), W - 1.0)
    gz = min(max((z - OZ) / CELL, 0.0), D - 1.0)
    x0 = int(math.floor(gx))
    z0 = int(math.floor(gz))
    x1 = min(x0 + 1, W - 1)
    z1 = min(z0 + 1, D - 1)
    tx = gx - x0 if x1 > x0 else 0.0
    tz = gz - z0 if z1 > z0 else 0.0
    top = at(x0, z0) + (at(x1, z0) - at(x0, z0)) * tx
    bot = at(x0, z1) + (at(x1, z1) - at(x0, z1)) * tx
    return top + (bot - top) * tz


def normal_at(x, z):
    if height_at(x, z) is None:
        return None
    e = CELL * 0.5
    max_x = OX + (W - 1) * CELL
    max_z = OZ + (D - 1) * CELL
    xm = max(x - e, OX)
    xp = min(x + e, max_x)
    zm = max(z - e, OZ)
    zp = min(z + e, max_z)
    dx = xp - xm
    dz = zp - zm
    if dx <= 0 or dz <= 0:
        return (0.0, 1.0, 0.0)
    dhdx = (height_at(xp, z) - height_at(xm, z)) / dx
    dhdz = (height_at(x, zp) - height_at(x, zm)) / dz
    n = (-dhdx, 1.0, -dhdz)
    l = math.sqrt(sum(c * c for c in n))
    return tuple(c / l for c in n)


def ray_aabb(o, d, mn, mx):
    """Slab method; returns (t, normal) or None. Origin inside -> (0,-d)."""
    tmin = 0.0
    tmax = math.inf
    normal = (0.0, 0.0, 0.0)
    inside = all(mn[i] <= o[i] <= mx[i] for i in range(3))
    for ax in range(3):
        if abs(d[ax]) < 1e-12:
            if o[ax] < mn[ax] or o[ax] > mx[ax]:
                return None
            continue
        t1 = (mn[ax] - o[ax]) / d[ax]
        t2 = (mx[ax] - o[ax]) / d[ax]
        n = [0.0, 0.0, 0.0]
        n[ax] = -1.0
        if t1 > t2:
            t1, t2 = t2, t1
            n[ax] = 1.0
        if t1 > tmin:
            tmin = t1
            normal = tuple(n)
        tmax = min(tmax, t2)
        if tmin > tmax:
            return None
    if inside:
        return (0.0, tuple(-c for c in d))
    if tmax < 0:
        return None
    return (tmin, normal)


def ray_terrain(o, d):
    h0 = height_at(o[0], o[2])
    if h0 is None:
        return None
    if o[1] <= h0:
        return (0.0, o, normal_at(o[0], o[2]) or (0.0, 1.0, 0.0))

    def g(t):
        p = (o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t)
        h = height_at(p[0], p[2])
        return None if h is None else p[1] - h

    step = CELL * 0.02
    t_prev = 0.0
    t = step
    while t <= MAX_DIST:
        gv = g(t)
        if gv is not None and gv <= 0.0:
            lo, hi = t_prev, t
            for _ in range(80):
                mid = 0.5 * (lo + hi)
                gm = g(mid)
                if gm is None:
                    break
                if gm <= 0.0:
                    hi = mid
                else:
                    lo = mid
            hit_t = 0.5 * (lo + hi)
            p = tuple(o[i] + d[i] * hit_t for i in range(3))
            return (hit_t, p, normal_at(p[0], p[2]) or (0.0, 1.0, 0.0))
        t_prev = t
        t += step
    return None


def oracle(o, d):
    """All candidate hits sorted; returns (best, margin_to_second)."""
    cands = []
    for mn, mx, kind in BOXES:
        r = ray_aabb(o, d, mn, mx)
        if r is not None:
            t, n = r
            p = tuple(o[i] + d[i] * t for i in range(3))
            cands.append((t, kind, p, n))
    rt = ray_terrain(o, d)
    if rt is not None:
        cands.append((rt[0], "terrain", rt[1], rt[2]))
    if d[1] < -1e-12:
        t = (GROUND_Y - o[1]) / d[1]
        if t >= 0:
            p = tuple(o[i] + d[i] * t for i in range(3))
            cands.append((t, "ground", p, (0.0, 1.0, 0.0)))
    cands = [c for c in cands if c[0] <= MAX_DIST]
    cands.sort(key=lambda c: c[0])
    if not cands:
        return (None, math.inf)
    margin = (cands[1][0] - cands[0][0]) if len(cands) > 1 else math.inf
    return (cands[0], margin)


def main():
    rng = random.Random(SEED)
    lines = []
    lines.append(f"terrain {W} {D} {OX} {OZ} {CELL} ground={GROUND_Y} maxdist={MAX_DIST}")
    lines.append("heights " + " ".join(f"{h:.9g}" for h in HEIGHTS))
    for mn, mx, kind in BOXES:
        lines.append(f"{kind} " + " ".join(f"{v:.9g}" for v in (*mn, *mx)))
    accepted = 0
    attempts = 0

    def emit(o, d):
        nonlocal accepted
        best, margin = oracle(o, d)
        if margin < 2e-3:
            return False
        if best is None:
            exp = "none -1 0 0 0 0 0 0"
        else:
            t, kind, p, n = best
            exp = f"{kind} {t:.9g} " + " ".join(f"{c:.9g}" for c in (*p, *n))
        lines.append("ray " + " ".join(f"{c:.9g}" for c in (*o, *d)) + " -> " + exp)
        accepted += 1
        return True

    # Aimed rays at each collider (guarantees box/ramp coverage).
    for mn, mx, _kind in BOXES:
        centre = tuple((mn[i] + mx[i]) * 0.5 for i in range(3))
        for _ in range(6):
            v = (rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1))
            l = math.sqrt(sum(c * c for c in v)) or 1.0
            dist = rng.uniform(10.0, 25.0)
            o = tuple(centre[i] + v[i] / l * dist for i in range(3))
            aim = tuple(centre[i] + rng.uniform(-1.0, 1.0) for i in range(3))
            d = tuple(aim[i] - o[i] for i in range(3))
            dl = math.sqrt(sum(c * c for c in d)) or 1.0
            emit(o, tuple(c / dl for c in d))

    while accepted < N_RAYS and attempts < N_RAYS * 20:
        attempts += 1
        o = (
            rng.uniform(-45.0, 45.0),
            rng.uniform(-2.0, 25.0),
            rng.uniform(-45.0, 45.0),
        )
        v = (rng.gauss(0, 1), rng.gauss(0, 1), rng.gauss(0, 1))
        l = math.sqrt(sum(c * c for c in v))
        if l < 1e-9:
            continue
        d = tuple(c / l for c in v)
        emit(o, d)
    lines.append(f"# accepted {accepted} attempts {attempts}")
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/raycast_oracle.txt", "w") as f:
        f.write(out)
    print(f"wrote {accepted} rays ({attempts} attempts)")


if __name__ == "__main__":
    main()
