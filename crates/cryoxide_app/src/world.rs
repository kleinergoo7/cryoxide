//! World construction: static-world data, terrain/vegetation/
//! prop mesh builders, scene population (authoritative sim fill),
//! and static-scene entity spawning. Presentation reads sim
//! state; population writes only fresh `Simulation`s.

use bevy::prelude::*;
use cryoxide_bevy::SimWorld;
use cryoxide_core::ai::NavGrid;
use cryoxide_core::inventory::{AbilityKind, ItemKind};
use cryoxide_core::math::Vec3 as CoreVec3;
use cryoxide_core::sim::EntityId;
use cryoxide_core::terrain::Heightfield;
use crate::characters::{PosedChicken, cry_to_bevy_pos, cry_to_bevy_quat};
use crate::level::LevelData;
use crate::materials::{MaterialParams, WorldMaterials, NO_TEXTURE};
use crate::{CurrentScene, MAX_MISSION_PROPS, NAV_CELLS, NAV_ORIGIN, PlacedBrush, PlayerId,
    SceneKind, TerrainShift, WaterLevel, LodProp, brush_is_collision_proxy, enemy_config, enemy_specs,
    hidden_world_category, load_brush_colliders, load_solid_placements, scene_id_of,
    surface_y};
use crate::tex::make_image;
use crate::world_mesh;
use crate::prop_materials;

/// One resolved prop material (.mtl params + optional diffuse).
#[derive(Clone)]
pub(crate) struct PropMaterialDef {
    pub(crate) params: MaterialParams,
    pub(crate) texture: Option<(u32, u32, Vec<u8>)>,
    /// .mtl shader name; "Nodraw" subsets are not rendered.
    pub(crate) shader: String,
}

/// Mission-prop geometry grouped under one resolved prop material.
pub(crate) struct PropBucket {
    pub(crate) mesh: world_mesh::MeshData,
    /// Index into `StaticWorld::prop_materials`.
    pub(crate) material: usize,
}

/// Static world meshes for the Bevy renderer: a terrain grid from the
/// authoritative heightfield plus demo boxes (terrain material), every
/// placed brush (brush material) and bounded mission props — props
/// whose CGF material resolves through prop_materials are bucketed
/// per material; unresolved props land in `props` (flat vertex
/// color). Built once in `setup`; recorded ranges are diagnostics.
pub(crate) struct StaticWorld {
    /// Patch centre (Bevy XZ) the world was built around.
    pub(crate) centre: [f32; 2],
    pub(crate) terrain: world_mesh::MeshData,
    pub(crate) brushes: world_mesh::MeshData,
    pub(crate) props: world_mesh::MeshData,
    pub(crate) ranges: Vec<world_mesh::MeshRange>,
    /// Props with real `_lodN` sibling files: baked per-level meshes +
    /// world center (spawned as individually swapped entities).
    pub(crate) lod_props: Vec<LodPropMesh>,
    /// Per-material prop buckets (material-resolved props only).
    pub(crate) prop_buckets: Vec<PropBucket>,
    pub(crate) prop_materials: Vec<PropMaterialDef>,
    /// Island ocean surface quad at the water level (empty when no
    /// island terrain / no finite water level).
    pub(crate) ocean: world_mesh::MeshData,
    /// Merged ground-cover instances decoded from the heightmap
    /// vegetation tail, filtered to the terrain patch around the
    /// scene centre (empty on non-island scenes).
    pub(crate) veg_cover: world_mesh::MeshData,
    /// Index into `prop_materials` for `veg_cover`, or `NO_TEXTURE`.
    pub(crate) veg_material: usize,
    /// Typed vegetation instances (octree type-2 records) grouped
    /// by S1 type: merged mesh + material index per type.
    pub(crate) veg_objects: Vec<(world_mesh::MeshData, usize)>,
    /// Type-14 distance-cloud quads grouped by section-B material.
    pub(crate) clouds: Vec<(world_mesh::MeshData, usize)>,
    /// Raw decoded cover instances (Bevy pos + yaw) for streaming
    /// rebuilds, plus the cover geom + its material index.
    pub(crate) veg_cover_instances: Vec<([f32; 3], f32)>,
    pub(crate) veg_cover_geom: Option<(VegGeom, usize)>,
    /// Raw typed instances (type, Bevy pos, yaw, scale) and the
    /// per-type geoms (type, geom, material index).
    pub(crate) veg_typed_instances: Vec<(u8, [f32; 3], f32, f32)>,
    pub(crate) veg_type_geoms: Vec<(u8, VegGeom, usize)>,
    /// Static placement decals (octree type-9 records) grouped by
    /// section-B material: merged quads + material index.
    pub(crate) decals: Vec<(world_mesh::MeshData, usize)>,
    /// Static objects (octree type-1 records) grouped by
    /// (section-A model, section-B material): merged meshes +
    /// material index.
    pub(crate) static_objects: Vec<(world_mesh::MeshData, usize)>,
    /// Type-12 strip quads grouped by section-B material,
    /// aligned with `strip_groups`.
    pub(crate) strip_meshes: Vec<(world_mesh::MeshData, usize)>,
    /// Raw decoded octree records + group keys + geoms retained
    /// for terrain-stream rebuilds (moved into `VegStreamData`
    /// at spawn). Groups cover the whole island so streaming
    /// can fill entities that are empty in the initial patch.
    pub(crate) decal_records: Vec<cryoxide_core::heightmap::VegDecal>,
    pub(crate) decal_groups: Vec<u8>,
    pub(crate) static_records: Vec<cryoxide_core::heightmap::VegStaticObject>,
    pub(crate) static_geoms: Vec<((i32, i32), VegGeom, usize)>,
    pub(crate) strip_records: Vec<cryoxide_core::heightmap::VegStripPatch>,
    pub(crate) strip_groups: Vec<i32>,
    pub(crate) terrain_shift: f32,
}

/// One prop with baked LOD levels (level 0 first).
pub(crate) struct LodPropMesh {
    pub(crate) center: [f32; 3],
    pub(crate) levels: Vec<world_mesh::MeshData>,
    /// Index into `StaticWorld::prop_materials`, or `NO_TEXTURE`.
    pub(crate) material: usize,
}

type PropGeom = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u16>);

pub(crate) fn extract_prop_geom(objects: &cryoxide_core::pak::PakArchive, actual: &str) -> Option<PropGeom> {
    let data = objects.extract(actual).ok()?;
    let cgf = cryoxide_core::cgf::parse_cgf(&data).ok()?;
    Some((
        cgf.positions(&data).ok()?,
        cgf.normals(&data).ok()?,
        cgf.uvs(&data).unwrap_or_default(),
        cgf.indices(&data).ok()?,
    ))
}

/// Contiguous `_lod1`, `_lod2`, … sibling pak entries for a model
/// (case-insensitive via the lowercase index), stopping at the first gap.
pub(crate) fn lod_sibling_entries(index: &std::collections::HashMap<String, &str>, actual: &str) -> Vec<String> {
    let base = actual.strip_suffix(".cgf").or_else(|| actual.strip_suffix(".CGF")).unwrap_or(actual);
    let mut out = Vec::new();
    for n in 1..=3 {
        let key = format!("{base}_lod{n}.cgf").to_lowercase();
        match index.get(&key) {
            Some(entry) => out.push((*entry).to_string()),
            None => break,
        }
    }
    out
}


/// One terrain render patch: 257×257 samples at 8 m centred on
/// `center`, snapped to the heightfield's 8 m grid, plus the demo
/// level boxes. Rebuilt by the streaming system as the player
/// travels (the authoritative heightfield is always the full
/// island; this is presentation only).
pub(crate) fn build_terrain_patch(terrain: &Heightfield, level: &LevelData, center: [f32; 2]) -> world_mesh::MeshData {
    let mut terrain_data = world_mesh::MeshData::default();
    let (gw, gd) = (257usize, 257usize);
    let step = 8.0f32;
    let snap = |c: f32, origin: f32| -> f32 {
        origin + (((c - origin) / step).floor() - (gw as f32 / 2.0)) * step
    };
    let ox = snap(center[0], terrain.origin_x);
    let oz = snap(center[1], terrain.origin_z);
    let mut heights = Vec::with_capacity(gw * gd);
    for iz in 0..gd {
        for ix in 0..gw {
            heights.push(terrain.height_at(ox + ix as f32 * step, oz + iz as f32 * step).unwrap_or(0.0));
        }
    }
    let base = heights[0];
    for h in heights.iter_mut() {
        *h -= base;
    }
    // Near-white vertex tint: the authored grass diffuse is already
    // green; the previous [0.35, 0.55, 0.25] multiplied it down to a
    // flat dark wash (and was the only color when the uncompressed
    // DDS failed to decode).
    let (tpos, tnrm, mut tuv, tcol, ti) =
        world_mesh::grid_mesh_app(&heights, gw, gd, step, [0.92, 0.97, 0.88]);
    let offset = Vec3::new(ox, base, oz);
    terrain_data.positions.extend(tpos.iter().map(|p| [p[0] + offset.x, p[1] + offset.y, p[2] + offset.z]));
    terrain_data.normals.extend(tnrm);
    // Terrain keeps the world-XZ planar mapping (getWorldUV 0.125 scale).
    for (i, p) in terrain_data.positions.iter().enumerate() {
        tuv[i] = [p[0] * 0.125, p[2] * 0.125];
    }
    terrain_data.uvs.extend(tuv);
    terrain_data.colors.extend(tcol.iter().map(|c| [c[0], c[1], c[2], 1.0]));
    terrain_data.indices.extend(ti);
    // Demo level boxes (authoritative colliders live in setup).
    for b in &level.boxes {
        let color = [b.rgb.0 as f32 / 255.0, b.rgb.1 as f32 / 255.0, b.rgb.2 as f32 / 255.0];
        let (mn, mx) = (b.aabb.min, b.aabb.max);
        terrain_data.push_box(
            [(mn.x + mx.x) * 0.5, (mn.y + mx.y) * 0.5, (mn.z + mx.z) * 0.5],
            [(mx.x - mn.x) * 0.5, (mx.y - mn.y) * 0.5, (mx.z - mn.z) * 0.5],
            color,
            1.0,
        );
    }
    terrain_data
}

/// Patch half-extent (m) for vegetation placement filters; the
/// terrain patch is 257×257 @ 8 m (half ≈ 1028 m).
pub(crate) const VEG_PATCH_HALF: f32 = 1030.0;

/// Deterministic per-instance yaw (record rotation undecoded).
pub(crate) fn veg_hash_yaw(i: usize) -> f32 {
    ((i as u32).wrapping_mul(2654435761) % 628) as f32 / 100.0
}

/// Merge cover instances within ±VEG_PATCH_HALF of `centre`
/// (stride-capped at 6000) using `geom` at 1.5× presentation
/// scale. Used at startup and on terrain-stream rebuilds.
pub(crate) fn build_veg_cover_mesh(
    instances: &[([f32; 3], f32)],
    geom: &VegGeom,
    centre: [f32; 2],
) -> world_mesh::MeshData {
    let in_patch: Vec<&([f32; 3], f32)> = instances
        .iter()
        .filter(|(p, _)| (p[0] - centre[0]).abs() <= VEG_PATCH_HALF && (p[2] - centre[1]).abs() <= VEG_PATCH_HALF)
        .collect();
    let cap = std::env::var_os("CRYOXIDE_COVER_CAP")
        .and_then(|v| v.to_str().and_then(|s| s.parse::<usize>().ok()))
        .filter(|v| *v > 0)
        .unwrap_or(2000);
    let stride = (in_patch.len() / cap).max(1);
    let mut mesh = world_mesh::MeshData::default();
    for (p, yaw) in in_patch.iter().step_by(stride) {
        mesh.extend_transformed(
            &geom.positions,
            &geom.normals,
            &geom.uvs,
            &geom.indices,
            Quat::from_rotation_y(*yaw),
            Vec3::new(p[0], p[1], p[2]),
            Vec3::splat(1.5),
            [1.0, 1.0, 1.0, 1.0],
        );
    }
    mesh
}

