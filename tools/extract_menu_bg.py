#!/usr/bin/env python3
"""Extracts the retail menu background video (bg.sfd: the world-map
zoom into the island that plays behind the Crysis start menu) into
assets/menu_bg.crmb, a small container the app can stream frames
from at runtime.

Source: <game>/Game/Localized/Video/bg.sfd (authorized extracted
asset; MPEG-1, 720x488, 29.97 fps, ~115 s, loops: last frame ~=
first frame). Frames are kept at the native rate (the retail
stage clock is 30 fps; 10/20 fps resampling visibly stepped),
centre-cropped to fill 512x288, and stored as JPEG (q:v 5).
Container layout (little-endian):

    char[4]  magic "CRMB"
    u32      version (1)
    u32      fps_num, u32 fps_den
    u32      width, u32 height
    u32      frame_count
    u32      reserved
    index[frame_count]: u64 offset (from file start), u32 length
    frame payloads (JPEG bytes)

Regenerate: python3 tools/extract_menu_bg.py [--game-dir PATH]
ffmpeg is taken from PATH or from the imageio-ffmpeg wheel.
"""
import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_GAME = os.path.join(os.path.dirname(ROOT), "extracted", "game", "Game")
OUT = os.path.join(ROOT, "assets", "menu_bg.crmb")
W, H = 512, 288
# MPEG-1 frame_rate_code -> (num, den).
FRAME_RATES = {
    1: (24000, 1001), 2: (24, 1), 3: (25, 1), 4: (30000, 1001),
    5: (30, 1), 6: (50, 1), 7: (60000, 1001), 8: (60, 1),
}


def source_fps(path):
    """Native frame rate from the MPEG-1 sequence header."""
    data = open(path, "rb").read(4096)
    at = data.find(b"\x00\x00\x01\xb3")
    if at < 0:
        return (30000, 1001)
    # After the start code: width[12] height[12] aspect[4] fps[4].
    code = data[at + 7] & 0xF
    return FRAME_RATES.get(code, (30000, 1001))


def find_ffmpeg():
    exe = shutil.which("ffmpeg")
    if exe:
        return exe
    try:
        import imageio_ffmpeg

        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:
        raise SystemExit("no ffmpeg on PATH and imageio-ffmpeg missing")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--game-dir", default=DEFAULT_GAME)
    ap.add_argument("--out", default=OUT)
    args = ap.parse_args()
    src = os.path.join(args.game_dir, "Localized", "Video", "bg.sfd")
    if not os.path.exists(src):
        raise SystemExit(f"missing {src}")
    ffmpeg = find_ffmpeg()
    fps_num, fps_den = source_fps(src)
    with tempfile.TemporaryDirectory() as td:
        pat = os.path.join(td, "f%05d.jpg")
        vf = f"scale={W}:{H}:force_original_aspect_ratio=increase,crop={W}:{H}"
        subprocess.run(
            [ffmpeg, "-hide_banner", "-loglevel", "error", "-i", src,
             "-vf", vf, "-q:v", "5", pat],
            check=True,
        )
        frames = [
            os.path.join(td, n)
            for n in sorted(os.listdir(td))
            if n.endswith(".jpg")
        ]
        if not frames:
            raise SystemExit("ffmpeg produced no frames")
        header_size = 32 + 12 * len(frames)
        offsets = []
        blobs = []
        pos = header_size
        for f in frames:
            data = open(f, "rb").read()
            offsets.append((pos, len(data)))
            blobs.append(data)
            pos += len(data)
    with open(args.out, "wb") as out:
        out.write(struct.pack("<4s7I", b"CRMB", 1, fps_num, fps_den, W, H, len(blobs), 0))
        for off, ln in offsets:
            out.write(struct.pack("<QI", off, ln))
        for b in blobs:
            out.write(b)
    print(f"wrote {args.out}: {len(blobs)} frames @ {fps_num}/{fps_den} fps, "
          f"{os.path.getsize(args.out)} bytes")


if __name__ == "__main__":
    main()
