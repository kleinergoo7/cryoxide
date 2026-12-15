//! Staged startup loading: level/terrain/brush placement
//! loaders and the per-frame load-stage driver.

use bevy::prelude::*;
use cryoxide_bevy::SimWorld;
use cryoxide_core::math::Vec3 as CoreVec3;
use cryoxide_core::terrain::Heightfield;
use crate::characters::{PosedChicken, PosedHarry, PosedHelena, cry_to_bevy_pos, cry_to_bevy_quat,
    load_posed_chicken, load_posed_harry, load_posed_helena};
use crate::state::TerrainShift;
use crate::level;
use crate::level::LevelData;
use crate::mission::load_mission_flow;
use crate::state::LoadState;
use crate::MAX_MISSION_PROPS;

pub(crate) fn load_level() -> LevelData {
    match level::find_level_file() {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => match LevelData::parse(&text) {
                Ok(lvl) => {
                    eprintln!("cryoxide: loaded level {} ({} boxes)", path.display(), lvl.boxes.len());
                    lvl
                }
                Err(e) => {
                    eprintln!("cryoxide: level parse failed ({e}); using built-in default layout");
                    LevelData::default()
                }
            },
            Err(e) => {
                eprintln!("cryoxide: cannot read {} ({e}); using built-in default layout", path.display());
                LevelData::default()
            }
        },
        None => {
            eprintln!("cryoxide: no assets/level1.txt found; using built-in default layout");
            LevelData::default()
        }
    }
}

pub(crate) fn load_terrain() -> Heightfield {
    match level::find_terrain_file() {
        Some(path) => match std::fs::read_to_string(&path) {
            Ok(text) => match Heightfield::parse(&text) {
                Ok(tf) => {
                    eprintln!(
                        "cryoxide: loaded terrain {} ({}x{} grid, cell {}m)",
                        path.display(), tf.width, tf.depth, tf.cell_size
                    );
                    tf
                }
                Err(e) => {
                    eprintln!("cryoxide: terrain parse failed ({e}); using procedural terrain");
                    Heightfield::procedural_default()
                }
            },
            Err(e) => {
                eprintln!("cryoxide: cannot read {} ({e}); using procedural terrain", path.display());
                Heightfield::procedural_default()
            }
        },
        None => {
            eprintln!("cryoxide: no assets/terrain1.txt found; using procedural terrain");
            Heightfield::procedural_default()
        }
    }
}


/// One placed brush from the level's layer files.
#[derive(Debug, Clone)]
pub(crate) struct PlacedBrush {
    pub(crate) guid: String,
    #[allow(dead_code)]
    pub(crate) name: String,
    pub(crate) pos: [f32; 3],
    pub(crate) rot: [f32; 4],
    /// Layer `Material="..."` (e.g.
    /// `Materials/special/collision_proxy_nomaterialset` for
    /// collision-only solids, which retail never renders).
    pub(crate) material: String,
}

/// Collision-proxy brushes are invisible in the reference
/// engine (collision only); rendering them fills the camera
/// with grey when the player stands inside one (the spawn
/// solid is such a proxy).
pub(crate) fn brush_is_collision_proxy(material: &str) -> bool {
    material.to_ascii_lowercase().contains("collision_proxy")
}

/// Solid placements from all layer files
/// (`Levels/island/Layers/*.lyr`, `<Object Type="Solid" Id="{GUID}"
/// Name="..." Pos="x,y,z" Rotate="qx,qy,qz,qw">`).
pub(crate) fn load_solid_placements(game_dir: &std::path::Path) -> Vec<PlacedBrush> {
    let layers_dir = game_dir.join("Levels/island/Layers");
    let Ok(entries) = std::fs::read_dir(&layers_dir) else { return Vec::new() };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("lyr") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for tag in text.split("<Object ").skip(1) {
            let Some(end) = tag.find('>') else { continue };
            let tag = &tag[..end];
            if !tag.contains("Type=\"Solid\"") {
                continue;
            }
            let attr = |name: &str| -> Option<String> {
                let pat = format!("{name}=\"");
                let start = tag.find(&pat)? + pat.len();
                let stop = tag[start..].find('"')? + start;
                Some(tag[start..stop].to_string())
            };
            let (Some(id), Some(pos)) = (attr("Id"), attr("Pos")) else { continue };
            let guid = id.trim_matches(|c| c == '{' || c == '}').to_lowercase();
            let nums: Vec<f32> = pos.split(',').filter_map(|v| v.trim().parse().ok()).collect();
            if nums.len() != 3 {
                continue;
            }
            let rot: Vec<f32> = attr("Rotate")
                .map(|r| r.split(',').filter_map(|v| v.trim().parse().ok()).collect())
                .unwrap_or_default();
            out.push(PlacedBrush {
                guid,
                name: attr("Name").unwrap_or_default(),
                pos: [nums[0], nums[1], nums[2]],
                rot: if rot.len() == 4 { [rot[0], rot[1], rot[2], rot[3]] } else { [0.0, 0.0, 0.0, 1.0] },
                material: attr("Material").unwrap_or_default(),
            });
        }
    }
    out
}