/// Merge typed instances of one type within the patch
/// (stride-capped at 1200) using `geom` at authored scales.
pub(crate) fn build_veg_object_mesh(
    instances: &[(u8, [f32; 3], f32, f32)],
    geom: &VegGeom,
    centre: [f32; 2],
    type_idx: u8,
) -> world_mesh::MeshData {
    let in_patch: Vec<&(u8, [f32; 3], f32, f32)> = instances
        .iter()
        .filter(|(t, p, _, _)| {
            *t == type_idx
                && (p[0] - centre[0]).abs() <= VEG_PATCH_HALF
                && (p[2] - centre[1]).abs() <= VEG_PATCH_HALF
        })
        .collect();
    // Default 300/type (was 1200): at 1200 the merged typed
    // meshes dominated the shadow pass (measured +34% fps from
    // the reduction; override with CRYOXIDE_VEG_CAP).
    let cap = std::env::var_os("CRYOXIDE_VEG_CAP")
        .and_then(|v| v.to_str().and_then(|s| s.parse::<usize>().ok()))
        .filter(|v| *v > 0)
        .unwrap_or(300);
    let stride = (in_patch.len() / cap).max(1);
    let mut mesh = world_mesh::MeshData::default();
    for (_, p, yaw, scale) in in_patch.iter().step_by(stride) {
        mesh.extend_transformed(
            &geom.positions,
            &geom.normals,
            &geom.uvs,
            &geom.indices,
            Quat::from_rotation_y(*yaw),
            Vec3::new(p[0], p[1], p[2]),
            Vec3::splat(*scale),
            [1.0, 1.0, 1.0, 1.0],
        );
    }
    mesh
}

/// Merge type-9 decal quads of one material byte within
/// ±VEG_PATCH_HALF of `centre` (Bevy coords). Used at startup
/// and on terrain-stream rebuilds. Returns (mesh, placed).
pub(crate) fn build_decal_mesh(
    records: &[cryoxide_core::heightmap::VegDecal],
    centre: [f32; 2],
    terrain_shift: f32,
    mat_byte: u8,
) -> (world_mesh::MeshData, usize) {
    let to_bevy = |v: [f32; 3]| Vec3::new(v[0], v[2], -v[1]);
    let mut mesh = world_mesh::MeshData::default();
    let mut placed = 0usize;
    for d in records.iter().filter(|d| d.material_byte == mat_byte) {
        let c0 = to_bevy(d.center);
        if (c0.x - centre[0]).abs() > VEG_PATCH_HALF || (c0.z - centre[1]).abs() > VEG_PATCH_HALF {
            continue;
        }
        let c = Vec3::new(c0.x, c0.y - terrain_shift, c0.z);
        let r = to_bevy(d.right);
        let u = to_bevy(d.up);
        let n = to_bevy(d.normal).normalize_or_zero();
        let base = mesh.positions.len() as u32;
        for (sr, su) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = c + r * (sr * d.half[0]) + u * (su * d.half[1]);
            mesh.positions.push(p.to_array());
            mesh.normals.push(n.to_array());
            mesh.uvs.push([(sr + 1.0) * 0.5, (su + 1.0) * 0.5]);
            mesh.colors.push([1.0, 1.0, 1.0, 1.0]);
        }
        mesh.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        placed += 1;
    }
    (mesh, placed)
}

/// Merge type-1 static objects of one (model, material) pair
/// within the patch, transformed by each record's affine.
/// Returns (mesh, placed).
pub(crate) fn build_static_object_mesh(
    records: &[cryoxide_core::heightmap::VegStaticObject],
    geom: &VegGeom,
    centre: [f32; 2],
    terrain_shift: f32,
    model_idx: i32,
    material_idx: i32,
) -> (world_mesh::MeshData, usize) {
    let mut mesh = world_mesh::MeshData::default();
    let mut placed = 0usize;
    for o in records
        .iter()
        .filter(|o| o.model_idx == model_idx && o.material_idx == material_idx)
    {
        // CRYOXIDE_STATIC_DEBUG=1: statics close to the patch centre
        // (diagnosing a static object filling the in-game view).
        if std::env::var_os("CRYOXIDE_STATIC_DEBUG").is_some() {
            let (_, tr) = static_object_transform(o, terrain_shift);
            let dxz = ((tr.x - centre[0]).powi(2) + (tr.z - centre[1]).powi(2)).sqrt();
            if dxz < 40.0 {
                eprintln!(
                    "cryoxide: static object model {model_idx} mat {material_idx} at {dxz:.1} m from centre: pos ({:.1},{:.1},{:.1}) scale {:.2}",
                    tr.x, tr.y, tr.z, o.scale
                );
            }
        }
        let p = o.position;
        if (p[0] - centre[0]).abs() > VEG_PATCH_HALF || (-p[1] - centre[1]).abs() > VEG_PATCH_HALF {
            continue;
        }
        let (quat, translation) = static_object_transform(o, terrain_shift);
        mesh.extend_transformed(
            &geom.positions,
            &geom.normals,
            &geom.uvs,
            &geom.indices,
            quat,
            translation,
            Vec3::splat(o.scale),
            [1.0, 1.0, 1.0, 1.0],
        );
        placed += 1;
    }
    (mesh, placed)
}

/// Merge type-12 strip RIBBONS of one material within the
/// patch. Entry stream structure (verified island-wide on all
/// 24 records): alternating strand pairs = cross-sections,
/// every section after the first duplicated once (editor
/// triangle-strip join pattern). The non-degenerate triangles
/// of the strip over the raw stream are exactly the quads
/// between consecutive unique sections (differential-tested in
/// `strip_ribbon_matches_entry_strip`); this builds those
/// quads directly. UVs (u across × field99, v along × field103)
/// are the only provisional part. Returns (mesh, placed quads).
pub(crate) fn build_strip_mesh(
    strips: &[cryoxide_core::heightmap::VegStripPatch],
    centre: [f32; 2],
    terrain_shift: f32,
    material_idx: i32,
) -> (world_mesh::MeshData, usize) {
    let to_bevy = |e: [f32; 3]| Vec3::new(e[0], e[2] - terrain_shift + 0.05, -e[1]);
    let mut mesh = world_mesh::MeshData::default();
    let mut placed = 0usize;
    for s in strips.iter().filter(|s| s.material_idx == material_idx) {
        // Unique cross-sections: strand pairs, consecutive
        // duplicates dropped (exact copies in the file).
        let mut sections: Vec<(Vec3, Vec3)> = Vec::new();
        for pair in s.entries.chunks_exact(2) {
            let sec = (to_bevy(pair[0]), to_bevy(pair[1]));
            if sections.last() != Some(&sec) {
                sections.push(sec);
            }
        }
        let mut along = 0.0f32;
        for w in sections.windows(2) {
            let (a1, b1) = w[0];
            let (a2, b2) = w[1];
            let mid = (a1 + b1 + a2 + b2) * 0.25;
            along += ((a2 + b2) * 0.5 - (a1 + b1) * 0.5).length();
            if (mid.x - centre[0]).abs() > VEG_PATCH_HALF || (mid.z - centre[1]).abs() > VEG_PATCH_HALF {
                continue;
            }
            let n = (b1 - a1).cross(a2 - a1).normalize_or_zero();
            let n = if n.y < 0.0 { -n } else { n };
            let base = mesh.positions.len() as u32;
            for (p, u) in [(a1, 0.0), (b1, 1.0), (b2, 1.0), (a2, 0.0)] {
                mesh.positions.push(p.to_array());
                mesh.normals.push(n.to_array());
                mesh.uvs.push([u * s.field99, along * s.field103]);
                mesh.colors.push([1.0, 1.0, 1.0, 1.0]);
            }
            // Diagonal B_k–A_{k+1}: exactly the deduped stream's
            // triangle-strip triangulation (differential-tested).
            mesh.indices.extend([base, base + 1, base + 3, base + 1, base + 2, base + 3]);
            placed += 1;
        }
    }
    (mesh, placed)
}

/// Bevy transform for a type-1 static object. The record's
/// affine is CryEngine row-vector convention
/// (`w = t + Σ vᵢ·rowᵢ`, rows orthonormal × uniform scale);
/// under the CE→Bevy map L(x,y,z)=(x,z,−y) (det +1) with model
/// verts already Bevy-converted, the columns become
/// `[L(row0), L(row2), −L(row1)]`. Convention verified by
/// transformed-bbox == record-bbox differential (app test
/// `static_object_transform_matches_record_bbox`).
pub(crate) fn static_object_transform(o: &cryoxide_core::heightmap::VegStaticObject, terrain_shift: f32) -> (Quat, Vec3) {
    let l = |r: [f32; 3]| Vec3::new(r[0], r[2], -r[1]);
    let m = Mat3::from_cols(l(o.rotation_rows[0]), l(o.rotation_rows[2]), -l(o.rotation_rows[1]));
    let t = Vec3::new(o.position[0], o.position[2] - terrain_shift, -o.position[1]);
    (Quat::from_mat3(&m), t)
}

/// Nearest spawn offset with clearance from static placements and
/// from typed vegetation / ground cover (the Solid-derived spawn can
/// sit inside a rock or a bush). Static records are tested against
/// their world AABB expanded by 6 m; typed vegetation requires
/// horizontal distance >= max(1.5, 3.0*scale) m and cover >= 1.5 m.
/// Candidates: the origin then rings of 4..=128 m in 16 directions;
/// the eye is ground + 1.5 m. Returns the feet position snapped to
/// terrain + 0.5 m, or None when no candidate is clear or terrain is
/// unavailable.
pub(crate) fn suggest_clear_spawn(
    records: &[cryoxide_core::heightmap::VegStaticObject],
    typed: &[(u8, [f32; 3], f32, f32)],
    cover: &[([f32; 3], f32)],
    terrain: &Heightfield,
    terrain_shift: f32,
    water_y: f32,
    centre: [f32; 2],
) -> Option<[f32; 3]> {
    const CLEAR: f32 = 6.0;
    let mut candidates: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    for ring in 1..=32 {
        let d = ring as f32 * 4.0;
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 16.0;
            candidates.push((d * a.cos(), d * a.sin()));
        }
    }
    // World AABBs (CE space -> Bevy: (x, z - shift, -y)) expanded by
    // CLEAR: the placement origin alone underestimates a big rock.
    let boxes: Vec<([f32; 3], [f32; 3])> = records
        .iter()
        .map(|o| {
            let lo = [o.bbox_min[0], o.bbox_min[2] - terrain_shift, -o.bbox_max[1]];
            let hi = [o.bbox_max[0], o.bbox_max[2] - terrain_shift, -o.bbox_min[1]];
            ([lo[0].min(hi[0]), lo[1].min(hi[1]), lo[2].min(hi[2])],
             [lo[0].max(hi[0]), lo[1].max(hi[1]), lo[2].max(hi[2])])
        })
        .collect();
    let mut best: (f32, f32, f32) = (0.0, 0.0, f32::INFINITY);
    for (dx, dz) in candidates {
        let (x, z) = (centre[0] + dx, centre[1] + dz);
        let Some(ground) = terrain.height_at(x, z) else { continue };
        // Never spawn in the ocean/swim region.
        if water_y.is_finite() && ground + 0.5 < water_y + 0.3 {
            continue;
        }
        let eye = [x, ground + 1.5, z];
        // Signed distance outside the nearest box (negative = inside).
        let mut worst = f32::INFINITY;
        for (lo, hi) in &boxes {
            let mut out = f32::NEG_INFINITY;
            for k in 0..3 {
                out = out.max(lo[k] - eye[k]).max(eye[k] - hi[k]);
            }
            worst = worst.min(out);
        }
        if worst > best.2 {
            best = (dx, dz, worst);
        }
        // Canopies overhang their base, so the typed radius is
        // generous: max(2 m, 3x scale); cover 2 m.
        let veg_clear = typed.iter().all(|(_, q, _, sc)| {
            // Authored scale reaches 10x for large trees; cap its
            // contribution so the search stays feasible (a strict
            // 8..16 m radius left no candidate in the spawn valley).
            let r = (3.0 * sc).max(2.0);
            (q[0] - x).powi(2) + (q[2] - z).powi(2) >= r * r
        }) && cover
            .iter()
            .all(|(q, _)| (q[0] - x).powi(2) + (q[2] - z).powi(2) >= 2.0 * 2.0);
        if worst >= CLEAR && veg_clear {
            if std::env::var_os("CRYOXIDE_STATIC_DEBUG").is_some() {
                let d2 = |q: [f32; 3]| ((q[0] - x).powi(2) + (q[2] - z).powi(2)).sqrt();
                let nt = typed.iter().map(|(_, q, _, _)| d2(*q)).fold(f32::INFINITY, f32::min);
                let nc = cover.iter().map(|(q, _)| d2(*q)).fold(f32::INFINITY, f32::min);
                eprintln!(
                    "cryoxide: spawn clearance pick ({x:.1},{z:.1}): nearest typed {nt:.1} m, cover {nc:.1} m"
                );
            }
            return Some([x, ground + 0.5, z]);
        }
    }
    if std::env::var_os("CRYOXIDE_STATIC_DEBUG").is_some() {
        eprintln!(
            "cryoxide: no clear spawn within 128 m; best offset ({:.0},{:.0}) m, signed clearance {:.1} m, {} static boxes",
            best.0, best.1, best.2, boxes.len()
        );
    }
    None
}

