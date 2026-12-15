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

## Remaining work for the client build

1. A D3D9 compat prelude reconciling Wine `basetsd.h`/`rpcdce.h`
   typedefs with `LinuxSpecific.h` (same technique as the NULL build:
   force-included shim header, documented patches only).
2. Build the `DIRECT3D9` variant of `RenderDll/Common` (~86 TUs,
   separate objects from the NULL variant) + `XRenderD3D9` (~45+
   subdirs). `builder` needs per-config defines (`-DDIRECT3D9`
   instead of `-DNULL_RENDERER`).
3. D3DX runtime audit: Wine headers declare `d3dx9*.h`, but the
   implementations live in the Wine PE `libd3dx9_43.dll`. Enumerate
   the `D3DX*` symbols the renderer actually references; math is
   mostly inline in `d3dx9math.h`; the rest need small native
   implementations (texture loaders, matrix helpers are inline).
4. Link `cryrenderd3d9.so` against DXVK's `libdxvk_d3d9.so`
   (`Direct3DCreate9`) and SDL2; HWND creation in `D3DSystem.cpp`
   must map to an SDL window handle (DXVK native WSI accepts an
   SDL window via its `native_sdl2` bridge).
5. `FFT_SSE.cpp` (excluded from NULL) is referenced by the D3D9
   build's water/ocean paths — port the MSVC asm to intrinsics or
   provide an FFT implementation behind the same interface.
