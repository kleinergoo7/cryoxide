# Asset formats

## Supported (own formats, tested)

### Level text (`assets/level1.txt`)
Line-oriented, `#` comments:
```text
spawn = x y z
box = minx miny minz maxx maxy maxz RRGGBB
```
Strict errors for unknown directives, duplicates, non-finite numbers,
inverted boxes, bad colors. Missing file → logged fallback layout in
the app (`cryoxide_app::level::default`); parse errors also fall back
with an stderr message (provisional, see `KNOWN_ISSUES.md`).

### Engine config (`config/engine.cfg`)
`key = value` lines; keys: `tick_rate_hz`, `seed`, `gravity`,
`ground_y`, `max_entities`, `player_accel`, `jump_velocity`,
`friction`. Unknown/duplicate/out-of-range keys are errors.
Canonical serialization round-trips bit-exactly.

### Terrain text (`assets/terrain1.txt`)
`origin` / `cell` / `width` / `depth` keys plus a `heights =` grid
(`depth` rows × `width` finite heights). Strict errors for missing or
duplicate keys, wrong counts, non-finite values, and dimensions
outside 2..=512. See `docs/terrain.md`.

### Snapshot / recording (`FPS1` / `FPSR`, v15)
Binary, little-endian, CRC-32 trailer. See `snapshot.rs` module docs
for the exact layout. Magics are format identifiers and are preserved
across the project rename; payload version bumps regenerate fixtures.

### Telemetry / analysis JSON
One-event-per-line JSON (`cryoxide_core::telemetry`) and evidence DB
JSON (`cryoxide_core::analysis`), deterministic field/key ordering.

## Not supported (no loader, no claims)

Proprietary game formats of any kind. Each future loader requires
authorized samples, a spec in this file, parser tests, fixtures, and
differential checks before a compatibility entry is added to
`COMPATIBILITY.md`.