pub(crate) fn build_world_meshes(
    terrain: &Heightfield,
    level: &LevelData,
    game_dir: &std::path::Path,
    terrain_shift: f32,
    mats: &WorldMaterials,
    center: [f32; 2],
    water_y: f32,
) -> StaticWorld {
    let mut ranges: Vec<world_mesh::MeshRange> = Vec::new();
    // Terrain patch (streamed around the player at runtime; see
    // stream_terrain_patch). Previously the patch was centred 512
    // cells from the origin and often missed the spawn entirely
    // (floating brushes over void in screenshots).
    let terrain_data = build_terrain_patch(terrain, level, center);
    if !terrain_data.indices.is_empty() {
        ranges.push(world_mesh::MeshRange {
            first_index: 0,
            index_count: terrain_data.indices.len() as u32,
            material: mats.terrain,
        });
    }

    // Brushes: all GUID-matched layer placements, transformed.
    let mut brushes = world_mesh::MeshData::default();
    let mut brush_materials: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut proxy_skipped = 0usize;
    let pak_path = game_dir.join("Levels/island/level.pak");
    if let Ok(pak) = cryoxide_core::pak::PakArchive::open_file(&pak_path) {
        let placements = load_solid_placements(game_dir);
        let mut by_guid: std::collections::HashMap<&str, &PlacedBrush> = std::collections::HashMap::new();
        for pl in &placements {
            by_guid.insert(pl.guid.as_str(), pl);
        }
        let mut names: Vec<String> = pak
            .entries()
            .iter()
            .filter(|e| e.name.starts_with("brush/") && e.name.to_lowercase().ends_with(".cgf"))
            .map(|e| e.name.clone())
            .collect();
        names.sort();
        for name in &names {
            let Some(guid) = name
                .rfind('{')
                .and_then(|st| name[st..].find('}').map(|e| name[st + 1..st + e].to_lowercase()))
            else {
                continue;
            };
            let Some(placed) = by_guid.get(guid.as_str()) else { continue };
            // Collision-proxy solids: colliders only (registered
            // separately from the same placements), never drawn —
            // the spawn point sits inside one, and its mesh filled
            // the whole view grey.
            if brush_is_collision_proxy(&placed.material) {
                proxy_skipped += 1;
                continue;
            }
            let Ok(data) = pak.extract(name) else { continue };
            let Ok(cgf) = cryoxide_core::cgf::parse_cgf(&data) else { continue };
            for m in cgf.material_names(&data).unwrap_or_default() {
                brush_materials.insert(m);
            }
            let (Ok(positions), Ok(indices_raw)) = (cgf.positions(&data), cgf.indices(&data)) else {
                continue;
            };
            let normals = cgf.normals(&data).unwrap_or_default();
            let uvs = cgf.uvs(&data).unwrap_or_default();
            let q = cry_to_bevy_quat(placed.rot);
            let rot = Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize();
            let pos = cry_to_bevy_pos(placed.pos);
            let translation = Vec3::new(pos[0], pos[1] - terrain_shift, pos[2]);
            let mapped: Vec<[f32; 3]> = positions.iter().map(|v| cry_to_bevy_pos(*v)).collect();
            let mapped_normals: Vec<[f32; 3]> =
                normals.iter().map(|n| cry_to_bevy_pos(*n)).collect();
            let range_start = brushes.indices.len() as u32;
            brushes.extend_transformed(
                &mapped,
                &mapped_normals,
                &uvs,
                &indices_raw.iter().map(|i| *i as u32).collect::<Vec<u32>>(),
                rot,
                translation,
                Vec3::ONE,
                // Mid grey-brown: at [0.55, 0.5, 0.45] sunlit brush
                // faces blew out to near-white against the terrain.
                [0.24, 0.23, 0.21, 1.0],
            );
            if brushes.indices.len() as u32 > range_start {
                ranges.push(world_mesh::MeshRange {
                    first_index: range_start,
                    index_count: brushes.indices.len() as u32 - range_start,
                    material: mats.brush,
                });
            }
        }
    }
    eprintln!("cryoxide: brush materials: {} distinct {}", brush_materials.len(),
        brush_materials.iter().take(6).cloned().collect::<Vec<_>>().join(", "));
    eprintln!("cryoxide: skipped {} collision-proxy brushes (collision only, not rendered)", proxy_skipped);

    // Mission props (static archetype-resolved models, bounded).
    // Props are split per CGF MeshSubset: each subset's MatID
    // resolves through effective_material_names → .mtl + diffuse
    // (prop_materials) and lands in that material's bucket;
    // unresolved subsets/props stay in the merged flat
    // vertex-color mesh. Models without valid subset data
    // (empty/out-of-range) fall back to whole-prop first-material
    // resolution; LOD props use their first subset's material.
    // Distinct-textured-material budget: 160.
    let mut props = world_mesh::MeshData::default();
    let mut lod_props: Vec<LodPropMesh> = Vec::new();
    let mut prop_buckets: Vec<PropBucket> = Vec::new();
    let mut prop_materials: Vec<PropMaterialDef> = Vec::new();
    let mut veg_cover = world_mesh::MeshData::default();
    let mut veg_material_idx = NO_TEXTURE;
    let mut veg_objects: Vec<(world_mesh::MeshData, usize)> = Vec::new();
    let mut clouds: Vec<(world_mesh::MeshData, usize)> = Vec::new();
    let mut veg_cover_instances: Vec<([f32; 3], f32)> = Vec::new();
    let mut veg_cover_geom: Option<(VegGeom, usize)> = None;
    let mut veg_typed_instances: Vec<(u8, [f32; 3], f32, f32)> = Vec::new();
    let mut veg_type_geoms: Vec<(u8, VegGeom, usize)> = Vec::new();
    let mut decals: Vec<(world_mesh::MeshData, usize)> = Vec::new();
    let mut static_objects: Vec<(world_mesh::MeshData, usize)> = Vec::new();
    let mut strip_meshes: Vec<(world_mesh::MeshData, usize)> = Vec::new();
    let mut decal_records: Vec<cryoxide_core::heightmap::VegDecal> = Vec::new();
    let mut decal_groups: Vec<u8> = Vec::new();
    let mut static_records: Vec<cryoxide_core::heightmap::VegStaticObject> = Vec::new();
    let mut static_geoms: Vec<((i32, i32), VegGeom, usize)> = Vec::new();
    let mut strip_records: Vec<cryoxide_core::heightmap::VegStripPatch> = Vec::new();
    let mut strip_groups: Vec<i32> = Vec::new();
    if let Ok(gd) = cryoxide_core::pak::PakArchive::open_file(&game_dir.join("GameData.pak")) {
        let mut protos = Vec::new();
        for entry in gd.entries() {
            let n = &entry.name;
            if n.starts_with("Libs/EntityArchetypes/") && n.ends_with(".xml") {
                if let Ok(data) = gd.extract(n) {
                    let stem = n.rsplit('/').next().unwrap_or(n).trim_end_matches(".xml");
                    if let Ok(mut pr) = cryoxide_core::level::parse_archetype_library(&String::from_utf8_lossy(&data), stem) {
                        protos.append(&mut pr);
                    }
                }
            }
        }
        if let (Ok(level_pak), Ok(objects)) = (
            cryoxide_core::pak::PakArchive::open_file(&pak_path),
            cryoxide_core::pak::PakArchive::open_file(&game_dir.join("Objects.pak")),
        ) {
            if let Ok(mission) = level_pak.extract("mission_mission0.xml") {
                if let Ok(entities) = cryoxide_core::level::parse_mission_entities(&String::from_utf8_lossy(&mission)) {
                    let index: std::collections::HashMap<String, &str> = objects
                        .entries()
                        .iter()
                        .map(|e| (e.name.to_lowercase(), e.name.as_str()))
                        .collect();
                    let mut resolver = prop_materials::PropMaterialResolver::new(game_dir);
                    let mut mat_by_name: std::collections::HashMap<String, usize> =
                        std::collections::HashMap::new();
                    let mut bucket_pos: std::collections::HashMap<usize, usize> =
                        std::collections::HashMap::new();
                    let mut textured_materials = 0usize;
                    let mut skipped_nodraw = 0usize;
                    let mut cache: std::collections::HashMap<String, Option<(Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u16>, Vec<String>, Vec<cryoxide_core::cgf::MeshSubset>, Option<String>)>> =
                        std::collections::HashMap::new();
                    let mut added = 0usize;
                    for ent in &entities {
                        if added >= MAX_MISSION_PROPS {
                            break;
                        }
                        let archetype_model = ent
                            .archetype
                            .as_deref()
                            .and_then(|a| cryoxide_core::level::resolve_archetype(&protos, a))
                            .and_then(|pr| pr.model.as_deref());
                        let Some(model) = ent.effective_model(archetype_model) else { continue };
                        let model = model.to_string();
                        let geom = cache
                            .entry(model.clone())
                            .or_insert_with(|| {
                                let actual = index.get(&model.to_lowercase())?;
                                let data = objects.extract(actual).ok()?;
                                let cgf = cryoxide_core::cgf::parse_cgf(&data).ok()?;
                                Some((
                                    cgf.positions(&data).ok()?,
                                    cgf.normals(&data).ok()?,
                                    cgf.uvs(&data).unwrap_or_default(),
                                    cgf.indices(&data).ok()?,
                                    cgf.effective_material_names(&data).unwrap_or_default(),
                                    cgf.subsets(&data).unwrap_or_default(),
                                    cgf.materials(&data).ok().and_then(|ms| {
                                        ms.iter().find(|m| m.word0 == 1).map(|m| m.name.clone())
                                    }),
                                ))
                            })
                            .clone();
                        let Some((positions, normals, uvs, indices_raw, eff_mats, subsets, root_material)) = geom else { continue };
                        // Shared dedupe/budget/push for a resolved
                        // material under `key`. Budget counts
                        // TEXTURED materials only (160: measured
                        // island demand is 148 distinct textured
                        // materials; the earlier 96 cap rejected
                        // ~50k verts of props to the grey bucket).
                        // Untextured resolutions still contribute
                        // .mtl tint/specular params and are cheap.
                        macro_rules! record_material {
                            ($key:expr, $data:expr) => {{
                                let key: String = $key;
                                if let Some(&i) = mat_by_name.get(&key) {
                                    i
                                } else {
                                    match $data {
                                        Some(d) if !(d.texture.is_some() && textured_materials >= 160) => {
                                            if d.texture.is_some() {
                                                textured_materials += 1;
                                            }
                                            let i = prop_materials.len();
                                            prop_materials.push(PropMaterialDef {
                                                params: MaterialParams {
                                                    diffuse: d.diffuse,
                                                    specular: d.specular,
                                                    emissive: d.emissive,
                                                    opacity: d.opacity,
                                                    shininess: d.shininess,
                                                },
                                                texture: d.texture,
                                                shader: d.shader,
                                            });
                                            mat_by_name.insert(key, i);
                                            i
                                        }
                                        _ => {
                                            mat_by_name.insert(key, NO_TEXTURE);
                                            NO_TEXTURE
                                        }
                                    }
                                }
                            }};
                        }
                        // Whole-prop fallback material (first
                        // effective material / library root when the
                        // model has one): used by LOD props and by
                        // models without valid subset data.
                        let mat_idx = {
                            let model_entry = index.get(&model.to_lowercase()).copied().unwrap_or("");
                            // Root-first: eff[0] is a bare child name
                            // for library models and does not resolve
                            // as a file; the root name does.
                            let fallback_name = root_material
                                .as_deref()
                                .or_else(|| eff_mats.first().map(|s| s.as_str()));
                            match fallback_name {
                                Some(name) if !name.is_empty() => {
                                    let key = name.to_lowercase();
                                    if mat_by_name.contains_key(&key) {
                                        mat_by_name[&key]
                                    } else {
                                        let d = resolver.resolve(name, model_entry);
                                        record_material!(key, d)
                                    }
                                }
                                _ => NO_TEXTURE,
                            }
                        };
                        // Per-subset material indices, resolved up
                        // front. Library models resolve through
                        // resolve_sub(root, child); others by the
                        // subset's direct material name.
                        let subsets_valid = !subsets.is_empty()
                            && subsets.iter().all(|s| {
                                s.first_index
                                    .checked_add(s.num_indices)
                                    .is_some_and(|e| e as usize <= indices_raw.len())
                                    && s.first_vertex
                                        .checked_add(s.num_vertices)
                                        .is_some_and(|e| e as usize <= positions.len())
                            });
                        let subset_mats: Vec<usize> = if subsets_valid {
                            let model_entry = index.get(&model.to_lowercase()).copied().unwrap_or("");
                            subsets
                                .iter()
                                .map(|s| {
                                    let sub_name = eff_mats.get(s.material_id as usize);
                                    match (&root_material, sub_name) {
                                        (Some(root), Some(sub)) if !sub.is_empty() => {
                                            let key = format!("{root}#{sub}").to_lowercase();
                                            if mat_by_name.contains_key(&key) {
                                                mat_by_name[&key]
                                            } else {
                                                let d = resolver.resolve_sub(root, sub, model_entry);
                                                record_material!(key, d)
                                            }
                                        }
                                        (_, Some(name)) if !name.is_empty() => {
                                            let key = name.to_lowercase();
                                            if mat_by_name.contains_key(&key) {
                                                mat_by_name[&key]
                                            } else {
                                                let d = resolver.resolve(name, model_entry);
                                                record_material!(key, d)
                                            }
                                        }
                                        // Empty/missing submaterial name:
                                        // fall back to the library root.
                                        (Some(root), _) => {
                                            let d = resolver.resolve_sub(root, "", model_entry);
                                            record_material!(root.to_lowercase(), d)
                                        }
                                        _ => NO_TEXTURE,
                                    }
                                })
                                .collect()
                        } else {
                            Vec::new()
                        };
                        // White vertex color only under a real
                        // texture (params tint + texels carry the
                        // look); untextured resolved materials keep
                        // the grey multiplier so 1,1,1-tinted .mtl
                        // props do not blow out to pure white.
                        let vcolor_for = |idx: usize, mats: &[PropMaterialDef]| -> [f32; 4] {
                            if idx != NO_TEXTURE && mats[idx].texture.is_some() {
                                [1.0, 1.0, 1.0, 1.0]
                            } else {
                                [0.62, 0.58, 0.52, 1.0]
                            }
                        };
                        let vcolor = vcolor_for(mat_idx, &prop_materials);
                        let rot = ent
                            .rot
                            .map(cry_to_bevy_quat)
                            .map(|q| Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize())
                            .unwrap_or(Quat::IDENTITY);
                        let pos = cry_to_bevy_pos(ent.pos);
                        let translation = Vec3::new(pos[0], pos[1] - terrain_shift, pos[2]);
                        let scale = ent.scale.map(|sc| Vec3::new(sc[0], sc[2], sc[1])).unwrap_or(Vec3::ONE);
                        let mapped: Vec<[f32; 3]> = positions.iter().map(|v| cry_to_bevy_pos(*v)).collect();
                        let mapped_normals: Vec<[f32; 3]> =
                            normals.iter().map(|n| cry_to_bevy_pos(*n)).collect();
                        // Props with real _lodN siblings become individually
                        // distance-swapped entities instead of merged geometry.
                        let siblings = index
                            .get(&model.to_lowercase())
                            .map(|actual| lod_sibling_entries(&index, actual))
                            .unwrap_or_default();
                        if !siblings.is_empty() {
                            let bake = |geom: &PropGeom| {
                                let mut d = world_mesh::MeshData::default();
                                let mp: Vec<[f32; 3]> = geom.0.iter().map(|v| cry_to_bevy_pos(*v)).collect();
                                let mn: Vec<[f32; 3]> = geom.1.iter().map(|v| cry_to_bevy_pos(*v)).collect();
                                d.extend_transformed(
                                    &mp,
                                    &mn,
                                    &geom.2,
                                    &geom.3.iter().map(|i| *i as u32).collect::<Vec<u32>>(),
                                    rot,
                                    translation,
                                    scale,
                                    vcolor,
                                );
                                d
                            };
                            let base_geom: PropGeom = (positions.clone(), normals.clone(), uvs.clone(), indices_raw.clone());
                            let mut levels = vec![bake(&base_geom)];
                            for sib in &siblings {
                                match extract_prop_geom(&objects, sib) {
                                    Some(g) => levels.push(bake(&g)),
                                    None => break,
                                }
                            }
                            if levels.len() >= 2 {
                                let nodraw = mat_idx != NO_TEXTURE
                                    && prop_materials[mat_idx]
                                        .shader
                                        .eq_ignore_ascii_case("nodraw");
                                if nodraw {
                                    skipped_nodraw += 1;
                                } else {
                                    lod_props.push(LodPropMesh {
                                        center: [translation.x, translation.y, translation.z],
                                        levels,
                                        material: mat_idx,
                                    });
                                }
                                added += 1;
                                continue;
                            }
                        }
                        let idx_u32: Vec<u32> = indices_raw.iter().map(|i| *i as u32).collect();
                        // (material index, index slice, vertex color)
                        // spans to emit: per-subset when valid,
                        // else one whole-prop span.
                        let spans: Vec<(usize, std::ops::Range<usize>)> = if subsets_valid {
                            subsets
                                .iter()
                                .zip(&subset_mats)
                                .map(|(s, &mi)| {
                                    (
                                        mi,
                                        s.first_index as usize
                                            ..(s.first_index + s.num_indices) as usize,
                                    )
                                })
                                .collect()
                        } else {
                            vec![(mat_idx, 0..idx_u32.len())]
                        };
                        for (mi, range) in spans {
                            // Nodraw proxy/collision subsets are
                            // collision geometry, not visible
                            // geometry — skip them entirely.
                            if mi != NO_TEXTURE
                                && prop_materials[mi]
                                    .shader
                                    .eq_ignore_ascii_case("nodraw")
                            {
                                skipped_nodraw += 1;
                                continue;
                            }
                            let color = vcolor_for(mi, &prop_materials);
                            let slice = &idx_u32[range];
                            if mi == NO_TEXTURE {
                                let range_start = props.indices.len() as u32;
                                props.extend_transformed(
                                    &mapped,
                                    &mapped_normals,
                                    &uvs,
                                    slice,
                                    rot,
                                    translation,
                                    scale,
                                    color,
                                );
                                if props.indices.len() as u32 > range_start {
                                    ranges.push(world_mesh::MeshRange {
                                        first_index: range_start,
                                        index_count: props.indices.len() as u32 - range_start,
                                        material: mats.terrain,
                                    });
                                }
                            } else {
                                let pos = *bucket_pos.entry(mi).or_insert_with(|| {
                                    prop_buckets.push(PropBucket {
                                        mesh: world_mesh::MeshData::default(),
                                        material: mi,
                                    });
                                    prop_buckets.len() - 1
                                });
                                prop_buckets[pos].mesh.extend_transformed(
                                    &mapped,
                                    &mapped_normals,
                                    &uvs,
                                    slice,
                                    rot,
                                    translation,
                                    scale,
                                    color,
                                );
                            }
                        }
                        added += 1;
                    }
                    eprintln!(
                        "cryoxide: prop material resolution: {} (skipped {} nodraw spans)",
                        resolver.stats_summary(),
                        skipped_nodraw
                    );
                    // Ground-cover vegetation decoded from the
                    // heightmap tail (real instance positions;
                    // ground-cover model named by the header
                    // vegetation layer). Filtered to the terrain
                    // patch around `center`, stride-capped.
                    if let Ok(hm) = level_pak.extract("terrain/heightmap.dat") {
                        if let (Ok(header), Ok(sections)) = (
                            cryoxide_core::heightmap::parse_heightmap_header(&hm),
                            cryoxide_core::heightmap::parse_heightmap_sections(&hm),
                        ) {
                            let end = cryoxide_core::heightmap::after_b_stream_end(&hm, sections.after_b_offset);
                            let extent = header.heightmap_size as f32 * header.unit_size as f32;
                            let insts = cryoxide_core::heightmap::vegetation_instances(&hm[end..], extent);
                            // Bevy-converted instance list retained
                            // for streaming rebuilds (yaw hashed once
                            // from the global index, stable).
                            veg_cover_instances = insts
                                .iter()
                                .enumerate()
                                .map(|(i, p)| {
                                    (
                                        [p.position[0], p.position[2] - terrain_shift, -p.position[1]],
                                        veg_hash_yaw(i),
                                    )
                                })
                                .collect();
                            let model_name = header.vegetation_layer.clone();
                            if !model_name.is_empty() {
                                let actual = index
                                    .get(&model_name.to_lowercase())
                                    .copied()
                                    .unwrap_or("");
                                if let Some((geom, def)) = load_vegetation_model(&objects, &mut resolver, actual) {
                                    if let Some(d) = def {
                                        if !(d.texture.is_some() && textured_materials >= 160) {
                                            veg_material_idx = prop_materials.len();
                                            prop_materials.push(d);
                                        }
                                    }
                                    veg_cover = build_veg_cover_mesh(&veg_cover_instances, &geom, center);
                                    let placed = if geom.positions.is_empty() {
                                        0
                                    } else {
                                        veg_cover.positions.len() / geom.positions.len()
                                    };
                                    eprintln!(
                                        "cryoxide: vegetation cover: {} placed in patch ({} island-wide decoded, model {})",
                                        placed,
                                        insts.len(),
                                        actual
                                    );
                                    veg_cover_geom = Some((geom, veg_material_idx));
                                }
                            }
                            // Typed vegetation instances from the
                            // octree stream (type-2 records grouped
                            // by S1 type index, real per-type models,
                            // authored scale; yaw from a deterministic
                            // hash — record yaw field undecoded).
                            if let Some(oct_insts) =
                                cryoxide_core::heightmap::vegetation_octree_instances(&hm[end..])
                            {
                                // Retain ALL decoded instances in Bevy
                                // coords for streaming rebuilds; patch
                                // filtering happens in the mesh builders.
                                veg_typed_instances = oct_insts
                                    .iter()
                                    .enumerate()
                                    .map(|(i, inst)| {
                                        (
                                            inst.type_idx,
                                            [
                                                inst.position[0],
                                                inst.position[2] - terrain_shift,
                                                -inst.position[1],
                                            ],
                                            veg_hash_yaw(i),
                                            inst.scale.clamp(0.15, 5.0),
                                        )
                                    })
                                    .collect();
                                let mut counts: std::collections::HashMap<u8, usize> =
                                    std::collections::HashMap::new();
                                for (t, p, _, _) in &veg_typed_instances {
                                    if (p[0] - center[0]).abs() <= VEG_PATCH_HALF
                                        && (p[2] - center[1]).abs() <= VEG_PATCH_HALF
                                    {
                                        *counts.entry(*t).or_default() += 1;
                                    }
                                }
                                let mut type_list: Vec<(u8, usize)> = counts.into_iter().collect();
                                type_list.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
                                let mut placed_total = 0usize;
                                for (type_idx, _) in type_list.into_iter().take(24) {
                                    let Some(rec) = sections.s1.get(type_idx as usize) else { continue };
                                    if rec.name.is_empty() {
                                        continue;
                                    }
                                    let Some(&actual) = index.get(&rec.name.to_lowercase()) else { continue };
                                    let Some((geom, def)) =
                                        load_vegetation_model(&objects, &mut resolver, actual)
                                    else {
                                        continue;
                                    };
                                    let mut mat_idx = NO_TEXTURE;
                                    if let Some(d) = def {
                                        if !(d.texture.is_some() && textured_materials >= 160) {
                                            if d.texture.is_some() {
                                                textured_materials += 1;
                                            }
                                            mat_idx = prop_materials.len();
                                            prop_materials.push(d);
                                        }
                                    }
                                    let mesh = build_veg_object_mesh(
                                        &veg_typed_instances, &geom, center, type_idx,
                                    );
                                    if !geom.positions.is_empty() {
                                        placed_total += mesh.positions.len() / geom.positions.len();
                                    }
                                    veg_type_geoms.push((type_idx, geom, mat_idx));
                                    veg_objects.push((mesh, mat_idx));
                                }
                                eprintln!(
                                    "cryoxide: typed vegetation: {} placed ({} types, {} island-wide decoded)",
                                    placed_total,
                                    veg_objects.len(),
                                    oct_insts.len()
                                );
                            }
                            // Type-14 distance clouds: flat quads
                            // stretched between the record's two
                            // positions (provisional presentation;
                            // the engine billboards them).
                            if let Some(oct_start) =
                                cryoxide_core::heightmap::vegetation_octree_start(&hm[end..])
                            {
                                let cloud_recs =
                                    cryoxide_core::heightmap::vegetation_clouds(&hm[end..], oct_start);
                                let mut by_mat: std::collections::BTreeMap<i32, Vec<usize>> =
                                    std::collections::BTreeMap::new();
                                for (i, c) in cloud_recs.iter().enumerate() {
                                    by_mat.entry(c.material_idx).or_default().push(i);
                                }
                                let mut cloud_placed = 0usize;
                                for (b_idx, idxs) in by_mat {
                                    let Some(rec) =
                                        sections.b_records.get(b_idx.max(0) as usize)
                                    else {
                                        continue;
                                    };
                                    let Some(d) = resolver.resolve(&rec.name, "") else {
                                        continue;
                                    };
                                    // Cap reached: keep the group with
                                    // the flat fallback material rather
                                    // than dropping it (typed layers
                                    // now legitimately consume budget).
                                    let mut mat_idx = NO_TEXTURE;
                                    if !(d.texture.is_some() && textured_materials >= 160) {
                                        if d.texture.is_some() {
                                            textured_materials += 1;
                                        }
                                        mat_idx = prop_materials.len();
                                        prop_materials.push(PropMaterialDef {
                                            params: MaterialParams {
                                                diffuse: d.diffuse,
                                                specular: d.specular,
                                                emissive: d.emissive,
                                                opacity: d.opacity,
                                                shininess: d.shininess,
                                            },
                                            texture: d.texture,
                                            shader: d.shader,
                                        });
                                    }
                                    let mut mesh = world_mesh::MeshData::default();
                                    for &i in &idxs {
                                        let c = &cloud_recs[i];
                                        let a = Vec3::new(c.a[0], c.a[2] - terrain_shift, -c.a[1]);
                                        let b = Vec3::new(c.b[0], c.b[2] - terrain_shift, -c.b[1]);
                                        let mid = (a + b) * 0.5;
                                        let axis3 = b - a;
                                        let horiz = Vec3::new(axis3.x, 0.0, axis3.z);
                                        let hlen = horiz.length();
                                        if hlen < 1.0 {
                                            continue;
                                        }
                                        let axis = horiz / hlen;
                                        let side = Vec3::new(-axis.z, 0.0, axis.x);
                                        let hl = axis3.length() * 0.5;
                                        let hw = hl * 0.35;
                                        let base = mesh.positions.len() as u32;
                                        for (sa, ss) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                                            let p = mid + axis * (sa * hl) + side * (ss * hw);
                                            mesh.positions.push(p.to_array());
                                            mesh.normals.push([0.0, 1.0, 0.0]);
                                            mesh.uvs.push([(sa + 1.0) * 0.5, (ss + 1.0) * 0.5]);
                                            mesh.colors.push([1.0, 1.0, 1.0, 1.0]);
                                        }
                                        mesh.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                                        cloud_placed += 1;
                                    }
                                    if !mesh.is_empty() {
                                        clouds.push((mesh, mat_idx));
                                    }
                                }
                                if cloud_placed > 0 {
                                    eprintln!(
                                        "cryoxide: distance clouds: {} placed ({} decoded)",
                                        cloud_placed,
                                        cloud_recs.len()
                                    );
                                }
                            }
                            // Static placement decals (type-9
                            // records): quads from decoded basis +
                            // bbox half-extents, grouped by section-B
                            // material byte over the WHOLE island;
                            // each group's mesh is patch-filtered
                            // via build_decal_mesh (same helper on
                            // stream rebuilds). Raw records retained
                            // in decal_records for streaming.
                            if let Some(decal_recs) =
                                cryoxide_core::heightmap::vegetation_decals(&hm[end..])
                            {
                                let mut by_mat: std::collections::BTreeMap<u8, Vec<usize>> =
                                    std::collections::BTreeMap::new();
                                for (i, d) in decal_recs.iter().enumerate() {
                                    by_mat.entry(d.material_byte).or_default().push(i);
                                }
                                let mut decal_placed = 0usize;
                                for (mat_byte, _idxs) in by_mat {
                                    let Some(rec) =
                                        sections.b_records.get(mat_byte as usize)
                                    else {
                                        continue;
                                    };
                                    let Some(d) = resolver.resolve(&rec.name, "") else {
                                        continue;
                                    };
                                    let mut mat_idx = NO_TEXTURE;
                                    if !(d.texture.is_some() && textured_materials >= 160) {
                                        if d.texture.is_some() {
                                            textured_materials += 1;
                                        }
                                        mat_idx = prop_materials.len();
                                        prop_materials.push(PropMaterialDef {
                                            params: MaterialParams {
                                                diffuse: d.diffuse,
                                                specular: d.specular,
                                                emissive: d.emissive,
                                                opacity: d.opacity,
                                                shininess: d.shininess,
                                            },
                                            texture: d.texture,
                                            shader: d.shader,
                                        });
                                    }
                                    let (mesh, n) =
                                        build_decal_mesh(&decal_recs, center, terrain_shift, mat_byte);
                                    decal_placed += n;
                                    decals.push((mesh, mat_idx));
                                    decal_groups.push(mat_byte);
                                }
                                if decal_placed > 0 {
                                    eprintln!(
                                        "cryoxide: static decals: {} placed ({} decoded)",
                                        decal_placed,
                                        decal_recs.len()
                                    );
                                }
                                decal_records = decal_recs;
                            }
                            // Static objects (type-1 records):
                            // heightmap-placed models (section-A
                            // CGF) with section-B material override,
                            // transformed by the decoded 3x4 affine.
                            // Grouped island-wide; meshes patch-
                            // filtered via build_static_object_mesh
                            // (same helper on stream rebuilds). Not
                            // mission entities (38/1774 within
                            // 0.6 m of one; core test).
                            if let Some(statics) =
                                cryoxide_core::heightmap::vegetation_static_objects(&hm[end..])
                            {
                                let mut by_pair: std::collections::BTreeMap<(i32, i32), Vec<usize>> =
                                    std::collections::BTreeMap::new();
                                for (i, o) in statics.iter().enumerate() {
                                    by_pair
                                        .entry((o.model_idx, o.material_idx))
                                        .or_default()
                                        .push(i);
                                }
                                let mut static_placed = 0usize;
                                let mut static_groups = 0usize;
                                let mut geom_cache: std::collections::HashMap<
                                    i32,
                                    (VegGeom, Option<PropMaterialDef>),
                                > = std::collections::HashMap::new();
                                for ((model_idx, mat_b), _idxs) in by_pair {
                                    let Some(arec) =
                                        sections.a_records.get(model_idx as usize)
                                    else {
                                        continue;
                                    };
                                    if arec.name.is_empty() {
                                        continue;
                                    }
                                    let Some(&actual) =
                                        index.get(&arec.name.to_lowercase())
                                    else {
                                        continue;
                                    };
                                    let (geom, model_def) = match geom_cache.get(&model_idx) {
                                        Some(pair) => pair.clone(),
                                        None => {
                                            let Some(pair) = load_vegetation_model(
                                                &objects, &mut resolver, actual,
                                            ) else {
                                                continue;
                                            };
                                            geom_cache.insert(model_idx, pair.clone());
                                            pair
                                        }
                                    };
                                    // Section-B material wins when it
                                    // resolves; else the model's own
                                    // dominant-subset material.
                                    let bdef = sections
                                        .b_records
                                        .get(mat_b as usize)
                                        .and_then(|r| resolver.resolve(&r.name, actual));
                                    let def = bdef
                                        .map(|d| PropMaterialDef {
                                            params: MaterialParams {
                                                diffuse: d.diffuse,
                                                specular: d.specular,
                                                emissive: d.emissive,
                                                opacity: d.opacity,
                                                shininess: d.shininess,
                                            },
                                            texture: d.texture,
                                            shader: d.shader,
                                        })
                                        .or(model_def);
                                    let mut mat_idx = NO_TEXTURE;
                                    if let Some(d) = def {
                                        if !(d.texture.is_some() && textured_materials >= 160) {
                                            if d.texture.is_some() {
                                                textured_materials += 1;
                                            }
                                            mat_idx = prop_materials.len();
                                            prop_materials.push(d);
                                        }
                                    }
                                    let (mesh, n) = build_static_object_mesh(
                                        &statics, &geom, center, terrain_shift, model_idx, mat_b,
                                    );
                                    static_objects.push((mesh, mat_idx));
                                    static_geoms.push(((model_idx, mat_b), geom, mat_idx));
                                    static_placed += n;
                                    static_groups += 1;
                                }
                                if static_placed > 0 {
                                    eprintln!(
                                        "cryoxide: static objects (type-1): {} placed ({} decoded, {} groups)",
                                        static_placed,
                                        statics.len(),
                                        static_groups
                                    );
                                }
                                static_records = statics;
                            }
                            // Shoreline strips (type-12 records):
                            // ribbon quads between consecutive
                            // unique cross-sections (the entry
                            // stream's own triangle-strip topology,
                            // differential-verified) under the
                            // section-B material (island: ocean
                            // wave). Only UV scaling is provisional.
                            if let Some(strips) =
                                cryoxide_core::heightmap::vegetation_strip_patches(&hm[end..])
                            {
                                let mut by_mat: std::collections::BTreeMap<i32, Vec<[f32; 3]>> =
                                    std::collections::BTreeMap::new();
                                for s in &strips {
                                    for e in &s.entries {
                                        by_mat.entry(s.material_idx).or_default().push(*e);
                                    }
                                }
                                let mut strip_placed = 0usize;
                                for (mat_b, _pts) in by_mat {
                                    let Some(rec) =
                                        sections.b_records.get(mat_b as usize)
                                    else {
                                        continue;
                                    };
                                    let Some(d) = resolver.resolve(&rec.name, "") else {
                                        continue;
                                    };
                                    let mut mat_idx = NO_TEXTURE;
                                    if !(d.texture.is_some() && textured_materials >= 160) {
                                        if d.texture.is_some() {
                                            textured_materials += 1;
                                        }
                                        mat_idx = prop_materials.len();
                                        prop_materials.push(PropMaterialDef {
                                            params: MaterialParams {
                                                diffuse: d.diffuse,
                                                specular: d.specular,
                                                emissive: d.emissive,
                                                opacity: d.opacity,
                                                shininess: d.shininess,
                                            },
                                            texture: d.texture,
                                            shader: d.shader,
                                        });
                                    }
                                    let (mesh, n) =
                                        build_strip_mesh(&strips, center, terrain_shift, mat_b);
                                    strip_placed += n;
                                    strip_meshes.push((mesh, mat_idx));
                                    strip_groups.push(mat_b);
                                }
                                if strip_placed > 0 {
                                    eprintln!(
                                        "cryoxide: shoreline strips (type-12, ribbon quads): {} placed ({} decoded)",
                                        strip_placed,
                                        strips.len()
                                    );
                                }
                                strip_records = strips;
                            }
                        }
                    }
                }
            }
        }
    }
    // One diagnostic range per material bucket (material field is
    // the prop_materials index namespace).
    for b in &prop_buckets {
        if !b.mesh.indices.is_empty() {
            ranges.push(world_mesh::MeshRange {
                first_index: 0,
                index_count: b.mesh.indices.len() as u32,
                material: b.material,
            });
        }
    }
    eprintln!(
        "cryoxide: prop materials: {} resolved ({} buckets, {} unresolved props verts)",
        prop_materials.len(),
        prop_buckets.len(),
        props.vertex_count()
    );
    // Island ocean: one large translucent quad at the heightmap
    // water level, centred on the terrain patch. Beyond the 2 km
    // terrain patch it reads as open sea to the horizon instead of
    // a hard patch edge over void. Provisional: flat untextured
    // surface (the editor water volume/shader is future work).
    let mut ocean = world_mesh::MeshData::default();
    if water_y.is_finite() {
        let half = 3000.0f32;
        let (cx, cz) = (center[0], center[1]);
        for (x, z) in [(-half, -half), (-half, half), (half, half), (half, -half)] {
            ocean.positions.push([cx + x, water_y, cz + z]);
            ocean.normals.push([0.0, 1.0, 0.0]);
            ocean.uvs.push([(cx + x) * 0.125, (cz + z) * 0.125]);
            ocean.colors.push([1.0, 1.0, 1.0, 1.0]);
        }
        ocean.indices.extend([0, 1, 2, 0, 2, 3]);
    }
    StaticWorld { centre: center, terrain: terrain_data, brushes, props, ranges, lod_props, prop_buckets, prop_materials, ocean, veg_cover, veg_material: veg_material_idx, veg_objects, clouds, veg_cover_instances, veg_cover_geom, veg_typed_instances, veg_type_geoms, decals, static_objects, strip_meshes, decal_records, decal_groups, static_records, static_geoms, strip_records, strip_groups, terrain_shift }
}


