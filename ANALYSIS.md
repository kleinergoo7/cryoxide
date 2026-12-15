# ANALYSIS.md — findings and evidence

Methodology: `reverse-engineering-testing-guide.md` (preserved
unchanged at repo root). This file records what evidence exists, where
it lives, and what remains unknown. No behavioral equivalence with any
external title is claimed anywhere in this project without evidence.

### CGF/heightmap field hunt (2026-12-15)

- Wrote `analysis/decompilation/CryoxideXref.java` (bounded string-xref export:
  finds needles, lists references, decompiles containing functions + callers,
  max 12). Ghidra 12.2 headless on `Cry3DEngine.dll` (3,175 functions).
- `SBrushTypeChunk` is referenced only from `FUN_300816b0`; that function has
  no Ghidra-visible callers, no absolute pointer to it exists in the file
  (VA or RVA scan), and no direct `call` targets it - the chunk dispatch is
  runtime-indirect, so pinning the `0x0E` consumer needs a dedicated session
  (data-flow on the dispatch table or dynamic tracing), not more xref work.
- `MtlFlags` anchors the .mtl parser (`FUN_30109000`, `FUN_3010a4e0`), not the
  CGF material chunk reader; `SubMtl` has no direct string xref.
- CGF reader identified: `FUN_3000a9e0(statObj, path, flag)` is the actual
  file-loading entry (called from the pool wrapper and from the
  default-object error path). Its 946-line pseudo-C shows a record type at
  +8 and a 5-case switch at +0xa8 for type 2 - the chunk dispatch is not a
  simple type switch, so mapping it fully is the work of the next dedicated
  session (data-flow on the reader or dynamic tracing).
- CGF loader chain anchored by the ".cgf" string xref pass: `FUN_300b7850`
  = `I3DEngine::LoadStatObj` -> `FUN_300b0cf0` (stat-obj pool/cache wrapper,
  891 B) -> deeper chunk reader (not yet identified; each layer so far is a
  wrapper). Continuing requires a dedicated session with data-flow on the
  reader class or dynamic tracing.
- Mode-descriptor cluster located in the CURRENT CryRenderD3D10.dll by
  constant scan (0x280/0x1e0 co-occurrence) and decompiled:
  `0x3816e070..0x3816ecb0` (seeder-like `FUN_3816ea10`: defaults
  0x280/0x1e0/0x1c then client-rect override; adopt-like `FUN_3816eb10`:
  memset 0x5c, flag-gated field copies). The flag-to-field mapping differs
  from the stored reconstruction (e.g. flags offset 0x10 gates index 0xf,
  not 0x12), again consistent with a different binary revision and a
  different descriptor layout. An exact match to the reconstruction has not
  been found, so the Unicorn differential needs the original binary build or
  a re-derivation of the reconstruction from the current DLL.
- **SDK source adopted as primary evidence (2026-12-15, ADR-13):**
  `crysis1.7z` extracted to `/mnt/hdd/Games/ce2sdk-work` (CryENGINE2
  engine + Crysis/Warhead GameDll sources). Resolved from source:
  CGF chunk enum (`CryHeaders.h`: 0x0E=Timing, 0x18=MeshPhysicsData,
  material chunk `MTL_NAME_CHUNK_DESC_0800` with `sh_opacity` at
  +276 = Q-CGF-3), timing chunk `TIMING_CHUNK_DESC_0918` (Q-CGF-4),
  mesh physics header `MESH_PHYSICS_DATA_CHUNK_DESC_0800`, and the
  heightmap scale (`fHeightmapZRatio`, Q-HM-1). The stale-address
  Ghidra artifacts remain historical; function-level claims now
  cite SDK file:line where available.
- Fresh Ghidra analysis of the same extracted CryRenderD3D10.dll: 6,370 functions vs 5,596 in the stored TSV, with only 351 common addresses - the stored decompilation artifacts were made on a DIFFERENT binary revision. Function addresses in older reconstruction notes (e.g. `0x381c86c0`) are therefore stale; the adopt code is inlined inside FUN_381c8230 in the current binary. Re-generating the stored artifacts from the current DLL is required before further address-based RE. (The Rust ports remain independently oracle-tested, so their correctness does not depend on the stale addresses.)
- Unicorn 2.1.4 installed (user site) and a PE-mapping differential harness
  written (`tools/unicorn_diff.py`: maps CryRenderD3D10.dll at its own image
  base, private stack/scratch, cdecl call with a sentinel return, stubs the
  display-mode seeder). Finding: the documented adopt address `0x381c86c0`
  is MID-FUNCTION in the current Ghidra analysis (inside FUN_381c8230), so
  the harness target must be re-validated against the current function TSV
  before it can produce differential evidence; the harness now takes
  `--func/--seeder` for that.
