# Native Linux64 build of the CryENGINE2 SDK (dedicated-server config)

Reproducible build of the original CryENGINE2 SDK source (`crysis1.7z`)
as native Linux x86-64 shared modules plus the dedicated-server
executable, using g++ and POSIX replacements for the Win32 surface.
This is the reference build used to validate CryOxide behaviour against
the original engine code. It is *not* part of the CryOxide runtime.

## Layout

- `patches/` — 43 unified patches (pristine → patched) applied to the
  extracted SDK sources. Every patch is a compat fix for a specific
  MSVC-ism or LP64 issue, annotated at the site (`// compat: ...`).
- `shims/` — header/source shim layer installed into the probe include
  dir (`SDK_PROBE`): `winbase.h` (MSVC typedefs/macros), `windows.h`
  (dedicated-launcher surface), `WinBase.cpp` (POSIX implementation of
  the Linux Win32-wrapper API that `platform_impl.h` expects in
  "WinBase.cpp"), `crymem.cpp` (malloc-backed CryMalloc family),
  per-module StdAfx force-include wrappers, `fvec.h`, SDL1→SDL2 key
  compat (`SDL/SDL.h`), generated Speex config types, and the
  dedicated-server `main()` driver + flash/LinuxInput stubs.
- `scripts/` — `build_tus.py` (per-module C++ TU driver, skips existing
  `.o`), `build_clibs.py` (in-tree C libraries: expat, MD5, BigDigits,
  Speex, GameSpy, Lua libs, FreeType), `build_gsrest.py` (remaining
  GameSpy SDK C files), `relink_all.py` (links every module `.so` with
  DT_NEEDED on all others + `-Bsymbolic`).
- `apply_patches.sh` — applies `patches/` (+ two case-fix symlinks) to a
  pristine extraction.
- `build_sdk_linux.sh` — master build (root objects → modules → C libs →
  links → `CrysisDedicatedServer`).

## Build

```sh
# 1. Extract SDK (top-level SDK/ tree from crysis1.7z), then patch:
chmod +x tools/sdk_build/apply_patches.sh tools/sdk_build/build_sdk_linux.sh
tools/sdk_build/apply_patches.sh /path/to/SDK/CryENGINE2/Main/Code

# 2. Build (incremental; re-running skips finished TUs):
SDK_CODE=/path/to/SDK/CryENGINE2/Main/Code \
SDK_BUILD=/tmp/opencode/sdkbuild \
SDK_PROBE=/tmp/opencode/sdkprobe \
tools/sdk_build/build_sdk_linux.sh
```

Common flags (all C++ TUs):
`g++ -std=gnu++98 -fpermissive -fPIC -O1 -D_RELEASE -DNULL_RENDERER
-D_RENDERER -DLINUX -DLINUX64 -D_CPU_X86 -D_CPU_SSE -include winbase.h`
plus per-module `-I` sets and, where the TU relies on its module PCH,
a force-included StdAfx wrapper from `shims/`.

## Run (dedicated server)

```sh
mkdir run && cd run
ln -s $SDK_BUILD/lib*.so .
ln -s $SDK_BUILD/libCryGame.so CryGame.dll   # CryLoadLibrary appends nothing on Linux
ln -sfn <retail>/Game Game ; ln -sfn <retail>/Game game
MODULE_PATH=$PWD/ LD_LIBRARY_PATH=$SDK_BUILD $SDK_BUILD/CrysisDedicatedServer -dedicated +map Multiplayer/IA/Armada
```

## Client (windowed, DXVK D3D9)

`cryrenderd3d9.so` (XRenderD3D9 + Common/D3D9 variant + native
`d3dx9_compat.cpp`) links against DXVK's native `libdxvk_d3d9.so`.
The client launcher (`CrysisClient`, from `shims/client_driver.cpp` +
`shims/client_main.cpp`) owns one SDL2 window, hands it to the game
via `startupParams.hWnd`/`CryGetSDLWindow()`, and the SDL2-ported
`LinuxInput` is the sole SDL event poller (resize drives
`r_Width`/`r_Height` cvars, which is how the D3D9 renderer resets).
A separate client-variant `libCryInput.so` (in `clientinput/`) carries
the real SDL2 input; the dedicated build keeps the no-device stub.

Verified (2026-12-15): client boots under `gamescope --backend
headless` (and directly on X11), creates the D3D9 device through DXVK
on an RX 580, loads `Multiplayer/IA/Armada` from retail data, and runs
the simulation/render loop steadily. See `DXVK_D3D9.md` for the
gamescope launch command and the one open issue: a latent
use-after-free in the shader-cache recompile path (`mfPostLoadFX`
reads a freed selector) that crashes the plain build at Fallback
shader load; the five shader-parser TUs are therefore built with ASAN
(quarantine masks the UAF) until that engine bug is fixed properly.
The dedicated server loads the same map to steady state with the
NULL renderer.

`fopenwrapper_basedir` is initialized from `getcwd()` at load in
`WinBase.cpp` (absolute install root — required by CryPak's Linux
`AdjustFileName`), and `_findfirst64` resolves directory components
case-insensitively (CryPak lowercases search paths; the filesystem
does not).

Operational notes (2026-12-15):
- **Shader cache**: failed compiles are cached as profile-255
  (non-compilable) in `Game/User/Shaders/Cache/**/*.fxcb` (plus
  `.cfxb`/`.cfib` FX bins) and trusted thereafter. Delete the
  whole `Game/User/Shaders` cache tree whenever the HLSL
  compiler changes (e.g. stub → real vkd3d-shader), or shaders
  stay broken (activations short-circuit with zero compiles
  and zero errors in the log).