/// Per-frame dynamic geometry: boxes for live AI agents, vehicles,
/// pickups, vegetation and rigid bodies from the authoritative sim, plus
/// the posed character meshes when loaded.
/// Load one vegetation model (real island plant CGF) + its
/// dominant-subset material. Provisional: whole-file first-stream
/// geometry (multi-group models render group 0 only) under the
/// largest subset's material; full per-subset vegetation layers
/// await heightmap vegetation-instance decoding.
pub(crate) fn load_vegetation_model(
    objects: &cryoxide_core::pak::PakArchive,
    resolver: &mut prop_materials::PropMaterialResolver,
    entry: &str,
) -> Option<(VegGeom, Option<PropMaterialDef>)> {
    let data = objects.extract(entry).ok()?;
    let cgf = cryoxide_core::cgf::parse_cgf(&data).ok()?;
    let positions = cgf.positions(&data).ok()?;
    let normals = cgf.normals(&data).unwrap_or_default();
    let uvs = cgf.uvs(&data).unwrap_or_default();
    let indices = cgf.indices(&data).ok()?;
    let eff = cgf.effective_material_names(&data).unwrap_or_default();
    let root = cgf
        .materials(&data)
        .ok()
        .and_then(|ms| ms.iter().find(|m| m.word0 == 1).map(|m| m.name.clone()));
    let group0 = cgf
        .mesh_groups(&data)
        .ok()
        .and_then(|gs| gs.into_iter().next())
        .map(|g| g.chunk_range);
    let subsets = match &group0 {
        Some(range) => cgf.subsets_in_range(&data, range.clone()),
        None => cgf.subsets(&data),
    }
    .unwrap_or_default();
    let largest = subsets
        .iter()
        .filter(|s| {
            s.num_indices > 0
                && s.first_index
                    .checked_add(s.num_indices)
                    .is_some_and(|e| e as usize <= indices.len())
                && s.first_vertex
                    .checked_add(s.num_vertices)
                    .is_some_and(|e| e as usize <= positions.len())
        })
        .max_by_key(|s| s.num_indices);
    let def = (|| {
        let (name, sub_root) = match largest {
            Some(s) => (eff.get(s.material_id as usize)?.as_str(), root.as_deref()),
            None => (root.as_deref().or_else(|| eff.first().map(|s| s.as_str()))?, None),
        };
        let resolved = match sub_root {
            Some(r) => resolver.resolve_sub(r, name, entry),
            None => resolver.resolve(name, entry),
        }?;
        Some(PropMaterialDef {
            params: MaterialParams {
                diffuse: resolved.diffuse,
                specular: resolved.specular,
                emissive: resolved.emissive,
                opacity: resolved.opacity,
                shininess: resolved.shininess,
            },
            texture: resolved.texture,
            shader: resolved.shader,
        })
    })();
    Some((
        VegGeom {
            positions: positions.iter().map(|v| cry_to_bevy_pos(*v)).collect(),
            normals: normals.iter().map(|n| cry_to_bevy_pos(*n)).collect(),
            uvs,
            indices: indices.iter().map(|i| *i as u32).collect(),
        },
        def,
    ))
}

