#!/usr/bin/env python3
"""Independent presentation-mesh oracle for cryoxide_app::world_mesh.

Reimplements from the spec (float64, no shared code with world_mesh.rs):

- ``MeshData::push_box``: a cuboid split into 24 corner vertices (6 faces x
  4), each face carrying its outward normal, 0..1 face UVs and the flat
  vertex color/alpha, wound CCW seen from outside (two triangles per face).
- ``mip_chain``: box-filtered RGBA8 mip chain, both axes halved with a
  minimum size of 1.
- ``compute_tangents``: per-vertex tangent from triangle accumulation of
  the position/UV derivatives, normalized; handedness is always +1 and
  vertices without usable UV area fall back to +X.
- ``sky_dome_mesh``: the 32-segment x 12-ring gradient dome. Position
  ``r*(sin(phi)cos(theta), cos(phi), sin(phi)sin(theta))``, matching
  normal, uv ``(seg/32, ring/12)`` and the zenith/horizon color lerp with
  ``t = max(cos(phi), 0)**0.65`` (lower hemisphere clamps to horizon).

MIP ROUNDING RULE (inferred from the documented behaviour "averaging the
available 2x2 texels (truncating integer mean)"): the destination size is
``(max(w//2, 1), max(h//2, 1))``. Each destination texel averages exactly
the source texels ``(2x+dx, 2y+dy)`` for ``dx, dy in {0,1}`` that satisfy
``sx < w`` and ``sy < h``; every RGBA channel is summed as an unsigned
integer and divided by the number of contributing texels using C-style
truncation (floor, all values non-negative). Consequences: the trailing
row/column of an odd dimension is *dropped*, never averaged in, and when a
dimension is 1 the 2x2 footprint degenerates to 1 or 2 texels.

FIXTURE FORMAT (``analysis/fixtures/presentation_oracle.txt``), one record
per line, whitespace separated, ``#`` starts a comment line. Floats are
printed ``%.9g`` and computed in float64; the Rust side is f32 and compares
with ``tol = 2e-6 * max(1, |expected|)``, except sky positions which use
``tol = 2e-6 * max(1, radius)`` (a near-zero component still carries
O(radius) f32 error). Hex payloads are lowercase, two characters per byte,
row-major RGBA.

    box  cx cy cz hx hy hz r g b a        start a push_box case
    bv   i px py pz nx ny nz u v r g b a  expected vertex i
    bi   i0 .. i35                       expected 36 indices
    mip  w h <hex rgba level0>            start a mip_chain case
    ml   level w h <hex rgba>             expected level bytes
    tan  id                              start a compute_tangents case
    tp   i x y z                         position i (pushed in order)
    tu   i u v                           uv i (may stop early; missing -> 0,0)
    ti   i0 i1 i2                        append one triangle
    tx   i x y z w                       expected tangent at vertex i
    sky  radius nverts nindices           start a sky_dome_mesh case
    sv   ring seg px py pz nx ny nz u v r g b a   expected vertex
    si   tri i0 i1 i2                    expected index triple

Regenerate with: python3 tools/presentation_oracle.py
"""
import math
import os

SEGMENTS = 32
RINGS = 12
ZENITH = (0.22, 0.46, 0.82)
HORIZON = (0.72, 0.82, 0.92)
FACE_UVS = ((0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0))
# (outward normal, four corner sign triples in CCW order seen from outside)
FACES = (
    ((0.0, 1.0, 0.0), ((-1.0, 1.0, -1.0), (-1.0, 1.0, 1.0), (1.0, 1.0, 1.0), (1.0, 1.0, -1.0))),
    ((0.0, -1.0, 0.0), ((-1.0, -1.0, -1.0), (1.0, -1.0, -1.0), (1.0, -1.0, 1.0), (-1.0, -1.0, 1.0))),
    ((1.0, 0.0, 0.0), ((1.0, -1.0, 1.0), (1.0, -1.0, -1.0), (1.0, 1.0, -1.0), (1.0, 1.0, 1.0))),
    ((-1.0, 0.0, 0.0), ((-1.0, -1.0, -1.0), (-1.0, -1.0, 1.0), (-1.0, 1.0, 1.0), (-1.0, 1.0, -1.0))),
    ((0.0, 0.0, 1.0), ((-1.0, -1.0, 1.0), (1.0, -1.0, 1.0), (1.0, 1.0, 1.0), (-1.0, 1.0, 1.0))),
    ((0.0, 0.0, -1.0), ((1.0, -1.0, -1.0), (-1.0, -1.0, -1.0), (-1.0, 1.0, -1.0), (1.0, 1.0, -1.0))),
)


