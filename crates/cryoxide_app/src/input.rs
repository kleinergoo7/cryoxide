//! Player input collection: keyboard/mouse sampling into queued
//! `InputFrame`s (the only presentation→sim write path), cursor
//! grab policy, and animation/aim helpers.

use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use cryoxide_bevy::{InputQueue, SimWorld};
use cryoxide_core::math::Vec3 as CoreVec3;
use cryoxide_core::sim::InputFrame;
use cryoxide_core::terrain::Heightfield;
use crate::console::DevConsole;
use crate::frontend::{FrontendScript, MenuOpen, SuppressNextGrab};
use crate::{PlayerId, PlayerView, Settings, Started, forward_xz, right_xz};

/// Equipment key presses sampled this tick (presentation → input).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct EquipmentKeys {
    pub(crate) medkit: bool,
    pub(crate) grenade: bool,
    pub(crate) dash: bool,
    pub(crate) surge: bool,
    pub(crate) throttle: f32,
    pub(crate) steer: f32,
    pub(crate) brake: bool,
    pub(crate) enter_vehicle: bool,
    pub(crate) exit_vehicle: bool,
    /// Primary fire (edge-triggered) and world-space aim direction.
    pub(crate) fire: bool,
    pub(crate) aim: CoreVec3,
}

pub(crate) fn build_input_frame(accel: CoreVec3, jump: bool, eq: EquipmentKeys) -> InputFrame {
    InputFrame {
        accel,
        jump,
        damage: 0.0,
        fire: eq.fire,
        aim: eq.aim,
        use_medkit: eq.medkit,
        throw_grenade: eq.grenade,
        dash: eq.dash,
        surge: eq.surge,
        vehicle_throttle: eq.throttle,
        vehicle_steer: eq.steer,
        vehicle_brake: eq.brake,
        enter_vehicle: eq.enter_vehicle,
        exit_vehicle: eq.exit_vehicle,
    }
}


pub(crate) fn player_input(
    started: Res<Started>,
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mouse_buttons: Res<ButtonInput<MouseButton>>,
    mut view: ResMut<PlayerView>,
    mut mouse_motion: MessageReader<MouseMotion>,
    mut cursors: Query<&mut CursorOptions, With<PrimaryWindow>>,
    sim: Res<SimWorld>,
    player_id: Option<Res<PlayerId>>,
    menu: Res<MenuOpen>,
    console: Res<DevConsole>,
    mut queue: ResMut<InputQueue>,
    mut suppress_grab: ResMut<SuppressNextGrab>,
    script: Res<FrontendScript>,
) {
    if menu.0 || !started.0 || console.open {
        for _ in mouse_motion.read() {}
        queue.0.push_back(InputFrame::default());
        return;
    }
    // The cursor is grabbed ONLY when the user clicks (never on startup),
    // and Escape always releases it. A click that just activated a
    // frontend button (closing the menu) must not grab: suppress it.
    let clicked = mouse_buttons.just_pressed(MouseButton::Left) && !suppress_grab.0;
    suppress_grab.0 = false;
    // Scripted input (headless verification) merges with real input:
    // held keys for movement, one-shot edges for actions, a fire edge.
    let down = |k: KeyCode| keys.pressed(k) || script.held(k);
    let tap = |k: KeyCode| keys.just_pressed(k) || script.tapped(k);
    let script_fire = script.fire();
    let script_held_fire = script.held_fire();
    let was_grabbed = view.cursor_grabbed;
    let released = keys.just_pressed(KeyCode::Escape);
    if let Ok(mut cursor) = cursors.single_mut() {
        let (want_grab, want_hide) = next_cursor_state(
            clicked,
            released,
            cursor.grab_mode != CursorGrabMode::None,
        );
        cursor.grab_mode = if want_grab { CursorGrabMode::Locked } else { CursorGrabMode::None };
        cursor.visible = !want_hide;
        view.cursor_grabbed = want_grab;
    }

    for event in mouse_motion.read() {
        view.rig.add_mouse(event.delta.x, event.delta.y);
    }

    // Movement uses the target yaw (immediate response); the rendered
    // camera uses the rig's smoothed yaw/pitch.
    let binds = &settings.binds;
    let forward = forward_xz(view.rig.target_yaw());
    let right = right_xz(view.rig.target_yaw());
    let mut dir = Vec3::ZERO;
    if down(binds.forward) {
        dir += forward;
    }
    if down(binds.back) {
        dir -= forward;
    }
    if down(binds.right) {
        dir += right;
    }
    if down(binds.left) {
        dir -= right;
    }
    let accel_len = sim.0.config().player_accel;
    let accel = if dir.length_squared() > 0.0 {
        dir.normalize() * accel_len
    } else {
        Vec3::ZERO
    };
    let driving = player_id
        .as_ref()
        .is_some_and(|pid| sim.0.vehicle_of_driver(pid.0).is_some());
    let e_pressed = tap(binds.use_key);
    let equipment = EquipmentKeys {
        medkit: tap(binds.medkit),
        grenade: tap(binds.grenade),
        dash: tap(binds.dash),
        surge: tap(binds.surge),
        throttle: if driving {
            (down(binds.forward) as i32 - down(binds.back) as i32) as f32
        } else {
            0.0
        },
        steer: if driving {
            (down(binds.right) as i32 - down(binds.left) as i32) as f32
        } else {
            0.0
        },
        brake: driving && tap(binds.jump),
        enter_vehicle: e_pressed && !driving,
        exit_vehicle: e_pressed && driving,
        // Fire only once the cursor is already grabbed, so the click that
        // grabs it does not also shoot. Holding the button (or a scripted
        // fire token) repeats at FIRE_INTERVAL_TICKS (automatic weapon).
        fire: (was_grabbed
            && (clicked
                || auto_fire_due(
                    mouse_buttons.pressed(MouseButton::Left) || script_held_fire,
                    sim.0.tick(),
                    FIRE_INTERVAL_TICKS,
                ))
            || script_fire)
            && !driving,
        aim: if driving {
            CoreVec3::ZERO
        } else {
            let (yaw, pitch) = (view.rig.target_yaw(), view.rig.target_pitch());
            CoreVec3::new(yaw.sin() * pitch.cos(), pitch.sin(), -yaw.cos() * pitch.cos())
        },
    };
    queue.0.push_back(build_input_frame(
        if driving {
            CoreVec3::ZERO
        } else {
            CoreVec3::new(accel.x, accel.y, accel.z)
        },
        !driving && tap(binds.jump),
        equipment,
    ));
}