- **`/tmp` quota (this sandbox)**: g++ temp files and the client
  run dir on `/tmp` hit `EDQUOT` ("Disk quota exceeded", g++
  aborts rc=134, truncated captures). Build/run with
  `TMPDIR=<hdd-dir>` and put the client run dir on the HDD
  (e.g. `/mnt/hdd/Games/ce2sdk-work/sdkclirun`, symlinks as in
  "Run (dedicated server)" above; `MODULE_PATH=<rundir>/`).

Verified state: all 15 modules link with **zero unresolved symbols**
(cross-module references resolve through the DT_NEEDED set; `gEnv`
and other per-DLL globals stay private via `-Bsymbolic`, matching
upstream Windows DLL semantics). The dedicated server initialises
CrySystem, Network, Physics, CryFont, AI, Animation, 3D Engine
(NULL renderer), ScriptSystem and EntitySystem, completes
`CGameStartup::Init`, and enters the main loop. Rendering before a
level is loaded dereferences the not-yet-created ObjManager — the SDK
ships no game data, so a level cannot load; this matches upstream
behaviour without assets.

## Documented deviations / exclusions

- **Allocator**: `crymem.cpp` replaces the pool allocator
  (`CryMemoryManager{,2}` objects are excluded from the link). The pool
  cannot be called before CrySystem's own static init and crashes other
  modules' static initializers in circular DT_NEEDED load order.
  Malloc-backed with live byte accounting; semantics identical,
  memory-statistics output differs.
- **Flash (Scaleform)**: `flash_stub.cpp` mirrors upstream's own
  `EXCLUDE_SCALEFORM_SDK` branches (factory returns null, info/memory
  hooks no-op). The Scaleform TUs are not compiled.
- **LinuxInput**: stub (init succeeds, no devices) — correct for a
  headless dedicated server. `LinuxInput.cpp` targets SDL 1.2; a real
  SDL2 port belongs with the client (DXVK) build.
- **FFT_SSE.cpp excluded**: MSVC inline x87/SSE asm TU; nothing in the
  NULL-renderer build references its symbols.
- **MusicSystem.cpp excluded**: the whole music system is `#ifdef WIN32`
  in the SDK; nothing on Linux references it.
- **CharacterInstanceFull.cpp / ModelData.cpp excluded**: dead TUs,
  absent from `CryAnimation.vcproj`/`Project.mk` (stale vs. this
  snapshot's interfaces).
- **Parachute.cpp excluded**: its header `VehicleMovementAerodynamic.h`
  is absent from the SDK snapshot entirely; nothing else references it.
- **GameStartup `RequestLoadMod`**: Win32 `CreateProcess` mod-restart
  body stubbed on Linux (logs and returns); the rest of the TU,
  including `CreateGameStartup`, is fully built.
- **CryMemoryManager2.cpp** is patched but not linked (see Allocator).
- **WinBase.cpp** is a from-scratch POSIX implementation of the
  SDK-declared wrapper API (the snapshot does not ship the file that
  `platform_impl.h:255` references). Handles are registry indices
  (`CHandle<int,-1>` cannot hold pointers on LP64).
- **UnixConsole `getch()`** now holds the console lock (ncurses
  `getch` can refresh internally; unlocked concurrent access crashes).
- **`CSystem::WarningV`** copies the va_list before first use (POSIX
  va_list consumption differs from MSVC; reusing it produced garbage
  `%s` arguments).
- `cryrendernull.so` is a symlink to `libXRenderNULL.so` placed next to
  the executable (the renderer's loader looks there first).

## Module contents (objects at time of writing)

CrySystem 69 (+XML/expat/MD5), CryPhysics 42, CryNetwork 123 (+GameSpy/
Speex/BigDigits C libs), CryScriptSystem 48, CryEntitySystem 39,
CryFont 11 + FreeType 94, CryInput 10, CryMovie 24, CryAnimation 62,
CryAISystem 74, Cry3DEngine 117, CryAction 300, CrySoundSystem 32,
CryGame 209, XRenderNULL 13 + RenderDll/Common 86.

## CMake build (Phase 1, recommended)

Unified target-based build (mirrors the script build's module
inventory and flags 1:1):

```sh
cd tools/sdk_build
cmake --preset linux-gcc-release
cmake --build --preset linux-gcc-release
```

Presets: `linux-gcc-{debug,release}`, `linux-clang-{debug,release}`,
`linux-clang-asan`, `windows-msvc-{debug,release}`,
`windows-clangcl-{debug,release}` (see `CMakePresets.json`).
Prerequisites match `build_sdk_linux.sh` (SDK_CODE, DXVK_BUILD_DIR,
VKD3D_BUILD_DIR, prebuilt Ruffle bridge). Output lands in
`build/<preset>/` with the same layout as the script build
(`libCry*.so`, `cryrenderd3d9.so`, `clientinput/libCryInput.so`,
`CrysisClient`), so `run_client_linux.sh` works unchanged with
`SDK_BUILD=<build dir>`. The script build remains as fallback until
CMake reaches full parity (dedicated-server + Windows presets are
configure-verified only; Windows currently builds via
`build_win_client.sh` - see MODERNIZATION.md).
