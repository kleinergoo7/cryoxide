# Engine Modernization — Progress Log

Structured increment: Linux primary, Windows secondary, one shared
platform-independent C++ codebase (CryENGINE2 SDK tree at
`/mnt/hdd/Games/ce2sdk-work/SDK/CryENGINE2/Main/Code`), built natively
x86-64 on both platforms, Direct3D renderer retained (DXVK Native on
Linux; no native Vulkan rewrite). Rust/ECS/native-Vulkan work is out
of scope (Phase 10 deferred). Previous roadmap work is preserved
untouched; this log records the new direction from 2026-12-16.

## Baseline (preserved state at Phase 1 start)

- **Linux native client**: builds via `build_sdk_linux.sh` +
  `scripts/build_tus.py`/`build_clibs.py`/`build_gsrest.py`/
  `relink_all.py` into `/mnt/hdd/Games/ce2sdk-work/sdkbuild2`
  (17 module `.so`s + `cryrenderd3d9.so` (DXVK) + `CrysisClient`).
  Launched through gamescope 1080p no-scale via
  `run_client_linux.sh`; StartMenu reachable, island level loads to
  checkpoint (known remaining native issues tracked in HANDOFF.md).
- **Windows cross-build**: mingw-w64 build (`build_win_client.sh`,
  output `/mnt/hdd/Games/ce2sdk-work/winbuild`) boots to StartMenu
  under Wine 12 TkG staging. **Open bug at baseline**: null call
  during sound initialization (after FMOD400 define was reverted;
  traces in CrySoundSystem entry). Not reverted — carried as known
  issue; Phase 1 does not depend on it.
- **Toolchain in this environment**: cmake, ninja, g++, clang++,
  ccache present; sccache, vcpkg, clang-tidy absent.
- **Audit**: no CMake anywhere in `tools/sdk_build`; module source
  inventory lives in `build_tus.py` CONFIGS; flags are per-script
  arrays; ASAN is ad-hoc; no presets/compile_commands/vcpkg.

## Phase 1 — Build system modernization (in progress)

Done:
- [x] Unified target-based CMake (`tools/sdk_build/CMakeLists.txt`)
  mirroring the `build_tus.py` module inventory 1:1. **Linux GCC
  release build verified end-to-end** (preset `linux-gcc-release`):
  all modules + `cryrenderd3d9.so` (DXVK) + `CrysisClient` built and
  the client reaches the StartMenu through gamescope at 1080p
  (screenshot `/tmp/opencode/cmake_smoke2.png`, 2026-12-16).
  Circular module links use placeholder SONAME libs (same trick as
  `relink_all.py`) because CMake forbids cyclic SHARED deps.
- [x] `CMakePresets.json`: linux-gcc/clang debug+release, linux-clang-asan,
  windows-msvc/clangcl debug+release. **Clang full build verified**
  (2026-12-16, after fixing Clang-only errors in the SDK tree:
  pointer-truncation casts via `uintptr_t`, dependent-base `this->`,
  enum-return casts, qualified-ctor calls removed, covariant-return
  macro exact-base fix, shim `GetCommandLineW`/`CommandLineToArgvW`
  signature fixes). Windows: presets configure-verified and
  `cry_root` smoke-compiles with `clang++ --target=x86_64-w64-mingw32`;
  full MSVC/clang-cl compile pending a Windows SDK in this
  environment. The mingw cross-build (`build_win_client.sh`) remains
  the tested Windows path until then.
- [x] `compile_commands.json` export (`CMAKE_EXPORT_COMPILE_COMMANDS`),
  ccache launcher auto-detect.
- [x] `vcpkg.json` manifest (sdl2, zlib) — system packages preferred
  on Linux, in-tree sources retained where they exist.
- [x] Sanitizer preset (`linux-clang-asan`, `CRY_ASAN=ON`); the five
  shader-parser TUs keep their unconditional ASAN -O0 build from the
  script build (latent UAF workaround, see DXVK_D3D9.md).
