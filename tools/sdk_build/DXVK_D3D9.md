# DXVK (native) + XRenderD3D9 assessment

The SDK renderer is D3D9-only. For a Linux *client* build the plan is
to compile `XRenderD3D9` natively and link it against upstream DXVK's
native D3D9 implementation (SDL2 WSI), instead of the NULL renderer
used for the dedicated server (`build_sdk_linux.sh`).

## DXVK build (verified working)

Upstream `doitsujin/dxvk` (v3.2.1), cloned outside the repo. The
MinGW sysroot headers poison pure-C++ subprojects (`dxbc-spirv` fails
on `_mingw.h` `#error`), so configure against the **Wine headers**
(`wine-devel`: `/usr/include/wine/windows`, which also provide the
full `d3dx9*.h` declaration set):

```sh
meson setup <build-dir> \
  -Dprefix=<install> -Denable_dxgi=true -Denable_d3d8=false \
  -Denable_d3d10=true -Denable_d3d11=true -Denable_d3d9=true \
  -Dnative_sdl2=enabled -Dnative_glfw=disabled -Dnative_sdl3=disabled \
  -Dnative_xcb=disabled -Dnative_wayland=disabled \
  -Dcpp_args=-I/usr/include/wine/windows
ninja -C <build-dir>
```

Result: complete build (316 targets), `src/d3d9/libdxvk_d3d9.so`
exports `Direct3DCreate9` and the `D3DPERF_*` entry points.

## vkd3d-shader build (for the real D3DXCompileShader)

Upstream vkd3d (WineHQ `gitlab.winehq.org/wine/vkd3d.git`, **2.2**,
not vkd3d-proton) provides `libvkd3d-shader` with the legacy
`VKD3D_SHADER_TARGET_D3D_BYTECODE` target (SM1–3 token bytecode +
CTAB emission) — verified by probe: `ps_2_0`/`vs_3_0`/`ps_3_0`
compile with standard CTAB chunk layout. Build notes (this
environment): `autogen.sh` needs autoconf/automake/libtool/bison/
flex + `perl-JSON`; configure needs SPIRV-Headers on CPPFLAGS
(`-I<spirv-headers>/include`, otherwise "spirv.h not found");
vkd3d's `make_spirv` needs Perl's `open` pragma (stub `open.pm`
on `PERL5LIB` on stripped perls); `configure.ac`'s conditional
`AM_CONDITIONAL([am__fastdepOBJC], [false])` must be hoisted
unconditional (regenerated `Makefile.in` otherwise errors).
Configure: `--disable-tests --without-xcb --without-ncurses
--without-opengl --without-metal`. Result:
`<tree>/.libs/libvkd3d-shader.so.1` (+ `.a`, non-PIC — link the
shared lib). `build_sdk_linux.sh` requires `VKD3D_BUILD_DIR`
pointing at this tree (include/ + .libs/).
Requires `include/vulkan/include` + `include/spirv/include` populated
(symlinks to system Vulkan-Headers / a SPIRV-Headers clone satisfy
meson's checks at `meson.build:43`).

## Phase A verification (2026-12-15, done)

- `tests/dxvk_standalone.cpp` — SDL2 window + DXVK-native D3D9:
  `Direct3DCreate9`, HAL device creation, 600 cleared/presented frames,
  resize with backbuffer-size change + device `Reset`, fullscreen
  on/off with `Reset` — **all PASS** on AMD RX 580 (RADV).
  Run with `DXVK_WSI_DRIVER=SDL2` (case-sensitive). The HWND in
  `D3DPRESENT_PARAMETERS.hDeviceWindow` is the `SDL_Window*` cast —
  DXVK's SDL WSI `fromHwnd` is a plain `reinterpret_cast`
  (`include/native/wsi/native_sdl2.h`). Compile mirroring DXVK's own
  include order: DXVK `include/` + `include/native/windows` **before**
  the Wine windows dir.
- `tests/abi_sizes.cpp` — type sizes under Wine headers vs. SDK shim
  headers (`-DABI_MODE_WINE` with `-DNOMINMAX`, `-DABI_MODE_SDK`):
  `DWORD/LONG/ULONG/HRESULT/BOOL` = 4 on both sides;
  `DWORD_PTR/UINT_PTR/INT_PTR/LONG_PTR` = 8 on both sides;
  `D3DMATRIX`/`D3DXMATRIX` = 64, `D3DCAPS9` = 304,
  `D3DPRESENT_PARAMETERS` = 64 (`hDeviceWindow` at offset 32).
  Only difference: `HANDLE` is 8 (`void*`, Wine/DXVK API side) vs. 4
  (SDK-internal `CHandle<int,-1>`) — the D3D9 API boundary field is
  `void*` on both sides, so this is representation, not mismatch.

## XRenderD3D9 probe (2026-12-15)

Spot-compiled representative TUs with the SDK flags plus
`-DDIRECT3D9`, `-I/usr/include/wine/windows` and the RenderDll StdAfx:

- `D3DLog.cpp` — compiles clean (only Win32-constant redefinition
  warnings between Wine and SDK headers).
- `D3DRenderAuxGeom.cpp`, `D3DTexture.cpp`, `D3DSprites.cpp` — blocked
  by header-marriage conflicts, all in Wine headers vs. SDK headers:
  `basetsd.h` typedefs (`INT64`/`UINT64`/`DWORD_PTR` widths differ
  under LP64 spellings) and an `rpcdce.h` macro collision.

## Status update (2026-12-15, Phases B/C done)

- **Renderer compiles and links**: `common9` (86 TUs) + `xrender9`
  (27 TUs, DXPS/OpenGL excluded) build with `-DDIRECT3D9` against the
  in-tree DXSDK headers + `d3d9shim/objbase.h` via `d3d9_prelude.h`
  (the Wine-headers route was abandoned: Wine `windef.h` defines
  `WIN64`/`WIN32` and flips SDK `platform.h` onto MSVC branches, and
  its `signed __int64` typedefs are ill-formed for GCC). DXUT is kept
  (not bypassed) with its Win32 surface shimmed in `WinBase.cpp`
  (SDL-backed via dlsym).
- **D3DX compat layer** (`shims/d3dx9_compat.cpp`):
  CTAB parser proven against retail bytecode, `ID3DXBuffer`/
  `ID3DXConstantTable` (getters real; all 16 `Set*` methods
  `E_NOTIMPL`), texture/surface/filter/fill functions for the
  handled format set, float16 conversions. `D3DXCompileShader`
  (in-memory) is **real** via upstream vkd3d-shader (see below);
  the FromFile/FromResource/Assemble variants remain stubbed.
  Surface/texture save is real for BMP/TGA; JPG/HDR/DDS and all
  volume saves remain `E_NOTIMPL`. `D3DXDisassembleShader`
  returns only the caller's comments (no disassembly, so CE2's
  per-shader instruction counts stay 0). Full stub inventory:
  see "Remaining stubs" below.
