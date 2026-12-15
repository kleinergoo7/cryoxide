#!/usr/bin/env python3
"""Independent heightmap oracle for cryoxide_core::heightmap.

Reimplements from spec (float64, no shared code):
- 40-byte header parse (version/size/unit/sector/subdivisions/
  scales/water/max-height/vegetation string),
- S1/A/B named-record section walks (standard + fleet layouts),
- afterB quadtree node stream walk (41-byte headers, sample
  counts, exact size formula, <=4096-byte resync),
- leaf height_at: first containing leaf, decoded heights
  min_height + (raw & ~15)*height_scale (SDK surface-type mask), edge-inclusive bilinear.

Regenerate with: python3 tools/heightmap_oracle.py
"""
import math
import random
import struct
import zipfile

MASK64 = (1 << 64) - 1


def u32le(b, o):
    return struct.unpack_from("<I", b, o)[0]


def f32le(b, o):
    return struct.unpack_from("<f", b, o)[0]


def fnv1a(data, h=0xCBF29CE484222325):
    for byte in data:
        h ^= byte
        h = (h * 0x100000001B3) & MASK64
    return h


def name_hash(names):
    h = 0xCBF29CE484222325
    for n in names:
        h = fnv1a(n.encode(), h)
        h = fnv1a(b"\0", h)
    return h


def parse_header(b):
    total = u32le(b, 4)
    assert total == len(b), (total, len(b))
    s = b[40:]
    end = s.index(b"\0")
    veg = s[:end].decode(errors="replace")
    return dict(
        version=u32le(b, 0),
        total=total,
        hsize=u32le(b, 8),
        unit=u32le(b, 12),
        sector=u32le(b, 16),
        subdiv=u32le(b, 20),
        hscale=f32le(b, 24),
        water=f32le(b, 28),
        maxh=u32le(b, 32),
        reserved=u32le(b, 36),
        veg=veg,
    )


def parse_sections(b):
    word9 = u32le(b, 36)
    if word9 != 0:
        s1_start, s1_count, s1_stride = 44, word9, 260
    else:
        s1_start, s1_count, s1_stride = 40, 1024, 332

    def records(start, count, stride):
        out = []
        for i in range(count):
            base = start + i * stride
            name_field = b[base : base + 256]
            end = name_field.find(b"\0")
            if end < 0:
                end = 256
            name = name_field[:end].decode(errors="replace")
            out.append((name, b[base + 256 : base + stride]))
        return out

    s1 = records(s1_start, s1_count, s1_stride)
    s1_end = s1_start + s1_count * s1_stride
    count_a = u32le(b, s1_end - 4)
    assert u32le(b, s1_end) == 0
    a_start = s1_end + 4
    a_recs = records(a_start, count_a, 260)
    a_end = a_start + count_a * 260
    assert u32le(b, a_end) == 0
    count_b = struct.unpack_from("<I", a_recs[-1][1], 0)[0] if a_recs else 0
    b_start = a_end + 4
    b_recs = records(b_start, count_b, 260)
    after_b = b_start + count_b * 260
    return s1, a_recs, b_recs, after_b


VALID_N = {0, 2, 3, 5, 9, 17, 33}


def parse_node_at(b, pos):
    if pos + 41 > len(b):
        return None
    f = lambda off: f32le(b, pos + off)
    mn = [f(0), f(4), f(8)]
    mx = [f(12), f(16), f(20)]
    if not all(math.isfinite(v) for v in mn + mx):
        return None
    if not all(mn[k] <= mx[k] for k in range(3)):
        return None
    wx = mx[0] - mn[0]
    wy = mx[1] - mn[1]
    if wx <= 0 or wx != wy:
        return None
    min_h = f(25)
    scale = f(29)
    if not math.isfinite(scale) or scale < 0.0:
        return None
    n = u32le(b, pos + 33)
    if n not in VALID_N:
        return None
    u37 = u32le(b, pos + 37)
    if u37 > 4096:
        return None
    size = 41 + 2 * n * n + 24 + u37
    if pos + size > len(b):
        return None
    samples = struct.unpack_from(f"<{n*n}H", b, pos + 41) if n else ()
    node = dict(
        offset=pos, min=mn, max=mx, flag=b[pos + 24], min_h=min_h,
        scale=scale, n=n, u37=u37, samples=samples,
    )
    return node, size


def walk_nodes(b, start):
    nodes = []
    pos = start
    while pos + 41 <= len(b):
        r = parse_node_at(b, pos)
        if r is not None:
            node, size = r
            pos += size
            nodes.append(node)
            continue
        found = None
        limit = min(pos + 4096, len(b) - 41)
        q = pos + 1
        while q <= limit:
            if parse_node_at(b, q) is not None:
                found = q
                break
            q += 1
        if found is None:
            break
        pos = found
    return nodes, pos


