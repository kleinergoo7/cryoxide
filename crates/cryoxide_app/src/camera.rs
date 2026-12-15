//! Camera follow + terrain/veg streaming: rig update from sim
//! state, sky follow, FPS log, and patch recentring rebuilds.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use cryoxide_bevy::{SimPaused, SimWorld};
use cryoxide_core::terrain::Heightfield;
use crate::frontend::{MenuNotice, MenuOpen, MenuRoot, MenuText, SelectedSlot, SlotInfo, list_slots, menu_text, slot_dir, slots_menu_text, start_menu_text};
use crate::settings::Settings;
use crate::level::LevelData;
use crate::state::{CurrentScene, LoadState, PlayerCamera, PlayerView, SceneKind, Started,
    TerrainRes, TerrainShift};
use crate::world::{SkyDome, TerrainPatchCentre, TerrainPatchMesh, VegCoverMesh, VegObjectMesh,
    StaticDecalMesh, StaticObjectMesh, StripMesh, VegStreamData, build_decal_mesh,
    build_static_object_mesh, build_strip_mesh, build_terrain_patch, build_veg_cover_mesh,
    build_veg_object_mesh};
use crate::{PlayerId, VegetationModels};

pub(crate) fn forward_xz(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, -yaw.cos())
}

pub(crate) fn right_xz(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, yaw.sin())
}

#[allow(dead_code)]
pub(crate) fn toggle_menu(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    load: Res<LoadState>,
    mut menu: ResMut<MenuOpen>,
    mut paused: ResMut<SimPaused>,
    mut started: ResMut<Started>,
    mut view: ResMut<PlayerView>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if !started.0 {
        if load.done && keys.just_pressed(KeyCode::Enter) {
            started.0 = true;
            menu.0 = false;
            paused.0 = false;
        }
        return;
    }
    if keys.just_pressed(settings.binds.pause) {
        menu.0 = !menu.0;
        paused.0 = menu.0;
        // Opening the menu releases the cursor; closing it does NOT
        // re-grab (the user clicks inside the window to grab again).
        if let Ok(mut cursor) = cursors.single_mut() {
            cursor.grab_mode = CursorGrabMode::None;
            cursor.visible = true;
        }
        view.cursor_grabbed = false;
    }
}

#[allow(dead_code)]
pub(crate) fn update_menu(
    menu: Res<MenuOpen>,
    started: Res<Started>,
    load: Res<LoadState>,
    settings: Res<Settings>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    selected: Res<SelectedSlot>,
    notice: Res<MenuNotice>,
    mut root: Query<&mut Node, With<MenuRoot>>,
    mut text: Query<&mut Text, With<MenuText>>,
    mut slot_cache: Local<Option<(u64, Vec<SlotInfo>)>>,
    mut frame: Local<u64>,
) {
    let open = menu.0 || !started.0;
    if let Ok(mut node) = root.single_mut() {
        let target = if open { Display::Flex } else { Display::None };
        if node.display != target {
            node.display = target;
        }
    }
    if open {
        if let Ok(mut t) = text.single_mut() {
            let (hp, max) = player_id
                .as_ref()
                .and_then(|pid| sim.0.entity(pid.0))
                .map(|e| (e.health, e.max_health))
                .unwrap_or((0.0, 0.0));
            let enemies_alive = sim
                .0
                .agents()
                .iter()
                .filter(|a| sim.0.entity(a.entity_id).is_some_and(|e| e.alive))
                .count();
            let vehicle_speed = player_id
                .as_ref()
                .and_then(|pid| sim.0.vehicle_of_driver(pid.0))
                .map(|v| v.speed);
            let line = if started.0 {
                // Slot files are ~67 MB island snapshots; parsing
                // them every frame stalls the menu refresh (the
                // post-save screenshot showed a stale list).
                // Cache the listing, refreshing every ~90 frames.
                *frame += 1;
                let stale = match &*slot_cache {
                    Some((at, _)) => *frame - *at >= 90,
                    None => true,
                };
                if stale {
                    *slot_cache = Some((*frame, list_slots(&slot_dir())));
                }
                let slots = &slot_cache.as_ref().expect("cache just filled").1;
                let slots_text = slots_menu_text(slots, selected.0, &notice.0);
                menu_text(sim.0.tick(), hp, max, enemies_alive, vehicle_speed, &settings, &slots_text)
            } else if load.done {
                start_menu_text().to_string()
            } else {
                format!("{}\n\n{}", start_menu_text(), load.text())
            };
            if t.0 != line {
                t.0 = line;
            }
        }
    }
}


