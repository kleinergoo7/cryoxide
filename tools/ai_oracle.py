#!/usr/bin/env python3
"""Independent AI-navigation oracle for cryoxide_core::ai.

Reimplements from spec (float64, no shared code):
- NavGrid::build blocked-cell rasterisation (footprint expanded
  by agent radius, vertical-span overlap test),
- 4-neighbour A* with Manhattan heuristic and deterministic
  (f, h, cell_index) tie-breaking, no closed-set skip, followed
  by greedy LOS string-pulling (sample every cell*0.25 along a
  segment; keep the farthest subsequent waypoint visible from
  the current anchor, repeat),
- perceive(): range + FOV-cone (close-range omnidirectional)
  + line-of-sight slab raycast against statics.

Emits grids, queries with expected paths, and perception cases;
the Rust differential test `ai_matches_python_oracle` replays
them through NavGrid::build / find_path / perceive.

Regenerate with: python3 tools/ai_oracle.py
"""
import heapq
import math
import random

DIRS = [(1, 0), (0, 1), (-1, 0), (0, -1)]


def build_blocked(ox, oz, cell, w, d, boxes, radius, ground_y, agent_h):
    blocked = []
    for iz in range(d):
        for ix in range(w):
            min_x = ox + ix * cell
            min_z = oz + iz * cell
            hit = False
            for mn, mx in boxes:
                if not (mn[1] < ground_y + agent_h and mx[1] > ground_y):
                    continue
                if (
                    mn[0] - radius < min_x + cell
                    and mx[0] + radius > min_x
                    and mn[2] - radius < min_z + cell
                    and mx[2] + radius > min_z
                ):
                    hit = True
                    break
            blocked.append(hit)
    return blocked


def world_to_cell(ox, oz, cell, w, d, x, z):
    ix = math.floor((x - ox) / cell)
    iz = math.floor((z - oz) / cell)
    if ix < 0 or iz < 0 or ix >= w or iz >= d:
        return None
    return (ix, iz)