- [x] This document + build instructions in `README.md`.

Phase 1 fixes made during bring-up (all in the porting layer, not
behavior changes): per-target umbrella force-include headers (CMake
dedupes repeated `-include`), BASE-first include order, glob fixes
(top-level sources), FreeType non-TU exclusions, gsrest platform
exclusions + `_LINUX=1`, `-DEXCLUDE_GPU_PARTICLE_PHYSICS` global
define parity (ISystem vtable), CryString.h STATIC_CHECK trap
guarded to MSVC (Clang eager instantiation).

Exit criteria: clean Linux GCC + Clang builds from presets; client
launches via gamescope to StartMenu with no baseline regression;
Windows presets configure (compile status honestly recorded).

## Phase 2 - Automated C++20 modernization (in progress)

Standard ladder: effective standard was `gnu++98` (explicit flag
overrode `CMAKE_CXX_STANDARD 17`). Bumped to `gnu++17`, then
`gnu++20` in `CMakeLists.txt`; both GCC and Clang build green at
C++20 on Linux (full 1380-TU build each).

Tooling: clang-tidy + cppcheck installed; `.clang-tidy` (opt-in
modernize checks only, vendored headers filtered), `scripts/run_tidy.sh`
(per-module or full-tree, consumes `compile_commands.json`).
IWYU not yet installed.

C++17/20 compatibility fixes (compiler-assisted, each site reviewed):
- bool->pointer `return false` -> `NULL` (CryAnimation, Entity,
  EntityClassRegistry, CrySoundSystem, ScriptRMI, PlayerProfileManager,
  CGFLoader, DDSImage), `false`->`NULL` matrix arg (D3DShadows).
- explicit `std::make_pair<K,V>` removed (rvalue-ref deduction, C++17).
- rvalue->`bool&` serialization args given named temporaries.
- `register` storage class removed (removed keyword in C++17),
  tree-wide, no asm register variables affected.
- `__TIMESTAMP__` macro spacing (C++11 ud-literal tokenization),
  `FLOAT_FMT","FLOAT_FMT` literal joining (C++11 reserved ud-suffix).
- narrowing in list-init: `0x1u << 31` enum masks, watermark macro
  made unsigned, `(int)` enum casts in STRUCT/ENUM info macros,
  `(int16)` serialized field cast, `(float)` bool/ternary in AI debug.
- C++11 `static_assert` breakage: GameSpy `_HASHTABLE_H` guard
  renamed (collided with libstdc++); `ext/hash_map` guard undef;
  GameSpy `max`/`min` macros bracketed around STL includes.
- C++20: allocator `value_type` mismatches fixed (VectorMap, 15
  containers), `std::lerp` ambiguity (local helper renamed
  `lerpFloat`), pseudo-destructor `~ITestPolyQueue::B()` ->
  `~B()`, `SNetObjectID::InvalidId` made `inline`.
- `_smart_ptr` gained a `std::nullptr_t` constructor.

Mechanical batch (clang-tidy `modernize-use-nullptr`, 854 main .cpp
files, exported fixes applied with `clang-apply-replacements`):
- Included-`.cpp` files were excluded from the fix pass (duplicate
  conflicting fixes corrupted macros on the first attempt; the tree
  was restored from a snapshot and redone).
- Post-apply repairs: `AllSubVars( (pVar...` extra parens,
  tidy-inserted `(void*)` casts in mem* calls (58 stripped, 15
  original casts restored from snapshot diff), `VALIDATOR_LOG`
  format-arg insertions reverted.
- Validated: GCC C++20 + Clang C++20 full builds green; gamescope
  1080p StartMenu smoke (fscommand log evidence; screenshot capture
  missed the window on the final run).

Snapshot of the pre-batch tree kept at
`/mnt/hdd/Games/ce2sdk-work/p2bak` for review/revert.

