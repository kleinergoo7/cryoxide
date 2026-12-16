# Third-party dependency inventory (Phase 3)

Status legend: **UPGRADED** (Phase 3), **ACTIVE** (in use, kept),
**DEFERRED** (compatibility-sensitive, later phase), **UNUSED**
(verified not referenced by the SDK build), **TOOLS** (developer
tools only, not part of the engine build).

Versions are as found in the tree at Phase 3 start; "system" means
the Linux build links the distribution package through CMake
imported targets (see `tools/sdk_build/CMakeLists.txt`).

## In-tree libraries compiled by the SDK build

| Library | Version found | Target | Modules | Status |
|---|---|---|---|---|
| Lua | 5.1 | lua_objs + luaext (lbitlib, vectorlib) | CryScriptSystem | ACTIVE - scripting runtime, migration deferred |
| Speex | 1.2-era (lib 1.3) | speex_objs + gvSpeex | CryNetwork VOIP | ACTIVE - codec behavior tied to network protocol |
| zlib | 1.2.1 headers (CrySystem/zlib), 1.1.3 (Image/zlib) | system `ZLIB::ZLIB` | CrySystem, CryFont, XRenderNULL | UPGRADED - engine now includes `<zlib.h>` (system headers) instead of the bundled 1.2.1 header while linking system zlib; bundled copies retained, not compiled |
| Expat | 1.95.2 (two copies: CrySystem/XML/Expat and Tools/CryXML/XML/Expat) | system `EXPAT::EXPAT` | CrySystem XML | UPGRADED - in-tree 1.95.2 objects no longer compiled; system Expat 2.x linked |
| FreeType | 2.1.10 (CryFont/FreeType2) | system `Freetype::Freetype` | CryFont | UPGRADED - in-tree sources no longer compiled; system FreeType 2.14 linked. Font metrics must be re-validated visually |
| libjpeg | 6b (RenderDll/Common/Textures/Image/jpeg6) + custom Jmemsrc.c | in-tree objects | RenderDll | ACTIVE - libjpeg-turbo migration candidate (compatible 6b API), deferred until texture pipeline tests exist |
| Squish | bundled, unversioned | in-tree | RenderDll, nvDXT shim | ACTIVE - DXT compression; behavior tied to texture output |
| NVDXT | prebuilt Windows SDK copy (25M) | none on Linux | texture tooling | UNUSED on Linux - Windows-only prebuilt; kept |

## SDKs / vendored middleware (SDKs/)

| Library | Version | Purpose | Status |
|---|---|---|---|
| Scaleform (GFx) | prebuilt, unversioned | UI middleware | DEFERRED - UI runtime is Phase 8 territory; Linux runs the Ruffle shim |
| GameSpy | unversioned (21M) | networking services | DEFERRED - networking subsystem phase; deprecated upstream |
| DXSDK (D3D9) | Jun 2010-era | Windows graphics headers/libs | ACTIVE on Windows - D3D9 renderer; DXVK Native on Linux uses shims |
| CRIMW | prebuilt | video middleware (CRI) | DEFERRED - video; EXCLUDE_CRI_SDK defined on Linux |
| STLPORT | 4.x-era (55M) | legacy STL | UNUSED - build uses libstdc++/libc++ everywhere; no references in build |
| PunkBuster | pbcl sources | anti-cheat | UNUSED - `__WITH_PB__` never defined |
| Solidshield | prebuilt | disc protection | UNUSED - not referenced by the SDK build |
| UniKey | prebuilt dongle SDK | licensing | UNUSED - `USING_UNIKEY_SECURITY` only under `CRYTEK_SDK_EVALUATION` |
| XT | prebuilt (54M) | copy protection + libpng | UNUSED - not referenced by the SDK build |
| IntelLaptop | prebuilt | laptop SDK | UNUSED - `USE_IntelLaptopGaming` commented out |
| BigDigits | 2.x sources | bignum for licensing | ACTIVE (CryNetwork) |
| p4api | Perforce API | tools | TOOLS |
| pdcurses | Windows curses | tools | TOOLS |

## FmodEx (CrySoundSystem/FmodEx)

FMOD Ex 4.14.03. ACTIVE on Linux via `libfmodex.a`; on Windows/mingw
the C++ API is stubbed in the shim (silent audio, documented
deviation). Phase 7.2 added OpenAL Soft (`OpenAL::OpenAL`, vcpkg
`openal-soft`) as the replacement backend behind `IAudioDevice`,
opt-in via `CRY_AUDIO_BACKEND=openal`; FMOD remains default until
playback (7.3) is validated.

## External build-time dependencies (not vendored)

| Dependency | Used by | Notes |
|---|---|---|
| SDL3 | launcher/input | ACTIVE (Phase 5); SDL2 replaced. DXVK Native rebuilt with `-Dnative_sdl3=enabled` |
| DXVK Native | D3D9 on Linux | DEFERRED - renderer integration is out of scope |
| vkd3d-shader 2.2 | D3DX shader compile | ACTIVE - version pinned for shader compatibility |
| Ruffle bridge (Rust, 0.1.0) | GFx UI on Linux | ACTIVE - `ruffle_bridge/Cargo.toml` |
| ncurses | CrySystem console | ACTIVE |
| pthreads | all modules | ACTIVE |

## Build-system dependency management

- `tools/sdk_build/vcpkg.json` manifest: `sdl3`, `zlib`, `expat`,
  `freetype` (Phase 3 added expat and freetype).
- Linux prefers system packages via `find_package` (SDL3, ZLIB,
  EXPAT, Freetype, Threads).
- Windows presets are host-gated to a Windows host; vcpkg supplies
  the same versions on Windows.
- Required Linux packages: gcc/g++ or clang, cmake, ninja,
  ccache (optional), SDL3-devel, zlib-devel, expat-devel,
  freetype-devel, ncurses-devel, and the DXVK Native / vkd3d / Ruffle
  bridge build outputs documented in README.md.

## Licensing notes

Bundled third-party sources keep their original license files in
their directories (zlib, Expat, FreeType, Lua, Speex, GameSpy,
Squish, jpeg6, STLport, BigDigits). System-linked libraries (zlib,
Expat, FreeType, SDL3, ncurses) are used under their distribution
licenses (zlib, MIT, FTL/GPLv2 dual, zlib, MIT). Proprietary
middleware (Scaleform, FMOD, CRI, Solidshield, UniKey, PunkBuster,
XT, NVDXT) is not redistributable; it remains in-tree only.
