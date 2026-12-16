#!/usr/bin/env python3
"""Decode the retail menu background video (bg.sfd, MPEG-1) into raw frames
for the Linux SDK client's frame-sequence IVideoPlayer shim.

Output (next to the video by default, read by
tools/sdk_build/shims/videoplayer_frames.cpp):

    <video>.frames/meta.txt    "fps_num fps_den width height frame_count"
    <video>.frames/frame%05d.bgra   raw BGRA frames at the native size/rate

Source: <game>/Game/Localized/Video/bg.sfd (authorized extracted asset,
720x488 29.97 fps ~115 s loop). ffmpeg is taken from PATH or the
imageio-ffmpeg wheel (same lookup as tools/extract_menu_bg.py).

Usage: python3 tools/extract_menu_bg_frames.py [--game-dir PATH] [--out DIR]
"""
import argparse
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEFAULT_GAME = os.path.join(os.path.dirname(ROOT), "extracted", "game", "Game")
FRAME_RATES = {
    1: (24000, 1001), 2: (24, 1), 3: (25, 1), 4: (30000, 1001),
    5: (30, 1), 6: (50, 1), 7: (60000, 1001), 8: (60, 1),
}


def find_ffmpeg():
    exe = shutil.which("ffmpeg")
    if exe:
        return exe
    try:
        import imageio_ffmpeg
        return imageio_ffmpeg.get_ffmpeg_exe()
    except Exception:
        return None


def mpeg1_info(path):
    # .sfd is an MPEG-1 program stream (pack header first); the sequence
    # header can sit many KB in, so scan a generous window.
    data = open(path, "rb").read(1 << 20)
    at = data.find(b"\x00\x00\x01\xb3")
    if at < 0 or at + 8 > len(data):
        return None
    w = (data[at + 4] << 4) | (data[at + 5] >> 4)
    h = ((data[at + 5] & 0xF) << 8) | data[at + 6]
    code = data[at + 7] & 0xF
    num, den = FRAME_RATES.get(code, (30000, 1001))
    return w, h, num, den


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--game-dir", default=DEFAULT_GAME)
    ap.add_argument("--out", default=None, help="frames dir (default <video>.frames)")
    ap.add_argument("--video", default="Localized/Video/bg.sfd")
    args = ap.parse_args()

    video = os.path.join(args.game_dir, args.video)
    if not os.path.isfile(video):
        sys.exit("video not found: %s" % video)
    info = mpeg1_info(video)
    if not info:
        sys.exit("not an MPEG-1 elementary stream: %s" % video)
    w, h, num, den = info
    out = args.out or video + ".frames"
    os.makedirs(out, exist_ok=True)
    ffmpeg = find_ffmpeg()
    if not ffmpeg:
        sys.exit("ffmpeg not found (install it or the imageio-ffmpeg wheel)")

    # JPEG frames: ~20x less disk bandwidth than raw BGRA at playback time
    # (the player decodes with libjpeg). Quality 3 is visually transparent
    # for this MPEG-1 source.
    cmd = [
        ffmpeg, "-y", "-hide_banner", "-loglevel", "error",
        "-i", video, "-an", "-c:v", "mjpeg", "-q:v", "3",
        "-f", "image2", os.path.join(out, "frame%05d.jpg"),
    ]
    print("decoding %s -> %s (%dx%d @ %d/%d, jpeg)" % (video, out, w, h, num, den))
    subprocess.check_call(cmd)
    count = len([n for n in os.listdir(out) if n.startswith("frame") and n.endswith(".jpg")])
    with open(os.path.join(out, "meta.txt"), "w") as f:
        f.write("%d %d %d %d %d jpg\n" % (num, den, w, h, count))
    print("wrote %d frames (%.1f MB)" % (count, count * w * h * 4 / 1e6))


if __name__ == "__main__":
    main()
