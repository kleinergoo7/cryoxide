//! Runtime settings + keybinds: persisted configuration, clamp
//! rules, pause-menu hotkeys, and application to rig/volume/vsync.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use cryoxide_bevy::SimWorld;
use cryoxide_bevy::SimPaused;
use crate::console::DevConsole;
use crate::frontend::{Frontend, FrontendScreen, LoadRequest, MenuNotice, MenuOpen, SAVE_PATH,
    SelectedSlot, decide_load, request_slot_load, save_snapshot_to};
use crate::{CurrentScene, PendingSlotLoad, PlayerView, SceneTransitionRequest, Started,
    load_snapshot_from, save_to_slot, slot_dir};

/// Rebindable gameplay keys (persisted as `bind_<action> = <KEY>`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Keybinds {
    pub(crate) forward: KeyCode,
    pub(crate) back: KeyCode,
    pub(crate) left: KeyCode,
    pub(crate) right: KeyCode,
    pub(crate) jump: KeyCode,
    pub(crate) medkit: KeyCode,
    pub(crate) grenade: KeyCode,
    pub(crate) dash: KeyCode,
    pub(crate) surge: KeyCode,
    pub(crate) use_key: KeyCode,
    pub(crate) pause: KeyCode,
    pub(crate) console: KeyCode,
}

impl Default for Keybinds {
    fn default() -> Self {
        Self {
            forward: KeyCode::KeyW,
            back: KeyCode::KeyS,
            left: KeyCode::KeyA,
            right: KeyCode::KeyD,
            jump: KeyCode::Space,
            medkit: KeyCode::Digit1,
            grenade: KeyCode::KeyG,
            dash: KeyCode::ShiftLeft,
            surge: KeyCode::KeyQ,
            use_key: KeyCode::KeyE,
            pause: KeyCode::Tab,
            console: KeyCode::Backquote,
        }
    }
}

impl Keybinds {
    /// Rebindable actions in display order.
    pub(crate) const ACTIONS: &'static [&'static str] = &[
        "forward", "back", "left", "right", "jump", "medkit", "grenade", "dash", "surge", "use",
        "pause", "console",
    ];

    pub(crate) fn get(&self, action: &str) -> Option<KeyCode> {
        Some(match action {
            "forward" => self.forward,
            "back" => self.back,
            "left" => self.left,
            "right" => self.right,
            "jump" => self.jump,
            "medkit" => self.medkit,
            "grenade" => self.grenade,
            "dash" => self.dash,
            "surge" => self.surge,
            "use" => self.use_key,
            "pause" => self.pause,
            "console" => self.console,
            _ => return None,
        })
    }

    /// Returns false for an unknown action.
    pub(crate) fn set(&mut self, action: &str, key: KeyCode) -> bool {
        let slot = match action {
            "forward" => &mut self.forward,
            "back" => &mut self.back,
            "left" => &mut self.left,
            "right" => &mut self.right,
            "jump" => &mut self.jump,
            "medkit" => &mut self.medkit,
            "grenade" => &mut self.grenade,
            "dash" => &mut self.dash,
            "surge" => &mut self.surge,
            "use" => &mut self.use_key,
            "pause" => &mut self.pause,
            "console" => &mut self.console,
            _ => return false,
        };
        *slot = key;
        true
    }
}

/// Stable text names for the rebindable keys (persistence + console).
pub(crate) fn key_name(k: KeyCode) -> &'static str {
    match k {
        KeyCode::KeyW => "W",
        KeyCode::KeyA => "A",
        KeyCode::KeyS => "S",
        KeyCode::KeyD => "D",
        KeyCode::KeyE => "E",
        KeyCode::KeyG => "G",
        KeyCode::KeyQ => "Q",
        KeyCode::KeyF => "F",
        KeyCode::KeyR => "R",
        KeyCode::KeyK => "K",
        KeyCode::Space => "SPACE",
        KeyCode::ShiftLeft => "SHIFT",
        KeyCode::Digit1 => "1",
        KeyCode::Digit2 => "2",
        KeyCode::Tab => "TAB",
        KeyCode::Backquote => "GRAVE",
        KeyCode::Escape => "ESC",
        _ => "?",
    }
}

/// Parse a key name; unknown names return None (binding unchanged).
pub(crate) fn parse_key_name(s: &str) -> Option<KeyCode> {
    Some(match s.trim().to_ascii_uppercase().as_str() {
        "W" => KeyCode::KeyW,
        "A" => KeyCode::KeyA,
        "S" => KeyCode::KeyS,
        "D" => KeyCode::KeyD,
        "E" => KeyCode::KeyE,
        "G" => KeyCode::KeyG,
        "Q" => KeyCode::KeyQ,
        "F" => KeyCode::KeyF,
        "R" => KeyCode::KeyR,
        "K" => KeyCode::KeyK,
        "SPACE" => KeyCode::Space,
        "SHIFT" => KeyCode::ShiftLeft,
        "1" => KeyCode::Digit1,
        "2" => KeyCode::Digit2,
        "TAB" => KeyCode::Tab,
        "GRAVE" => KeyCode::Backquote,
        "ESC" => KeyCode::Escape,
        _ => return None,
    })
}