/// Refresh per-instance vegetation entities from sim state:
/// real model geometry scaled by remaining health (trampling
/// shrinks the plant), box fallback when a model failed to load.
pub(crate) fn update_vegetation_meshes(
    sim: Res<SimWorld>,
    models: Res<VegetationModels>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut query: Query<(&Mesh3d, &VegetationMesh)>,
) {
    let vegs = sim.0.vegetation();
    for (handle, VegetationMesh(idx)) in query.iter_mut() {
        let Some(v) = vegs.get(*idx) else { continue };
        let frac = (v.health / v.max_health).clamp(0.02, 1.0);
        let yaw = models.yaws.get(*idx).copied().unwrap_or(0.0);
        let geom = match v.kind {
            cryoxide_core::sim::VegetationKind::Tree => models.tree.as_ref(),
            cryoxide_core::sim::VegetationKind::Bush => models.bush.as_ref(),
        };
        let mut data = world_mesh::MeshData::default();
        match geom {
            Some(g) => {
                // Presentation scale: the authored bush model is
                // ~0.6 m (129 verts), near-invisible at gameplay
                // distances; 1.6x reads as a waist-high shrub.
                let kind_scale = match v.kind {
                    cryoxide_core::sim::VegetationKind::Bush => 1.6,
                    _ => 1.0,
                };
                data.extend_transformed(
                    &g.positions,
                    &g.normals,
                    &g.uvs,
                    &g.indices,
                    Quat::from_rotation_y(yaw),
                    Vec3::new(v.position.x, v.position.y, v.position.z),
                    Vec3::splat(frac * kind_scale),
                    [1.0, 1.0, 1.0, 1.0],
                );
            }
            None => match v.kind {
                cryoxide_core::sim::VegetationKind::Tree => {
                    data.push_box([v.position.x, v.position.y + 0.8, v.position.z], [0.15, 0.8, 0.15], [0.4, 0.28, 0.15], 1.0);
                    data.push_box([v.position.x, v.position.y + 2.2, v.position.z], [1.2 * frac, 1.2 * frac, 1.2 * frac], [0.2, 0.5, 0.25], 1.0);
                }
                _ => {
                    let r = v.radius * frac;
                    data.push_box([v.position.x, v.position.y + 0.5, v.position.z], [r, r, r], [0.2, 0.5, 0.25], 1.0);
                }
            },
        }
        if let Some(mesh) = meshes.get_mut(handle) {
            *mesh = data.to_mesh();
        }
    }
}


