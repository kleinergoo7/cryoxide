# SOURCE_MAP.md — reference source → CryOxide mapping

Mandatory source-first methodology (adopted 2026-12-15, ADR-13/14):
the CryENGINE2 SDK source is the **primary implementation
evidence**. For every subsystem: locate the source, analyze
algorithms/order/numerics/errors, map against our Rust, implement
from understood semantics (original Rust code — no verbatim copying
of proprietary source, no proprietary code at runtime), verify with
source-backed differentials/boundary/runtime tests, document
remaining discrepancies. Binaries/Ghidra/Unicorn/runtime checks
resolve version discrepancies (SDK snapshot is newer than the
1.1/1.2.6156 retail binaries) and missing code. Guessed constants
are forbidden where reliable evidence exists.

Machine-readable twin: `source_map.json` (keep in sync; the audit
script `tools/architecture_check.py` verifies both files exist and
every listed Rust path exists).

## Provenance

- Artifact: `/home/reng/Downloads/crysis1.7z` — 101,108,791 bytes,
  7z (LZMA2 solid), 19,265 files / 942 MB, internal timestamps
  2017-07-04. Extracted to `/mnt/hdd/Games/ce2sdk-work/` (outside
  the repo; never vendored).
- Contents: `SDK/CryENGINE2/Main/Code/{CryEngine,Crysis,CrysisWars,
  Warhead,Game,Sandbox,Tools,SDKs}` — full CE2 engine modules
  (Cry3DEngine, CryAction, CryAISystem, CryAnimation, CryCommon,
  CryEntitySystem, CryFont, CryInput, CryMovie, CryNetwork,
  CryPhysics, CryScriptSystem, CrySoundSystem, CrySystem,
  RenderDll), Crysis + Warhead + CrysisWars GameDlls, Sandbox2
  editor, tools, third-party SDKs. File counts: CryEngine 3,177;
  Crysis 473; CrysisWars 483; Warhead 476; Game 499; Sandbox 1,545;
  Tools 9,924; SDKs 2,680.
- Version posture: post-2007 SDK snapshot (includes Warhead/
  CrysisWars trees) — **newer than the retail 6156 binaries** our
  assets come from. Treat source as primary, but cross-check any
  constant that disagrees with asset/binary evidence and record
  the discrepancy (see VERIFICATION.md).
- License posture: tree carries per-file Crytek copyright headers
  and no top-level license file (third-party subtrees carry their
  own: zlib, Speex `COPYING`, FreeType, etc.). Permitted use in
  this project: **study semantics and reimplement originally**;
  no verbatim source/code copying into the repo, no proprietary
  code executed or shipped at runtime (existing GOAL constraint).
  File-format identifiers and factual constants (chunk layouts,
  tuning values) are treated as interoperability facts with
  citations, as before.

## Subsystem map (seed — enriched by the 2026-12-15 audits)

| SDK component | Rust home | Evidence/tests | Status | Next slice |
|---|---|---|---|---|
| `CryCommon/CryHeaders.h` CGF chunk enum + chunk descs | `cryoxide_core::cgf` | fleet differentials (24k+ chunks) | **done** (0x14/0x0E/0x18 resolved) | BoneMesh/Controller chunks still raw |
| `Cry3DEngine/CGF/CGFLoader.cpp` | `cryoxide_core::cgf` | stream/subset/material differentials | partial | `LoadPhysicsDataChunk` payload interpretation (serialized phys geom) |
| `Cry3DEngine/terrain*` + `I3DEngine.h STerrainInfo` | `cryoxide_core::heightmap` | Python heightmap oracle (exact walks, 4,800 samples) | matches; Q-HM-1 resolved | vegetation octree semantics vs `terrain_load` |
| `CryPhysics/pe_*.cpp`, `CryPhysics.h` | `cryoxide_core::physics` | Python physics oracle (3,320 states) | provisional (own integrator) | re-derive integrator/contact constants from source |
| `Crysis/GameDll/Actor.cpp` + `pe_player` | `cryoxide_core::sim` controller | Python controller oracle (1,020 ticks) | provisional constants | movement constants/integrator from source |
| `CryAction/FlowSystem/Nodes/*` (328 registered) | `cryoxide_core::flow` | synthetic graph tests + mission-edge execution | ~22 classes implemented | remaining pure-logic/math/entity nodes per audit |
| `Crysis/GameDll/Vehicle*.cpp` | `cryoxide_core::vehicle` | Python vehicle oracle (bicycle model) | provisional planar model | wheeled-vehicle model from source |
| `CryAnimation` (Chr/CAF/FK) | `cryoxide_core::cgf/anim` | Python anim oracle (401 records) | matches sampling/FK | blending rules from source (`CryCharInstance`) |
| `CryAISystem` perception/nav | `cryoxide_core::ai` | Python AI oracle (52 queries, 30 cases) | partial (own grid/A*) | perception radii/FOV + memory from source |
| `CrySoundSystem` + FSB3 in SDKs | `cryoxide_core::fsb/ogg`, app audio | decoders vs real banks; Vorbis lag-0 vs GStreamer | partial (IMA drift, MP2 synthesis missing) | FSB cluster decode exactness from source |
| `CrySystem` config/CVar/CPU | `cryoxide_core::config/cvar/cpu` | Game.log differential (CPU) | matches | — |
| `RenderDll` (D3D10) material/shader semantics | `cryoxide_app` materials | texture censuses, screenshot probes | provisional mapping | material parameter mapping from source |
| `CryInput` | app input glue | scripted-input sessions | provisional | input device semantics as needed |
| Sandbox2 editor formats | — | — | out of scope unless runtime-relevant | — |

## Rewrite policy ("from scratch, source-first")

The engine is rewritten subsystem-by-subsystem from SDK semantics
into the existing modular Rust/Bevy architecture — never by
discarding the working executable. Each slice: (1) read source,
(2) write/extend the independent oracle from the source formulas,
(3) implement in Rust, (4) differential + boundary + runtime
tests, (5) screenshot/replay verification, (6) checkpoint. A
subsystem is "source-derived" only when its constants and order
trace to cited SDK file:line (recorded in `analysis.rs`
`FUNCTION_STATUSES` / this map). Provisional implementations stay
labelled provisional in `KNOWN_ISSUES.md` until replaced.