def node_hash(nodes):
    h = 0xCBF29CE484222325
    for nd in nodes:
        buf = struct.pack("<Q", nd["offset"])
        buf += struct.pack("<6f", *nd["min"], *nd["max"])
        buf += struct.pack("<I", nd["n"]) + struct.pack("<I", nd["u37"])
        if nd["samples"]:
            buf += struct.pack(f"<{len(nd['samples'])}H", *nd["samples"])
        h = fnv1a(buf, h)
    return h


def height_at(leaves_by_sector, leaves, x, y):
    key = (math.floor(x / 64), math.floor(y / 64))
    for nd in leaves_by_sector.get(key, ()):  # stream order preserved
        if x >= nd["min"][0] and x <= nd["max"][0] and y >= nd["min"][1] and y <= nd["max"][1]:
            n = nd["n"]
            if n < 2:
                return None
            heights = [nd["min_h"] + (r & ~15) * nd["scale"] for r in nd["samples"]]
            u = (x - nd["min"][0]) / (nd["max"][0] - nd["min"][0]) * (n - 1)
            v = (y - nd["min"][1]) / (nd["max"][1] - nd["min"][1]) * (n - 1)
            x0 = min(int(math.floor(u)), n - 2)
            y0 = min(int(math.floor(v)), n - 2)
            fx = min(max(u - x0, 0.0), 1.0)
            fy = min(max(v - y0, 0.0), 1.0)
            at = lambda xi, yi: heights[xi * n + yi]
            top = at(x0, y0) + (at(x0, y0 + 1) - at(x0, y0)) * fy
            bot = at(x0 + 1, y0) + (at(x0 + 1, y0 + 1) - at(x0 + 1, y0)) * fy
            return top + (bot - top) * fx
    # Fallback full scan (sector index is an optimisation only;
    # semantics = first containing leaf in stream order). The
    # sector bucket uses 64 m cells but leaves can be larger:
    # register big leaves in every touched sector at build time.
    return None


def main():
    rng = random.Random(20261214)
    levels = [
        ("island", "../extracted/game/Game/Levels/island/level.pak", 3000),
        ("core", "../extracted/game/Game/Levels/core/level.pak", 1000),
        ("fleet", "../extracted/game/Game/Levels/fleet/level.pak", 800),
    ]
    lines = []
    for name, pak_path, nsamples in levels:
        z = zipfile.ZipFile(pak_path)
        data = z.read("terrain/heightmap.dat")
        hdr = parse_header(data)
        s1, a_recs, b_recs, after_b = parse_sections(data)
        nodes, stream_end = walk_nodes(data, after_b)
        lines.append(f"level {name}")
        lines.append(
            "header "
            + " ".join(
                str(hdr[k])
                for k in ("version", "total", "hsize", "unit", "sector", "subdiv")
            )
            + f" {hdr['hscale']:.9g} {hdr['water']:.9g} {hdr['maxh']} {hdr['reserved']}"
        )
        lines.append(
            f"sections {len(s1)} {len(a_recs)} {len(b_recs)} {after_b} "
            f"{name_hash([n for n, _ in s1]):016x} "
            f"{name_hash([n for n, _ in a_recs]):016x} "
            f"{name_hash([n for n, _ in b_recs]):016x}"
        )
        lines.append(f"nodes {len(nodes)} {stream_end} {node_hash(nodes):016x}")
        leaves = [nd for nd in nodes if nd["n"] > 0]
        by_sector = {}
        for nd in leaves:
            for sx in range(math.floor(nd["min"][0] / 64), math.floor(nd["max"][0] / 64) + 1):
                for sy in range(math.floor(nd["min"][1] / 64), math.floor(nd["max"][1] / 64) + 1):
                    by_sector.setdefault((sx, sy), []).append(nd)
        extent = hdr["hsize"] if hdr["hsize"] > 0 else 8192
        for _ in range(nsamples):
            x = rng.uniform(0.0, extent)
            y = rng.uniform(0.0, extent)
            h = height_at(by_sector, leaves, x, y)
            lines.append(
                f"sample {x:.9g} {y:.9g} "
                + (f"{h:.9g}" if h is not None else "none")
            )
        print(name, "nodes", len(nodes), "end", stream_end)
    out = "\n".join(lines) + "\n"
    with open("analysis/fixtures/heightmap_oracle.txt", "w") as f:
        f.write(out)
    print("wrote analysis/fixtures/heightmap_oracle.txt")


if __name__ == "__main__":
    main()