#[derive(Component)]
pub(crate) struct ViewmodelMesh;

/// Gradient sky dome (recentred on the camera each frame).
#[derive(Component)]
pub(crate) struct SkyDome;

/// Tag on every scene-static presentation entity (despawned on
/// scene transition).
#[derive(Component)]
pub(crate) struct SceneMesh;

/// Tag on the streamed terrain-patch entity (mesh rebuilt as
/// the player travels).
#[derive(Component)]
pub(crate) struct TerrainPatchMesh;

/// Current terrain-patch centre (world XZ the patch was built
/// around; streaming rebuilds past the trigger distance).
#[derive(Resource)]
pub(crate) struct TerrainPatchCentre(pub(crate) [f32; 2]);

/// One trampleable vegetation instance (index into the sim's
/// vegetation list, in spawn order).
#[derive(Component)]
pub(crate) struct VegetationMesh(pub(crate) usize);

/// Tag on the merged ground-cover entity (streaming-rebuilt).
#[derive(Component)]
pub(crate) struct VegCoverMesh;

/// Tag on a per-type typed-vegetation entity (streaming-rebuilt).
#[derive(Component)]
pub(crate) struct VegObjectMesh(pub(crate) u8);

/// Tag on a per-material-byte type-9 decal entity (streaming).
/// (`DecalMesh` is the live impact-decal tag.)
#[derive(Component)]
pub(crate) struct StaticDecalMesh(pub(crate) u8);

