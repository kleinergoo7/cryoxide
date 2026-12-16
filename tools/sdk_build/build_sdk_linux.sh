#!/usr/bin/env bash
# Build the CryENGINE2 SDK natively on Linux64 (dedicated-server config:
# XRenderNULL renderer) from a patched SDK extraction.
#
# Prerequisites:
#   SDK_CODE  - path to extracted + patched SDK/CryENGINE2/Main/Code
#               (see apply_patches.sh; source archive: crysis1.7z)
#   DXVK_BUILD_DIR - upstream DXVK native build tree (see DXVK_D3D9.md)
#   VKD3D_BUILD_DIR - upstream vkd3d source/build tree (libvkd3d-shader for
#               the real D3DXCompileShader; see DXVK_D3D9.md)
#   RUFFLE_BRIDGE_A - prebuilt Ruffle GFx bridge (cargo build --release in
#               tools/sdk_build/ruffle_bridge; default path under HERE)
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
RUFFLE_BRIDGE_A=${RUFFLE_BRIDGE_A:-$HERE/ruffle_bridge/target/release/libruffle_bridge.a}
export SDK_CODE SDK_BUILD SDK_PROBE RUFFLE_BRIDGE_A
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
python3 "$HERE/scripts/build_clibs.py" expat md5 bigdigits luaext lua speex gamespy freetype
python3 "$HERE/scripts/build_gsrest.py"

echo "== shim translation units (GFx/Ruffle shim, LinuxInput stub, Jmemsrc)"
mkdir -p "$SDK_BUILD/sys" "$SDK_BUILD/input" "$SDK_BUILD/null"
# GFx shim (Ruffle-backed Scaleform replacement) links into libCrySystem;
# the static bridge archive is added by relink_all.py via RUFFLE_BRIDGE_A.
if [ ! -f "$SDK_BUILD/sys/gfx_shim.o" ] || [ "$SDK_PROBE/gfx_shim.cpp" -nt "$SDK_BUILD/sys/gfx_shim.o" ]; then
  g++ "${BASEFLAGS[@]}" "${INC[@]}" -I"$SDK_CODE/SDKs/Scaleform/Include" \
    -c "$SDK_PROBE/gfx_shim.cpp" -o "$SDK_BUILD/sys/gfx_shim.o"
fi
[ -f "$SDK_BUILD/input/LinuxInput.o" ] || g++ "${BASEFLAGS[@]}" "${INC[@]}" -I"$SDK_CODE/CryEngine/CryInput" -c "$SDK_PROBE/linuxinput_stub.cpp" -o "$SDK_BUILD/input/LinuxInput.o"
# MusicCVars.cpp needs ISystem/IConsole force-included (its own StdAfx.h
# does not provide them on Linux); compiled manually, excluded in build_tus.
[ -f "$SDK_BUILD/sound/MusicSystem_MusicCVars.o" ] || g++ "${BASEFLAGS[@]}" -include CrySysStdAfx.h -include ISystem.h -include IConsole.h \
  "${INC[@]}" -I"$SDK_CODE/CryEngine/CrySoundSystem" -I"$SDK_CODE/CryEngine/CrySoundSystem/FmodEx/inc" \
  -c "$SDK_CODE/CryEngine/CrySoundSystem/MusicSystem/MusicCVars.cpp" -o "$SDK_BUILD/sound/MusicSystem_MusicCVars.o"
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

echo "== D3D9 renderer variant (Common-D3D9 + XRenderD3D9, DXSDK headers)"
# vkd3d-shader provides the real HLSL->SM1-3 compiler for D3DXCompileShader.
VKD3D_BUILD_DIR=${VKD3D_BUILD_DIR:?set VKD3D_BUILD_DIR to the upstream vkd3d tree (see DXVK_D3D9.md)}
python3 "$HERE/scripts/build_tus.py" common9 xrender9
# Rebuild when the shim source is newer than the object (an existence-only
# guard silently kept a stale stubbed object after shims/ was updated).
if [ ! -f "$SDK_BUILD/d3dx9_compat.o" ] || [ "$SDK_PROBE/d3dx9_compat.cpp" -nt "$SDK_BUILD/d3dx9_compat.o" ]; then
  g++ "${BASEFLAGS[@]}" -DDIRECT3D9 -include d3d9_prelude.h \
    -I"$SDK_PROBE/d3d9shim" -I"$SDK_CODE/SDKs/DXSDK/Include" -I"$VKD3D_BUILD_DIR/include" "${INC[@]}" \
    -I"$SDK_CODE/CryEngine/RenderDll/Common" -I"$SDK_CODE/CryEngine/RenderDll/XRenderD3D9" \
    -I"$SDK_CODE/CryEngine/RenderDll" -I"$SDK_CODE/CryEngine/Cry3DEngine" \
    -c "$SDK_PROBE/d3dx9_compat.cpp" -o "$SDK_BUILD/d3dx9_compat.o"