/// Real island terrain: the FULL heightmap
/// (`terrain/heightmap.dat` afterB quadtree nodes, 4096² samples at
/// 2 m = 8192 m across), rasterized fast, mapped with the CryEngine
/// Z-up → Y-up convention (our_z = −CE_y) and shifted so the map
/// minimum sits at y=0 (the sim ground plane stays below all terrain;
/// elevations keep their exact relative values). Returns None
/// without assets.
pub(crate) fn load_island_terrain(game_dir: &std::path::Path) -> Option<(Heightfield, f32, f32)> {
    use cryoxide_core::heightmap;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Levels/island/level.pak")).ok()?;
    let data = pak.extract("terrain/heightmap.dat").ok()?;
    let header = heightmap::parse_heightmap_header(&data).ok()?;
    let sections = heightmap::parse_heightmap_sections(&data).ok()?;
    let nodes = heightmap::parse_after_b_nodes(&data, sections.after_b_offset).ok()?;
    let (w, d, cell) = (header.heightmap_size as usize, header.heightmap_size as usize, header.unit_size as f32);
    let extent = (w as f32 - 1.0) * cell;
    // Rasterize in CryEngine space (node AABBs live in CE x/y)...
    let ce = heightmap::rasterize_grid(&nodes, 0.0, 0.0, cell, w, d);
    // ...then flip rows for the Y-up mapping our_z = −CE_y.
    let mut heights = Vec::with_capacity(w * d);
    for iz in 0..d {
        let ce_row = d - 1 - iz;
        heights.extend_from_slice(&ce[ce_row * w..(ce_row + 1) * w]);
    }
    // Outside all leaves = sea floor (lowest real sample); shift so the
    // minimum sits at y=0 (sim ground plane stays below all terrain).
    let mut min_h = f32::INFINITY;
    for h in &heights {
        if !h.is_nan() {
            min_h = min_h.min(*h);
        }
    }
    if !min_h.is_finite() {
        return None;
    }
    for h in heights.iter_mut() {
        if h.is_nan() {
            *h = min_h;
        }
        *h -= min_h;
    }
    let tf = Heightfield::new(0.0, -extent, cell, w as u32, d as u32, heights).ok()?;
    eprintln!(
        "cryoxide: loaded FULL island terrain {}x{} at {cell} m ({} nodes, min {min_h:.1} m shifted to 0)",
        w, d, nodes.len()
    );
    // Third value: ocean surface in shifted (Bevy/sim) space.
    let water_y = header.water_level - min_h;
    Some((tf, if min_h.is_finite() { min_h } else { 0.0 }, water_y))
}


/// Register authoritative brush colliders (ash presents the meshes).
/// Returns (colliders_added, guid_matched).
pub(crate) fn load_brush_colliders(sim: &mut SimWorld, game_dir: &std::path::Path, terrain_shift: f32) -> (usize, usize) {
    let mut brush_count = 0usize;
    let mut matched_total = 0usize;
    let pak_path = game_dir.join("Levels/island/level.pak");
    let Ok(pak) = cryoxide_core::pak::PakArchive::open_file(&pak_path) else { return (0, 0) };
    let placements = load_solid_placements(game_dir);
    let mut by_guid: std::collections::HashMap<&str, &PlacedBrush> = std::collections::HashMap::new();
    for p in &placements {
        by_guid.insert(p.guid.as_str(), p);
    }
    let mut brush_names: Vec<String> = pak
        .entries()
        .iter()
        .filter(|e| e.name.starts_with("brush/") && e.name.to_lowercase().ends_with(".cgf"))
        .map(|e| e.name.clone())
        .collect();
    brush_names.sort();
    for name in &brush_names {
        let Some(guid) = name
            .rfind('{')
            .and_then(|s| name[s..].find('}').map(|e| name[s + 1..s + e].to_lowercase()))
        else {
            continue;
        };
        let Some(placed) = by_guid.get(guid.as_str()) else { continue };
        matched_total += 1;
        let Ok(data) = pak.extract(name) else { continue };
        let Ok(cgf) = cryoxide_core::cgf::parse_cgf(&data) else { continue };
        let Ok(Some((bmin, bmax))) = cgf.bounding_box(&data) else { continue };
        let q = cry_to_bevy_quat(placed.rot);
        let rot = Quat::from_xyzw(q[0], q[1], q[2], q[3]).normalize();
        let pos = cry_to_bevy_pos(placed.pos);
        let translation = Vec3::new(pos[0], pos[1] - terrain_shift, pos[2]);
        let mut lo = [f32::INFINITY; 3];
        let mut hi = [f32::NEG_INFINITY; 3];
        for corner in 0..8 {
            let local = Vec3::new(
                if corner & 1 == 0 { bmin[0] } else { bmax[0] },
                if corner & 2 == 0 { bmin[1] } else { bmax[1] },
                if corner & 4 == 0 { bmin[2] } else { bmax[2] },
            );
            let mapped = cry_to_bevy_pos([local.x, local.y, local.z]);
            let world = rot * Vec3::new(mapped[0], mapped[1], mapped[2]) + translation;
            for k in 0..3 {
                lo[k] = lo[k].min(world[k]);
                hi[k] = hi[k].max(world[k]);
            }
        }
        let collider = cryoxide_core::math::Aabb::new(
            CoreVec3::new(lo[0], lo[1], lo[2]),
            CoreVec3::new(hi[0], hi[1], hi[2]),
        );
        let _ = sim.0.add_collider(collider);
        brush_count += 1;
    }
    eprintln!("cryoxide: spawned {brush_count} brushes ({matched_total} of {} GUID-matched to layer placements)", brush_names.len());
    (brush_count, matched_total)
}