/// Tag on a per-(model, material) type-1 static-object entity
/// (streaming-rebuilt).
#[derive(Component)]
pub(crate) struct StaticObjectMesh(pub(crate) i32, pub(crate) i32);

/// Tag on a per-material type-12 strip entity (streaming).
#[derive(Component)]
pub(crate) struct StripMesh(pub(crate) i32);

/// Raw decoded vegetation instances + model geometry retained
/// for terrain-stream rebuilds (moved out of `StaticWorld` at
/// spawn; replaced wholesale on scene transitions).
#[derive(Resource)]
pub(crate) struct VegStreamData {
    pub(crate) cover_instances: Vec<([f32; 3], f32)>,
    pub(crate) cover_geom: Option<VegGeom>,
    pub(crate) typed_instances: Vec<(u8, [f32; 3], f32, f32)>,
    pub(crate) type_geoms: Vec<(u8, VegGeom)>,
    /// Type-9 records + resolved material-byte groups.
    pub(crate) decal_records: Vec<cryoxide_core::heightmap::VegDecal>,
    pub(crate) decal_groups: Vec<u8>,
    /// Type-1 records + per-(model, material) geoms.
    pub(crate) static_records: Vec<cryoxide_core::heightmap::VegStaticObject>,
    pub(crate) static_geoms: Vec<((i32, i32), VegGeom)>,
    /// Type-12 strip records + resolved material groups.
    pub(crate) strip_records: Vec<cryoxide_core::heightmap::VegStripPatch>,
    pub(crate) strip_groups: Vec<i32>,
    pub(crate) terrain_shift: f32,
}

impl VegStreamData {
    pub(crate) fn empty() -> Self {
        Self {
            cover_instances: Vec::new(),
            cover_geom: None,
            typed_instances: Vec::new(),
            type_geoms: Vec::new(),
            decal_records: Vec::new(),
            decal_groups: Vec::new(),
            static_records: Vec::new(),
            static_geoms: Vec::new(),
            strip_records: Vec::new(),
            strip_groups: Vec::new(),
            terrain_shift: 0.0,
        }
    }
}

/// Move the streaming inputs out of a freshly built world.
pub(crate) fn take_veg_stream_data(world: &mut StaticWorld) -> VegStreamData {
    VegStreamData {
        cover_instances: std::mem::take(&mut world.veg_cover_instances),
        cover_geom: world.veg_cover_geom.take().map(|(g, _)| g),
        typed_instances: std::mem::take(&mut world.veg_typed_instances),
        type_geoms: world
            .veg_type_geoms
            .drain(..)
            .map(|(t, g, _)| (t, g))
            .collect(),
        decal_records: std::mem::take(&mut world.decal_records),
        decal_groups: std::mem::take(&mut world.decal_groups),
        static_records: std::mem::take(&mut world.static_records),
        static_geoms: world
            .static_geoms
            .drain(..)
            .map(|(k, g, _)| (k, g))
            .collect(),
        strip_records: std::mem::take(&mut world.strip_records),
        strip_groups: std::mem::take(&mut world.strip_groups),
        terrain_shift: world.terrain_shift,
    }
}

/// Bevy-space vegetation model geometry (converted once at load).
#[derive(Clone)]
pub(crate) struct VegGeom {
    pub(crate) positions: Vec<[f32; 3]>,
    pub(crate) normals: Vec<[f32; 3]>,
    pub(crate) uvs: Vec<[f32; 2]>,
    pub(crate) indices: Vec<u32>,
}

/// Vegetation models + per-instance yaw for the presentation
/// entities. `None` geometry falls back to health-scaled boxes.
#[derive(Resource)]
pub(crate) struct VegetationModels {
    pub(crate) bush: Option<VegGeom>,
    pub(crate) tree: Option<VegGeom>,
    pub(crate) yaws: Vec<f32>,
    pub(crate) bush_mat: Option<Handle<StandardMaterial>>,
    pub(crate) tree_mat: Option<Handle<StandardMaterial>>,
}

/// Island world materials retained for transition rebuilds.
#[derive(Resource)]
pub(crate) struct WorldMatsRes(pub(crate) WorldMaterials);


/// Player state carried across a scene transition (position is
/// re-anchored at the target scene's spawn; health/equipment
/// persist, matching checkpoint-transition semantics).
pub(crate) struct CarryState {
    pub(crate) health: f32,
    pub(crate) medkits: u32,
    pub(crate) grenades: u32,
}

impl CarryState {
    pub(crate) fn from_sim(sim: &cryoxide_core::sim::Simulation, id: EntityId) -> Self {
        let (health, medkits, grenades) = match sim.entity(id) {
            Some(e) => (
                e.health,
                sim.item_count(id, ItemKind::Medkit).unwrap_or(0),
                sim.item_count(id, ItemKind::Grenade).unwrap_or(0),
            ),
            None => (100.0, 2, 2),
        };
        Self { health, medkits, grenades }
    }
}

/// One vegetation instance to spawn in the sim (+ presentation yaw).
pub(crate) struct VegSpec {
    pub(crate) kind: cryoxide_core::sim::VegetationKind,
    pub(crate) pos: CoreVec3,
    pub(crate) radius: f32,
    pub(crate) health: f32,
    pub(crate) yaw: f32,
}

/// Populate a fresh simulation for one scene: terrain is set by
/// the caller; this registers level boxes, (island) brush
/// colliders, nav grid, the player with carried state, enemies,
/// demo vehicle, water volumes and vegetation. Returns the
/// player id and the vegetation specs (sim spawn order).
#[allow(clippy::too_many_arguments)]
pub(crate) fn populate_scene_sim(
    sim: &mut SimWorld,
    kind: SceneKind,
    level: &LevelData,
    terrain: &Heightfield,
    spawn: CoreVec3,
    shift: f32,
    game_dir: &std::path::Path,
    water_y: f32,
    carry: &CarryState,
    load_brushes: bool,
) -> (EntityId, Vec<VegSpec>) {
    sim.0.set_scene_id(scene_id_of(kind));
    register_level_boxes(&mut sim.0, level);
    if load_brushes && kind == SceneKind::Island {
        let _ = load_brush_colliders(sim, game_dir, shift);
    }
    build_nav_grid(&mut sim.0);
    let player_id = sim.0.spawn(spawn, carry.health).expect("spawn player");
    if carry.medkits > 0 {
        let _ = sim.0.give_item(player_id, ItemKind::Medkit, carry.medkits);
    }
    if carry.grenades > 0 {
        let _ = sim.0.give_item(player_id, ItemKind::Grenade, carry.grenades);
    }
    spawn_enemies_for(&mut sim.0, spawn, terrain);
    spawn_demo_vehicle_for(&mut sim.0, terrain, spawn);
    // Swim pool (both scenes) + island ocean volume.
    let pool = cryoxide_core::math::Aabb::new(
        CoreVec3::new(3.0, 0.0, 6.0),
        CoreVec3::new(7.0, 1.2, 10.0),
    );
    if let Err(e) = sim.0.add_water_region(pool) {
        eprintln!("cryoxide: water region failed ({e})");
    }
    if water_y.is_finite() {
        let ocean_region = cryoxide_core::math::Aabb::new(
            CoreVec3::new(terrain.origin_x, -50.0, terrain.origin_z),
            CoreVec3::new(
                terrain.origin_x + (terrain.width as f32 - 1.0) * terrain.cell_size,
                water_y,
                terrain.origin_z + (terrain.depth as f32 - 1.0) * terrain.cell_size,
            ),
        );
        if let Err(e) = sim.0.add_water_region(ocean_region) {
            eprintln!("cryoxide: ocean water region failed ({e})");
        }
    }
    let veg_specs: Vec<VegSpec> = [
        (cryoxide_core::sim::VegetationKind::Bush, 1.8_f32, -7.5_f32, 0.8_f32, 10.0_f32, 0.7_f32),
        (cryoxide_core::sim::VegetationKind::Bush, -6.5, -4.0, 0.8, 10.0, 2.4),
        (cryoxide_core::sim::VegetationKind::Tree, -4.5, -8.5, 1.0, 30.0, 1.3),
    ]
    .into_iter()
    .map(|(kind2, dx, dz, radius, health, yaw)| {
        let x = spawn.x + dx;
        let z = spawn.z + dz;
        VegSpec {
            kind: kind2,
            pos: CoreVec3::new(x, surface_y(terrain, x, z), z),
            radius,
            health,
            yaw,
        }
    })
    .collect();
    for spec in &veg_specs {
        if let Err(e) = sim.0.spawn_vegetation(spec.kind, spec.pos, spec.radius, spec.health) {
            eprintln!("cryoxide: vegetation spawn failed ({e})");
        }
    }
    (player_id, veg_specs)
}


/// Island player spawn: at the first real Solid placement snapped
/// to the terrain surface, else the level file's spawn point.
pub(crate) fn island_spawn_point(terrain: &Heightfield, game_dir: &std::path::Path, fallback: CoreVec3) -> CoreVec3 {
    let mut candidates: Vec<&std::path::Path> = vec![
        game_dir,
        std::path::Path::new("../extracted/game/Game"),
        std::path::Path::new("extracted/game/Game"),
    ];
    candidates.dedup();
    candidates
        .into_iter()
        .filter(|c| c.join("Levels/island/level.pak").exists())
        .flat_map(|c| {
            let solids = load_solid_placements(c);
            let first = solids.first().map(|p| cry_to_bevy_pos(p.pos))?;
            let ground = terrain.height_at(first[0], first[2]).unwrap_or(first[1]);
            Some(CoreVec3::new(first[0], ground + 0.5, first[2]))
        })
        .next()
        .unwrap_or(fallback)
}

/// Register a level's static boxes as sim colliders with the
/// setup destructible rule (boxes past the ground slab are
/// destructible demo targets). Shared by startup and scene
/// transitions.
pub(crate) fn register_level_boxes(sim: &mut cryoxide_core::sim::Simulation, level: &LevelData) {
    for (bi, b) in level.boxes.iter().enumerate() {
        let collider_idx = sim.add_collider(b.aabb).expect("level box collider");
        if bi >= 2 {
            sim.set_collider_health(collider_idx, 30.0).expect("set destructible health");
        }
    }
}

/// Nav grid from the registered colliders (authoritative AI input).
pub(crate) fn build_nav_grid(sim: &mut cryoxide_core::sim::Simulation) {
    match NavGrid::build(
        NAV_ORIGIN,
        NAV_ORIGIN,
        1.0,
        NAV_CELLS,
        NAV_CELLS,
        sim.colliders(),
        0.4,
        0.0,
        1.8,
    ) {
        Ok(grid) => {
            if let Err(e) = sim.set_nav_grid(grid) {
                eprintln!("cryoxide: nav grid rejected ({e}); enemies will not path");
            }
        }
        Err(e) => eprintln!("cryoxide: nav grid build failed ({e}); enemies will not path"),
    }
}

/// Spawn the two patrolling AI enemies for a scene spawn point.
pub(crate) fn spawn_enemies_for(sim: &mut cryoxide_core::sim::Simulation, spawn: CoreVec3, terrain: &Heightfield) {
    for spec in enemy_specs(spawn, terrain) {
        match sim.spawn(spec.position, 60.0) {
            Ok(enemy_id) => {
                let patrol = spec.patrol.clone();
                if let Err(e) =
                    sim.add_ai_agent(enemy_id, enemy_config(patrol), CoreVec3::new(0.0, 0.0, -1.0))
                {
                    eprintln!("cryoxide: enemy agent setup failed ({e})");
                }
                eprintln!(
                    "cryoxide: spawned enemy {enemy_id} at ({:.1}, {:.1}, {:.1})",
                    spec.position.x, spec.position.y, spec.position.z
                );
            }
            Err(e) => eprintln!("cryoxide: enemy spawn failed ({e})"),
        }
    }
}