- **Client runs**: SDL2 launcher (`client_driver.cpp` owns the single
  window, `CryGetSDLWindow()` accessor, `startupParams.hWnd`), SDL2
  `LinuxInput` port (sole poller; resize → `r_Width`/`r_Height`
  cvars), dedicated server and client both load
  `Multiplayer/IA/Armada` from retail data and run steadily
  (verified under `gamescope --backend headless` in a user namespace
  — the sandbox `/tmp/.X11-unix` ownership blocks stock nested
  gamescope; on a normal desktop use:
  `gamescope -W 1920 -H 1080 -w 1280 -h 720 -- …CrysisClient +map Multiplayer/IA/Armada`).
- **Open issue (non-ASAN crash)**: latent use-after-free in the
  shader-cache recompile path — `mfPostLoadFX` reads a freed
  `STechniqueSelector`/`CShader` after `SaveBinShader` deletes its
  temp bin; masked upstream by the pool allocator (freed memory stays
  valid). The five shader-parser TUs are built with ASAN in the
  client build (quarantine masks the UAF; verified steady under
  gamescope). Fixing the lifetime bug in engine code is the remaining
  blocker for a plain build. Retail shader cache is v4.4 vs SDK 4.6 —
  accepted-as-invalid (recompile from `.cfx` sources) is the current
  path; direct v4.4 parsing crashes at the same site.

## Remaining work for the client build

1. **Fix the `mfPostLoadFX` use-after-free** (see above) so the plain
   (non-ASAN) build runs; then drop the ASAN shader-TU special case.
2. ~~Real `D3DXCompileShader`~~ **Done** (2026-12-15): in-memory
   `D3DXCompileShader` compiles via upstream vkd3d-shader 2.2
   (`VKD3D_SHADER_TARGET_D3D_BYTECODE`, CTAB included, `#define`s
   prepended, row/column-major from `D3DXSHADER_PACKMATRIX_*`).
   The earlier "libvkd3d-shader is SM4+ only" note was wrong —
   that describes the DXBC/DXIL path (and vkd3d-proton); upstream
   vkd3d-shader's D3D-bytecode target covers SM1–3. FromFile/
   FromResource/AssembleShader variants remain stubbed (CE2 uses
   the in-memory entry point).