Windows: cross-target configure (`clang++ --target=x86_64-w64-mingw32`)
and `cry_root` compile verified at C++20.

`modernize-use-using` batch (177 files, audited):
- Every typedef->using change was token-audited against the snapshot;
  clang-tidy's buggy rewrites (e.g. dropping `const` from a
  member-function-pointer typedef in FaceJoystick.cpp) were reverted.
  153 exact-equivalent conversions kept, 79 unsafe ones reverted to
  the original typedef.
- GCC + Clang full builds green afterwards.

`modernize-use-override` batch (200 files, audited):
- Only pure `override` insertions kept (630 lines); rewrites that also
  dropped `virtual` or otherwise changed tokens were reverted
  conservatively (1255 lines).
- GCC + Clang full builds green afterwards.

Final validation: GCC C++20 and Clang C++20 full builds from presets
green; gamescope 1080p smoke reaches the interactive StartMenu
(`MenuOpened`/`BtnCallBack` fscommands in the bridge log, no CRITICAL
errors; screenshot `/tmp/opencode/p2_final_smoke.png`); Windows
cross-target configure + `cry_root` compile green.

Snapshots for review/revert: `p2bak` (pre-nullptr),
`p2bak_np` (pre-using), `p2bak_using` (pre-override) under
`/mnt/hdd/Games/ce2sdk-work/`.

Not run: ASAN preset full build (documented as pending); runtime smoke
of Clang binaries. Deferred (higher-risk, later phases): `auto_ptr` ->
`unique_ptr`, RAII ownership redesign, `span`/`string_view`,
`std::array`, legacy formatting.

## Phase 3 - Third-party dependency modernization (in progress)

Full inventory: `DEPENDENCIES.md`.

Upgraded (each validated by a full GCC build, then Clang at the end):
- zlib: engine code included the bundled 1.2.1 headers
  (`zlib/zlib.h`) while linking the system zlib. Seven CrySystem
  files now include `<zlib.h>`; bundled copies (1.2.1, 1.1.3) are
  retained but no longer used.
- Expat 1.95.2 (two bundled copies) -> system Expat 2.11
  (`EXPAT::EXPAT`); in-tree Expat objects removed from CrySystem;
  `xml.cpp` includes `<expat.h>`.
- FreeType 2.1.10 (bundled full source) -> system FreeType 2.14.3
  (`Freetype::Freetype`); in-tree FreeType objects removed from
  CryFont; includes use `ft2build.h` + `FT_*_H`.

`vcpkg.json` now lists `sdl2`, `zlib`, `expat`, `freetype`.
Linux system packages required: SDL2, zlib, expat, freetype,
ncurses (devel packages).

Validation: GCC C++20 full build green after each upgrade; Clang
C++20 build green (incremental - every affected module recompiled and
relinked; the full Clang tree was green at the end of Phase 2); gamescope 1080p smoke reaches
the interactive StartMenu (`MenuOpened`/`BtnCallBack` fscommands) with
the new Expat/FreeType/zlib. One non-reproducible segfault was seen at
forced teardown (kill during X server shutdown) in one run; a rerun
was clean - consistent with the known gamescope/X teardown race.
Windows cross-target configure + `cry_root` compile green.

Kept / deferred: Lua 5.1, Speex, libjpeg 6b (libjpeg-turbo candidate),
Squish, FMOD Ex 4.14, Scaleform, GameSpy, DXVK Native, SDL2, vkd3d.
Unused SDKs verified (STLport, PunkBuster, Solidshield, UniKey, XT,
IntelLaptop) and retained on disk, documented in DEPENDENCIES.md.

## Phase 4 - Portable core infrastructure (in progress)