def fmt(v):
    return f"{v:.9g}"


def fvals(vs):
    return " ".join(fmt(v) for v in vs)


def hex_bytes(data):
    return "".join(f"{b:02x}" for b in data)


# ---------------- push_box ----------------

def push_box(center, half, color, alpha):
    verts = []
    indices = []
    for normal, corners in FACES:
        base = len(verts)
        for signs, uv in zip(corners, FACE_UVS):
            pos = tuple(center[k] + half[k] * signs[k] for k in range(3))
            verts.append((pos, normal, uv, (color[0], color[1], color[2], alpha)))
        indices += [base, base + 1, base + 2, base, base + 2, base + 3]
    return verts, indices


def box_scenario(center, half, color, alpha):
    verts, indices = push_box(center, half, color, alpha)
    lines = ["box " + fvals((*center, *half, *color, alpha))]
    for i, (pos, nrm, uv, col) in enumerate(verts):
        lines.append(f"bv {i} " + fvals((*pos, *nrm, *uv, *col)))
    lines.append("bi " + " ".join(str(i) for i in indices))
    return lines


# ---------------- mip_chain ----------------

def mip_chain(rgba, width, height):
    assert len(rgba) == width * height * 4
    levels = [list(rgba)]
    w, h = max(width, 1), max(height, 1)
    while w > 1 or h > 1:
        src = levels[-1]
        nw, nh = max(w // 2, 1), max(h // 2, 1)
        dst = [0] * (nw * nh * 4)
        for y in range(nh):
            for x in range(nw):
                acc = [0, 0, 0, 0]
                count = 0
                for dy in range(2):
                    for dx in range(2):
                        sx, sy = 2 * x + dx, 2 * y + dy
                        if sx < w and sy < h:
                            o = (sy * w + sx) * 4
                            for c in range(4):
                                acc[c] += src[o + c]
                            count += 1
                o = (y * nw + x) * 4
                for c in range(4):
                    dst[o + c] = acc[c] // max(count, 1)
        levels.append(dst)
        w, h = nw, nh
    return levels


def image(width, height, fn):
    out = []
    for y in range(height):
        for x in range(width):
            out.extend(fn(x, y))
    return out


def mip_scenario(width, height, rgba):
    levels = mip_chain(rgba, width, height)
    lines = [f"mip {width} {height} {hex_bytes(rgba)}"]
    w, h = max(width, 1), max(height, 1)
    for level, data in enumerate(levels):
        lines.append(f"ml {level} {w} {h} {hex_bytes(data)}")
        w, h = max(w // 2, 1), max(h // 2, 1)
    return lines


# ---------------- compute_tangents ----------------

def compute_tangents(positions, uvs, indices):
    n = len(positions)
    acc = [[0.0, 0.0, 0.0] for _ in range(n)]
    for k in range(0, len(indices) - len(indices) % 3, 3):
        i0, i1, i2 = indices[k], indices[k + 1], indices[k + 2]
        if i0 >= n or i1 >= n or i2 >= n:
            continue
        p0, p1, p2 = positions[i0], positions[i1], positions[i2]
        t0 = uvs[i0] if i0 < len(uvs) else (0.0, 0.0)
        t1 = uvs[i1] if i1 < len(uvs) else (0.0, 0.0)
        t2 = uvs[i2] if i2 < len(uvs) else (0.0, 0.0)
        e1 = [p1[c] - p0[c] for c in range(3)]
        e2 = [p2[c] - p0[c] for c in range(3)]
        d1 = (t1[0] - t0[0], t1[1] - t0[1])
        d2 = (t2[0] - t0[0], t2[1] - t0[1])
        det = d1[0] * d2[1] - d2[0] * d1[1]
        if abs(det) < 1e-12:
            continue
        tangent = [(e1[c] * d2[1] - e2[c] * d1[1]) / det for c in range(3)]
        for i in (i0, i1, i2):
            for c in range(3):
                acc[i][c] += tangent[c]
    out = []
    for a in acc:
        length_sq = sum(c * c for c in a)
        if length_sq > 1e-12:
            inv = 1.0 / math.sqrt(length_sq)
            out.append((a[0] * inv, a[1] * inv, a[2] * inv, 1.0))
        else:
            out.append((1.0, 0.0, 0.0, 1.0))
    return out


def tangent_scenario(tid, positions, uvs, indices):
    lines = [f"tan {tid}"]
    for i, p in enumerate(positions):
        lines.append(f"tp {i} {fvals(p)}")
    for i, uv in enumerate(uvs):
        lines.append(f"tu {i} {fvals(uv)}")
    for k in range(0, len(indices) - len(indices) % 3, 3):
        lines.append(f"ti {indices[k]} {indices[k + 1]} {indices[k + 2]}")
    tangents = compute_tangents(positions, uvs, indices)
    for i, t in enumerate(tangents):
        lines.append(f"tx {i} {fvals(t)}")
    return lines


# ---------------- sky_dome_mesh ----------------

def sky_dome(radius):
    verts = []
    for ring in range(RINGS + 1):
        v = ring / RINGS
        phi = v * math.pi
        sinp, cosp = math.sin(phi), math.cos(phi)
        t = max(cosp, 0.0) ** 0.65
        color = tuple(
            HORIZON[c] + (ZENITH[c] - HORIZON[c]) * t for c in range(3)
        ) + (1.0,)
        for seg in range(SEGMENTS):
            theta = seg / SEGMENTS * math.tau
            sint, cost = math.sin(theta), math.cos(theta)
            pos = (radius * sinp * cost, radius * cosp, radius * sinp * sint)
            nrm = (sinp * cost, cosp, sinp * sint)
            uv = (seg / SEGMENTS, v)
            verts.append((pos, nrm, uv, color))
    indices = []
    for ring in range(RINGS):
        for seg in range(SEGMENTS):
            a = ring * SEGMENTS + seg
            b = ring * SEGMENTS + (seg + 1) % SEGMENTS
            c = (ring + 1) * SEGMENTS + seg
            d = (ring + 1) * SEGMENTS + (seg + 1) % SEGMENTS
            indices += [a, c, b, b, c, d]
    return verts, indices


def sky_scenario(radius, rings, segs):
    verts, indices = sky_dome(radius)
    lines = [f"sky {fmt(radius)} {len(verts)} {len(indices)}"]
    for ring in rings:
        for seg in segs:
            pos, nrm, uv, col = verts[ring * SEGMENTS + seg]
            lines.append(
                f"sv {ring} {seg} " + fvals((*pos, *nrm, *uv, *col))
            )
    # First two triangles, the seg-wrap pair on ring 0 and on the last ring.
    for tri in (0, 1, 2 * 31, 2 * 31 + 1, 2 * (11 * SEGMENTS + 31), 2 * (11 * SEGMENTS + 31) + 1):
        lines.append(f"si {tri} {indices[3 * tri]} {indices[3 * tri + 1]} {indices[3 * tri + 2]}")
    return lines


# ---------------- main ----------------

HEADER = """\
# Presentation-mesh oracle fixture (generated by tools/presentation_oracle.py).
# Consumed by cryoxide_app world_mesh tests::presentation_oracle_fixture_matches.
# One record per line, whitespace separated, '#' starts a comment.
# Floats are %.9g computed in float64; Rust computes in f32 and compares
# with tol = 2e-6 * max(1, |expected|), except sky positions which use
# tol = 2e-6 * max(1, radius) (near-zero components carry O(radius) f32
# error). Hex is lowercase, 2 chars per byte, row-major RGBA.
#
# Records: box/bv/bi (push_box), mip/ml (mip_chain), tan/tp/tu/ti/tx
# (compute_tangents), sky/sv/si (sky_dome_mesh) -- see the script docstring.
#
# MIP ROUNDING RULE: destination size (max(w//2,1), max(h//2,1)); each
# destination texel averages the in-bounds source texels (2x+dx, 2y+dy),
# dx,dy in {0,1}, every channel summed as u32 and divided by the texel count
# with C truncation (floor). The trailing row/column of an odd dimension is
# dropped, not averaged; a dimension of 1 reduces the footprint to 1-2 texels.
"""


def main():
    lines = [HEADER.rstrip("\n")]

    # push_box: full extents, fully degenerate, flat, negative half extent.
    lines += box_scenario((1.25, -2.5, 0.75), (0.5, 0.25, 1.5), (0.1, 0.2, 0.3), 0.75)
    lines += box_scenario((0.0, 0.0, 0.0), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), 1.0)
    lines += box_scenario((-3.0, 4.0, 5.0), (2.0, 0.0, 0.5), (0.9, 0.5, 0.25), 0.0)
    lines += box_scenario((0.5, 0.5, 0.5), (-0.5, 0.25, -2.0), (0.25, 0.75, 0.5), 0.5)

    # mip_chain: even square, odd non-square (5x3 -> 2x1 -> 1x1), 6x2, 7x4,
    # a single column, a single row and the 1x1 minimum.
    def quad(x, y):
        v = 40 if x < 2 and y < 2 else 80 if x >= 2 and y < 2 else 120 if y >= 2 else 0
        return (v, v // 2, 255 - v, 255)

    lines += mip_scenario(4, 4, image(4, 4, quad))
    lines += mip_scenario(5, 3, image(5, 3, lambda x, y: [(x * 37 + y * 11 + c * 53) % 256 for c in range(4)]))
    lines += mip_scenario(6, 2, image(6, 2, lambda x, y: [(x * 20 + y * 50 + c * 7) % 256 for c in range(4)]))
    lines += mip_scenario(7, 4, image(7, 4, lambda x, y: [(x * 13 + y * 29 + c * 31) % 256 for c in range(4)]))
    lines += mip_scenario(1, 5, image(1, 5, lambda x, y: [(y * 10 + c * 17) % 256 for c in range(4)]))
    lines += mip_scenario(5, 1, image(5, 1, lambda x, y: [(x * 30 + c) % 256 for c in range(4)]))
    lines += mip_scenario(1, 1, [1, 2, 3, 4])

    # compute_tangents: flat quad; then mixed UV area sharing vertices, a
    # degenerate triangle, an out-of-range index, a trailing partial triangle
    # and a short uv array (missing uvs read as 0,0).
    lines += tangent_scenario(
        0,
        [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (1.0, 0.0, 1.0), (0.0, 0.0, 1.0)],
        [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        [0, 1, 2, 0, 2, 3],
    )
    lines += tangent_scenario(
        1,
        [
            (0.0, 0.0, 0.0),
            (1.0, 0.0, 0.0),
            (0.0, 0.0, 1.0),
            (0.0, 1.0, 0.0),
            (2.0, 0.0, 0.0),
            (2.0, 1.0, 0.0),
            (2.0, 0.0, 1.0),
            (9.0, 9.0, 9.0),
        ],
        [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)],
        [0, 1, 2, 0, 2, 3, 4, 5, 6, 0, 1, 99, 4, 5],
    )

    # sky_dome_mesh: small and large radii; sampled rings/segs.
    lines += sky_scenario(0.01, (0, 6, 12), (0, 16))
    lines += sky_scenario(100.0, (0, 1, 3, 6, 9, 11, 12), (0, 1, 7, 16, 31))
    lines += sky_scenario(1000.0, (0, 3, 6, 12), (0, 16))

    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    out_path = os.path.join(root, "analysis", "fixtures", "presentation_oracle.txt")
    with open(out_path, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {out_path} ({len(lines)} lines)")


if __name__ == "__main__":
    main()
