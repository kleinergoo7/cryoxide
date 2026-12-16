# SDK native-compile probe (2026-12-15)

Proves the CryENGINE2 SDK headers compile under modern g++ on
Linux with a minimal shim set, ahead of any per-module build work.

- `probe.cpp` — includes `<CryModuleDefs.h>` (eCryM_Physics),
  `<platform.h>`, `CryHeaders.h`; prints chunk-type constants,
  `sizeof` the three chunk descriptors this project reimplemented
  (Timing, MTL_NAME, MeshPhysicsData), and `iszero()` behaviour.
- `winbase.h` / `new.h` — MSVC-header shims force-included first
  (`-include winbase.h`), mirroring what the SDK's era Linux build
  (Project.mk / BinLinux) assumed from its toolchain environment.

Build:
  g++ -std=c++03 -fpermissive -DLINUX64 -include winbase.h \
      -I tools/sdk_probe \
      -I <sdk>/Code/CryEngine/CryCommon \
      -I <sdk>/Code/CryEngine/CryPhysics \
      tools/sdk_probe/probe.cpp -o probe

Status at capture: subsystem headers (CryHeaders/Cry_Math) parse;
remaining errors are confined to the platform-compat layer
(MultiThread interlocked intrinsics, `_heapchk`, `real` typedef
gating on `_CPU_SSE`, `int64` declaration order in
LinuxSpecific.h) — era-toolchain (GCC 3.2/4.x, MSVC) assumptions.
A full BinLinux engine build needs the SDK's Project.mk flow plus
compat fixups; that is out of scope for the Rust engine path,
whose build is verified separately (`cargo build --release
--workspace` + launched-binary screenshot).
