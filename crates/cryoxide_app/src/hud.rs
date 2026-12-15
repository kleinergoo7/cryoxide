//! HUD overlays: FPS readout, crosshair root, HUD text markers.

use bevy::prelude::*;
use cryoxide_core::inventory::{AbilityKind, ItemKind};
use cryoxide_core::sim::ENTER_VEHICLE_RANGE;
use crate::{LoadState, MissionFlow, PlayerId, Started};
use cryoxide_bevy::SimWorld;
use crate::frontend::MenuOpen;

#[derive(Component)]
pub(crate) struct HudText;

/// Centre crosshair overlay (visible only while playing).
#[derive(Component)]
pub(crate) struct CrosshairRoot;

/// Top-right FPS readout.
#[derive(Component)]
pub(crate) struct HudFps;

/// Smoothed frame-rate meter for the HUD (0.5 s windows).
#[derive(Resource, Default)]
pub(crate) struct FpsMeter {
    pub(crate) acc: f32,
    pub(crate) frames: u32,
    pub(crate) shown: f32,
}

/// HUD label for a measured frame rate (`--` before the first window).
pub(crate) fn fps_label(fps: f32) -> String {
    if fps.is_finite() && fps > 0.0 {
        format!("FPS {:.0}", fps)
    } else {
        "FPS --".to_string()
    }
}

pub(crate) fn update_fps_hud(
    time: Res<Time>,
    mut meter: ResMut<FpsMeter>,
    started: Res<Started>,
    menu: Res<MenuOpen>,
    mut text: Query<(&mut Text, &mut Node), With<HudFps>>,
) {
    meter.acc += time.delta_secs();
    meter.frames += 1;
    if meter.acc >= 0.5 {
        meter.shown = meter.frames as f32 / meter.acc;
        meter.acc = 0.0;
        meter.frames = 0;
    }
    if let Ok((mut t, mut node)) = text.single_mut() {
        node.display = if started.0 && !menu.0 { Display::Flex } else { Display::None };
        let label = fps_label(meter.shown);
        if t.0 != label {
            t.0 = label;
        }
    }
}

pub(crate) fn hud_line(
    health: f32,
    max_health: f32,
    medkits: u32,
    grenades: u32,
    dash_remaining: u64,
    surge_remaining: u64,
    vehicle_status: &str,
) -> String {
    let ready = |rem: u64| if rem == 0 { "ready".to_string() } else { format!("CD {rem}") };
    let base = format!(
        "HP {health:.0}/{max_health:.0} | [1] Medkit x{medkits}  [G] Grenade x{grenades} | \
         [Shift] Dash {}  [Q] Surge {}",
        ready(dash_remaining),
        ready(surge_remaining)
    );
    if vehicle_status.is_empty() {
        base
    } else {
        format!("{base} | {vehicle_status}")
    }
}


pub(crate) fn update_hud(
    player_id: Option<Res<PlayerId>>,
    objective: Option<Res<MissionFlow>>,
    sim: Res<SimWorld>,
    started: Res<Started>,
    menu: Res<MenuOpen>,
    mut hud: Query<(&mut Text, &mut Node), With<HudText>>,
) {
    // No gameplay HUD behind the frontend shell.
    if let Ok((_, mut node)) = hud.single_mut() {
        node.display = if started.0 && !menu.0 { Display::Flex } else { Display::None };
    }
    let Some(pid) = player_id else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };
    let tick = sim.0.tick();
    let vehicle_status = if sim.0.vehicle_of_driver(pid.0).is_some() {
        "[E] exit vehicle".to_string()
    } else if sim.0.vehicles().iter().any(|v| {
        v.driver.is_none()
            && ((v.position.x - entity.position.x).powi(2)
                + (v.position.z - entity.position.z).powi(2))
                .sqrt()
                <= ENTER_VEHICLE_RANGE + v.config.radius
    }) {
        "[E] enter vehicle".to_string()
    } else {
        String::new()
    };
    let line = hud_line(
        entity.health,
        entity.max_health,
        entity.item_count(ItemKind::Medkit),
        entity.item_count(ItemKind::Grenade),
        entity.ability_remaining(AbilityKind::Dash, tick),
        entity.ability_remaining(AbilityKind::Surge, tick),
        &vehicle_status,
    );
    let line = match objective.as_ref().map(|o| o.objective_text()) {
        Some(o) if !o.is_empty() => format!("{line} | {o}"),
        _ => line,
    };
    if let Ok((mut text, _)) = hud.single_mut() {
        if text.0 != line {
            text.0 = line;
        }
    }
}


/// Show the crosshair only while playing (not in menus or while loading).
pub(crate) fn update_crosshair(
    started: Res<Started>,
    menu: Res<MenuOpen>,
    load: Res<LoadState>,
    mut root: Query<&mut Node, With<CrosshairRoot>>,
) {
    let playing = started.0 && !menu.0 && load.done;
    if let Ok(mut node) = root.single_mut() {
        node.display = if playing { Display::Flex } else { Display::None };
    }
}

