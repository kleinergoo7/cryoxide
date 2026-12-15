//! Scene transitions: build a fresh target scene off-line
//! (phase 1), then swap sim + presentation atomically (phase 2),
//! applying any deferred cross-scene slot load at the boundary.

use bevy::prelude::*;
use cryoxide_bevy::{SimEntity, SimWorld};
use crate::characters::{PosedChicken, PosedHarry, PosedHelena};
use crate::frontend::request_slot_load;
use crate::level::LevelData;
use cryoxide_core::sim::EntityId;
use crate::state::{CurrentScene, PendingSlotLoad, SceneKind, SceneRestartRequest,
    SceneTransitionRequest, TerrainRes, TerrainShift, WaterLevel};
use crate::materials::{WorldMaterials, make_scene_materials};
use crate::world_mesh;
use crate::dynmesh::Decals;
use crate::frontend::MenuNotice;
use crate::world::{CarryState, SceneMesh, TerrainPatchCentre, StaticWorld, VegetationMesh, VegetationModels, VegSpec,
    WorldMatsRes, build_world_meshes, populate_scene_sim, spawn_static_scene,
    take_veg_stream_data, VegStreamData, island_spawn_point};
use crate::{PlayerId, find_game_dir, load_snapshot_from, load_terrain};

/// Apply a requested scene transition (`scene island|demo`):
/// capture player carry state, build a fresh sim for the target
/// scene, despawn the old scene's presentation entities, spawn
/// the new scene's, and swap sim/player id. Big hitch expected
/// (island world rebuild); logged with elapsed time.
/// A fully-built target scene ready to swap in (phase 1 output).
pub(crate) struct PreparedScene {
    pub(crate) target: SceneKind,
    pub(crate) sim: SimWorld,
    pub(crate) world: StaticWorld,
    pub(crate) veg_specs: Vec<VegSpec>,
    pub(crate) carry: CarryState,
    pub(crate) new_player: EntityId,
    pub(crate) spawn: [f32; 2],
}

#[derive(Resource, Default)]
pub(crate) struct PreparedTransition(pub(crate) Option<PreparedScene>);

/// Phase 1 of a scene transition: build the target scene's sim +
/// static world into `PreparedTransition` (heavy work, no ECS
/// changes yet). Split from `apply_scene_transition` because the
/// combined system exceeded Bevy's per-system parameter limit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_scene_transition(
    mut request: ResMut<SceneTransitionRequest>,
    mut restart: ResMut<SceneRestartRequest>,
    current: Res<CurrentScene>,
    level: Res<LevelData>,
    terrain_res: Res<TerrainRes>,
    shift: Res<TerrainShift>,
    water_level: Res<WaterLevel>,
    mats_res: Res<WorldMatsRes>,
    sim: Res<SimWorld>,
    player_id: Option<Res<PlayerId>>,
    mut prepared: ResMut<PreparedTransition>,
) {
    let Some(target) = request.0.take() else { return };
    let force_restart = restart.0;
    restart.0 = false;
    if target == current.0 && !force_restart {
        eprintln!("cryoxide: scene transition already at {target:?}");
        return;
    }
    let started = std::time::Instant::now();
    let carry = if force_restart {
        // New Game: defaults, nothing carried from the old run.
        CarryState { health: 100.0, medkits: 2, grenades: 2 }
    } else {
        match player_id.as_deref() {
            Some(p) => CarryState::from_sim(&sim.0, p.0),
            None => CarryState { health: 100.0, medkits: 2, grenades: 2 },
        }
    };
    let (terrain, shift_v, water_y, spawn, game_dir) = match target {
        SceneKind::Island => {
            let gd = find_game_dir().unwrap_or_else(|| std::path::Path::new("../extracted/game/Game"));
            (
                terrain_res.0.clone(),
                shift.0,
                water_level.0,
                island_spawn_point(&terrain_res.0, gd, level.spawn),
                gd.to_path_buf(),
            )
        }
        SceneKind::Demo => (
            load_terrain(),
            0.0,
            f32::NEG_INFINITY,
            level.spawn,
            std::path::PathBuf::from("/nonexistent"),
        ),
    };
    let mut fresh = SimWorld(cryoxide_core::sim::Simulation::new(sim.0.config().clone()));
    fresh.0.set_terrain(terrain.clone());
    let (new_player, veg_specs) = populate_scene_sim(
        &mut fresh, target, &level, &terrain, spawn, shift_v, &game_dir, water_y, &carry, true,
    );
    let fallback_mats = WorldMaterials::empty();
    let mats_ref: &WorldMaterials = match target {
        SceneKind::Island => &mats_res.0,
        SceneKind::Demo => &fallback_mats,
    };
    let world = build_world_meshes(
        &terrain, &level, &game_dir, shift_v, mats_ref, [spawn.x, spawn.z], water_y,
    );
    prepared.0 = Some(PreparedScene {
        target,
        sim: fresh,
        world,
        veg_specs,
        carry,
        new_player,
        spawn: [spawn.x, spawn.z],
    });
    eprintln!(
        "cryoxide: scene {target:?} prepared in {:?}",
        started.elapsed()
    );
}