3. **Scaleform (Ruffle-backed GFx shim, in progress 2026-12-15)**:
   retail-experience boot (start menu) needs real GFx. In-tree
   Scaleform ships headers + Win32/Xbox/PS3 binaries only (the
   `.a` files are PS3 PowerPC — verified), and upstream defines
   `EXCLUDE_SCALEFORM_SDK` for Linux. Approach: enable Scaleform
   (patch `CryEngine_CryCommon_ProjectDefines.h.patch` — note
   this adds 7 `SF_*` virtuals to `IRenderer`, so **full clean
   rebuild**), compile the engine glue TUs (`CrySystem/Scaleform/*`,
   previously excluded), and link a GFx-library replacement:
   - `shims/gfx_shim.cpp` implements the GFx C++ API surface the
     glue uses (loader/movie def/view, values, events, memory,
     refcounts, render config, image info) on top of
     - `tools/sdk_build/ruffle_bridge/` (Rust staticlib over
       ruffle_core/ruffle_render): recording RenderBackend
       (tessellates shapes, stores bitmaps, resolves the command
       list to triangle draws in stage pixels), AS2 invoke/
       variables by path, fscommand + ExternalInterface callbacks,
       mouse/keyboard events. Display replays draws through
       `GFx::Renderer` (`GRendererXRender` glue → engine `SF_*`
       → D3D9/DXVK) with XY16iC32/XY16iCF32 vertices.
   - Ruffle clone: `git clone --depth 1 https://github.com/ruffle-rs/ruffle`
     then apply `patches/ruffle_fork_pub_avm1.patch` (makes
     `avm1`, `avm1::object`, `display_object` public for the
     bridge's path-based AS calls), then
     `cargo build --release` in `ruffle_bridge/` →
     `libruffle_bridge.a` (72 MB; `RUFFLE_BRIDGE_A` env in
     `build_sdk_linux.sh`/`relink_all.py`). `ruffle_bridge`'s
     Cargo.toml path deps point at the clone location
     (`/mnt/hdd/Games/ce2sdk-work/ruffle`) — adjust when cloning
     elsewhere.
   - Known v1 gaps: gradient fills baked per-vertex (banding),
     filters/Stage3D unsupported, MovieClip/object GFxValues
     lossy (GFxValue has no object type anyway), external SWF
     imports via null navigator, GotoFrame stub.
   - Also needed: `VK_*` key codes in `shims/winbase.h`;
     `O::` qualification fix in `GAtomic.h`
     (`SDKs_Scaleform_Include_GAtomic.h.patch`, two-phase lookup
     on modern GCC).
4. **FMOD**: no Linux FMOD Ex runtime in-tree; audio init degrades
   silently (verified non-fatal). OpenAL Soft adapter is the bounded
   path if audio is wanted.
5. Minor: localization XMLs fail to load from `english*.pak`
   (bind-root prefix mismatch), `CVAR ... is declared not synced`
   prints garbage names (empty-CryString NULL conversion — root fix
   is in `CryStringT::operator const_str`, deferred to a full
   rebuild), dedicated-server pre-level render still relies on the
   map being loaded during init (upstream sequencing, now reachable).
6. **Black frame (fixed 2026-12-15)**: the client presented at
   ~330 fps but the window was black. Measured chain
   (backbuffer/HDR captures via `capture_frames`):
   steady backbuffer pure black; HDR target uniform saturated
   cyan; `+r_HDRRendering 0` showed the sky dome. Two causes,
   both fixed:
   - **Shader-cache poisoning**: failed compiles are cached as
     profile-255 (non-compilable) items in
     `Game/User/Shaders/Cache/**/*.fxcb` (plus `.cfxb`/`.cfib`
     FX bins) and trusted by timestamp thereafter. The
     stub-compiler era poisoned all three; activations
     short-circuited at `mfActivate`'s profile-255 return with
     **zero compiles and zero errors** in logs. Clearing the
     whole `User/Shaders` cache tree (not just `.cfxb`)
     restored on-demand compilation (748 shaders compiled,
     zero `mfFallBack` warnings afterwards). **Delete the
     entire `Game/User/Shaders` cache whenever the HLSL
     compiler changes.**
   - **Compat-layer heap over-read**: `dx9c_WalkShaderComments`
     read past the bytecode buffer after END searching for a
     post-END CTAB (ASAN heap-buffer-overflow in
     `mfActivateCacheItem` -> `D3DXGetShaderConstantTable`).
     Fixed with stop-on-match callbacks + padded
     `CD3DXBuffer` allocations.
   - Defensive engine guards (patch
     `CryEngine_RenderDll_XRenderD3D9_D3DHWShader.cpp.patch`):
     `mfFallBack` no longer returns Ok for an uncompiled/
     missing fallback (was a `[null+8]` crash in
     `mfSet`/`mfBind`), precaches instance 0 with a reentry
     guard and stale-pointer recompute. With a clean cache the
     fallback compiles normally and the guards stay silent.
   Result: HDR-on steady-state captures show the Armada scene
   (foggy sky/terrain/structures, tonemapped). The item-1
   `mfPostLoadFX` UAF remains latent (whole-renderer ASAN build
   shows only the unrelated `CItem` UAF + two benign overlap
   spammers); it no longer blocks rendering with a clean cache.

## Remaining stubs (compat layer, audited 2026-12-15)

- `ID3DXConstantTable` all 16 `Set*` methods → `E_NOTIMPL`.
- `D3DXCompileShaderFromFile{,W}`, `…FromResource{,W}`,
  `D3DXAssembleShader` → error stub (in-memory compile is real).
- `D3DXDisassembleShader` → comments only, no disassembly.
- `D3DXGetShaderOutputSemantics` / `D3DXGetShaderSamplers`
  → `S_OK`, count 0.
- `D3DXCreateTextureShader`, `D3DXFill{Texture,CubeTexture,
  VolumeTexture}TX`, `D3DXSaveVolumeToFile*` → `E_NOTIMPL`.
- Save surface/texture: BMP/TGA real; JPG/HDR/DDS → `E_NOTIMPL`.
- Unhandled pixel formats in load/filter/fill helpers
  (`dx9c_BPP<=0`, unpack/pack defaults, DXT in volume paths)
  → `E_NOTIMPL`.
- `D3DXCheckVersion` ≡ TRUE, `D3DXGetDriverLevel` ≡ 900.
- Subsystem level: Flash/Scaleform stubbed (no menus/HUD);
  no Linux FMOD backend (silent audio); malloc allocator
  replaces the pool allocator; `RequestLoadMod` stubbed;
  engine `ScreenShot()` is WIN32-only (use frame capture).

## Frame-capture diagnostics

`+capture_frames 1 +capture_file_format bmp` captures the
backbuffer every frame via `CaptureFrameBufferToFile` →
`D3DXSaveSurfaceToFile` (real BMP now). Files land next to the
capture folder with a literal backslash in the name
(`CaptureOutput\FrameNNNNNN.bmp` in the run dir — upstream
path construction). To capture only steady-state frames
without flooding the disk, gate the save calls by env:
`DX9C_CAPTURE_SKIP=n` (skip first n save calls, pretending
success) and `DX9C_CAPTURE_MAX=m` (save at most m), with a
`[dx9c] capture seen=…` progress line on stderr every 250
calls when skipping. Note `GetRenderTargetData` still runs
every frame, so captured runs present slower than uncaptured.

**Fast steady-state capture (saves minutes):** frame-count
skips are wasteful (precache burns ~10–20k frames before
gameplay). Prefer wall-time gating + a watcher that kills the
client as soon as the file lands:
`DX9C_CAPTURE_DELAY_SEC=75 DX9C_CAPTURE_MAX=1` (monotonic
seconds from the first save call; combined with SKIP by AND),
warm shader cache (first run after a cache clear compiles
~750 shaders over several minutes — do that once, then reuse),
run dir + `TMPDIR` on HDD (see README quota note), and:

```sh
while [ ! -s 'CaptureOutput\Frame*.bmp' ]; do sleep 2; done  # + size check
pkill -9 -x CrysisClient; pkill -9 -f gamescope --backend headless
```

`e_precache_level=0` does **not** skip precache (upstream
`LevelSystem.cpp:1005` guards with `&&` where `||` was meant);
don't rely on it. For lifetime bugs, use the parallel
whole-renderer ASAN build instead of the 5-TU subset:
`scripts/build_asan_all.py` (incremental, mtime-aware) →
link `d3d9asan/*.o` as `cryrenderd3d9.so`, run with
`ASAN_OPTIONS=detect_leaks=0:alloc_dealloc_mismatch=0:halt_on_error=0:log_path=<rundir>/asanrep`
(log separates the two known-benign overlap spammers,
`fpStripExtension` strncpy and `CullLightsPerTriangle`
memcpy, from real UAF/overflow reports). That build is what
found the `dx9c_WalkShaderComments` post-END heap over-read
(stop-on-match callbacks + padded `CD3DXBuffer` allocations
fix it; no-CTAB shaders can still peek 1 DWORD past END on
engine-owned buffers, same as retail D3DX).