fi

# Frame-sequence video player (Linux replacement for the excluded CRI SDK).
if [ ! -f "$SDK_BUILD/videoplayer_frames.o" ] || [ "$SDK_PROBE/videoplayer_frames.cpp" -nt "$SDK_BUILD/videoplayer_frames.o" ]; then
  g++ "${BASEFLAGS[@]}" -DDIRECT3D9 -include d3d9_prelude.h \
    -I"$SDK_PROBE/d3d9shim" -I"$SDK_CODE/SDKs/DXSDK/Include" "${INC[@]}" \
    -I"$SDK_CODE/CryEngine/RenderDll/Common" -I"$SDK_CODE/CryEngine/RenderDll/XRenderD3D9" \
    -I"$SDK_CODE/CryEngine/RenderDll" \
    -c "$SDK_PROBE/videoplayer_frames.cpp" -o "$SDK_BUILD/videoplayer_frames.o"
fi

# The five shader-parser TUs are (re)built with ASAN unconditionally, on
# purpose: build_tus.py above may have just produced plain objects for the
# same paths, and the ASAN versions must overwrite them every run.
# A latent use-after-free
# in the shader-cache recompile path (mfPostLoadFX reads a freed selector
# object; masked upstream by the pool allocator) crashes the plain build
# at Fallback shader load. ASAN quarantine masks it until that bug is
# fixed in engine code. See DXVK_D3D9.md.
echo "== ASAN shader-parser TUs (latent UAF workaround, see DXVK_D3D9.md)"
for f in Shaders/ParserBin Shaders/ShaderFXParseBin Shaders/Parser Shaders/ShaderCore Shaders/ShaderScript; do
    b=$(echo "$f" | sed 's|/|_|g')
    g++ -std=gnu++98 -fpermissive -fPIC -O0 -g -fsanitize=address -fno-omit-frame-pointer \
        -D_RELEASE -DDIRECT3D9 -D_RENDERER -DLINUX -DLINUX64 -D_CPU_X86 -D_CPU_SSE \
        -include winbase.h -include d3d9_prelude.h \
        -I"$SDK_PROBE/d3d9shim" -I"$SDK_CODE/SDKs/DXSDK/Include" "${INC[@]}" \
        -I"$SDK_CODE/CryEngine/RenderDll/Common" -I"$SDK_CODE/CryEngine/RenderDll/XRenderD3D9" \
        -I"$SDK_CODE/CryEngine/RenderDll" -I"$SDK_CODE/CryEngine/Cry3DEngine" -I"$SDK_CODE/CryEngine/CryFont" \
        -c "$SDK_CODE/CryEngine/RenderDll/Common/$f.cpp" -o "$SDK_BUILD/d3d9/$b.o"
done

echo "== link cryrenderd3d9.so (DXVK native D3D9 runtime)"
DXVK_BUILD_DIR=${DXVK_BUILD_DIR:?set DXVK_BUILD_DIR to the DXVK native build tree (see DXVK_D3D9.md)}
OTHER_LIBS=""
for l in CrySystem CryPhysics CryNetwork CryScriptSystem CryEntitySystem CryFont CryInput CryMovie \
         CryAnimation CryAISystem Cry3DEngine CryAction CrySoundSystem CryGame XRenderNULL; do
    OTHER_LIBS="$OTHER_LIBS -l$l"
