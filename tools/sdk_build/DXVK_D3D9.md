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
- **D3DX compat layer** (`shims/d3dx9_compat.cpp`, ~3100 lines):
  CTAB parser proven against retail bytecode, `ID3DXBuffer`/
  `ID3DXConstantTable`, texture/surface/filter/fill functions,
  float16 conversions; `D3DXCompileShader` stubbed (cache-first
  design makes it a fallback), save/disassemble stubbed.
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
2. **Real `D3DXCompileShader`** (SM2/SM3 HLSL→bytecode) if runtime
   compilation beyond the shipped cache is required — currently a
   stub returning an error buffer (engine falls back gracefully).
   `libvkd3d-shader` (SM4+ only) does not cover `ps_2_0`/`vs_3_0`.
3. **Scaleform**: still stubbed (`EXCLUDE_SCALEFORM_SDK` branches) —
   menus/HUD render nothing; console-launched play works. Evaluate
   Ruffle or an authorized Linux GFx build separately (weeks-scale).
4. **FMOD**: no Linux FMOD Ex runtime in-tree; audio init degrades
   silently (verified non-fatal). OpenAL Soft adapter is the bounded
   path if audio is wanted.
5. Minor: localization XMLs fail to load from `english*.pak`
   (bind-root prefix mismatch), `CVAR ... is declared not synced`
   prints garbage names (empty-CryString NULL conversion — root fix
   is in `CryStringT::operator const_str`, deferred to a full
   rebuild), dedicated-server pre-level render still relies on the
   map being loaded during init (upstream sequencing, now reachable).
