# CPU detection (decompilation-derived)

Evidence: Ghidra 12.2 headless decompilation of the authorized
local `CrySystem.dll` (pristine backup), targeting the functions
that reference the `--- CPU detection ---` / `3DNow!` strings.
Artifacts in `analysis/decompilation/CrySystem-cpu-*` (refs TSV,
pseudo-C, disassembly for cross-checking):
`FUN_3650a7e0` (per-processor reporting loop) →
`FUN_3650a090` (per-CPU detection).

## Recovered behavior (inferred from pseudo-C + asm)

- Vendor matched on CPUID leaf 0 (EBX, EDX, ECX order):
  `AuthenticAMD` → enum 3, flags `0x1c`;
  `GenuineIntel` → enum 1, flags `0x18`; otherwise unknown
  (enum 0, family 15, model 0, stepping 0, flags 0).
- Family/model/stepping = leaf-1 EAX base nibbles (bits 11:8 /
  7:4 / 3:0); extended family/model fields are ignored.
- Caller-visible features decode the flags word: bit1 MMX,
  bit3 SSE, bit2 3DNow! — hence neither vendor path reports MMX
  and AMD always reports 3DNow! (quirks preserved deliberately).
- FPU shows “On-Chip” iff leaf-1 ECX bit 0 (vendor paths).
- Serial-number bytes are cleared on both vendor paths ⇒
  “not present”.

## Implementation

`cryoxide_core::cpu::detect_cpu_features(&CpuidLeaves)` is a pure
function of raw register values (no CPUID instruction in core, so
it is deterministic and unit-testable). The app samples native
CPUID (`__cpuid_count`) at startup and logs the result.

## Verification status

- Assembly cross-check: `OR [RBP+8],0x1c` (AMD) / `0x18` (Intel),
  vendor compares, nibble masks — matches pseudo-C.
- Runtime differential (this host, Ryzen 7 5800X): ours prints
  `vendor=Amd family=15 model=1 stepping=0 flags=0x1c
  mmx=false sse=true 3dnow=true fpu_on_chip=true`, matching the
  reference log fields exactly.
- Intel/unknown paths: synthetic-leaf tests only (no such hardware
  available here) — recorded as such in `analysis/functions.json`.
- Not replicated: brand-string filling (`FUN_3650a000`), fallback
  CPU-name model table, speed estimation, hyperthreading tail in
  the unknown-vendor path.
