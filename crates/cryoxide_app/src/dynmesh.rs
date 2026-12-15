//! Dynamic presentation: per-frame dynamic/transparent mesh
//! rebuilds from sim state, impact decals, viewmodel rig grip,
//! and distance LOD swapping. Read-only over the sim.

use bevy::prelude::*;
use cryoxide_bevy::SimWorld;
use cryoxide_core::inventory::ItemKind;
use cryoxide_core::math::Vec3 as CoreVec3;
use crate::audio::{FaceSync, MusicHandle, VorbisPcmAudio};
use crate::characters::{PosedChicken, PosedHarry, PosedHelena};
use crate::input::{AgentAnimPhases, anim_state_latch, clip_tick_from_phase};
use crate::world_mesh;
use crate::frontend::MenuOpen;
use crate::world::ViewmodelMesh;
use crate::{CurrentScene, PlayerCamera, PlayerId, PlayerView, SceneKind, Started, TerrainRes};

pub(crate) fn build_dynamic_mesh(
    harry: Option<&PosedHarry>,
    chicken: Option<&PosedChicken>,
    helena: Option<&PosedHarry>,
    sim: &cryoxide_core::sim::Simulation,
    lip_weights: Option<(f32, f32)>,
    anim_phases: &mut std::collections::HashMap<
        u64,
        (
            cryoxide_core::anim::ProceduralAnim,
            cryoxide_core::anim::AnimStateMachine,
        ),
    >,
    anim_dt: f32,
) -> world_mesh::MeshData {
    let mut data = world_mesh::MeshData::default();
    for agent in sim.agents() {
        if let Some(e) = sim.entity(agent.entity_id) {
            if e.alive {
                let speed = (e.velocity.x * e.velocity.x + e.velocity.z * e.velocity.z).sqrt();
                // Stateful locomotion state with hysteresis (per agent),
                // so the clip blend does not flap at speed thresholds.
                let state = anim_state_latch(anim_phases, agent.entity_id, speed, e.grounded);
                // Integrated skeletal animation: skin the Helena
                // full-body skeleton per agent with speed-blended
                // clips (idle/walk/run) when the posed character
                // loaded; falls back to the tinted capsule box
                // otherwise. (The Harry model is head-only —
                // 0.33 m, test-pinned — so it is not used here.)
                // Tint is provisional (dynamic mesh has no texture
                // binding yet); geometry/animation are real.
                // Distance-driven locomotion phase per agent (dt from
                // the frame clock; the sampler is deterministic).
                let phase = {
                    let a = &mut anim_phases.entry(agent.entity_id).or_insert_with(|| {
                        (
                            cryoxide_core::anim::ProceduralAnim::new(
                                cryoxide_core::anim::AnimConfig::default(),
                            ),
                            cryoxide_core::anim::AnimStateMachine::new(),
                        )
                    });
                    a.0.step(anim_dt, speed, e.grounded);
                    a.0.phase
                };
                let skinned = helena.map(|h| {
                    let weights = cryoxide_core::anim::clip_blend_weights(state, speed);
                    let tick = clip_tick_from_phase(phase, h.max_tick)
                        .wrapping_add(agent.entity_id as u32 * 7);
                    let posed = h.blended_locomotion_positions(tick, weights);
                    let f = agent.facing;
                    let yaw = if f.x * f.x + f.z * f.z > 1e-9 { f.x.atan2(-f.z) } else { 0.0 };
                    data.extend_transformed(
                        &posed,
                        &h.normals,
                        &h.uvs,
                        &h.indices,
                        Quat::from_rotation_y(yaw),
                        Vec3::new(e.position.x, e.position.y, e.position.z),
                        Vec3::ONE,
                        [0.92, 0.87, 0.8, 1.0],
                    );
                });
                if skinned.is_none() {
                    // Locomotion bob from the sim-driven anim state.
                    let tick = sim.tick() as f32;
                    let bob = match state {
                        cryoxide_core::anim::AnimState::Walk => 0.05 * (tick * 0.35).sin().abs(),
                        cryoxide_core::anim::AnimState::Run => 0.08 * (tick * 0.5).sin().abs(),
                        _ => 0.0,
                    };
                    data.push_box([e.position.x, e.position.y + 0.9 + bob, e.position.z], [0.4, 0.9, 0.4], [0.8, 0.2, 0.2], 1.0);
                }
            }
        }
    }
    for v in sim.vehicles() {
        // Vehicle presented as body + cabin + 4 wheels, yawed to
        // its heading (sim convention). The previous single
        // saturated-blue unrotated box read as a flat slab artifact
        // whenever it was near the camera.
        let p = [v.position.x, v.position.y, v.position.z];
        let (s, c) = v.yaw.sin_cos();
        let fwd = [s, 0.0, -c];
        let right = [c, 0.0, s];
        let at = |rf: f32, up: f32, ff: f32| -> [f32; 3] {
            [
                p[0] + right[0] * rf + fwd[0] * ff,
                p[1] + up,
                p[2] + right[2] * rf + fwd[2] * ff,
            ]
        };
        data.push_box_yaw(at(0.0, 0.62, 0.0), [0.9, 0.42, 2.1], [0.34, 0.38, 0.26], 1.0, v.yaw);
        data.push_box_yaw(at(0.0, 1.22, -0.3), [0.75, 0.34, 0.95], [0.22, 0.27, 0.21], 1.0, v.yaw);
        for (rf, ff) in [(-0.88, 1.35), (0.88, 1.35), (-0.88, -1.35), (0.88, -1.35)] {
            data.push_box_yaw(at(rf, 0.3, ff), [0.24, 0.3, 0.3], [0.07, 0.07, 0.07], 1.0, v.yaw);
        }
    }
    for pk in sim.pickups().iter().filter(|pk| !pk.taken) {
        data.push_box([pk.position.x, pk.position.y + 0.25, pk.position.z], [0.18, 0.18, 0.18], [0.2, 0.9, 0.3], 1.0);
    }
    // Vegetation is presented by dedicated per-instance entities
    // (real CGF models, health-scaled) — see
    // update_vegetation_meshes. It is deliberately not part of the
    // merged dynamic box mesh anymore.
    for b in sim.bodies() {
        data.push_box([b.position.x, b.position.y, b.position.z], [b.radius, b.radius, b.radius], [0.85, 0.25, 0.2], 1.0);
    }
    if let Some(h) = harry {
        let base = data.positions.len() as u32;
        let tick = if h.max_tick > 0 { h.tick % h.max_tick } else { 0 };
        // Idle amplitude modulated by the player's locomotion state
        // (showcase coupling; no locomotion clips exist for this skeleton).
        let player_speed = sim
            .entities()
            .first()
            .map(|e| (e.velocity.x * e.velocity.x + e.velocity.z * e.velocity.z).sqrt())
            .unwrap_or(0.0);
        let player_grounded = sim.entities().first().map(|e| e.grounded).unwrap_or(true);
        let rest_w = match cryoxide_core::anim::anim_state_for(player_speed, player_grounded) {
            cryoxide_core::anim::AnimState::Idle => 0.0,
            cryoxide_core::anim::AnimState::Walk => 0.4,
            cryoxide_core::anim::AnimState::Run => 0.7,
            cryoxide_core::anim::AnimState::Airborne => 0.55,
        };
        // Facial morphs: audio-driven lip-sync weights when music is
        // playing, else the documented demo sine cycle.
        let (jaw_w, lip_w) = lip_weights.unwrap_or_else(|| {
            (
                0.5 + 0.5 * (tick as f32 * 0.04).sin(),
                0.5 + 0.5 * (tick as f32 * 0.03 + 1.7).sin(),
            )
        });
        for p in h.blended_morphed_positions(tick, rest_w, &[("jaw_dropper", jaw_w), ("lip_pucker", lip_w)]) {
            data.positions.push([p[0] + 2.5, p[1], p[2] + 2.5]);
            data.normals.push([0.0, 1.0, 0.0]);
            data.uvs.push([0.0, 0.0]);
            data.colors.push([0.72, 0.58, 0.45, 1.0]);
        }
        data.indices.extend(h.indices.iter().map(|i| i + base));
        // Helmet attachment on the posed head bone (same +2.5 placement).
        if let Some(head) = h.bone_world_position(tick, "head") {
            data.push_box(
                [head[0] + 2.5, head[1] + 0.13, head[2] + 2.5],
                [0.16, 0.09, 0.16],
                [0.25, 0.22, 0.18],
                1.0,
            );
        }
    }
    if let Some(helena) = helena {
        // True locomotion blend driven by the player's anim state.
        let p_speed = sim
            .entities()
            .first()
            .map(|e| (e.velocity.x * e.velocity.x + e.velocity.z * e.velocity.z).sqrt())
            .unwrap_or(0.0);
        let p_grounded = sim.entities().first().map(|e| e.grounded).unwrap_or(true);
        let state = cryoxide_core::anim::anim_state_for(p_speed, p_grounded);
        let weights = cryoxide_core::anim::clip_blend_weights(state, p_speed);
        let base = data.positions.len() as u32;
        for p in helena.blended_locomotion_positions(helena.tick, weights) {
            data.positions.push([p[0] - 2.5, p[1], p[2] + 2.5]);
            data.normals.push([0.0, 1.0, 0.0]);
            data.uvs.push([0.0, 0.0]);
            data.colors.push([0.72, 0.58, 0.45, 1.0]);
        }
        data.indices.extend(helena.indices.iter().map(|i| i + base));
    }
    if let Some(c) = chicken {
        let base = data.positions.len() as u32;
        let tick = if c.max_tick > 0 { c.tick % c.max_tick } else { 0 };
        for p in c.posed_positions(tick) {
            data.positions.push([p[0] - 2.5, p[1], p[2] + 2.5]);
            data.normals.push([0.0, 1.0, 0.0]);
            data.uvs.push([0.0, 0.0]);
            data.colors.push([0.85, 0.82, 0.72, 1.0]);
        }
        data.indices.extend(c.indices.iter().map(|i| i + base));
    }
    data
}