/// Runtime-adjustable settings (P4 settings screen; applied to the
/// camera rig and audio volume).
#[derive(Resource, Clone, PartialEq, Debug)]
pub(crate) struct Settings {
    pub(crate) fov_deg: f32,
    pub(crate) sensitivity: f32,
    pub(crate) volume: f32,
    /// Directional-light shadow pass (runtime toggle; the
    /// `CRYOXIDE_SHADOWS=0` env still forces it off at startup).
    pub(crate) shadows: bool,
    /// Presentation vsync (runtime toggle; `CRYOXIDE_VSYNC` env wins).
    pub(crate) vsync: bool,
    pub(crate) binds: Keybinds,
}

impl Default for Settings {
    fn default() -> Self {
        Self { fov_deg: 75.0, sensitivity: 0.0025, volume: 1.0, shadows: true, vsync: true, binds: Keybinds::default() }
    }
}

/// One settings adjustment (bound to a key in the pause menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingAction {
    FovUp,
    FovDown,
    SenseUp,
    SenseDown,
    VolumeUp,
    VolumeDown,
    ShadowsToggle,
    VsyncToggle,
}

/// Settings file (simple `key = value` lines; unknown keys and
/// malformed lines are ignored, values clamp on load).
pub(crate) const SETTINGS_PATH: &str = "config/settings.cfg";

pub(crate) fn settings_to_text(s: &Settings) -> String {
    let mut out = format!(
        "# CryOxide settings (written by the settings screen)\nfov_deg = {}\nsensitivity = {}\nvolume = {}\nshadows = {}\nvsync = {}\n",
        s.fov_deg, s.sensitivity, s.volume, s.shadows, s.vsync
    );
    for action in Keybinds::ACTIONS {
        if let Some(key) = s.binds.get(action) {
            out.push_str(&format!("bind_{action} = {}\n", key_name(key)));
        }
    }
    out
}

pub(crate) fn settings_from_text(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if let Some(action) = k.trim().strip_prefix("bind_") {
            if let Some(key) = parse_key_name(v) {
                s.binds.set(action, key);
            }
            continue;
        }
        if k.trim() == "shadows" {
            s.shadows = matches!(v.trim(), "true" | "1");
            continue;
        }
        if k.trim() == "vsync" {
            s.vsync = matches!(v.trim(), "true" | "1");
            continue;
        }
        let Ok(v) = v.trim().parse::<f32>() else { continue };
        if !v.is_finite() {
            continue;
        }
        match k.trim() {
            "fov_deg" => s.fov_deg = v,
            "sensitivity" => s.sensitivity = v,
            "volume" => s.volume = v,
            _ => {}
        }
    }
    s.normalized()
}

impl Settings {
    /// Clamp every field to its documented range (used on load).
    pub(crate) fn normalized(mut self) -> Self {
        self.fov_deg = self.fov_deg.clamp(60.0, 110.0);
        self.sensitivity = self.sensitivity.clamp(0.0005, 0.01);
        self.volume = self.volume.clamp(0.0, 1.0);
        self
    }

    /// Apply one adjustment with documented clamps:
    /// FOV 60..110 deg (5 deg steps), sensitivity 0.0005..0.01
    /// (×/÷1.25), volume 0..1 (0.1 steps).
    pub(crate) fn adjust(&mut self, action: SettingAction) {
        match action {
            SettingAction::FovUp => self.fov_deg = (self.fov_deg + 5.0).min(110.0),
            SettingAction::FovDown => self.fov_deg = (self.fov_deg - 5.0).max(60.0),
            SettingAction::SenseUp => self.sensitivity = (self.sensitivity * 1.25).min(0.01),
            SettingAction::SenseDown => self.sensitivity = (self.sensitivity / 1.25).max(0.0005),
            SettingAction::VolumeUp => self.volume = (self.volume + 0.1).min(1.0),
            SettingAction::VolumeDown => self.volume = (self.volume - 0.1).max(0.0),
            SettingAction::ShadowsToggle => self.shadows = !self.shadows,
            SettingAction::VsyncToggle => self.vsync = !self.vsync,
        }
    }
}