done
g++ -shared -fsanitize=address -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed \
    -o "$SDK_BUILD/cryrenderd3d9.so" "$SDK_BUILD"/d3d9/*.o "$SDK_BUILD/d3dx9_compat.o" "$SDK_BUILD/videoplayer_frames.o" \
    -L"$SDK_BUILD" $OTHER_LIBS -L"$DXVK_BUILD_DIR/src/d3d9" -ldxvk_d3d9 \
    -L"$VKD3D_BUILD_DIR/.libs" -lvkd3d-shader \
    -Wl,-rpath,"$DXVK_BUILD_DIR/src/d3d9" -Wl,-rpath,"$VKD3D_BUILD_DIR/.libs" -lpthread -ldl -lz -lSDL2

echo "== client input variant (real SDL2 LinuxInput) + client executable"
mkdir -p "$SDK_BUILD/clientinput"
cp "$SDK_BUILD"/input/*.o "$SDK_BUILD/clientinput/" 2>/dev/null || true
g++ "${BASEFLAGS[@]}" "${INC[@]}" -I"$SDK_CODE/CryEngine/CryInput" \
    -c "$SDK_CODE/CryEngine/CryInput/LinuxInput.cpp" -o "$SDK_BUILD/clientinput/LinuxInput.o"
g++ -shared -Wl,--allow-multiple-definition -Wl,-Bsymbolic -Wl,--no-as-needed \
    -o "$SDK_BUILD/clientinput/libCryInput.so" "$SDK_BUILD"/clientinput/*.o "$SDK_BUILD/crymem.o" \
    -L"$SDK_BUILD" $OTHER_LIBS -lpthread -ldl -lSDL2
[ -f "$SDK_BUILD/client_main.o" ] || g++ "${BASEFLAGS[@]}" $(sdl2-config --cflags) "${INC[@]}" \
    -I"$SDK_CODE/Crysis/DedicatedLauncher" \
    -c "$SDK_PROBE/client_main.cpp" -o "$SDK_BUILD/client_main.o"
[ -f "$SDK_BUILD/client_driver.o" ] || g++ -std=gnu++98 -fpermissive -O1 $(sdl2-config --cflags) \
    -c "$SDK_PROBE/client_driver.cpp" -o "$SDK_BUILD/client_driver.o"
g++ -O1 -g -fsanitize=address "$SDK_BUILD/client_driver.o" "$SDK_BUILD/client_main.o" \
    "$SDK_BUILD/crymem.o" "$SDK_BUILD/CryCommon.o" \
    -Wl,--allow-multiple-definition -Wl,--export-dynamic -ldl -lpthread $(sdl2-config --libs) \
    -o "$SDK_BUILD/CrysisClient"

cat <<'EOF'

Build complete. To run the dedicated server:
  mkdir -p /tmp/opencode/sdkrun (or any run dir)
  ln -s $SDK_BUILD/lib*.so <rundir>/ ; ln -s $SDK_BUILD/libCryGame.so <rundir>/CryGame.dll
  ln -sfn <retail>/Game <rundir>/Game ; ln -sfn <retail>/Game <rundir>/game
  MODULE_PATH=<rundir>/ LD_LIBRARY_PATH=$SDK_BUILD $SDK_BUILD/CrysisDedicatedServer -dedicated +map Multiplayer/IA/Armada

To run the client (windowed, DXVK D3D9 via gamescope):
  mkdir -p /tmp/opencode/sdkclirun (or any run dir)
  ln -s $SDK_BUILD/lib*.so <rundir>/ ; ln -s $SDK_BUILD/clientinput/libCryInput.so <rundir>/
  ln -s $SDK_BUILD/libCryGame.so <rundir>/CryGame.dll
  ln -sfn <retail>/Game <rundir>/Game ; ln -sfn <retail>/Game <rundir>/game
  ASAN_OPTIONS=detect_leaks=0:alloc_dealloc_mismatch=0:halt_on_error=0 \
  MODULE_PATH=<rundir>/ LD_LIBRARY_PATH=$SDK_BUILD:$SDK_BUILD/clientinput:$DXVK_BUILD_DIR/src/d3d9:$VKD3D_BUILD_DIR/.libs \
  DXVK_WSI_DRIVER=SDL3 gamescope -W 1920 -H 1080 -w 1280 -h 720 -- \
    $SDK_BUILD/CrysisClient +map Multiplayer/IA/Armada
EOF