/// Translucent water volumes (blend material; drawn after opaque),
/// sorted far-to-near from `eye` so overlapping volumes blend in
/// painter's order (per-box sorting; triangles within a box keep the
/// authored topology).
pub(crate) fn build_transparent_mesh(sim: &cryoxide_core::sim::Simulation, eye: [f32; 3]) -> world_mesh::MeshData {
    let mut waters: Vec<_> = sim.waters().iter().collect();
    waters.sort_by(|a, b| {
        let da = a.aabb.center();
        let db = b.aabb.center();
        let dist_a = (da.x - eye[0]).powi(2) + (da.y - eye[1]).powi(2) + (da.z - eye[2]).powi(2);
        let dist_b = (db.x - eye[0]).powi(2) + (db.y - eye[1]).powi(2) + (db.z - eye[2]).powi(2);
        dist_b.partial_cmp(&dist_a).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut data = world_mesh::MeshData::default();
    for w in waters {
        let c = w.aabb.center();
        let h = (w.aabb.max - w.aabb.min) * 0.5;
        data.push_box([c.x, c.y, c.z], [h.x, h.y, h.z], [0.15, 0.35, 0.8], 0.45);
    }
    data
}

/// First-person viewmodel mesh data: one elongated receiver box plus a
/// barrel tip, authored around the origin (forward = -Z).
pub(crate) fn build_viewmodel_mesh() -> world_mesh::MeshData {
    let mut data = world_mesh::MeshData::default();
    // Mid-grey vertex colors: the previous 0.16/0.10 multiplied the
    // material tint down to a near-black wedge on screen.
    data.push_box([0.0, 0.0, -0.18], [0.045, 0.06, 0.24], [0.52, 0.52, 0.55], 1.0);
    data.push_box([0.0, 0.015, -0.52], [0.018, 0.018, 0.1], [0.38, 0.38, 0.38], 1.0);
    data
}

/// Grip attachment (grenade pouch): visible while the player carries
/// grenades, positioned at the viewmodel grip socket each frame.
#[derive(Component)]
pub(crate) struct AttachmentMesh;

/// Live impact decals (presentation-only; placement raycasts read sim
/// state, never write it).
#[derive(Resource, Default)]
pub(crate) struct Decals(pub(crate) world_mesh::DecalStore);

#[derive(Component)]
pub(crate) struct DecalMesh;

/// On the same click that fires, raycast read-only and drop a decal at
/// the hit surface. Runs after `player_input` in FixedUpdate so the
/// grab state matches the shot that was queued.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_decals_on_fire(
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    view: Res<PlayerView>,
    started: Res<Started>,
    menu: Res<MenuOpen>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    terrain: Res<TerrainRes>,
    scene: Res<CurrentScene>,
    mut decals: ResMut<Decals>,
    mut was_grabbed: Local<bool>,
) {
    // Decal raycasts use the island terrain resource; skip in the
    // demo scene (its terrain is not the TerrainRes one).
    if scene.0 != SceneKind::Island {
        return;
    }
    let clicked = mouse_buttons.just_pressed(MouseButton::Left);
    let fire_click = clicked && *was_grabbed && started.0 && !menu.0;
    *was_grabbed = view.cursor_grabbed;
    if !fire_click {
        return;
    }
    let Some(pid) = player_id.as_ref() else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };
    if !entity.alive || sim.0.vehicle_of_driver(pid.0).is_some() {
        return;
    }
    let eye = view.rig.eye_position(entity.position);
    let (yaw, pitch) = (view.rig.target_yaw(), view.rig.target_pitch());
    let dir = CoreVec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos());
    let targets: Vec<_> = sim
        .0
        .entities()
        .iter()
        .filter(|e| e.id != pid.0)
        .cloned()
        .collect();
    if let Some(hit) = cryoxide_core::combat::raycast(
        eye,
        dir,
        cryoxide_core::sim::WEAPON_RANGE,
        sim.0.colliders(),
        Some(&terrain.0),
        sim.0.config().ground_y,
        sim.0.bodies(),
        &targets,
    ) {
        decals.0.add(world_mesh::Decal {
            center: [hit.point.x, hit.point.y, hit.point.z],
            normal: [hit.normal.x, hit.normal.y, hit.normal.z],
            size: 0.35,
        });
    }
}

