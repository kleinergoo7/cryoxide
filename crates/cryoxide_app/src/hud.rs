//! HUD overlays: FPS readout, crosshair root, HUD text markers.

use bevy::prelude::*;
use crate::frontend::MenuOpen;
use crate::Started;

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

