# Terrain subsystem

`cryoxide_core::terrain::Heightfield` — a regular grid over the XZ
plane with per-point heights, sampled bilinearly.

## Asset format (`assets/terrain1.txt`)

```text
origin = <x> <z>        # world position of grid point (0,0)
cell = <metres>         # spacing between grid points (> 0)
width = <points in x>   # >= 2
depth = <points in z>   # >= 2
heights =
<depth rows of <width> finite heights>
```

Strict parser: missing/duplicate keys, wrong counts, non-finite
values, and out-of-range dimensions are errors. `procedural_default()`
provides a deterministic analytic fallback (25×25, 2 m cells) used by
the app when no terrain file exists (logged).

## Queries

- `height_at(x, z) -> Option<f32>` — bilinear interpolation inside
  the grid domain, `None` outside.
- `normal_at(x, z) -> Option<Vec3>` — central differences of
  `height_at` (clamped at edges), normalized.

## Collision (in `Simulation::step`)

After substepped AABB/ramp movement and before the ground-plane
clamp, the surface under the entity centre is resolved:

- falling onto the surface, or walking uphill within `step_height`
  of the previous feet height → snap to surface, grounded
  (`Landed` event when falling onto it)
- walking downhill within `step_height` → snap down, stays grounded

Provisional limits (see `KNOWN_ISSUES.md`): point-sampled at the
entity centre, steep terrain faces are not side-blocked, no slope
velocity projection/friction adaptation, no streaming patches.

## Rendering (`cryoxide_app`)

The app builds a triangle mesh from the grid (positions, heightfield
normals, indices) with a PBR material; the flat ground box remains
as an underlay outside the terrain footprint.