/// Refresh the decal mesh entity from the store.
pub(crate) fn update_decal_mesh(
    mut meshes: ResMut<Assets<Mesh>>,
    decals: Res<Decals>,
    mut mesh_q: Query<&Mesh3d, With<DecalMesh>>,
) {
    if let Ok(handle) = mesh_q.single_mut() {
        if let Some(mesh) = meshes.get_mut(handle) {
            *mesh = world_mesh::build_decal_mesh(&decals.0.decals).to_mesh();
        }
    }
}

/// Attach the viewmodel to the rendered view each frame (hidden while
/// driving/menu). Orientation looks along the rig's forward vector.
pub(crate) fn update_viewmodel(
    view: Res<PlayerView>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    menu: Res<MenuOpen>,
    started: Res<Started>,
    mut vm: Query<(&mut Transform, &mut Visibility), With<ViewmodelMesh>>,
    mut att: Query<(&mut Transform, &mut Visibility), (With<AttachmentMesh>, Without<ViewmodelMesh>)>,
) {
    let Ok((mut t, mut vis)) = vm.single_mut() else { return };
    let driving = player_id
        .as_ref()
        .is_some_and(|pid| sim.0.vehicle_of_driver(pid.0).is_some());
    if menu.0 || !started.0 || driving {
        *vis = Visibility::Hidden;
        if let Ok((_, mut avis)) = att.single_mut() {
            *avis = Visibility::Hidden;
        }
        return;
    }
    *vis = Visibility::Inherited;
    let Some(pid) = player_id.as_ref() else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };
    let eye = view.rig.eye_position(entity.position);
    let pos = view.rig.viewmodel_position(eye);
    let fwd = view.rig.forward();
    let target = Vec3::new(pos.x + fwd.x, pos.y + fwd.y, pos.z + fwd.z);
    *t = Transform::from_translation(Vec3::new(pos.x, pos.y, pos.z)).looking_at(target, Vec3::Y);
    // 0.55 (was 0.75): at the 0.45 m anchor the receiver filled too
    // much of the frame in screenshots.
    t.scale = Vec3::splat(0.55);
    // Grip attachment follows the grip socket; shown only while the
    // player actually carries grenades (sim inventory state).
    if let Ok((mut at, mut avis)) = att.single_mut() {
        let grip = view
            .rig
            .viewmodel_socket_position(cryoxide_core::camera::ViewmodelSocket::Grip, eye);
        *at = Transform::from_translation(Vec3::new(grip.x, grip.y, grip.z)).looking_at(target, Vec3::Y);
        *avis = if entity.item_count(ItemKind::Grenade) > 0 {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// A prop with distance-swapped LOD meshes.
#[derive(Component)]
pub(crate) struct LodProp {
    pub(crate) center: Vec3,
    pub(crate) levels: Vec<Handle<Mesh>>,
    pub(crate) tracker: world_mesh::LodTracker,
}

/// Swap prop LOD meshes by camera distance (hysteresis prevents flap).
pub(crate) fn update_lod_props(
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
    mut props: Query<(&mut LodProp, &mut Mesh3d)>,
) {
    let Ok(cam) = camera.single() else { return };
    let eye = cam.translation();
    for (mut lp, mut mesh) in &mut props {
        if lp.levels.is_empty() {
            continue;
        }
        let d = eye.distance(lp.center);
        if lp.tracker.update(d) {
            let lod = lp.tracker.lod().min(lp.levels.len() - 1);
            *mesh = Mesh3d(lp.levels[lod].clone());
        }
    }
}

#[derive(Component)]
pub(crate) struct DynamicMesh;

#[derive(Component)]
pub(crate) struct WaterMesh;

/// Refresh the per-frame dynamic/water mesh assets from sim state.
pub(crate) fn update_dynamic_meshes(
    mut meshes: ResMut<Assets<Mesh>>,
    harry: Option<Res<PosedHarry>>,
    chicken: Option<Res<PosedChicken>>,
    mut helena: Option<ResMut<PosedHelena>>,
    sim: Res<SimWorld>,
    music: Res<MusicHandle>,
    music_assets: Res<Assets<VorbisPcmAudio>>,
    mut face: ResMut<FaceSync>,
    time: Res<Time>,
    mut phases: ResMut<AgentAnimPhases>,
    mut music_cursor: Local<usize>,
    mut dynamic: Query<&Mesh3d, With<DynamicMesh>>,
    mut water: Query<&Mesh3d, With<WaterMesh>>,
    camera: Query<&GlobalTransform, With<PlayerCamera>>,
) {
    if let Some(h) = helena.as_deref_mut() {
        h.0.tick = h.0.tick.wrapping_add(1);
    }
    // Lip-sync weights from the music envelope (512-sample chunks).
    let lip_weights = music.0.as_ref().and_then(|handle| music_assets.get(handle)).map(|audio| {
        let samples = &audio.samples;
        if samples.is_empty() {
            return face.0.update(0.0);
        }
        let start = *music_cursor % samples.len();
        let end = (start + 512).min(samples.len());
        let amp = cryoxide_core::anim::rms_amplitude(&samples[start..end]);
        *music_cursor = end % samples.len();
        face.0.update(amp)
    });
    let data = build_dynamic_mesh(
        harry.as_deref(),
        chicken.as_deref(),
        helena.as_deref().map(|h| &h.0),
        &sim.0,
        lip_weights,
        &mut phases.0,
        time.delta_secs(),
    );
    if let Ok(handle) = dynamic.single_mut() {
        if let Some(mesh) = meshes.get_mut(handle) {
            *mesh = data.to_mesh();
        }
    }
    let eye = camera
        .single()
        .map(|t| t.translation().to_array())
        .unwrap_or([0.0, 0.0, 0.0]);
    let tdata = build_transparent_mesh(&sim.0, eye);
    if let Ok(handle) = water.single_mut() {
        if let Some(mesh) = meshes.get_mut(handle) {
            // Water has no content most frames: keep the shared fallback.
            *mesh = tdata.to_mesh();
        }
    }
}