/// Phase 2: swap the prepared scene in — despawn old presentation
/// entities, spawn the new scene's, swap sim + player id.
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_scene_transition(
    mut commands: Commands,
    mut prepared: ResMut<PreparedTransition>,
    mut current: ResMut<CurrentScene>,
    mats_res: Res<WorldMatsRes>,
    mut sim: ResMut<SimWorld>,
    mut player_id: Option<ResMut<PlayerId>>,
    mut veg_models: ResMut<VegetationModels>,
    mut decals: ResMut<Decals>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    scene_entities: Query<Entity, Or<(With<SceneMesh>, With<VegetationMesh>)>>,
    mut follower: Query<&mut SimEntity>,
    mut pending: ResMut<PendingSlotLoad>,
    mut notice: ResMut<MenuNotice>,
) {
    let Some(scene) = prepared.0.take() else { return };
    let PreparedScene {
        target,
        sim: fresh,
        mut world,
        veg_specs,
        carry,
        new_player,
        spawn,
    } = scene;
    commands.insert_resource(TerrainPatchCentre(spawn));
    for e in scene_entities.iter() {
        commands.entity(e).despawn();
    }
    let fallback_mats = WorldMaterials::empty();
    let mats_ref: &WorldMaterials = match target {
        SceneKind::Island => &mats_res.0,
        SceneKind::Demo => &fallback_mats,
    };
    let (terrain_mat, brush_mat) = make_scene_materials(mats_ref, &mut images, &mut materials);
    let prop_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        perceptual_roughness: 0.85,
        metallic: 0.0,
        ..Default::default()
    });
    let water_mat = materials.add(StandardMaterial {
        base_color: Color::srgba(0.15, 0.35, 0.8, 0.45),
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 0.25,
        metallic: 0.0,
        ..Default::default()
    });
    spawn_static_scene(
        &mut commands, &mut meshes, &mut materials, &mut images, &world,
        terrain_mat, brush_mat, prop_mat.clone(), water_mat,
    );
    commands.insert_resource(take_veg_stream_data(&mut world));
    veg_models.yaws = veg_specs.iter().map(|s| s.yaw).collect();
    for (i, spec) in veg_specs.iter().enumerate() {
        let mat = match spec.kind {
            cryoxide_core::sim::VegetationKind::Tree => veg_models.tree_mat.clone(),
            _ => veg_models.bush_mat.clone(),
        }
        .unwrap_or_else(|| prop_mat.clone());
        commands.spawn((
            VegetationMesh(i),
            Mesh3d(meshes.add(world_mesh::MeshData::default().to_mesh())),
            MeshMaterial3d(mat),
            Transform::IDENTITY,
        ));
    }
    *sim = fresh;
    match player_id.as_deref_mut() {
        Some(p) => p.0 = new_player,
        None => commands.insert_resource(PlayerId(new_player)),
    }
    for mut f in follower.iter_mut() {
        f.0 = new_player;
    }
    decals.0 = world_mesh::DecalStore::default();
    current.0 = target;
    // Cross-scene snapshot load: restore into the fresh scene sim
    // (deterministic restoration — the snapshot replaces the
    // carried fresh state wholesale).
    if let Some(path) = pending.0.take() {
        match load_snapshot_from(&mut sim.0, &path) {
            Ok(tick) => {
                notice.0 = format!("loaded {} (tick {tick})", path.display());
                eprintln!("cryoxide: {}", notice.0);
                if let Some(first) = sim.0.entities().first() {
                    let pid = first.id;
                    match player_id.as_deref_mut() {
                        Some(p) => p.0 = pid,
                        None => commands.insert_resource(PlayerId(pid)),
                    }
                    for mut f in follower.iter_mut() {
                        f.0 = pid;
                    }
                }
            }
            Err(e) => {
                notice.0 = format!("load failed: {e}");
                eprintln!("cryoxide: {}", notice.0);
            }
        }
    }
    eprintln!(
        "cryoxide: scene transition -> {target:?} complete (carried hp={:.0} medkits={} grenades={})",
        carry.health, carry.medkits, carry.grenades
    );
}

