# Sanitizer configurations and findings (Phase 6)

## Configurations

| Name | How to build | Notes |
|---|---|---|
| ASan (full) | `cmake --preset linux-clang-asan` then build | `CRY_ASAN=ON`: `-fsanitize=address` on every target via `cry_common_config`; RelWithDebInfo |
| ASan (mixed, default release) | `linux-gcc-release` preset | The shader-parser TUs are unconditionally `-O0 -g -fsanitize=address` (pre-existing workaround); the rest of the tree is uninstrumented but links libasan |
| UBSan | `cmake --preset linux-clang-ubsan` | Preset added in Phase 6; full build not yet run |
| TSan | `cmake --preset linux-clang-tsan` | Preset added in Phase 6; not yet run (incompatible with ASan) |

Runtime options used for client runs (from `run_client_linux.sh`):
`ASAN_OPTIONS=detect_leaks=0:alloc_dealloc_mismatch=0:halt_on_error=0`
(`detect_leaks=0`: the engine intentionally leaks at shutdown; see below.)

Reproduction for the findings on this page:

```
# rebuild first (the fix is in CryMemoryManager_impl.h)
tools/sdk_build/scripts/... (cmake --build --preset linux-gcc-release)
# run the client natively with the mismatch check enabled
ASAN_OPTIONS=detect_leaks=0:alloc_dealloc_mismatch=1:halt_on_error=1 \
DXVK_WSI_DRIVER=SDL3 LD_LIBRARY_PATH=... build/linux-gcc-release/CrysisClient \
  +r_Fullscreen 1 +r_Width 1280 +r_Height 720
```

## Finding 1: alloc-dealloc-mismatch (malloc vs operator delete) - FIXED

Report (before the fix), during libCryNetwork static init:

```
ERROR: AddressSanitizer: alloc-dealloc-mismatch (malloc vs operator delete)
    #0 operator delete(void*, unsigned long)          (libasan)
    #1 VectorMap<...>::insert                          (libCryNetwork.so)
    #2 CCompressionRegistry::RegisterPolicy
    #3 _GLOBAL__sub_I_AdaptiveFloatPolicy.cpp
allocated by thread T0 here:
    #0 malloc
    #1 CryModuleMalloc                                (libCryNetwork.so)
```

Root cause: `CryMemoryManager_impl.h` (compiled into every module) replaces
global `operator new`/`operator new[]` with malloc-backed versions and
`operator delete(void*)`/`operator delete[](void*)`, but not the C++14
**sized** deletes. The compiler prefers the sized delete, so libstdc++'s
sized delete was called for malloc-backed blocks. (`CryMemoryManager.h`
contains the same block but it is dead code behind `#if defined(LINUX) && 0`.)

Fix: added `operator delete(void*, size_t)` and
`operator delete[](void*, size_t)` (with `noexcept`, part of the signature
since C++17) to `CryMemoryManager_impl.h`, paired with the existing
overrides. Verified: `libCryNetwork.so` now defines the sized deletes
(`T operator delete(void*, unsigned long)`) and the mismatch at
`VectorMap::insert` no longer occurs.

## Finding 2: alloc-dealloc-mismatch (operator new vs free) - ASAN-INTEGRATION ARTIFACT

Report (after Finding 1 was fixed):

```
ERROR: AddressSanitizer: alloc-dealloc-mismatch (operator new vs free)
    #0 free
    #1 CryModuleFree                                  (libCrySystem.so)
    #2 operator delete(void*, unsigned long)          (libCrySystem.so)
    #3 GetFilenameNoCase
    ...
allocated by thread T0 here:
    #0 operator new(unsigned long)                     (libasan)
    #1 std::__cxx11::basic_string<...>::_M_mutate      (libstdc++.so.6)
```

Evidence-based diagnosis: the memory is allocated *inside libstdc++.so*
(its own `std::string` code), where the `operator new` reference is
interposed by libasan because the executable links the ASan runtime (the
shader-parser TUs require it). The same string is destroyed in engine code
compiled without instrumentation, which calls the module-local sized delete
and therefore `CryModuleFree` -> `free`. Mixed instrumentation inside one
process makes the allocation and deallocation routes differ; this is an
ASan integration artifact, not an engine memory bug.

Options considered: (a) remove the module-local new/delete overrides - a
memory-architecture change out of scope; (b) remove the unconditional ASan
from the shader-parser TUs - re-exposes a latent documented UAF; (c) keep
the narrow `alloc_dealloc_mismatch=0` suppression. (c) is retained and is
now justified by the stacks above. In a fully instrumented build (ASan
preset) the same mixed-routing problem exists wherever module-local
overrides are used, so the suppression stays needed there too.

## Finding 3: clang-analyzer triage

- `CPUDetect.h` `GetPhysCPUAffinityMask`: out-of-bounds read for
  `iCPU > count` (unbounded loop + off-by-one guard). **Fixed**: bounded
  loop, `>=` guard, same results for valid indices.
- `CryPak.cpp:1523` use-after-free report: **false positive**. The
  `_smart_ptr` is AddRef'd by `std::set::insert`; only the pointer value is
  converted to an integer after the local pointer is released.
- `TypeInfo.cpp` size_t->int narrowing: **fixed** (`nPrefixLength`/`p`
  are now `size_t`).
- `strcpy` insecureAPI and dead-store reports: pre-existing hardening
  items, not memory-safety defects; left for a later pass.

## Known remaining findings (documented, not sanitizer artifacts)

- Particle-emitter SEGV during island level load (previous phases).
- `mfPostLoadFX` use-after-free family in the D3D shader path (mitigated
  by the ASan shader-TU workaround; root fix pending).
- `D3DXCompileShader` double-free (non-fatal) on level load.
- LeakSanitizer is disabled at runtime: the engine intentionally does not
  free all shutdown allocations; enabling LSan requires a leak baseline
  that does not exist yet.

## Teardown SIGSEGV - evidence

All SIGSEGV core dumps recorded during the gamescope smoke runs are from
`/usr/bin/gamescope` (`coredumpctl list`), not from `CrysisClient`; the
client logs a clean `LinuxInput/SDL Shutdown`. The teardown crash is in
the external gamescope process during X/Wayland shutdown after the client
is killed.

## Untested paths

UBSan and TSan full builds have not been run in this phase; the
multiplayer/island level-load paths have not been sanitizer-clean.
