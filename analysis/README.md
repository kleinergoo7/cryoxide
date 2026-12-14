# Analysis evidence

Machine-readable evidence storage (mini-goal 3), following the
reverse-engineering testing guide (§§2–4, §24).

- `schemas/function-record.schema.json` — per-function record shape
  (guide §24): identity, status, evidence kinds, source path,
  unresolved items.
- `schemas/trace-event.schema.json` — one dynamic trace event per line.
- `functions.json` — seed evidence DB for this project's own core
  functions (`original_address: null`; no external binary has been
  analyzed for reconstruction, and none is claimed).
- `traces/sample-trace.jsonl` — generated from
  `fixtures/sample.telemetry.jsonl` (event name → trace event).
- `fixtures/` — deterministic CLI artifacts (snapshot, recording,
  replayed snapshot, telemetry, summary) regenerated via
  `cryoxide-headless scenario` from `../config/engine.cfg`.

Types and validation live in `cryoxide_core::analysis`
(`FunctionRecord`, `TraceEvent`, `EvidenceDb`). Add evidence by
constructing records, validating them, and regenerating fixtures —
never by hand-editing binary fixtures.