/// Demo vehicle ahead-left of spawn (initial view is -Z).
pub(crate) fn spawn_demo_vehicle_for(sim: &mut cryoxide_core::sim::Simulation, terrain: &Heightfield, spawn: CoreVec3) {
    let vehicle_pos = CoreVec3::new(
        spawn.x - 2.0,
        surface_y(terrain, spawn.x - 2.0, spawn.z - 6.5),
        spawn.z - 6.5,
    );
    match sim.spawn_vehicle(vehicle_pos, 0.0, cryoxide_core::vehicle::VehicleConfig::default()) {
        Ok(vid) => {
            eprintln!("cryoxide: spawned demo vehicle {vid} at ({:.1}, {:.1}, {:.1})", vehicle_pos.x, vehicle_pos.y, vehicle_pos.z);
        }
        Err(e) => eprintln!("cryoxide: vehicle spawn failed ({e})"),
    }
}


/// Spawn one scene's static presentation entities (terrain,
/// brushes, merged + bucketed props, LOD props, ocean), all
/// tagged `SceneMesh` for transition despawn. Shared by startup
/// and scene transitions.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_static_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    images: &mut Assets<Image>,
    world: &StaticWorld,
    terrain_mat: Handle<StandardMaterial>,
    brush_mat: Handle<StandardMaterial>,
    prop_mat: Handle<StandardMaterial>,
    water_mat: Handle<StandardMaterial>,
) {
    commands.spawn((
        SceneMesh,
        TerrainPatchMesh,
        Mesh3d(meshes.add(world.terrain.to_mesh())),
        MeshMaterial3d(terrain_mat),
        Transform::IDENTITY,
    ));
    commands.spawn((
        SceneMesh,
        Mesh3d(meshes.add(world.brushes.to_mesh())),
        MeshMaterial3d(brush_mat),
        Transform::IDENTITY,
    ));
    // CRYOXIDE_HIDE_WORLD keeps spawn ORDER and material allocation
    // identical (only the spawn is skipped), so the bisect cannot be
    // confounded by shifted material indices.
    let hide_props = hidden_world_category("props");
    if !hide_props {
        commands.spawn((
            SceneMesh,
            Mesh3d(meshes.add(world.props.to_mesh())),
            MeshMaterial3d(prop_mat.clone()),
            Transform::IDENTITY,
        ));
    }
    let mut prop_mat_handles: std::collections::HashMap<usize, Handle<StandardMaterial>> =
        std::collections::HashMap::new();
    let mut resolve_handle = |idx: usize,
                              mats: &mut Assets<StandardMaterial>,
                              images: &mut Assets<Image>|
     -> Handle<StandardMaterial> {
        if let Some(h) = prop_mat_handles.get(&idx) {
            return h.clone();
        }
        let h = world
            .prop_materials
            .get(idx)
            .map(|def| {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                mats.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    alpha_mode: p.alpha_mode(),
                    ..Default::default()
                })
            })
            .unwrap_or_else(|| prop_mat.clone());
        prop_mat_handles.insert(idx, h.clone());
        h
    };
    for bucket in &world.prop_buckets {
        if bucket.mesh.is_empty() {
            continue;
        }
        let handle = resolve_handle(bucket.material, materials, images);
        let spawned = commands.spawn((
            SceneMesh,
            Mesh3d(meshes.add(bucket.mesh.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        )).id();
        if hide_props { commands.entity(spawned).insert(Visibility::Hidden); }
    }
    for lp in &world.lod_props {
        let handles: Vec<Handle<Mesh>> = lp.levels.iter().map(|d| meshes.add(d.to_mesh())).collect();
        let mat_handle = if lp.material == NO_TEXTURE {
            prop_mat.clone()
        } else {
            resolve_handle(lp.material, materials, images)
        };
        let spawned = commands.spawn((
            SceneMesh,
            Mesh3d(handles[0].clone()),
            MeshMaterial3d(mat_handle),
            LodProp {
                center: Vec3::from_array(lp.center),
                levels: handles,
                tracker: world_mesh::LodTracker::default(),
            },
            Transform::IDENTITY,
        )).id();
        if hide_props { commands.entity(spawned).insert(Visibility::Hidden); }
    }
    if !world.ocean.is_empty() && !hidden_world_category("ocean") {
        commands.spawn((
            SceneMesh,
            Mesh3d(meshes.add(world.ocean.to_mesh())),
            MeshMaterial3d(water_mat),
            Transform::IDENTITY,
        ));
    }
    if world.veg_cover_geom.is_some() {
        // Ground-cover cards need alpha cutout when textured
        // (dedicated material; bucket materials stay opaque).
        let handle = match world.prop_materials.get(world.veg_material) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    alpha_mode: AlphaMode::Mask(0.5),
                    // Vegetation cards are two-sided in CryEngine;
                    // single-sided culling hid the cover entirely
                    // after the CE→Bevy axis conversion.
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            _ => prop_mat.clone(),
        };
        if !hidden_world_category("veg") {
        commands.spawn((
            SceneMesh,
            VegCoverMesh,
            // Grass cover does not cast (alpha-cutout shadow cost
            // measured dominant; retail uses impostor shadows).
            bevy::light::NotShadowCaster,
            Mesh3d(meshes.add(world.veg_cover.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        ));
        }
    }
    // Typed vegetation objects (trees/bushes/rocks from the
    // octree stream), textured ones alpha-cutout like the cover.
    // Spawned even when empty in the initial patch so streaming
    // rebuilds can fill them later.
        // Types whose section-B material index is absent (sentinel) render
    // with a subdued vegetation tint instead of glaring white.
    let veg_fallback_mat = materials.add(StandardMaterial {
        base_color: Color::srgb(0.32, 0.38, 0.28),
        cull_mode: None,
        perceptual_roughness: 0.9,
        ..Default::default()
    });
for ((type_idx, _, _), (mesh_data, mat_idx)) in world.veg_type_geoms.iter().zip(world.veg_objects.iter()) {
        let hide_veg = hidden_world_category("veg");
        let branch = match world.prop_materials.get(*mat_idx) {
        Some(d) if d.texture.is_some() => "textured",
        Some(_) => "tint",
        None => "fallback",
    };
    if std::env::var_os("CRYOXIDE_STATIC_DEBUG").is_some() {
        let nearest = world
            .veg_typed_instances
            .iter()
            .filter(|(t, _, _, _)| t == type_idx)
            .map(|(_, q, _, _)| {
                ((q[0] - world.centre[0]).powi(2) + (q[2] - world.centre[1]).powi(2)).sqrt()
            })
            .fold(f32::INFINITY, f32::min);
        if nearest < 40.0 {
            eprintln!("cryoxide: veg type {type_idx} mat {mat_idx} branch {branch} nearest {nearest:.1} m");
        }
    }
    let handle = match world.prop_materials.get(*mat_idx) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    alpha_mode: AlphaMode::Mask(0.5),
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
                      Some(def) => {
              // Known material without a decoded diffuse: keep its
              // .mtl tint instead of flat white (the near vegetation
              // rendered as a uniform light grey before).
              let p = &def.params;
              materials.add(StandardMaterial {
                  base_color: p.base_color(),
                  cull_mode: None,
                  emissive: p.emissive_color(),
                  perceptual_roughness: p.roughness(),
                  metallic: p.metallic(),
                  ..Default::default()
              })
          }
          None => veg_fallback_mat.clone(),
        };
    let spawned = commands.spawn((
            SceneMesh,
            VegObjectMesh(*type_idx),
            bevy::light::NotShadowCaster,
            Mesh3d(meshes.add(mesh_data.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        )).id();
        if hide_veg { commands.entity(spawned).insert(Visibility::Hidden); }
    }
    // Distance clouds (type-14 records): soft-blended quads.
    for (mesh_data, mat_idx) in &world.clouds {
        if mesh_data.is_empty() {
            continue;
        }
        let handle = match world.prop_materials.get(*mat_idx) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    alpha_mode: AlphaMode::Blend,
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            _ => prop_mat.clone(),
        };
        commands.spawn((
            SceneMesh,
            bevy::light::NotShadowCaster,
            Mesh3d(meshes.add(mesh_data.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        ));
    }
    // Static placement decals (type-9 records): soft-blend quads.
    // Spawned even when empty in the initial patch so streaming
    // rebuilds can fill them later.
    for (mat_byte, (mesh_data, mat_idx)) in world.decal_groups.iter().zip(world.decals.iter()) {
        let hide_decals = hidden_world_category("decals");
        let handle = match world.prop_materials.get(*mat_idx) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    alpha_mode: AlphaMode::Blend,
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            _ => prop_mat.clone(),
        };
        let spawned = commands.spawn((
            SceneMesh,
            StaticDecalMesh(*mat_byte),
            bevy::light::NotShadowCaster,
            Mesh3d(meshes.add(mesh_data.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        )).id();
        if hide_decals { commands.entity(spawned).insert(Visibility::Hidden); }
    }
    // Static objects (type-1 records): opaque textured rocks /
    // structures (default alpha mode), two-sided like the other
    // merged layers. Spawned even when empty in the initial
    // patch so streaming rebuilds can fill them later.
    for (((model_idx, mat_b), _, _), (mesh_data, mat_idx)) in
        world.static_geoms.iter().zip(world.static_objects.iter())
    {
        let hide_statics = hidden_world_category("statics");
        let handle = match world.prop_materials.get(*mat_idx) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            Some(def) => {
                // Known material without a decoded diffuse: keep its .mtl
                // tint instead of flat white.
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    cull_mode: None,
                    alpha_mode: AlphaMode::Blend,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            None => prop_mat.clone(),
        };
        let spawned = commands.spawn((
            SceneMesh,
            StaticObjectMesh(*model_idx, *mat_b),
            Mesh3d(meshes.add(mesh_data.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        )).id();
        if hide_statics { commands.entity(spawned).insert(Visibility::Hidden); }
    }
    // Shoreline strips (type-12 records, ribbon quads):
    // soft-blend like decals; spawned even when empty in the
    // initial patch for streaming rebuilds.
    for (mat_b, (mesh_data, mat_idx)) in world.strip_groups.iter().zip(world.strip_meshes.iter()) {
        let hide_strips = hidden_world_category("strips");
        let handle = match world.prop_materials.get(*mat_idx) {
            Some(def) if def.texture.is_some() => {
                let tex = def.texture.as_ref().map(|t| make_image(images, t, true));
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    base_color_texture: tex,
                    alpha_mode: AlphaMode::Blend,
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            Some(def) => {
                // Known material without a decoded diffuse: keep its .mtl
                // tint instead of flat white.
                let p = &def.params;
                materials.add(StandardMaterial {
                    base_color: p.base_color(),
                    cull_mode: None,
                    emissive: p.emissive_color(),
                    perceptual_roughness: p.roughness(),
                    metallic: p.metallic(),
                    ..Default::default()
                })
            }
            None => prop_mat.clone(),
        };
        let spawned = commands.spawn((
            SceneMesh,
            StripMesh(*mat_b),
            bevy::light::NotShadowCaster,
            Mesh3d(meshes.add(mesh_data.to_mesh())),
            MeshMaterial3d(handle),
            Transform::IDENTITY,
        )).id();
        if hide_strips { commands.entity(spawned).insert(Visibility::Hidden); }
    }
}

