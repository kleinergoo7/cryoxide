#!/bin/bash
# Build and run the SDL3 + DXVK Native WSI verification gate (Phase 5).
# Uses the SDL3-enabled DXVK build tree (default:
# /mnt/hdd/Games/ce2sdk-work/dxvk-build-sdl3) and the system SDL3.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
SDK_BUILD_DIR=$(cd "$HERE/.." && pwd)
SDK_CODE=${SDK_CODE:-/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code}
DXVK_SDL3_DIR=${DXVK_SDL3_DIR:-/mnt/hdd/Games/ce2sdk-work/dxvk-build-sdl3}
OUT=${OUT:-/tmp/opencode/sdl3_dxvk_gate}
FORCE=$(mktemp -d)
printf '#include "winbase.h"\n#define D3D9_PRELUDE_STANDALONE\n#include "d3d9_prelude.h"\n#include "platform.h"\n' > "$FORCE/prelude.h"

g++ -std=gnu++20 -O1 -g -DLINUX -DLINUX64 -D_RELEASE -D_CPU_X86 -D_CPU_SSE \
  -include "$FORCE/prelude.h" \
  -I "$SDK_BUILD_DIR/shims" -I "$SDK_BUILD_DIR/shims/d3d9shim" \
  -I "$SDK_CODE/SDKs/DXSDK/Include" \
  -I "$SDK_CODE/CryEngine/CryCommon" -I "$DXVK_SDL3_DIR/../dxvk-src/src" \
  $(pkg-config --cflags sdl3) \
  "$HERE/sdl3_dxvk_gate.cpp" -o "$OUT" \
  $(pkg-config --libs sdl3) -ldl \
  -L "$DXVK_SDL3_DIR/src/d3d9" -Wl,-rpath,"$DXVK_SDL3_DIR/src/d3d9"

DXVK_WSI_DRIVER=SDL3 \
LD_LIBRARY_PATH="$DXVK_SDL3_DIR/src/d3d9:$DXVK_SDL3_DIR/src/dxgi:${LD_LIBRARY_PATH:-}" \
  "$OUT"
