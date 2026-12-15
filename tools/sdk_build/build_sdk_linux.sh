#!/usr/bin/env bash
# Build the CryENGINE2 SDK natively on Linux64 (dedicated-server config:
# XRenderNULL renderer) from a patched SDK extraction.
#
# Prerequisites:
#   SDK_CODE  - path to extracted + patched SDK/CryENGINE2/Main/Code
#               (see apply_patches.sh; source archive: crysis1.7z)
#   g++, gcc, python3, SDL2, zlib, ncurses development files
#
# Optional:
#   SDK_BUILD (default /tmp/opencode/sdkbuild) - object/module output dir
#   SDK_PROBE (default /tmp/opencode/sdkprobe) - shim include dir
#
# The build is incremental: scripts skip translation units whose .o file
# already exists in SDK_BUILD.
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
SDK_CODE=${SDK_CODE:?set SDK_CODE to the patched SDK Main/Code directory}
SDK_BUILD=${SDK_BUILD:-/tmp/opencode/sdkbuild}
SDK_PROBE=${SDK_PROBE:-/tmp/opencode/sdkprobe}
export SDK_CODE SDK_BUILD SDK_PROBE
mkdir -p "$SDK_BUILD" "$SDK_PROBE"
cp -r "$HERE/shims/." "$SDK_PROBE/"

INC=(-I"$SDK_PROBE" -I"$SDK_CODE" -I"$SDK_CODE/CryEngine/CryCommon" -I"$SDK_CODE/CryEngine/CrySystem")
BASEFLAGS=(-std=gnu++98 -fpermissive -fPIC -O1 -D_RELEASE -DNULL_RENDERER -D_RENDERER -DLINUX -DLINUX64 -D_CPU_X86 -D_CPU_SSE -include winbase.h)

echo "== root objects (crymem, WinBase, CryCommon)"
[ -f "$SDK_BUILD/crymem.o" ] || g++ "${BASEFLAGS[@]}" "${INC[@]}" -c "$SDK_PROBE/crymem.cpp" -o "$SDK_BUILD/crymem.o"
[ -f "$SDK_BUILD/WinBase.o" ] || g++ "${BASEFLAGS[@]}" "${INC[@]}" -c "$SDK_PROBE/WinBase.cpp" -o "$SDK_BUILD/WinBase.o"
[ -f "$SDK_BUILD/CryCommon.o" ] || g++ "${BASEFLAGS[@]}" "${INC[@]}" -c "$SDK_CODE/CryEngine/CryCommon/CryCommon.cpp" -o "$SDK_BUILD/CryCommon.o"

echo "== module translation units (C++)"
python3 "$HERE/scripts/build_tus.py" phys anim ai entity script net sys sound action 3d font input movie null nullown game

echo "== in-tree C libraries"
python3 "$HERE/scripts/build_clibs.py" expat md5 bigdigits luaext speex gamespy freetype
python3 "$HERE/scripts/build_gsrest.py"

echo "== shim translation units (flash stub, LinuxInput stub, Jmemsrc)"
mkdir -p "$SDK_BUILD/sys" "$SDK_BUILD/input" "$SDK_BUILD/null"
[ -f "$SDK_BUILD/sys/flash_stub.o" ] || g++ "${BASEFLAGS[@]}" -include CrySysStdAfx.h "${INC[@]}" -c "$SDK_PROBE/flash_stub.cpp" -o "$SDK_BUILD/sys/flash_stub.o"
[ -f "$SDK_BUILD/input/LinuxInput.o" ] || g++ "${BASEFLAGS[@]}" "${INC[@]}" -I"$SDK_CODE/CryEngine/CryInput" -c "$SDK_PROBE/linuxinput_stub.cpp" -o "$SDK_BUILD/input/LinuxInput.o"
[ -f "$SDK_BUILD/null/Textures_Image_Jmemsrc.o" ] || gcc -std=gnu99 -fPIC -O1 -D_RELEASE -DLINUX \
    -I"$SDK_CODE/CryEngine/RenderDll/Common/Textures/Image/jpeg6" \
    -c "$SDK_CODE/CryEngine/RenderDll/Common/Textures/Image/Jmemsrc.c" \
    -o "$SDK_BUILD/null/Textures_Image_Jmemsrc.o"
# gvSpeex needs the Speex headers with the generated config types.
[ -f "$SDK_BUILD/net/gs_voice2_gvSpeex.o" ] || gcc -std=gnu99 -fPIC -O1 -D_RELEASE -DLINUX -D_LINUX=1 \
    -I"$SDK_PROBE" -I"$SDK_PROBE/speexcfg" -I"$SDK_CODE/SDKs" -I"$SDK_CODE/SDKs/Speex/include" \
    -I"$SDK_CODE/SDKs/Speex/include/speex" -I"$SDK_CODE/SDKs/GameSpy" -I"$SDK_CODE/SDKs/GameSpy/voice2" \
    -c "$SDK_CODE/SDKs/GameSpy/voice2/gvSpeex.c" -o "$SDK_BUILD/net/gs_voice2_gvSpeex.o" || true
# PasswordReminder is C++ (GameSpy pr module).
[ -f "$SDK_BUILD/net/gs_pr_PasswordReminder.o" ] || g++ "${BASEFLAGS[@]}" -include gamespy_linux.h -include CryNetStdAfx.h \
    "${INC[@]}" -I"$SDK_PROBE/pr_stdafx" -I"$SDK_CODE/CryEngine/CryPhysics" -I"$SDK_CODE/CryEngine/CryNetwork" -I"$SDK_CODE/SDKs" \
    -c "$SDK_CODE/SDKs/GameSpy/pr/PasswordReminder.cpp" -o "$SDK_BUILD/net/gs_pr_PasswordReminder.o" || true

echo "== link modules (DT_NEEDED set + -Bsymbolic)"
python3 "$HERE/scripts/relink_all.py"

echo "== dedicated server executable"
[ -f "$SDK_BUILD/dedicated_main.o" ] || g++ "${BASEFLAGS[@]}" -include dedicated_shim.h "${INC[@]}" \
    -I"$SDK_CODE/Crysis/DedicatedLauncher" \
    -c "$SDK_CODE/Crysis/DedicatedLauncher/Main.cpp" -o "$SDK_BUILD/dedicated_main.o"
[ -f "$SDK_BUILD/dedicated_driver.o" ] || g++ -std=gnu++98 -fpermissive -O1 -c "$SDK_PROBE/dedicated_driver.cpp" -o "$SDK_BUILD/dedicated_driver.o"
g++ -O1 "$SDK_BUILD/dedicated_driver.o" "$SDK_BUILD/dedicated_main.o" "$SDK_BUILD/crymem.o" "$SDK_BUILD/CryCommon.o" \
    -Wl,--allow-multiple-definition -ldl -lpthread -o "$SDK_BUILD/CrysisDedicatedServer"
ln -sf libXRenderNULL.so "$SDK_BUILD/cryrendernull.so"

cat <<'EOF'

Build complete. To run the dedicated server:
  mkdir -p /tmp/opencode/sdkrun (or any run dir)
  ln -s $SDK_BUILD/lib*.so <rundir>/ ; ln -s $SDK_BUILD/libCryGame.so <rundir>/CryGame.dll
  MODULE_PATH=<rundir>/ LD_LIBRARY_PATH=$SDK_BUILD $SDK_BUILD/CrysisDedicatedServer -dedicated
EOF