Audited: `platform.h`, `LinuxSpecific.h`, `Linux32/64Specific.h`,
`Win32specific.h`, `Linux_Win32Wrapper.h`, `CryLibrary.h`,
`CryThread*` family, `MultiThread.h`, `CryTimer`/`ITimer`, and the
porting shims (`shims/WinBase.cpp`, `winbase.h`, `windows.h`).

Changes (each followed by a full GCC build; Clang at the end):
- Thread-local storage: `THREADLOCAL` is now standard `thread_local`
  (was `__thread` / `__declspec(thread)`). The macro is kept for
  source compatibility; only C++ files use it.
- Timing: the `QueryPerformanceCounter` shim uses
  `std::chrono::steady_clock` (monotonic) with the original 100ns
  units preserved so engine timer math is unchanged; `CrySleep`/
  `Sleep` use `std::this_thread::sleep_for`.
- Atomics: `LinuxSpecific.h` `InterlockedIncrement/Decrement` used a
  single global, uninitialized pthread mutex; replaced with
  `__atomic_add_fetch/__atomic_sub_fetch` (`__ATOMIC_SEQ_CST`,
  matching the previous mutex semantics). `CryInterlocked*` shim
  functions already used `__sync` builtins and were kept.
- Compile-time checks: `STATIC_CHECK` is now standard
  `static_assert` (was a template-instantiation trick).
- Module loading: `CryLibrary.h` already provided the portable
  `CryLoadLibrary`/`CryGetProcAddress`/`CryFreeLibrary` interface over
  `LoadLibrary`/`dlopen`. Fixed UB in the Linux branch
  (`std::string(getenv("MODULE_PATH"))` when unset) and made the
  helpers `inline` (ODR-clean instead of per-TU copies).
- Alignment: `DEFINE_ALIGNED_DATA*` was evaluated for `alignas` but
  kept as attributes - the macro is used inside `typedef`
  declarations (e.g. `Vec4A` in Cry_Vector3.h), where `alignas` is
  ill-formed (Clang rejects it). Documented in the headers.
- Types: verified `int32`/`int64`/`uint32`/`uint64` are already
  portable (`int`, `long long`, `unsigned int`, `unsigned long long`)
  on both platforms; no `long`-size assumptions needed changing.

Teardown segfault: tracked with core dumps (`coredumpctl`). Every
SIGSEGV core recorded during the smoke runs comes from
`/usr/bin/gamescope`; no CrysisClient core exists for these runs and
the client logs a clean `LinuxInput/SDL Shutdown`. Evidence therefore
points at gamescope's X/Wayland teardown after the forced kill, not at
the engine.

Validation: GCC C++20 full build green; Clang C++20 full build green;
Windows cross-target `cry_root` compile green; gamescope 1080p smoke
reaches the StartMenu (menu label log lines, no CRITICAL, no crash).

Remaining platform-specific code (kept, documented): the Win32
emulation layer required by the D3D9-derived engine code
(`LinuxSpecific.h`, `Linux_Win32Wrapper.h`, `WinBase.cpp` shims,
DXSDK on Windows), SDL2 input, FMOD, Scaleform/Ruffle, the CryPak
virtual filesystem, and the pthreads/Windows thread implementations
behind the existing `CryThreadImpl` interface.

## Phase 5 - Unified SDL3 window management and input (in progress)

Mandatory DXVK Native gate: DXVK 3.2.1 has a `native_sdl3` meson option
and a full `src/wsi/sdl3` backend. The DXVK source was re-fetched
(v3.2.1) and rebuilt into a separate tree
(`/mnt/hdd/Games/ce2sdk-work/dxvk-build-sdl3`,
`-Dnative_sdl3=enabled -Dnative_sdl2=disabled`), keeping the working
SDL2 build untouched. A standalone gate program
(`tools/sdk_build/tests/sdl3_dxvk_gate.cpp` +
`run_sdl3_dxvk_gate.sh`) verifies SDL3 window creation, DXVK device
creation on the SDL3 window (`DXVK_WSI_DRIVER=SDL3`), presentation,
window resize, fullscreen transition with unchanged desktop
resolution, focus events and clean shutdown: all PASS.
(`d3d9_prelude.h` gained a `D3D9_PRELUDE_STANDALONE` guard so the gate
can use the D3D types without the renderer stdafx.)