def find_path(ox, oz, cell, w, d, blocked, start, goal):
    s = world_to_cell(ox, oz, cell, w, d, start[0], start[2])
    g = world_to_cell(ox, oz, cell, w, d, goal[0], goal[2])
    if s is None or g is None:
        return None

    def idx(x, z):
        return z * w + x

    def is_blocked(x, z):
        if x >= w or z >= d:
            return True
        return blocked[z * w + x]

    if is_blocked(*s) or is_blocked(*g):
        return None
    sx, sz = s
    gx, gz = g

    def heur(x, z):
        return abs(x - gx) + abs(z - gz)

    n = w * d
    inf = float("inf")
    g_score = [10**18] * n
    came = [-1] * n
    start_i = idx(sx, sz)
    goal_i = idx(gx, gz)
    g_score[start_i] = 0
    heap = [(heur(sx, sz), heur(sx, sz), start_i)]
    found = False
    while heap:
        _f, _h, cur = heapq.heappop(heap)
        if cur == goal_i:
            found = True
            break
        cx, cz = cur % w, cur // w
        cur_g = g_score[cur]
        for dx, dz in DIRS:
            nx, nz = cx + dx, cz + dz
            if nx < 0 or nz < 0 or nx >= w or nz >= d:
                continue
            if is_blocked(nx, nz):
                continue
            ni = idx(nx, nz)
            tentative = cur_g + 1
            if tentative < g_score[ni]:
                g_score[ni] = tentative
                came[ni] = cur
                h = heur(nx, nz)
                heapq.heappush(heap, (tentative + h, h, ni))
    if not found:
        return None
    cells = []
    cur = goal_i
    while True:
        cells.append(cur)
        if cur == start_i:
            break
        cur = came[cur]
        if cur < 0:
            return None
    cells.reverse()

    def centre(i):
        return (ox + (i % w + 0.5) * cell, 0.0, oz + (i // w + 0.5) * cell)

    points = [centre(i) for i in cells[1:]]
    if points:
        lx, _ly, lz = points[-1]
        points[-1] = (goal[0], 0.0, goal[2])
    else:
        points.append((goal[0], 0.0, goal[2]))
    return smooth_path(ox, oz, cell, w, d, blocked, start, points)


def has_los(ox, oz, cell, w, d, blocked, a, b):
    dx = b[0] - a[0]
    dz = b[2] - a[2]
    dist = math.hypot(dx, dz)
    if dist == 0.0:
        c = world_to_cell(ox, oz, cell, w, d, a[0], a[2])
        return c is not None and not blocked[c[1] * w + c[0]]
    step = cell * 0.25
    steps = math.ceil(dist / step)
    for i in range(steps + 1):
        dd = min(i * step, dist)
        frac = dd / dist
        x = a[0] + dx * frac
        z = a[2] + dz * frac
        c = world_to_cell(ox, oz, cell, w, d, x, z)
        if c is None or blocked[c[1] * w + c[0]]:
            return False
    return True


def smooth_path(ox, oz, cell, w, d, blocked, start, points):
    if len(points) <= 1:
        return points
    out = []
    anchor = (start[0], 0.0, start[2])
    i = 0
    while i < len(points):
        farthest = i
        for j in range(len(points) - 1, i - 1, -1):
            if has_los(ox, oz, cell, w, d, blocked, anchor, points[j]):
                farthest = j
                break
        out.append(points[farthest])
        anchor = points[farthest]
        i = farthest + 1
    return out


def ray_aabb(o, d, mn, mx):
    """Slab test; returns t or None (origin inside -> 0)."""
    tmin = 0.0
    tmax = math.inf
    inside = all(mn[i] <= o[i] <= mx[i] for i in range(3))
    for ax in range(3):
        if abs(d[ax]) < 1e-12:
            if o[ax] < mn[ax] or o[ax] > mx[ax]:
                return None
            continue
        t1 = (mn[ax] - o[ax]) / d[ax]
        t2 = (mx[ax] - o[ax]) / d[ax]
        if t1 > t2:
            t1, t2 = t2, t1
        tmin = max(tmin, t1)
        tmax = min(tmax, t2)
        if tmin > tmax:
            return None
    if inside:
        return 0.0
    if tmax < 0:
        return None
    return tmin


def perceive(observer, facing, entities, boxes, cfg):
    """entities: [(id, pos3, alive)]; cfg=(range, fov_cos, close_range)."""
    prange, fov_cos, close_range = cfg
    eye = (observer[1][0], observer[1][1] + 0.9, observer[1][2])
    fl = math.hypot(facing[0], facing[2])
    if fl > 0:
        f = (facing[0] / fl, 0.0, facing[2] / fl)
    else:
        f = (0.0, 0.0, -1.0)
    best = None
    for eid, pos, alive in entities:
        if eid == observer[0] or not alive:
            continue
        teye = (pos[0], pos[1] + 0.9, pos[2])
        to = (teye[0] - eye[0], teye[1] - eye[1], teye[2] - eye[2])
        dist = math.sqrt(sum(c * c for c in to))
        if dist > prange or dist == 0.0:
            continue
        if dist > close_range:
            dot = sum((to[i] / dist) * f[i] for i in range(3))
            if dot < fov_cos:
                continue
        if dist > 1e-4:
            d = tuple(c / dist for c in to)
            blocked = False
            for mn, mx in boxes:
                t = ray_aabb(eye, d, mn, mx)
                if t is not None and t <= dist and t < dist - 1e-3:
                    blocked = True
                    break
            if blocked:
                continue
        if best is None or dist < best[2]:
            best = (eid, teye, dist)
    return best


SCENES = [
    # name, ox, oz, cell, w, d, radius, ground_y, agent_h, boxes
    (
        "g1",
        0.0, 0.0, 1.0, 24, 24, 0.4, 0.0, 1.8,
        [
            ((5.0, 0.0, 0.0), (6.0, 2.0, 18.0)),
            ((12.0, 0.0, 6.0), (13.0, 2.0, 24.0)),
            ((18.0, 0.0, 0.0), (20.0, 1.0, 8.0)),
            ((2.0, 0.0, 20.0), (8.0, 1.5, 21.0)),
            ((15.0, 0.0, 15.0), (17.0, 3.0, 17.0)),
        ],
    ),
    (
        "g2",
        -10.0, -6.0, 2.0, 16, 16, 0.5, 0.0, 1.8,
        [
            ((-2.0, 0.0, -6.0), (0.0, 2.0, 10.0)),
            ((6.0, 5.0, -6.0), (10.0, 9.0, 26.0)),  # above span: no block
            ((-8.0, -2.0, 8.0), (-4.0, -0.5, 14.0)),  # below span: no block
            ((2.0, 0.0, 12.0), (8.0, 1.0, 14.0)),
        ],
    ),
]

PERC_CFG = (20.0, 0.5, 1.0)


def main():
    rng = random.Random(31337)
    lines = []
    for name, ox, oz, cell, w, d, radius, gy, ah, boxes in SCENES:
        blocked = build_blocked(ox, oz, cell, w, d, boxes, radius, gy, ah)
        lines.append(f"scene {name} {ox} {oz} {cell} {w} {d} {radius} {gy} {ah}")
        for mn, mx in boxes:
            lines.append("box " + " ".join(f"{v:.9g}" for v in (*mn, *mx)))
        lines.append("blocked " + "".join("1" if b else "0" for b in blocked))
        free = [
            (ix, iz)
            for iz in range(d)
            for ix in range(w)
            if not blocked[iz * w + ix]
        ]
        for _ in range(25):
            sx, sz = rng.choice(free)
            gx, gz = rng.choice(free)
            start = (ox + (sx + rng.random()) * cell, 0.0, oz + (sz + rng.random()) * cell)
            goal = (ox + (gx + rng.random()) * cell, 0.0, oz + (gz + rng.random()) * cell)
            path = find_path(ox, oz, cell, w, d, blocked, start, goal)
            if path is None:
                exp = "none"
            else:
                exp = "path " + ";".join(
                    f"{p[0]:.9g},{p[1]:.9g},{p[2]:.9g}" for p in path
                )
            lines.append(
                "query "
                + " ".join(f"{v:.9g}" for v in (*start, *goal))
                + " -> "
                + exp
            )
        # Fixed edge queries: out-of-bounds goal, blocked start.
        for start, goal in [
            ((ox + 0.5 * cell, 0.0, oz + 0.5 * cell), (ox + (w + 3) * cell, 0.0, oz + 0.5 * cell)),
        ]:
            path = find_path(ox, oz, cell, w, d, blocked, start, goal)
            exp = "none" if path is None else "path " + ";".join(
                f"{p[0]:.9g},{p[1]:.9g},{p[2]:.9g}" for p in path
            )
            lines.append(
                "query "
                + " ".join(f"{v:.9g}" for v in (*start, *goal))
                + " -> "
                + exp
            )

    # Perception cases.
    perc_boxes = [((2.0, 0.0, -2.0), (3.0, 3.0, 2.0)), ((-6.0, 0.0, 3.0), (-4.0, 2.0, 5.0))]
    for case in range(30):
        observer = (1, (0.0, 0.0, 0.0), True)
        facing = (rng.uniform(-1, 1), 0.0, rng.uniform(-1, 1))
        ents = []
        for eid in range(2, 8):
            pos = (
                rng.uniform(-15.0, 15.0),
                rng.uniform(0.0, 2.0),
                rng.uniform(-15.0, 15.0),
            )
            ents.append((eid, pos, rng.random() > 0.2))
        best = perceive(observer, facing, [observer] + ents, perc_boxes, PERC_CFG)
        if best is None:
            exp = "none"
        else:
            exp = (
                f"{best[0]} "
                + " ".join(f"{c:.9g}" for c in (*best[1], best[2]))
            )
        lines.append("percbox " + " ".join(f"{v:.9g}" for v in (perc_boxes[0][0] + perc_boxes[0][1])))
        lines.append("percbox " + " ".join(f"{v:.9g}" for v in (perc_boxes[1][0] + perc_boxes[1][1])))
        lines.append(
            "perceive "
            + " ".join(f"{v:.9g}" for v in (*facing, *PERC_CFG))
            + " obs "
            + " ".join(f"{v:.9g}" for v in observer[1])
        )
        for eid, pos, alive in ents:
            lines.append(
                f"ent {eid} {pos[0]:.9g} {pos[1]:.9g} {pos[2]:.9g} {1 if alive else 0}"
            )
        lines.append("percexp " + exp)

    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/ai_oracle.txt", "w") as f:
        f.write(out)
    print("wrote analysis/fixtures/ai_oracle.txt")


if __name__ == "__main__":
    main()