/// Hide destroyed level-box meshes and scale vegetation visuals
/// by remaining health fraction (presentation reads sim state).


/// Update and return an agent's hysteresis locomotion state (the state
/// machine lives with its per-agent animation phase).
pub(crate) fn anim_state_latch(
    phases: &mut std::collections::HashMap<
        u64,
        (
            cryoxide_core::anim::ProceduralAnim,
            cryoxide_core::anim::AnimStateMachine,
        ),
    >,
    id: u64,
    speed: f32,
    grounded: bool,
) -> cryoxide_core::anim::AnimState {
    let entry = phases.entry(id).or_insert_with(|| {
        (
            cryoxide_core::anim::ProceduralAnim::new(
                cryoxide_core::anim::AnimConfig::default(),
            ),
            cryoxide_core::anim::AnimStateMachine::new(),
        )
    });
    entry.1.update(speed, grounded)
}

/// Ticks between shots while the fire button is held (~10 shots/s at
/// the 60 Hz simulation rate).
pub(crate) const FIRE_INTERVAL_TICKS: u64 = 6;

/// Automatic-fire cadence: true on every `interval`-th tick while
/// `held`. A zero interval disables automatic fire.
pub(crate) fn auto_fire_due(held: bool, tick: u64, interval: u64) -> bool {
    held && interval > 0 && tick % interval == 0
}

/// Map a locomotion phase (radians, wrapped) onto a clip timeline of
/// `max_tick` frames: phase 0 = first frame, phase TAU = first frame
/// again. Negative phases wrap; a zero-length clip maps to 0.
pub(crate) fn clip_tick_from_phase(phase: f32, max_tick: u32) -> u32 {
    if max_tick == 0 || !phase.is_finite() {
        return 0;
    }
    let t = (phase / std::f32::consts::TAU).rem_euclid(1.0);
    ((t * max_tick as f32) as u32).min(max_tick - 1)
}

/// Per-agent locomotion phase (distance-driven) used to pick the
/// skeletal clip frame, so limb motion matches each agent's speed
/// instead of a shared global tick.
#[derive(Resource, Default)]
pub(crate) struct AgentAnimPhases(pub(crate) 
    std::collections::HashMap<
        u64,
        (
            cryoxide_core::anim::ProceduralAnim,
            cryoxide_core::anim::AnimStateMachine,
        ),
    >,
);


/// Aim the camera downhill from `spawn` (yaw only): gradient of the
/// heightfield in the Bevy XZ plane, forward convention
/// (sin(yaw), 0, -cos(yaw)). No-op on flat ground or bad sensitivity.
pub(crate) fn face_downhill(view: &mut PlayerView, terrain: &Heightfield, spawn: CoreVec3) {
    let e = 8.0f32;
    let hx = terrain.height_at(spawn.x + e, spawn.z).unwrap_or(spawn.y)
        - terrain.height_at(spawn.x - e, spawn.z).unwrap_or(spawn.y);
    let hz = terrain.height_at(spawn.x, spawn.z + e).unwrap_or(spawn.y)
        - terrain.height_at(spawn.x, spawn.z - e).unwrap_or(spawn.y);
    let (dx, dz) = (-hx, -hz);
    if dx * dx + dz * dz > 1e-6 {
        let want_yaw = dx.atan2(-dz);
        let delta = wrap_delta_angle(want_yaw - view.rig.target_yaw());
        let sens = view.rig.config().sensitivity;
        if sens > 0.0 && delta.is_finite() {
            view.rig.add_mouse(delta / sens, 0.0);
            view.rig.update(10.0, 0.0, true);
        }
    }
}

pub(crate) fn wrap_delta_angle(mut d: f32) -> f32 {
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}


/// Cursor grab decision: grab+hide only on a click, release on Escape
/// (release wins if both happen in one tick); otherwise keep state.
pub(crate) fn next_cursor_state(clicked: bool, released: bool, currently_grabbed: bool) -> (bool, bool) {
    if released {
        (false, false)
    } else if clicked {
        (true, true)
    } else {
        (currently_grabbed, currently_grabbed)
    }
}

