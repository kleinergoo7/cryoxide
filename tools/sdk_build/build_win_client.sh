#!/usr/bin/env bash
# Cross-build the full SDK Crysis client for 64-bit Windows with mingw-w64.
#
# Prerequisites:
#   SDK_CODE - patched SDK Main/Code (same tree as the Linux build)
#   x86_64-w64-mingw32-g++ / gcc, cargo target x86_64-pc-windows-gnu
#   Ruffle bridge: cargo build --release --target x86_64-pc-windows-gnu
#     in tools/sdk_build/ruffle_bridge (provides libruffle_bridge.a)
#
# Output: $SDK_BUILD_WIN (PE DLLs + Crysis.exe). Assemble a runnable
# layout: Bin64/ with the binaries + Game/ data + engine.cfg containing
#   [General]
#   sys_dll_game=CryGame.dll
# and launch: wine Bin64/Crysis.exe -DX9 +r_Width 1920 +r_Height 1080
#
# Notes (hard-won): compile every module with the SAME defines
# (-DEXCLUDE_GPU_PARTICLE_PHYSICS in particular - ProjectDefines.h sets it
# only when WIN64 is already defined, which shifts ISystem's vtable by one
# slot if timing differs per TU). Link DLLs with --export-all-symbols and
# put the malloc-backed crymem_win.o first (pool allocator is unsafe
# before CrySystem static init); keep DllMain out of generated implibs.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
SDK_CODE=${SDK_CODE:?set SDK_CODE to the patched SDK Main/Code directory}
SDK_BUILD_WIN=${SDK_BUILD_WIN:-/mnt/hdd/Games/ce2sdk-work/winbuild}
export SDK_CODE SDK_BUILD_WIN JOBS=${JOBS:-8}
export RUFFLE_BRIDGE_A_WIN=${RUFFLE_BRIDGE_A_WIN:-$HERE/ruffle_bridge/target/x86_64-pc-windows-gnu/release/libruffle_bridge.a}

echo "== module TUs (native Win32 paths, mingw)"
python3 "$HERE/scripts/build_tus_win.py" phys anim ai entity script net sys sound action 3d font input movie game common9 xrender9
echo "== in-tree C libraries"
python3 "$HERE/scripts/build_clibs_win.py" expat md5 bigdigits luaext lua speex freetype gamespy
python3 "$HERE/scripts/build_gsrest_win.py"
echo "== link DLLs + Crysis.exe"
python3 "$HERE/scripts/relink_win.py"
echo "== done: $SDK_BUILD_WIN"