- Disassembly scan for the material payload word at +276 (`0x114`): every
  `movss/mov 0x114(...)` hit is stack-relative (a local), none is a struct-field
  read of the CGF material payload, so the field cannot be pinned by
  displacement search either.
- Earlier probes: `Q-HM-1` word is not the terrain max height (decoded maxima
  1021.4 m island / 11.2 m fleet), and the material +276 word correlates with
  the word0 class but remains unpinned.

## Evidence inventory

| Kind | Artifact | Location |
|---|---|---|
| Independent test vectors | SplitMix64 outputs (Python reference), CRC-32 check value | `hash.rs`/`rng.rs` tests documented inline |
| Synthetic fixtures | Deterministic scenario run: snapshot, recording, replayed snapshot, telemetry, summary (seed 424242, 6 entities, 300 ticks, fingerprint `0x3f44345cbafa674d` (snapshot v15)) | `analysis/fixtures/sample.*` |
| Trace example | JSONL trace events derived from fixture telemetry shape | `analysis/traces/sample-trace.jsonl` |
| Function records | Guide-§24-shaped records for core functions, with statuses and unresolved items | `analysis/functions.json` |
| Static PE metadata | Headers/sections/import DLLs/cvar-like strings for 3 authorized local reference binaries (sha256-pinned) | `analysis/static-crysis-binaries.json` |
| Decompilation samples | Ghidra 12.2 headless function inventories + sampled pseudo-C (50 functions, inferred only) | `analysis/decompilation/` |
| Schemas | JSON schemas for function records and trace events | `analysis/schemas/` |
| Differential results | Replay PASS + diff IDENTICAL on fixtures; per-tick trajectory test in suite | `VERIFICATION.md` |

## Findings (this codebase, verified)

- Fixed-step partitioning is exact: whole-microsecond frame times sum
  to identical tick counts regardless of partitioning (`FixedClock`).
- Snapshot/recording corruptions (bit flips, truncation, bad magic,
  absurd counts) are rejected with typed errors, never panics
  (4000-case fuzz in integration tests; 2000 iterations via CLI).
- Gravity-sign mutation is detected by the trajectory/ground tests
  (see `VERIFICATION.md`).

## Static analysis of authorized local reference binaries (2026-12-13)

Method: Python PE-header/section parse + `objdump -p` import-DLL
listing + `strings -a` cvar-pattern extraction, recorded in
`analysis/static-crysis-binaries.json` (full sha256 per file).

| Binary | sha256 (prefix) | Sections | Import DLLs | Cvar-like strings |
|---|---|---|---|---|
| `Crysis64.exe` | `40092494833f…` | 6 | 4 (KERNEL32, USER32, SHELL32, MSVCR80) | 0 |
| `CrySystem.dll` (pristine backup) | `f54900b26170…` | 7 | 11 (incl. WININET, AVIFIL32) | 149 |
| `CryRenderD3D10.dll` | `5bf35593a54d…` | 8 | 9 (incl. `d3d10.dll`, `d3dx10_34.dll`) | 291 |

Decompilation (same day, after installing tooling): Ghidra 12.2
(`ghidra_12.2_PUBLIC`, sha256-verified download) with JDK 25
(`java-25-openjdk-devel`), run headlessly via `analyzeHeadless`
with the bounded export script in
`analysis/decompilation/CryoxideDecompile.java`. Results, stored
under `analysis/decompilation/`:

| Binary | Functions found | Sampled decompiled (pseudo-C) |
|---|---|---|
| `Crysis64.exe` | 32 | 16/16 ok |
| `CrySystem.dll` (pristine) | 5,375 | 17/17 ok |
| `CryRenderD3D10.dll` | 5,595 | 17/17 ok |

Sampled functions are recorded in `analysis/functions.json` with
status `static_analysis` and evidence `[decompiled, static]` —
i.e. **inferred only**: not yet cross-validated against assembly,
implemented, or tested (guide levels: L1 metadata → L2/L3 sampled
pseudo-C for those functions). Earlier radare2 attempts (5.9.8,
`aaa`/`pdc`) found no functions in the stub and produced no
pseudo-C; Ghidra headless succeeded on all three binaries.
Do not treat sampled pseudo-C as recovered original algorithms
without the cross-validation steps in `AGENTS.md`.

## Targeted decompilation: CrySystem CPU detection (2026-12-13)