Engine migration SDL2 -> SDL3:
- `shims/client_driver.cpp`, `shims/client_main.cpp`: SDL3 headers,
  no window-position arguments, SDL3 bool return convention.
- `CryInput/LinuxInput.cpp`: SDL3 event types (`SDL_EVENT_*`),
  `event.key.key`/`event.key.mod`, per-window window events
  (`SDL_EVENT_WINDOW_RESIZED/FOCUS_GAINED/FOCUS_LOST/CLOSE_REQUESTED`),
  float mouse/wheel coordinates, `SDL_SetWindowRelativeMouseMode`,
  window-scoped text input, `thread_local` key-name buffer. Legacy key
  and modifier names were migrated with SDL's own rename table
  (`SDL_oldnames.h`), not by hand.
- `CMakeLists.txt`: `find_package(SDL3 CONFIG)` with a pkg-config
  fallback (`SDL3::SDL3`), replacing all `SDL2::SDL2` links.
- `vcpkg.json`: `sdl2` -> `sdl3`.
- `run_client_linux.sh`/`build_sdk_linux.sh`: `DXVK_WSI_DRIVER=SDL3`,
  DXVK build dir default now the SDL3 build.

Event loop: the launcher driver only owns the window; `LinuxInput` is
the single `SDL_PollEvent` consumer (documented in client_driver.cpp).

Validation: GCC C++20 full build green; Clang C++20 build green;
Windows cross-target `cry_root` compile green; gamescope 1080p smoke
reaches the interactive StartMenu with SDL3; native X11 run (no
gamescope) at 1280x720 fullscreen kept the desktop at 1920x1080
(`xdotool getdisplaygeometry` before/during). Wayland: no Wayland
session in this environment - SDL3's Wayland backend is compiled in
but untested here. The Windows client window path still uses the
DXUT/Win32 implementation (not rebuilt in this environment).

## Phase 6 - Memory safety, 64-bit correctness and runtime stability (in progress)

Sanitizer configuration and findings report: `SANITIZERS.md`.

Alloc-dealloc-mismatch (the documented ASAN_OPTIONS suppression):
- Root cause: `CryMemoryManager_impl.h` replaces global `operator new`
  (malloc-backed) and the unsized `operator delete`, but not the C++14
  sized deletes, which the compiler prefers. Fixed by adding
  `operator delete(void*, size_t)` / `operator delete[](void*, size_t)`
  (noexcept) next to the existing overrides.
- The remaining mismatch (`operator new vs free`) is an ASan
  integration artifact from mixed instrumentation: libstdc++ internals
  are interposed by libasan while engine code frees through the
  module-local delete. The narrow `alloc_dealloc_mismatch=0`
  suppression is retained and now justified by stacks in SANITIZERS.md.

Static analysis triage (clang-analyzer + bugprone checks on CryCommon
and CrySystem):
- `CPUDetect.h GetPhysCPUAffinityMask`: out-of-bounds read for
  `iCPU > count` (unbounded loop, off-by-one guard) - fixed with a
  bounded loop and `>=` guard.
