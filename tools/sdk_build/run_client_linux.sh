#!/bin/sh
# Launch the native Linux SDK Crysis client through gamescope at 1080p.
#
# All runs (SDK and retail) go through gamescope. This script pins the SDK
# client to a 1920x1080 gamescope output *and* a 1920x1080 nested surface, so
# the Scaleform menu lays out at its authored 1366x768 stage scaled into a
# 1080p viewport (matching retail's 1080p presentation).
#
# Usage: run_client_linux.sh [rundir] [extra CrysisClient args...]
#   rundir  directory with the Cry*.so symlinks + Game/ data (default:
#           $SDK_CLIENT_RUN_DIR or /mnt/hdd/Games/ce2sdk-work/sdkclirun2)
#
# Environment overrides:
#   SDK_BUILD          build tree (default /mnt/hdd/Games/ce2sdk-work/sdkbuild2)
#   CRYSIS_WIDTH/HEIGHT  gamescope output + nested size (default 1920x1080)
#   CRYSIS_ASPECT      video mode list filter: 0=any (default), 1=5:4,
#                      2=4:3, 3=16:10, 4=16:9, 5=21:9
#   CRYSIS_BORDERLESS  1 = borderless windowed (default), 0 = decorated
#   CRYSIS_FULLSCREEN  1 = fullscreen (default), 0 = windowed
#   GFX_DEBUG=1        extra shim/bridge diagnostics (default off)
#   DXVK_BUILD_DIR / VKD3D_BUILD_DIR  as documented in DXVK_D3D9.md
set -eu

SCRIPT_DIR=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
SDK_BUILD=${SDK_BUILD:-/mnt/hdd/Games/ce2sdk-work/sdkbuild2}
DXVK_BUILD_DIR=${DXVK_BUILD_DIR:-/mnt/hdd/Games/ce2sdk-work/dxvk-build-sdl3}
VKD3D_BUILD_DIR=${VKD3D_BUILD_DIR:-/mnt/hdd/Games/ce2sdk-work/vkd3d}
RUN_DIR=${SDK_CLIENT_RUN_DIR:-/mnt/hdd/Games/ce2sdk-work/sdkclirun2}
# Optional rundir as first argument (only when it is an existing directory).
if [ $# -gt 0 ] && [ -d "$1" ]; then
    RUN_DIR=$1
    shift
fi
WIDTH=${CRYSIS_WIDTH:-1920}
HEIGHT=${CRYSIS_HEIGHT:-1080}
# Aspect ratio filter for the video mode dropdown (0 = show every mode).
ASPECT=${CRYSIS_ASPECT:-0}
# Windowed flavour: 1 = borderless desktop-sized, 0 = decorated window.
BORDERLESS=${CRYSIS_BORDERLESS:-1}
# Fullscreen by default (like retail's max settings); override with
# CRYSIS_FULLSCREEN=0 for debugging.
FULLSCREEN=${CRYSIS_FULLSCREEN:-1}
export CRYSIS_WIDTH="$WIDTH"
export CRYSIS_HEIGHT="$HEIGHT"
export CRYSIS_BORDERLESS="$BORDERLESS"

if [ ! -x "$SDK_BUILD/CrysisClient" ]; then
    echo "error: $SDK_BUILD/CrysisClient not found (set SDK_BUILD)" >&2
    exit 1
fi
if ! command -v gamescope >/dev/null 2>&1; then
    echo "error: gamescope not found in PATH (all runs go through gamescope)" >&2
    exit 1
fi

# Containers where /tmp/.X11-unix is owned by a foreign uid: give gamescope a
# private socket dir (same approach as launch-crysis.sh for the retail client).
if [ -z "${CRYSIS_IN_GAMESCOPE_NS:-}" ] && [ -d /tmp/.X11-unix ]; then
    _x11_owner=$(stat -c %u /tmp/.X11-unix 2>/dev/null || printf "")
    if [ -n "$_x11_owner" ] && [ "$_x11_owner" != "$(id -u)" ] && [ "$_x11_owner" != "0" ]; then
        export CRYSIS_IN_GAMESCOPE_NS=1
        exec unshare -rm sh -c 'mount -t tmpfs -o mode=1777 tmpfs /tmp/.X11-unix || exit 1; exec "$@"' sh "$0" "$@"
    fi
fi

cd "$RUN_DIR"
export MODULE_PATH="$RUN_DIR/"
export LD_LIBRARY_PATH="$SDK_BUILD/clientinput:$SDK_BUILD:$DXVK_BUILD_DIR/src/d3d9:$VKD3D_BUILD_DIR/.libs${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export DXVK_WSI_DRIVER=SDL3
export DXVK_LOG_LEVEL=${DXVK_LOG_LEVEL:-none}
export ASAN_OPTIONS=${ASAN_OPTIONS:-detect_leaks=0:alloc_dealloc_mismatch=0:halt_on_error=0}
export GFX_DEBUG=${GFX_DEBUG:-}
export TMPDIR=${TMPDIR:-/mnt/hdd/Games/ce2sdk-work/tmpbuild}

# Never scale: the output is the game's resolution (scale factor 1), and
# -S fit + -m 1 pin the scaler to 1:1 so a smaller game window is letterboxed
# instead of being upscaled/stretched by the compositor.
exec gamescope -W "$WIDTH" -H "$HEIGHT" -w "$WIDTH" -h "$HEIGHT" -S fit -m 1 -- \
    "$SDK_BUILD/CrysisClient" +r_Fullscreen "$FULLSCREEN" +r_Width "$WIDTH" +r_Height "$HEIGHT" +r_AspectRatio "$ASPECT" +r_Borderless "$BORDERLESS" "$@"