/// Settings keys while the pause menu is open:
/// [ / ] FOV, , / . sensitivity, - / = volume, F5 save, F9 load.
pub(crate) fn settings_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut menu: ResMut<MenuOpen>,
    started: Res<Started>,
    mut settings: ResMut<Settings>,
    mut sim: ResMut<SimWorld>,
    mut console: ResMut<DevConsole>,
    mut paused: ResMut<SimPaused>,
    mut selected: ResMut<SelectedSlot>,
    mut notice: ResMut<MenuNotice>,
    scene: Res<CurrentScene>,
    mut scene_request: ResMut<SceneTransitionRequest>,
    mut pending: ResMut<PendingSlotLoad>,
    frontend: Res<Frontend>,
) {
    if !menu.0 || !started.0 {
        return;
    }
    // Checkpoint-slot UI keys: 1-9 select, S save, Enter load.
    let digits = [
        KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
        KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            selected.0 = i as u32 + 1;
            notice.0.clear();
        }
    }
    if keys.just_pressed(KeyCode::KeyS) {
        notice.0 = match save_to_slot(&sim.0, &slot_dir(), selected.0) {
            Ok(tick) => format!("saved slot {} (tick {tick}) [ok]", selected.0),
            Err(e) => format!("save failed: {e}"),
        };
        eprintln!("cryoxide: {}", notice.0);
    }
    // Enter loads the selected slot — except on the frontend Load
    // screen, where Enter activates the selected row instead
    // (update_frontend owns that screen's activation).
    if keys.just_pressed(KeyCode::Enter) && frontend.screen != FrontendScreen::Load {
        match request_slot_load(selected.0, &mut sim.0, scene.0, &mut scene_request, &mut pending) {
            Ok(msg) => {
                eprintln!("cryoxide: {msg}");
                notice.0 = msg;
                menu.0 = false;
                paused.0 = false;
            }
            Err(e) => {
                notice.0 = e.clone();
                eprintln!("cryoxide: {e}");
            }
        }
        return;
    }
    if keys.just_pressed(KeyCode::F5) {
        match save_snapshot_to(&sim.0, std::path::Path::new(SAVE_PATH)) {
            Ok(tick) => {
                eprintln!("cryoxide: saved snapshot to {SAVE_PATH} at tick {tick}");
                console.push_log(format!("saved at tick {tick}"));
            }
            Err(e) => console.push_log(format!("save failed: {e}")),
        }
    }
    if keys.just_pressed(KeyCode::F9) {
        let path = std::path::Path::new(SAVE_PATH);
        match decide_load(path, scene.0) {
            Ok(LoadRequest::Direct) => match load_snapshot_from(&mut sim.0, path) {
                Ok(tick) => {
                    eprintln!("cryoxide: loaded snapshot from {SAVE_PATH} at tick {tick}");
                    console.push_log(format!("loaded tick {tick}"));
                }
                Err(e) => console.push_log(format!("load failed: {e}")),
            },
            Ok(LoadRequest::Deferred(kind)) => {
                eprintln!("cryoxide: quicksave is in scene {kind:?}; transitioning then loading");
                console.push_log(format!("quicksave is in {kind:?} — switching scene…"));
                scene_request.0 = Some(kind);
                pending.0 = Some(path.to_path_buf());
            }
            Err(e) => console.push_log(format!("load failed: {e}")),
        }
    }
    let action = if keys.just_pressed(KeyCode::BracketRight) {
        Some(SettingAction::FovUp)
    } else if keys.just_pressed(KeyCode::BracketLeft) {
        Some(SettingAction::FovDown)
    } else if keys.just_pressed(KeyCode::Period) {
        Some(SettingAction::SenseUp)
    } else if keys.just_pressed(KeyCode::Comma) {
        Some(SettingAction::SenseDown)
    } else if keys.just_pressed(KeyCode::Equal) {
        Some(SettingAction::VolumeUp)
    } else if keys.just_pressed(KeyCode::Minus) {
        Some(SettingAction::VolumeDown)
    } else {
        None
    };
    if let Some(a) = action {
        settings.adjust(a);
    }
}

/// Apply settings to the camera rig (and audio volume when present).
pub(crate) fn apply_settings(
    settings: Res<Settings>,
    mut view: ResMut<PlayerView>,
    mut volume: Option<ResMut<bevy::audio::GlobalVolume>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
    mut last: Local<Option<Settings>>,
) {
    if last.as_ref() == Some(&*settings) {
        return;
    }
    let mut config = *view.rig.config();
    config.base_fov_deg = settings.fov_deg;
    config.sensitivity = settings.sensitivity;
    view.rig.set_config(config);
    if let Some(vol) = volume.as_mut() {
        vol.volume = bevy::audio::Volume::Linear(settings.volume);
    }
    // Vsync setting (the CRYOXIDE_VSYNC env still wins when set).
    if std::env::var_os("CRYOXIDE_VSYNC").is_none() {
        if let Ok(mut window) = windows.single_mut() {
            window.present_mode = if settings.vsync {
                bevy::window::PresentMode::AutoVsync
            } else {
                bevy::window::PresentMode::AutoNoVsync
            };
        }
    }
    // Persist (best-effort; failures are logged, never fatal).
    let _ = std::fs::create_dir_all("config");
    if let Err(e) = std::fs::write(SETTINGS_PATH, settings_to_text(&settings)) {
        eprintln!("cryoxide: cannot write {SETTINGS_PATH} ({e})");
    }
    *last = Some(settings.clone());
}