/// First existing game asset directory, if any.
pub(crate) fn find_game_dir() -> Option<&'static std::path::Path> {
    ["../extracted/game/Game", "extracted/game/Game"]
        .into_iter()
        .map(std::path::Path::new)
        .find(|p| p.exists())
}

/// Execute ONE load stage per Update so the loading overlay renders
/// between stages. Stages: brushes -> mission props/flow -> Harry ->
/// chicken. Missing assets just skip the stage's work.
pub(crate) fn run_load_stage(
    mut load: ResMut<LoadState>,
    mut commands: Commands,
    mut sim: ResMut<SimWorld>,
    shift: Res<TerrainShift>,
) {
    if load.done {
        return;
    }
    let game_dir = find_game_dir();
    match load.stage {
        0 => {
            if let Some(dir) = game_dir {
                load_brush_colliders(&mut sim, dir, shift.0);
            }
        }
        1 => {
            if let Some(dir) = game_dir {
                let (spawned, models) = spawn_mission_props_geometry(dir);
                eprintln!("cryoxide: resolved {spawned} mission props ({models} distinct models; cap {MAX_MISSION_PROPS})");
                if let Some(flow) = load_mission_flow(dir) {
                    eprintln!("cryoxide: mission flow: {}", flow.objective_text());
                    commands.insert_resource(flow);
                }
            }
        }
        2 => {
            if let Some(dir) = game_dir {
                if let Some(harry) = load_posed_harry(dir) {
                    commands.insert_resource(harry);
                }
                if let Some(helena) = load_posed_helena(dir) {
                    eprintln!("cryoxide: posed Helena loaded ({} verts, idle/walk/run clips)", helena.rest_positions.len());
                    commands.insert_resource(PosedHelena(helena));
                }
            }
        }
        3 => {
            if let Some(dir) = game_dir {
                if let Some(chicken) = load_posed_chicken(dir) {
                    commands.insert_resource(chicken);
                }
            }
        }
        _ => {}
    }
    load.advance();
}

/// Mission prop geometry resolution (counts only; ash presents the meshes).
pub(crate) fn spawn_mission_props_geometry(game_dir: &std::path::Path) -> (usize, usize) {
    use cryoxide_core::{level, pak::PakArchive};
    let Ok(level_pak) = PakArchive::open_file(&game_dir.join("Levels/island/level.pak")) else {
        return (0, 0);
    };
    let Ok(mission) = level_pak.extract("mission_mission0.xml") else { return (0, 0) };
    let Ok(entities) = level::parse_mission_entities(&String::from_utf8_lossy(&mission)) else {
        return (0, 0);
    };
    let Ok(gd) = PakArchive::open_file(&game_dir.join("GameData.pak")) else { return (0, 0) };
    let mut protos = Vec::new();
    for entry in gd.entries() {
        let n = &entry.name;
        if n.starts_with("Libs/EntityArchetypes/") && n.ends_with(".xml") {
            if let Ok(data) = gd.extract(n) {
                let stem = n.rsplit('/').next().unwrap_or(n).trim_end_matches(".xml");
                if let Ok(mut p) = level::parse_archetype_library(&String::from_utf8_lossy(&data), stem) {
                    protos.append(&mut p);
                }
            }
        }
    }
    let mut models: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    let mut spawned = 0usize;
    for ent in &entities {
        if spawned >= MAX_MISSION_PROPS {
            break;
        }
        let archetype_model = ent
            .archetype
            .as_deref()
            .and_then(|a| level::resolve_archetype(&protos, a))
            .and_then(|p| p.model.as_deref());
        if let Some(model) = ent.effective_model(archetype_model) {
            models.insert(model.to_string());
            spawned += 1;
        }
    }
    (spawned, models.len())
}