/// Env-gated FPS logger state (`CRYOXIDE_FPS_LOG=1` prints
/// average FPS + frame time every ~2 s of simulated time).
#[derive(Default)]
pub(crate) struct FpsLog {
    pub(crate) frames: u32,
    pub(crate) acc: f32,
    pub(crate) enabled: Option<bool>,
}

/// Bundled mesh queries for terrain-stream rebuilds (keeps
/// `follow_camera_and_player` under Bevy's system-param limit).
#[derive(SystemParam)]
pub(crate) struct StreamMeshQueries<'w, 's> {
    pub(crate) patch: Query<'w, 's, &'static Mesh3d, With<TerrainPatchMesh>>,
    pub(crate) cover: Query<'w, 's, &'static Mesh3d, With<VegCoverMesh>>,
    pub(crate) objects: Query<'w, 's, (&'static Mesh3d, &'static VegObjectMesh)>,
    pub(crate) decals: Query<'w, 's, (&'static Mesh3d, &'static StaticDecalMesh)>,
    pub(crate) statics: Query<'w, 's, (&'static Mesh3d, &'static StaticObjectMesh)>,
    pub(crate) strips: Query<'w, 's, (&'static Mesh3d, &'static StripMesh)>,
}

pub(crate) fn follow_camera_and_player(
    time: Res<Time>,
    mut view: ResMut<PlayerView>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    mut camera: Query<(&mut Transform, &mut Projection), With<PlayerCamera>>,
    mut sky: Query<&mut Transform, (With<SkyDome>, Without<PlayerCamera>)>,
    terrain: Res<TerrainRes>,
    level: Res<LevelData>,
    scene: Res<CurrentScene>,
    mut centre: ResMut<TerrainPatchCentre>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut trigger_cache: Local<Option<f32>>,
    veg_data: Res<VegStreamData>,
    stream_q: StreamMeshQueries,
    mut fps_log: Local<FpsLog>,
) {
    let Some(pid) = player_id else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };

    // Advance the deterministic camera rig (smoothing/FOV/head-bob)
    // from the authoritative entity state.
    let horizontal_speed = (entity.velocity.x * entity.velocity.x
        + entity.velocity.z * entity.velocity.z)
        .sqrt();
    view.rig.update(time.delta_secs(), horizontal_speed, entity.grounded);

    let eye_core = view.rig.eye_position(entity.position);
    let eye = Vec3::new(eye_core.x, eye_core.y, eye_core.z);
    let fwd_core = view.rig.forward();
    let forward = Vec3::new(fwd_core.x, fwd_core.y, fwd_core.z);
    if let Ok((mut cam_t, mut projection)) = camera.single_mut() {
        *cam_t = Transform::from_translation(eye).looking_at(eye + forward, Vec3::Y);
        if let Projection::Perspective(persp) = &mut *projection {
            persp.fov = view.rig.fov_deg().to_radians();
            // Cover the 8 km terrain patch + 9 km sky dome (default
            // far is only 1000 m).
            persp.far = 20000.0;
        }
    }
    if let Ok(mut sky_t) = sky.single_mut() {
        sky_t.translation = eye;
    }

    // FPS diagnostics (opt-in): average over ~2 s windows.
    let enabled = *fps_log.enabled.get_or_insert_with(|| {
        std::env::var_os("CRYOXIDE_FPS_LOG").is_some_and(|v| v != "0")
    });
    if enabled {
        fps_log.frames += 1;
        fps_log.acc += time.delta_secs();
        if fps_log.acc >= 2.0 {
            let fps = fps_log.frames as f32 / fps_log.acc;
            eprintln!(
                "cryoxide: fps {fps:.1} (frame {:.2} ms, {} frames/{:.2}s) eye=({:.1},{:.1},{:.1}) yaw={:.2} pitch={:.2}",
                1000.0 / fps,
                fps_log.frames,
                fps_log.acc,
                eye.x,
                eye.y,
                eye.z,
                view.rig.view_yaw(),
                view.rig.view_pitch()
            );
            fps_log.frames = 0;
            fps_log.acc = 0.0;
        }
    }

    // Terrain streaming: rebuild the render patch around the
    // player when they travel past the trigger distance from
    // the patch centre (island only; the demo scene is tiny).
    // Trigger defaults to 768 m (patch half-extent is 1028 m);
    // CRYOXIDE_PATCH_TRIGGER_M overrides for automated runs.
    if scene.0 == SceneKind::Island {
        let trigger = *trigger_cache.get_or_insert_with(|| {
            std::env::var_os("CRYOXIDE_PATCH_TRIGGER_M")
                .and_then(|v| v.to_str().and_then(|s| s.parse::<f32>().ok()))
                .filter(|v| *v > 0.0)
                .unwrap_or(768.0)
        });
        let dx = entity.position.x - centre.0[0];
        let dz = entity.position.z - centre.0[1];
        if dx * dx + dz * dz > trigger * trigger {
            let started = std::time::Instant::now();
            let patch = build_terrain_patch(
                &terrain.0,
                &level,
                [entity.position.x, entity.position.z],
            );
            if let Ok(handle) = stream_q.patch.single() {
                if let Some(mesh) = meshes.get_mut(handle) {
                    *mesh = patch.to_mesh();
                }
            }
            centre.0 = [entity.position.x, entity.position.z];
            // Vegetation layers follow the patch: rebuild cover +
            // typed meshes for the new centre from retained
            // decoded instances (no pak IO on this path).
            let mut cover_n = 0usize;
            let mut typed_n = 0usize;
            if let Some(geom) = &veg_data.cover_geom {
                let m = build_veg_cover_mesh(&veg_data.cover_instances, geom, centre.0);
                cover_n = if geom.positions.is_empty() { 0 } else { m.positions.len() / geom.positions.len() };
                if let Ok(handle) = stream_q.cover.single() {
                    if let Some(mesh) = meshes.get_mut(handle) {
                        *mesh = m.to_mesh();
                    }
                }
            }
            for (type_idx, geom) in &veg_data.type_geoms {
                let m = build_veg_object_mesh(&veg_data.typed_instances, geom, centre.0, *type_idx);
                if !geom.positions.is_empty() {
                    typed_n += m.positions.len() / geom.positions.len();
                }
                for (handle, VegObjectMesh(t)) in stream_q.objects.iter() {
                    if t == type_idx {
                        if let Some(mesh) = meshes.get_mut(handle) {
                            *mesh = m.to_mesh();
                        }
                        break;
                    }
                }
            }
            // Octree placement layers follow the patch too:
            // type-9 decals, type-1 static objects, type-12
            // strips — rebuilt from retained records/geoms.
            let mut decal_n = 0usize;
            for mat_byte in &veg_data.decal_groups {
                let (m, n) = build_decal_mesh(
                    &veg_data.decal_records, centre.0, veg_data.terrain_shift, *mat_byte,
                );
                decal_n += n;
                for (handle, StaticDecalMesh(b)) in stream_q.decals.iter() {
                    if b == mat_byte {
                        if let Some(mesh) = meshes.get_mut(handle) {
                            *mesh = m.to_mesh();
                        }
                        break;
                    }
                }
            }
            let mut static_n = 0usize;
            for ((model_idx, mat_b), geom) in &veg_data.static_geoms {
                let (m, n) = build_static_object_mesh(
                    &veg_data.static_records, geom, centre.0, veg_data.terrain_shift, *model_idx, *mat_b,
                );
                static_n += n;
                for (handle, StaticObjectMesh(mi, mb)) in stream_q.statics.iter() {
                    if mi == model_idx && mb == mat_b {
                        if let Some(mesh) = meshes.get_mut(handle) {
                            *mesh = m.to_mesh();
                        }
                        break;
                    }
                }
            }
            let mut strip_n = 0usize;
            for mat_b in &veg_data.strip_groups {
                let (m, n) = build_strip_mesh(
                    &veg_data.strip_records, centre.0, veg_data.terrain_shift, *mat_b,
                );
                strip_n += n;
                for (handle, StripMesh(mb)) in stream_q.strips.iter() {
                    if mb == mat_b {
                        if let Some(mesh) = meshes.get_mut(handle) {
                            *mesh = m.to_mesh();
                        }
                        break;
                    }
                }
            }
            eprintln!(
                "cryoxide: terrain patch streamed to ({:.0}, {:.0}) in {:?} (vegetation cover={} typed={} decals={} statics={} strips={})",
                entity.position.x,
                entity.position.z,
                started.elapsed(),
                cover_n,
                typed_n,
                decal_n,
                static_n,
                strip_n
            );
        }
    }
}