- `TypeInfo.cpp`: size_t -> int narrowing - fixed (`size_t` indices).
- `CryPak.cpp:1523` use-after-free: false positive (`_smart_ptr` is
  AddRef'd by `std::set::insert`; only the pointer value is converted).
- `strcpy` insecureAPI / dead stores: hardening backlog.

Teardown SIGSEGV: `coredumpctl` shows the core dumps belong to
`/usr/bin/gamescope`, not the client - documented in SANITIZERS.md.

Validation: GCC C++20 full build green; Clang build green; Windows
cross-target `cry_root` compile green.

Not yet run: full ASan preset build, UBSan and TSan configurations,
LSan baseline. Known remaining findings (particle-emitter SEGV,
mfPostLoadFX UAF family, D3DXCompileShader double-free) are documented
in SANITIZERS.md.

## Phase 7 - Audio, video and networking modernization (in progress)

Audit document: `AUDIO_VIDEO_NETWORKING.md`.

Done so far:
- Audio infrastructure audited: FMOD Ex 4.14.03 + EventSystem across 43
  files (`CrySoundSystem`), in-tree Ogg Vorbis, microphone, music
  system, four reverb implementations, null/dummy backend.
- Backend evaluation recorded: OpenAL Soft recommended (3D listener,
  EFX reverb matching the existing EAX/DSP layer, PipeWire/PulseAudio
  via its own backend, Windows); SDL3 Audio and miniaudio lack the
  spatial/EFX model. Not yet implemented.
- All 16 `[sndtrace]` debug prints in the sound subsystem are now
  gated behind the `SND_TRACE` environment variable (was unconditional
  stderr noise from the Windows sound-crash investigation).
  `libCrySoundSystem.so` rebuilds green.

Phase 7.2 (OpenAL Soft device foundation) done:
- `find_package(OpenAL)` + `OpenAL::OpenAL` linked into CrySoundSystem;
  `openal-soft` added to the vcpkg manifest.
- New `AudioDeviceOpenAL` (`IAudioDevice`): device enumeration, context
  lifecycle/ownership, ALC error reporting, master volume/mute/pause/
  Doppler params, capture enumeration. Buffers return null until 7.3.
- Selection via `CRY_AUDIO_BACKEND=openal` (Linux); FMOD stays default,
  dummy fallback unchanged.
- Standalone tone test (`tests/p7_openal_tone.cpp`): 440 Hz tone
  renders PLAYING -> STOPPED in 1.02 s, looping verified, clean
  shutdown. Wave-capture backend unavailable in this OpenAL build.
- GCC full build green; Clang obj_sound green; client boots to menu
  with the selection present.

Open: engine playback buffers/sources (7.3), spatial audio (7.4),
streaming/mixing (7.5), EFX events + microphone (7.6), video/FFmpeg
(7.7), networking (7.8). Details in AUDIO_VIDEO_NETWORKING.md.

## Phase 5/8 UI+window follow-up (menu naming, 1080p borderless, resolution)

Main menu localization: 12 label keys referenced by the UI were missing
from `Game/Languages/ui_text_messages.xml`. The official English strings
were recovered from the shipped `English1.pak` (not invented) and added
to both the repository copy and the run directory:
ui_menu_VSYNC/MotionBlur/CONTROLLERSENSITIVITY/MODNAME/MODVERSION/
MODTEAM/MODURL/MOD_TITLE/DESCRIPTION/BUTTON07, ui_btn_LOADMOD/UNLOAD.

Window management / resolution:
- `CD3D9Renderer::EnumDisplayFormats` on Linux now enumerates SDL3
  display modes (`CryGetSDLDisplayModes` in the launcher) instead of the
  incomplete DXUT adapter list. The Video Mode dropdown now contains the
  real 16:9 modes including 1280x720 and 1920x1080 (verified in the
  `addResolution` bridge log) instead of the Flash fallback list starting
  at 640x480.
- DXVK D3D9 swapchain patched to request desktop (borderless) fullscreen
  (`ModeSwitch=false`); it previously switched the physical display mode
  (observed desktop becoming 1280x720).
- `LinuxInput`: window-resize events no longer overwrite r_Width/r_Height
  in fullscreen, so the internal render resolution stays independent of
  the desktop resolution.
- Launcher: borderless desktop-sized window is the default on Linux
  (`CRYSIS_BORDERLESS=0` restores the decorated window).
- `LinuxInput`: mouse motion/button coordinates and relative deltas are
  converted from window pixels to backbuffer pixels (menu hit-testing and
  in-game sensitivity were off when window != backbuffer).
- Verified natively (no gamescope): desktop 1920x1080 before/during,
  window 1920x1080 borderless, internal render resolution 1280x720.

## Phase 5/8 follow-up results (resolution apply path)

- `CD3D9Renderer::ChangeResolution` on Linux no longer calls
  `DXUTCreateDevice` (DXUT cannot manage the launcher-owned SDL3
  window). It now updates the SDL window
  (`SDL_SetWindowFullscreen`/`SDL_SetWindowSize`) and resets the
  existing D3D9 device with a local copy of the present parameters
  (backbuffer = r_Width x r_Height, `Windowed = TRUE`; DXVK scales to
  the borderless window). The Windows path is unchanged.
- Runtime apply chain verified end to end: menu -> r_width/r_height
  cvars -> BeginFrame detects the change -> ChangeResolution ->
  SDL + device Reset. Log shows `Change resolution: 1280x720x32
  (Fullscreen)` with no Reset failure; window geometry 1920x1080 at
  0,0; desktop resolution 1920x1080 before and during (xdotool).
- GCC and Clang builds of the renderer module are green (Clang has no
  -fpermissive, which forced a field-by-field present-parameter copy
  instead of a struct assignment and a non-const local).
- Remaining: the Video Mode dropdown repopulates only on certain menu
  transitions (stale fallback list possible on an already-open
  Graphics page), the residual mouse offset (Scaleform stage size),
  and localization of labels that still show raw @keys when the loose
  XML is overridden by the pak copy.

## Stage A - SDL3-direct window path (portable rewrite)

- Desktop size for the renderer is now queried through SDL3
  (`CryGetSDLDesktopSize` -> `SDL_GetDesktopDisplayMode`) instead of the
  Win32 `GetSystemMetrics` emulation (`D3DSystem.cpp` SetWindow).
- In-game console clipboard (Copy/Paste) on Linux is now implemented
  with SDL3 (`CrySetSDLClipboardText`/`CryGetSDLClipboardText` in the
  launcher, SDL-owning TU) instead of the Win32 clipboard emulation;
  the Windows path is unchanged (`XConsole.cpp`).
- Borderless desktop fullscreen default, SDL3 display-mode enumeration
  and the SDL+device-reset resolution apply path were already in place
  from the preceding batch (see above).
- Validation: GCC and Clang full builds green; native X11 run reaches
  the menu with the desktop at 1920x1080 before/during and the SDL
  window at 1920x1080 (xdotool); no CRITICAL errors.

## Resolution apply path fix (1920x1080 stuck at 1024x768)

- Root cause: `CD3D9Renderer::AdjustWindowForChange()` compares the
  renderer size against `m_pd3dpp`, which still held the startup device
  parameters (1024x768). The Linux `ChangeResolution` branch resets the
  device with a local present-parameter copy, so `m_pd3dpp` was never
  updated: right after a successful 1920x1080 Reset the comparison failed,
  `r_Width/r_Height` were written back as 1024/768, the SDL window was
  resized through the Win32 `SetWindowPos` emulation and a resize feedback
  loop followed (converging at 1030x793 windowed).
- Fix: the Linux branch now also writes the applied values into the DXUT
  device settings present parameters (`pDevSettings->d3d9.pp`, which
  `m_pd3dpp` points to on PC), so the renderer state, the cvars and the
  SDL window stay consistent.
- Verified natively (1920x1080 request): exactly one
  `Change resolution: 1920x1080x32 (Fullscreen)` and no later revert,
  window 1920x1080 at 0,0, screenshot 1920x1080, desktop 1920x1080
  before/during (xdotool). Earlier the same run ended at 1030x793
  windowed.

## Stage B - SDL3 input device rewrite

- `CryInput/LinuxInput.cpp` was rewritten as one SDL3-driven keyboard/
  mouse device (single authoritative event pump in `Update()`):
  - Physical `SDL_Scancode`s are the device-specific ids. The key table
    is generated from SDL's scancode enum: contiguous families (top-row
    digits, keypad digits, function keys) by range, letters from the
    engine's QWERTY order, and a small per-scancode switch for the rest.
    No hand-written SDLK_* list remains, and bindings no longer depend on
    the active keyboard layout (the US position names the key, like
    DirectInput).
  - Key repeat is handled once (repeated KEY_DOWNs are dropped; the
    engine's hold events are unchanged).
  - Absolute (UI cursor, HardwareMouse) and relative (gameplay axes)
    mouse paths both convert window coordinates to backbuffer pixels via
    `SDL_GetWindowSize` (mouse events are in window coordinates, not
    pixels - the earlier `SDL_GetWindowSizeInPixels` conversion was
    wrong on high-DPI displays; identical at scale 1).
  - Focus loss releases every held key/button (and leaves relative
    mouse mode); focus gain re-acquires it when gameplay had grabbed it.
    `ClearKeyState` resets the same tracked state.
  - Text input stays a separate stream (`SDL_EVENT_TEXT_INPUT`);
    `GetKeyName` falls back to SDL's layout database for printable keys.
  - Right/middle mouse buttons now map to mouse2/mouse3 like DXInput
    (they were swapped), X1/X2 map to mouse4/mouse5, and the SDL1-era
    synthetic warp deltas on grab were removed.
- Validation: full GCC and Clang builds green; native run reaches the
  menu, engine-level `i_debug` shows the expected names (`down`, `up`,
  `space`, `a` pressed/released), the focus-loss handler runs without
  leaving stuck keys (SDL also delivers key-ups on focus loss, so the
  release loop is a safety net), desktop stays 1920x1080 and the window
  stays 1920x1080 borderless.
  Windows runtime is not available here; the file stays Linux-guarded
  (`USE_LINUXINPUT`) and the Windows DXInput path is untouched.

## Display settings (window mode, aspect ratio, F11)

- `r_Borderless` (new, default 1): windowed presentation flavour.
  Window modes are `r_Fullscreen 1` (fullscreen, always borderless),
  `r_Fullscreen 0` + `r_Borderless 1` (borderless desktop window) and
  `r_Fullscreen 0` + `r_Borderless 0` (decorated window at r_Width x
  r_Height). `ChangeResolution` applies borders/size through SDL3, and
  the renderer detects `r_Borderless` changes like width/height changes.
  The launcher exposes them as `CRYSIS_FULLSCREEN`/`CRYSIS_BORDERLESS`.
- `r_AspectRatio` (new, default 0 = any; 1=5:4, 2=4:3, 3=16:10,
  4=16:9, 5=21:9): filters the video mode dropdown; the current mode is
  always kept in the list. Launcher option `CRYSIS_ASPECT`.
- F11 toggles fullscreen at runtime (consumed by the input device, does
  not reach gameplay); toggling back restores the previous windowed
  flavour and size because `r_Borderless`/`r_Width`/`r_Height` are not
  modified by the toggle.
- The Flash menu content is fixed (the retail movie has no window-mode
  or aspect-ratio widgets - the `ui_menu_ASPECTRATIO` string is unused
  in every shipped .gfx), so selection is via launcher variables or the
  console; the existing Fullscreen checkbox keeps working.

## Later phases (not started)

Phases 2–9 per project direction (C++20 mechanical modernization,
dependency audit, portable core, SDL window/input consolidation,
memory-safety/64-bit fixes, audio/video (OpenAL Soft/miniaudio/FFmpeg
evaluation), UI middleware isolation, DXVK integration hardening).
Phase 10 (Rust/ECS/rewrite) deferred indefinitely.