Target: `FUN_3650a090` (per-CPU detection, 1858 bytes) called by
`FUN_3650a7e0` (per-processor reporting loop), located via string
references (`3DNow!`, `--- CPU detection ---`, `Processor %d:`) with
`analysis/decompilation/CryoxideTargeted.java`; inner function
decompiled by address with `CryoxideByAddr.java`. Artifacts:
`analysis/decompilation/CrySystem-cpu-refs.tsv`,
`CrySystem-cpu-targeted.c`, `CrySystem-cpu-targeted-asm.txt`,
`CrySystem-cpuinner-decompiled.c`, `CrySystem-cpuinner-asm.txt`.

Recovered semantics (pseudo-C, cross-checked in disassembly —
e.g. `OR dword ptr [RBP+8],0x1c` at `3650a0fc` for AMD, `0x18` at
`3650a20e` for Intel, CPUID leaf-0 EBX/EDX/ECX vendor compares):

- Vendor from leaf-0 EBX/EDX/ECX vs `AuthenticAMD` (enum 3,
  flags `0x1c`) / `GenuineIntel` (enum 1, flags `0x18`); unknown
  vendor falls back to family 15/model 0/stepping 0, flags 0.
- Family/model/stepping are leaf-1 EAX **base nibbles only**
  (bits 11:8 / 7:4 / 3:0); extended family/model ignored.
- Caller prints MMX from flags bit 1, SSE from bit 3, 3DNow! from
  bit 2 — so neither vendor path reports MMX and AMD always
  reports 3DNow! (original quirks, preserved deliberately).
- FPU "On-Chip" iff leaf-1 ECX bit 0; serial bytes cleared ⇒
  always “not present” on these paths.

Runtime cross-validation: on this host (Ryzen 7 5800X) the
reference log prints Family 15, Model 1, Stepping 0, MMX not
present, SSE present, 3DNow! present — exactly what the recovered
rules predict. Implemented as `cryoxide_core::cpu::detect_cpu_features`
(pure function of raw leaves) with synthetic-leaf tests for the
AMD/Intel/unknown paths; the app samples native CPUID at startup
and logs the same fields (runtime differential on AMD verified;
Intel/unknown synthetic only). Records: external functions =
`static_analysis` (inferred); our implementation =
`differential_passed` (see `analysis/functions.json`).

## Targeted decompilation: CryRenderD3D10 device creation (2026-12-13)

Targets found via string/xref exports (`CryRender-device*`,
`CryRender-devcreate*`, `CryRender-devcreatecallers*` in
`analysis/decompilation/`):

- `FUN_381c99b0` — loads system `d3d10.dll`/`dxgi.dll`, resolves
  `D3D10CreateDevice`/`CreateDXGIFactory` pointers; failure makes
  the wrapper return `E_FAIL (0x80004005)`.
- `FUN_381c9cf0` — wrapper inserting `Software = NULL` and
  forwarding adapter/driver-type/flags/stack args to
  `D3D10CreateDevice` (asm-verified register/stack forwarding;
  SDK/out slot provenance only partially resolved — recorded
  unresolved in `functions.json`).
- `FUN_381c4480` — main creation path: `EnumAdapters` by settings
  ordinal (failure → `0x80040905`), create device, enumerate
  outputs, create swapchain; callback errors map to
  `0x80040907`/`0x80040908`/`0x80040903`.
- `FUN_381c7d80` — fallback loop over driver types `[0, 1]`
  (hardware, then reference with null adapter).
- `FUN_381c0870` — error-code → message switch (`0x80040901`…
  `0x8004090a`), incl. remote-session and D3D9/D3D10 variants.

Implemented in Rust as pure planning semantics
(`cryoxide_core::device`): ordinal selection, driver-type
fallback order, error-code mapping, feature level `0x1000` /
SDK `0x3000` constants. Runtime cross-check: DXVK logs from the
reference game under Wine report feature level 10_0 on this
single RX 580 adapter, consistent with the plan for ordinal 0.
External functions remain *inferred* (`static_analysis`); our
planning function is *differential_passed* (synthetic + runtime
observations) — no actual D3D10CreateDevice call exists in core,
and no creation-oracle equivalence is claimed.

## Targeted decompilation: CrySystem CVar groups (2026-12-13)

Targets found via string references (`ConsoleVariableGroup`,
`REQUIRE_APP_RESTART`, `cheat protected`); artifacts in
`analysis/decompilation/CrySystem-cvar-*`:

- `FUN_36565c50` — flags→names dumper. Append order (asm
  `BT` tests in this sequence): bit9 `SAVEGAME, `, bit11
  `READONLY, `, bit8 `DUMPTODISK, `, bit12
  `REQUIRE_LEVEL_RELOAD, `, bit13 `REQUIRE_APP_RESTART, `,
  bit19 `RESTRICTEDMODE, `; trailing `", "` stripped.
- `FUN_36575aa0` — group insert/parse: group is `default`
  (case-insensitive) or numeric (`sscanf %d`, else
  “is no valid group”); duplicate keys report
  “specified mutliple times” (original spelling); non-default
  groups checked against the default group (“is not missing
  in default”).
- `FUN_36578020` — group verify/apply by type tag
  (1 int / 2 float / 3 string): typed compare of current vs
  default (exact, incl. float `==`), cheat-flag (bit1) error
  when a default-matching protected variable is present,
  strict mode (0) stops at first mismatch, other modes log
  diffs and apply.

Implemented as `cryoxide_core::cvar` (flag names, typed registry
with sscanf-style parsing, group parse/verify with the recovered
error strings). External functions recorded *inferred*
(`static_analysis`); ours *differential_passed* on synthetic
cases. Not replicated: RB-tree internals, filter-map exclusion
semantics (inferred from control flow), callback side effects.

## Targeted decompilation: CryRenderD3D10 swapchain desc (2026-12-13)

Targets found via the `Windowed` string and by address; artifacts
in `analysis/decompilation/CryRender-swapdesc*` (pseudo-C + asm):

- `FUN_381c5b90` — builds the 0x78-byte descriptor (header +
  28 payload words) and a 17-word companion struct. Defaults:
  payload[1]=1, [2]=0x16, [3]=2|0x50, [6]=0x15 (32-bit) / 0x16,
  [7]=1 or 2 (global), [10]=1, [14]=windowed arg, [16]=0x4d
  (0x4b when the mode-flag arg is nonzero), [19]=0x80000000.
  Settings overrides: +0x2b4/+0x2b8 width/height, +0x29c word 0,
  +0x2a8/+0x2a0 windowed forcing, +0x2bc–be refresh word 1/2/4,
  +0x2c4 word-19 mapping, +0x284 busy → `E_FAIL`. Quirk: the
  builder sets byte +0x2bf=1 at entry, so the 0x40/0x20 scanline
  arms are unreachable on this path (preserved, recorded).
- `FUN_381c9870` + `FUN_381c9680` — payload layout conversion
  (selector +0x298 == 10) and its format-code jump table
  (asm constants cross-checked, e.g. 0x15→0x1c, 0x4d→0x28).
- `FUN_380c8710` — ChangeResolution: width≥512, height≥300,
  depth snapped 16 (<24) / 32, unchanged-test over
  width/height/depth/fullscreen/refresh-id; fullscreen-16 zeroes
  the mode-flag field. Runtime cross-check: reference `Game.log`
  reports `1920x1080x32`, which normalizes to itself.
- `FUN_381c03d0` — backbuffer desc: mip/array = 1, usage 0,
  bind 0x40, RTV dimension 3 (5 when sample count > 1).
- `FUN_381bf9e0` — settings-block defaults (-1 sentinels at
  +0x298/29c/2a4/2ac/2b0/2c4) and factory-init result codes.

Implemented as `cryoxide_core::swapchain` (word-level plan,
converter, resolution normalization, backbuffer desc). External
functions *inferred*; ours *differential_passed* on synthetic
cases. Companion word 2 is never written by the reference on this
path (Rust zeroes it — recorded divergence, see KNOWN_ISSUES).

## Unresolved / not yet analyzed

- Sampled pseudo-C exists for 50 external functions (see above) but
  is **inferred only**: no cross-validation, Rust implementation, or
  differential testing of those semantics has happened yet;
  `analysis/functions.json` marks them `static_analysis` with
  `original_address` set, distinct from this project's own records
  (`original_address: null`, implemented/tested/verified statuses).
- No coverage measurement yet (`cargo llvm-cov` not installed) — branch
  coverage of `cryoxide_core` is unknown, not assumed.
- No symbolic/concolic execution, mutation-score campaign, or
  structural/binary comparison has been run. These are tracked as
  future verification work in `ROADMAP.md`/`TESTING.md`, not claimed.
- Exact shutdown behaviour of `cryoxide_app` under all exit paths
  (window close, SIGINT/SIGTERM) is only smoke-verified via timeout.

## How to add evidence

Follow `analysis/README.md`: add records with `EvidenceDb` validation,
keep traces JSONL-queryable, regenerate fixtures through
`cryoxide-headless`, and update `VERIFICATION.md` with the command and
numeric result. Preserve counterexamples/minimized failing inputs.
