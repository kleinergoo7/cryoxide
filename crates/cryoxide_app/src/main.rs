//! `cryoxide` executable: smallest launchable engine.
//!
//! - Loads a level from `assets/level1.txt` (external plain-text asset;
//!   built-in fallback layout if no file exists — see `level.rs`).
//! - Renders ground + boxes with Bevy PBR, a directional light, and a
//!   first-person camera.
//! - Player movement/collision is authoritative in `cryoxide_core`:
//!   this crate samples keyboard/mouse, queues one `InputFrame` per
//!   fixed tick, and `cryoxide_bevy` steps/projects the simulation.

mod level;
mod prop_materials;
mod world_mesh;

use bevy::audio::{AddAudioSource, AudioPlayer, AudioSource, Decodable, PlaybackMode, PlaybackSettings, Source, SpatialListener, SpatialScale, Volume};
use bevy::reflect::TypePath;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseMotion;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use cryoxide_bevy::{InputQueue, SimEntity, SimPaused, SimWorld};
use cryoxide_core::camera::CameraRig;
use cryoxide_core::config::EngineConfig;
use cryoxide_core::ai::{AiConfig, NavGrid};
use cryoxide_core::inventory::{AbilityKind, ItemKind};
use cryoxide_core::terrain::Heightfield;
use cryoxide_core::math::Vec3 as CoreVec3;
use cryoxide_core::sim::{EntityId, InputFrame, ENTER_VEHICLE_RANGE};
use std::time::Duration;

use level::LevelData;

#[derive(Resource)]
struct PlayerId(EntityId);

#[derive(Resource)]
struct TerrainRes(Heightfield);

/// Height shift applied to the full island terrain (map minimum to 0);
/// mission entity heights subtract it to land in the same space.
#[derive(Resource, Default)]
struct TerrainShift(f32);

/// Island ocean surface height in Bevy/sim space (heightmap header
/// water level minus the terrain min-height shift), or
/// `f32::NEG_INFINITY` when no island terrain was loaded (no ocean).
#[derive(Resource)]
struct WaterLevel(f32);

#[derive(Resource, Default)]
struct PlayerView {
    rig: CameraRig,
    /// Cursor is currently grabbed (only after a click).
    cursor_grabbed: bool,
}

#[derive(Component)]
struct PlayerCamera;

#[derive(Component)]
struct HudText;

/// Centre crosshair overlay (visible only while playing).
#[derive(Component)]
struct CrosshairRoot;

/// Top-right FPS readout.
#[derive(Component)]
struct HudFps;

/// Smoothed frame-rate meter for the HUD (0.5 s windows).
#[derive(Resource, Default)]
struct FpsMeter {
    acc: f32,
    frames: u32,
    shown: f32,
}

/// HUD label for a measured frame rate (`--` before the first window).
fn fps_label(fps: f32) -> String {
    if fps.is_finite() && fps > 0.0 {
        format!("FPS {:.0}", fps)
    } else {
        "FPS --".to_string()
    }
}

fn update_fps_hud(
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

#[derive(Component)]
struct MenuRoot;

#[derive(Component)]
struct MenuText;

/// Frontend screens (military sci-fi shell over the live 3D scene).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum FrontendScreen {
    Loading,
    #[default]
    Main,
    /// Retail "SINGLE PLAYER" sub-menu (New/Continue/Load).
    SinglePlayer,
    /// Retail "PROFILE" sub-menu (single persisted default profile).
    Profile,
    Load,
    Settings,
    Credits,
    Pause,
    /// Retail quit confirmation (Shutdown popup: "Do you want to
    /// quit?" YES/NO) — Quit never exits immediately.
    Shutdown,
}

/// One activatable frontend row/button.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MenuItem {
    /// Retail top-level rows (Main screen, in retail order).
    SinglePlayer,
    MultiPlayer,
    Mods,
    Profile,
    ProfileDefault,
    NewGame,
    ContinueGame,
    SaveCheckpoint,
    LoadGame,
    Settings,
    Credits,
    Quit,
    QuitYes,
    QuitNo,
    Resume,
    QuitToMenu,
    Back,
    Slot(u32),
    SetFov,
    SetSens,
    SetVolume,
    SetShadows,
    SetVsync,
}

/// Every row that gets a spawned button entity (visibility is
/// per-screen; see `menu_items_for`).
const ALL_MENU_ITEMS: &[MenuItem] = &[
    MenuItem::SinglePlayer,
    MenuItem::MultiPlayer,
    MenuItem::Mods,
    MenuItem::Profile,
    MenuItem::ProfileDefault,
    MenuItem::NewGame,
    MenuItem::ContinueGame,
    MenuItem::SaveCheckpoint,
    MenuItem::LoadGame,
    MenuItem::Settings,
    MenuItem::Credits,
    MenuItem::Quit,
    MenuItem::QuitYes,
    MenuItem::QuitNo,
    MenuItem::Resume,
    MenuItem::QuitToMenu,
    MenuItem::Back,
    MenuItem::Slot(1),
    MenuItem::Slot(2),
    MenuItem::Slot(3),
    MenuItem::Slot(4),
    MenuItem::Slot(5),
    MenuItem::Slot(6),
    MenuItem::Slot(7),
    MenuItem::Slot(8),
    MenuItem::Slot(9),
    MenuItem::SetFov,
    MenuItem::SetSens,
    MenuItem::SetVolume,
    MenuItem::SetShadows,
    MenuItem::SetVsync,
];

/// Ordered rows shown on a screen. `Continue` appears only when a
/// populated slot exists; slot rows always list 1..=9. The Main
/// screen mirrors the retail start menu order (Single Player /
/// Multiplayer / Mods / Profile / Options / Credits / Quit);
/// New/Continue/Load live on the Single Player sub-screen, as in
/// the retail `SinglePlayer.swf`.
fn menu_items_for(screen: FrontendScreen, has_continue: bool) -> Vec<MenuItem> {
    match screen {
        FrontendScreen::Loading => Vec::new(),
        FrontendScreen::Main => vec![
            MenuItem::SinglePlayer,
            MenuItem::MultiPlayer,
            MenuItem::Mods,
            MenuItem::Profile,
            MenuItem::Settings,
            MenuItem::Credits,
            MenuItem::Quit,
        ],
        FrontendScreen::SinglePlayer => {
            let mut v = vec![MenuItem::NewGame];
            if has_continue {
                v.push(MenuItem::ContinueGame);
            }
            v.extend([MenuItem::LoadGame, MenuItem::Back]);
            v
        }
        FrontendScreen::Profile => vec![MenuItem::ProfileDefault, MenuItem::Back],
        FrontendScreen::Pause => vec![
            MenuItem::Resume,
            MenuItem::SaveCheckpoint,
            MenuItem::LoadGame,
            MenuItem::Settings,
            MenuItem::QuitToMenu,
            MenuItem::Quit,
        ],
        FrontendScreen::Load => {
            let mut v: Vec<MenuItem> = (1..=MAX_SLOT).map(MenuItem::Slot).collect();
            v.push(MenuItem::Back);
            v
        }
        FrontendScreen::Settings => vec![
            MenuItem::SetFov,
            MenuItem::SetSens,
            MenuItem::SetVolume,
            MenuItem::SetShadows,
            MenuItem::SetVsync,
            MenuItem::Back,
        ],
        FrontendScreen::Credits => vec![MenuItem::Back],
        FrontendScreen::Shutdown => vec![MenuItem::QuitYes, MenuItem::QuitNo],
    }
}

/// Next frontend screen from gating state (pure; tested headless).
/// Loading gates everything until assets are in; before the game
/// starts the shell shows Main (sub-screens stay put); once started,
/// opening the pause menu pulls Main/Loading/Credits into Pause.
fn synced_screen(current: FrontendScreen, load_done: bool, started: bool, menu_open: bool) -> FrontendScreen {
    if !load_done {
        return FrontendScreen::Loading;
    }
    if !started {
        return match current {
            FrontendScreen::Loading | FrontendScreen::Pause => FrontendScreen::Main,
            other => other,
        };
    }
    if menu_open
        && matches!(current, FrontendScreen::Loading | FrontendScreen::Main | FrontendScreen::Credits)
    {
        return FrontendScreen::Pause;
    }
    current
}

/// Wrap-around selection move over `len` rows (len 0 → 0).
fn menu_move(selected: usize, len: usize, down: bool) -> usize {
    if len == 0 {
        return 0;
    }
    if down {
        (selected + 1) % len
    } else {
        (selected + len - 1) % len
    }
}

#[derive(Component, Clone, Copy)]
struct MenuButton(MenuItem);

#[derive(Component, Clone, Copy)]
struct MenuButtonText(MenuItem);

#[derive(Component)]
struct CreditsText;

#[derive(Component)]
struct LoadingText;

#[derive(Component)]
struct NoticeText;

#[derive(Component)]
struct PauseStatsText;

/// Full-screen retail-menu backdrop image (scanline field).
#[derive(Component)]
struct MenuBg;

/// Retail menu background video (bg.sfd frames, see
/// tools/extract_menu_bg.py): JPEG frames in one container,
/// decoded and swapped into `handle` while the frontend is up.
#[derive(Resource)]
struct MenuBgVideo {
    data: Vec<u8>,
    frames: Vec<(u64, u32)>,
    fps: f32,
    handle: Handle<Image>,
    current: usize,
    acc: f32,
}

/// Panel heading text ("MENU" / "OPTIONS" / ... per screen).
#[derive(Component)]
struct MenuPanelHeader;

/// Static frontend text whose font size scales with the window
/// height (base size authored at 720p, like the retail 1366x768
/// stage scaled to the display).
#[derive(Component)]
struct MenuScaledText(f32);

/// Frontend (main-menu shell) state.
#[derive(Resource)]
struct Frontend {
    screen: FrontendScreen,
    /// Screen Back returns to (Pause from in-game, Main otherwise).
    return_to: FrontendScreen,
    selected: usize,
    /// 0→1 fade-in timer after each screen change.
    fade: f32,
    /// Menu-camera drift base yaw (captured when frontend becomes
    /// visible pre-start).
    base_yaw: f32,
}

impl Default for Frontend {
    fn default() -> Self {
        Self {
            screen: FrontendScreen::Loading,
            return_to: FrontendScreen::Main,
            selected: 0,
            fade: 1.0,
            base_yaw: 0.0,
        }
    }
}

impl Frontend {
    fn show(&mut self, screen: FrontendScreen) {
        self.show_logged(screen, false);
    }

    /// `show` with an optional transition log line
    /// (`CRYOXIDE_FRONTEND_DEBUG=1`) covering every screen change,
    /// whether it came from the gating sync or a menu action.
    fn show_logged(&mut self, screen: FrontendScreen, debug: bool) {
        if self.screen != screen {
            if debug {
                eprintln!("cryoxide: frontend screen {:?} -> {screen:?}", self.screen);
            }
            self.screen = screen;
            self.selected = 0;
            self.fade = 0.0;
        }
    }
}

/// Set by a mouse-activated frontend action that closes the menu:
/// the same click must not immediately grab the cursor (grab only
/// on a fresh click inside the window, per user preference).
#[derive(Resource, Default)]
struct SuppressNextGrab(bool);

#[derive(Resource, Default)]
struct MenuOpen(bool);

/// Env-gated frontend diagnostics (`CRYOXIDE_FRONTEND_DEBUG=1`):
/// logs screen changes, selection moves, activations, slot probes,
/// settings changes and scripted input. Log-only, no behavior change.
#[derive(Resource, Default)]
struct FrontendDebug(bool);

/// One scripted input token: an optional key held for `frames`
/// frames and/or a one-shot fire edge (`key*frames` holds, plain
/// tokens are one frame).
#[derive(Clone, Copy, PartialEq, Debug)]
struct ScriptToken {
    key: Option<KeyCode>,
    fire: bool,
    frames: u32,
}

/// Scripted input for headless verification
/// (`CRYOXIDE_FRONTEND_SCRIPT="enter,w*40,space,g,tab,down,enter"`):
/// tokens drive the frontend AND gameplay (movement is held, actions
/// are one-shot edges), so recorded sessions can exercise the real
/// gameplay loop without sending synthetic keyboard events to the
/// desktop. Tokens: up/down/left/right/enter/space/escape/tab plus
/// gameplay w/a/s/d/fire/g/medkit(1)/dash(shift)/surge(q)/use(e).
#[derive(Resource)]
struct FrontendScript {
    tokens: Vec<ScriptToken>,
    next: usize,
    /// Frames the current token has left to be held.
    remaining: u32,
    /// Inter-token pause so a menu transition can settle.
    wait: u32,
    gap: u32,
    current: Option<ScriptToken>,
    /// True only on the first frame of the current token.
    just: bool,
    done: bool,
}

impl Default for FrontendScript {
    fn default() -> Self {
        let tokens = std::env::var("CRYOXIDE_FRONTEND_SCRIPT")
            .map(|s| parse_frontend_script(&s))
            .unwrap_or_default();
        let done = tokens.is_empty();
        Self {
            tokens,
            next: 0,
            remaining: 0,
            wait: 0,
            gap: 10,
            current: None,
            just: false,
            done,
        }
    }
}

impl FrontendScript {
    /// Advance the script clock (only once loading finished) and latch
    /// the current token.
    fn tick(&mut self, enabled: bool) {
        self.just = false;
        if !enabled || self.done {
            return;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return;
        }
        if self.remaining > 0 {
            self.remaining -= 1;
            if self.remaining == 0 {
                self.current = None;
                self.wait = self.gap;
            }
            return;
        }
        if let Some(tok) = self.tokens.get(self.next).copied() {
            eprintln!(
                "cryoxide: script: key={:?} fire={} x{} ({}/{})",
                tok.key, tok.fire, tok.frames, self.next + 1, self.tokens.len()
            );
            self.current = Some(tok);
            self.next += 1;
            self.just = true;
            self.remaining = tok.frames;
        } else {
            self.done = true;
        }
    }

    /// Key held this frame (real "pressed" semantics).
    fn held(&self, key: KeyCode) -> bool {
        self.current.is_some_and(|t| t.key == Some(key))
    }

    /// Key edge this frame (real "just_pressed" semantics).
    fn tapped(&self, key: KeyCode) -> bool {
        self.just && self.current.is_some_and(|t| t.key == Some(key))
    }

    /// Primary-fire edge this frame.
    fn fire(&self) -> bool {
        self.just && self.current.is_some_and(|t| t.fire)
    }

    /// Fire token currently held (repeats at the weapon cadence).
    fn held_fire(&self) -> bool {
        self.current.is_some_and(|t| t.fire)
    }
}

/// Parse the comma-separated script tokens (`key` or `key*frames`);
/// unknown tokens are skipped, whitespace and case are ignored.
fn parse_frontend_script(text: &str) -> Vec<ScriptToken> {
    text.split(',')
        .filter_map(|t| {
            let t = t.trim();
            let (name, frames) = match t.split_once('*') {
                Some((n, f)) => (
                    n.trim(),
                    f.trim().parse::<u32>().ok().filter(|v| *v > 0).unwrap_or(1),
                ),
                None => (t, 1),
            };
            let lower = name.to_ascii_lowercase();
            if lower == "fire" {
                return Some(ScriptToken { key: None, fire: true, frames });
            }
            let key = match lower.as_str() {
                "up" => KeyCode::ArrowUp,
                "down" => KeyCode::ArrowDown,
                "left" => KeyCode::ArrowLeft,
                "right" => KeyCode::ArrowRight,
                "enter" | "return" => KeyCode::Enter,
                "space" | "jump" => KeyCode::Space,
                "escape" | "esc" => KeyCode::Escape,
                "tab" => KeyCode::Tab,
                "w" => KeyCode::KeyW,
                "a" => KeyCode::KeyA,
                "s" => KeyCode::KeyS,
                "d" => KeyCode::KeyD,
                "g" | "grenade" => KeyCode::KeyG,
                "1" | "medkit" => KeyCode::Digit1,
                "shift" | "dash" => KeyCode::ShiftLeft,
                "q" | "surge" => KeyCode::KeyQ,
                "e" | "use" => KeyCode::KeyE,
                _ => return None,
            };
            Some(ScriptToken { key: Some(key), fire: false, frames })
        })
        .collect()
}

/// Developer console state (`` ` `` toggles it).
#[derive(Resource, Default)]
struct DevConsole {
    open: bool,
    input: String,
    /// Line submitted this frame, drained by the executor.
    pending: Option<String>,
    history: Vec<String>,
    log: Vec<String>,
}

impl DevConsole {
    fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            if !c.is_control() {
                self.input.push(c);
            }
        }
    }

    fn backspace(&mut self) {
        self.input.pop();
    }

    /// Move the current line to `pending` (empty lines are ignored).
    fn submit(&mut self) {
        let line = std::mem::take(&mut self.input);
        if line.trim().is_empty() {
            return;
        }
        self.history.push(line.clone());
        self.pending = Some(line);
    }

    fn push_log(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
        while self.log.len() > 12 {
            self.log.remove(0);
        }
    }
}

#[derive(Component)]
struct ConsoleRoot;

#[derive(Component)]
struct ConsoleText;

/// One parsed console line.
#[derive(Debug, Clone, PartialEq)]
enum ConsoleCommand {
    Help,
    Clear,
    Pause,
    Resume,
    Quit,
    Fov(f32),
    Sensitivity(f32),
    Volume(f32),
    Bind { action: String, key: String },
    Binds,
    Save,
    Load,
    SaveSlot(u32),
    LoadSlot(u32),
    Transition(u32),
    Slots,
    ChangeScene(SceneKind),
    Unknown(String),
}

fn parse_console_command(line: &str) -> ConsoleCommand {
    let mut words = line.split_whitespace();
    let Some(cmd) = words.next() else {
        return ConsoleCommand::Unknown(String::new());
    };
    let arg = words.next();
    let num = arg.and_then(|a| a.parse::<f32>().ok());
    let unknown = || ConsoleCommand::Unknown(line.trim().to_string());
    match cmd.to_ascii_lowercase().as_str() {
        "help" => ConsoleCommand::Help,
        "clear" => ConsoleCommand::Clear,
        "pause" => ConsoleCommand::Pause,
        "resume" => ConsoleCommand::Resume,
        "quit" | "exit" => ConsoleCommand::Quit,
        "binds" => ConsoleCommand::Binds,
        "save" => match arg {
            Some(a) => a.parse::<u32>().map(ConsoleCommand::SaveSlot).unwrap_or_else(|_| unknown()),
            None => ConsoleCommand::Save,
        },
        "load" => match arg {
            Some(a) => a.parse::<u32>().map(ConsoleCommand::LoadSlot).unwrap_or_else(|_| unknown()),
            None => ConsoleCommand::Load,
        },
        "transition" => match arg {
            Some(a) => a.parse::<u32>().map(ConsoleCommand::Transition).unwrap_or_else(|_| unknown()),
            None => ConsoleCommand::Transition(1),
        },
        "slots" => ConsoleCommand::Slots,
        "scene" => match arg.map(str::to_ascii_lowercase).as_deref() {
            Some("demo") => ConsoleCommand::ChangeScene(SceneKind::Demo),
            Some("island") => ConsoleCommand::ChangeScene(SceneKind::Island),
            _ => unknown(),
        },
        "bind" => match (arg, words.next()) {
            (Some(action), Some(key)) => ConsoleCommand::Bind {
                action: action.to_ascii_lowercase(),
                key: key.to_string(),
            },
            _ => unknown(),
        },
        "fov" => num.map(ConsoleCommand::Fov).unwrap_or_else(unknown),
        "sens" | "sensitivity" => num.map(ConsoleCommand::Sensitivity).unwrap_or_else(unknown),
        "volume" => num.map(ConsoleCommand::Volume).unwrap_or_else(unknown),
        _ => unknown(),
    }
}

/// Rebindable gameplay keys (persisted as `bind_<action> = <KEY>`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Keybinds {
    forward: KeyCode,
    back: KeyCode,
    left: KeyCode,
    right: KeyCode,
    jump: KeyCode,
    medkit: KeyCode,
    grenade: KeyCode,
    dash: KeyCode,
    surge: KeyCode,
    use_key: KeyCode,
    pause: KeyCode,
    console: KeyCode,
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
    const ACTIONS: &'static [&'static str] = &[
        "forward", "back", "left", "right", "jump", "medkit", "grenade", "dash", "surge", "use",
        "pause", "console",
    ];

    fn get(&self, action: &str) -> Option<KeyCode> {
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
    fn set(&mut self, action: &str, key: KeyCode) -> bool {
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
fn key_name(k: KeyCode) -> &'static str {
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
fn parse_key_name(s: &str) -> Option<KeyCode> {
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
struct Settings {
    fov_deg: f32,
    sensitivity: f32,
    volume: f32,
    /// Directional-light shadow pass (runtime toggle; the
    /// `CRYOXIDE_SHADOWS=0` env still forces it off at startup).
    shadows: bool,
    /// Presentation vsync (runtime toggle; `CRYOXIDE_VSYNC` env wins).
    vsync: bool,
    binds: Keybinds,
}

impl Default for Settings {
    fn default() -> Self {
        Self { fov_deg: 75.0, sensitivity: 0.0025, volume: 1.0, shadows: true, vsync: true, binds: Keybinds::default() }
    }
}

/// One settings adjustment (bound to a key in the pause menu).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingAction {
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
const SETTINGS_PATH: &str = "config/settings.cfg";

fn settings_to_text(s: &Settings) -> String {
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

fn settings_from_text(text: &str) -> Settings {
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
    fn normalized(mut self) -> Self {
        self.fov_deg = self.fov_deg.clamp(60.0, 110.0);
        self.sensitivity = self.sensitivity.clamp(0.0005, 0.01);
        self.volume = self.volume.clamp(0.0, 1.0);
        self
    }

    /// Apply one adjustment with documented clamps:
    /// FOV 60..110 deg (5 deg steps), sensitivity 0.0005..0.01
    /// (×/÷1.25), volume 0..1 (0.1 steps).
    fn adjust(&mut self, action: SettingAction) {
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

/// Decoded Vorbis PCM as a Bevy asset (interleaved f32), produced by the
/// verified `cryoxide_core::ogg` decoder and played through rodio.
#[derive(Asset, Clone, TypePath)]
struct VorbisPcmAudio {
    samples: std::sync::Arc<Vec<f32>>,
    channels: u16,
    sample_rate: u32,
}

/// rodio source over the decoded PCM.
#[derive(Clone)]
struct VorbisPcmSource {
    samples: std::sync::Arc<Vec<f32>>,
    pos: usize,
    channels: u16,
    sample_rate: u32,
}

impl Iterator for VorbisPcmSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let s = self.samples.get(self.pos).copied();
        self.pos += 1;
        s
    }
}

impl Source for VorbisPcmSource {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> u16 {
        self.channels
    }

    fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<std::time::Duration> {
        let frames = self.samples.len() as f64 / (self.channels as f64 * self.sample_rate as f64);
        Some(std::time::Duration::from_secs_f64(frames))
    }
}

impl Decodable for VorbisPcmAudio {
    type DecoderItem = f32;
    type Decoder = VorbisPcmSource;

    fn decoder(&self) -> Self::Decoder {
        VorbisPcmSource {
            samples: self.samples.clone(),
            pos: 0,
            channels: self.channels,
            sample_rate: self.sample_rate,
        }
    }
}

/// Full-track Vorbis decode in flight (worker thread sends the PCM).
#[derive(Resource, Default)]
struct MusicDecode(std::sync::Mutex<Option<std::sync::mpsc::Receiver<VorbisPcmAudio>>>);

/// Start looping music playback once the worker thread delivers the PCM.
/// Handle of the decoded music asset (for envelope-driven lip-sync).
#[derive(Resource, Default)]
struct MusicHandle(Option<Handle<VorbisPcmAudio>>);

/// Audio-driven facial weight driver (jaw/pucker morph weights).
#[derive(Resource, Default)]
struct FaceSync(cryoxide_core::anim::LipSync);

fn start_music_when_ready(
    mut commands: Commands,
    mut assets: ResMut<Assets<VorbisPcmAudio>>,
    rx: ResMut<MusicDecode>,
    mut music_handle: ResMut<MusicHandle>,
) {
    let mut guard = match rx.0.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let Some(ready) = take_ready(&mut guard) else { return };
    let handle = assets.add(ready);
    music_handle.0 = Some(handle.clone());
    commands.spawn((
        AudioPlayer::<VorbisPcmAudio>(handle),
        PlaybackSettings::LOOP.with_volume(Volume::Linear(0.2)),
    ));
    eprintln!("cryoxide: Vorbis music playback started (full track)");
}

/// Non-blocking take from the decode channel; clears it on completion or
/// when the worker is gone.
fn take_ready(rx: &mut Option<std::sync::mpsc::Receiver<VorbisPcmAudio>>) -> Option<VorbisPcmAudio> {
    let recv = rx.as_ref()?;
    match recv.try_recv() {
        Ok(audio) => {
            *rx = None;
            Some(audio)
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            *rx = None;
            None
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => None,
    }
}

/// Frontend state: the start menu is shown (and the sim paused)
/// until the user presses Enter.
#[derive(Resource, Default)]
struct Started(bool);

/// Index into sim telemetry events already consumed by audio
/// hooks, plus the sim tick it was synced at (a tick regression
/// from snapshot load / scene transition resets the index —
/// audit D5: stale cursors dropped fresh events).
#[derive(Resource, Default)]
struct AudioCursor {
    index: usize,
    tick: u64,
}

#[derive(Resource)]
struct AudioDebug(bool);

/// Loaded cue samples (assets/*.wav via the core WAV loader's
/// file format; Bevy decodes them for playback).
#[derive(Resource)]
struct AudioHandles {
    click: Handle<AudioSource>,
    thud: Handle<AudioSource>,
    explosion: Handle<AudioSource>,
    pickup: Handle<AudioSource>,
}

impl AudioHandles {
    fn for_kind(&self, kind: cryoxide_core::audio::CueKind) -> &Handle<AudioSource> {
        use cryoxide_core::audio::CueKind as K;
        match kind {
            K::Thud | K::Land | K::Died => &self.thud,
            K::Explosion => &self.explosion,
            K::Pickup => &self.pickup,
            _ => &self.click,
        }
    }
}

fn cue_asset_path(kind: cryoxide_core::audio::CueKind) -> &'static str {
    use cryoxide_core::audio::CueKind as K;
    match kind {
        K::Thud | K::Land | K::Died => "thud.wav",
        K::Explosion => "explosion.wav",
        K::Pickup => "pickup.wav",
        _ => "ui_click.wav",
    }
}

fn cue_speed(kind: cryoxide_core::audio::CueKind) -> f32 {
    use cryoxide_core::audio::CueKind as K;
    match kind {
        K::Thud => 1.0,
        K::Died => 0.7,
        K::Pickup => 1.0,
        K::Jump => 1.4,
        K::Land => 0.8,
        K::Explosion => 1.0,
        K::ItemUse => 1.0,
        K::Ability => 1.2,
        K::VehicleEnter | K::VehicleExit => 0.9,
    }
}

/// Credits screen text (original production credits).
fn credits_text() -> &'static str {
    "CRYOXIDE is an original, clean-room engine written in Rust.\n\
     It renders authorized legacy game assets through Bevy/wgpu\n\
     on native Linux x86-64 — no proprietary engine code runs here.\n\n\
     ENGINE   Rust · Bevy · wgpu/Vulkan · custom deterministic sim\n\
     ASSETS   decoded at runtime from your legally acquired game files\n\
     AUDIO    WAV/FSB/MP2/Vorbis decode · spatial cue playback\n\
     STATE    snapshot v16 checkpoints · deterministic replay\n\n\
     Thanks to the reverse-engineering testing methodology that\n\
     keeps every claim here measured, not imagined."
}

/// Start-menu text (shown until Enter).
fn start_menu_text() -> &'static str {
    "CRYOXIDE\n\nPress Enter to start\n\n\
     WASD move | Space jump | mouse look (click to capture mouse)\n\
     1 medkit | G grenade | Shift dash | Q surge | E vehicle\n\
     Tab pause menu | Escape releases the mouse"
}

/// Checkpoint-slot section of the pause menu (pure text builder):
/// one line per slot 1-9 with selection marker, then controls.
fn slots_menu_text(slots: &[SlotInfo], selected: u32, notice: &str) -> String {
    let mut s = String::from("\n\nCHECKPOINTS\n");
    for n in 1..=MAX_SLOT {
        let marker = if n == selected { ">" } else { " " };
        match slots.iter().find(|i| i.slot == n) {
            Some(info) => match info.tick {
                Some(t) => {
                    let scene = info
                        .scene_id
                        .and_then(scene_kind_of)
                        .map(|k| match k {
                            SceneKind::Island => "island",
                            SceneKind::Demo => "demo",
                        })
                        .unwrap_or("?");
                    s.push_str(&format!("{marker} {n}: tick {t} [{scene}]\n"));
                }
                None => s.push_str(&format!("{marker} {n}: corrupt/unreadable\n")),
            },
            None => s.push_str(&format!("{marker} {n}: empty\n")),
        }
    }
    s.push_str("[1-9] select  [S] save here  [Enter] load  |  F5/F9 quick slot 1");
    if !notice.is_empty() {
        s.push_str(&format!("\n{notice}"));
    }
    s
}

fn menu_text(
    tick: u64,
    health: f32,
    max_health: f32,
    enemies_alive: usize,
    vehicle_speed: Option<f32>,
    settings: &Settings,
    slots_text: &str,
) -> String {
    let vehicle_line = vehicle_speed
        .map(|s| format!("Vehicle speed {s:.1} m/s"))
        .unwrap_or_default();
    format!(
        "PAUSED\n\nTick {tick}\nHP {health:.0}/{max_health:.0}\nEnemies alive: {enemies_alive}\n{vehicle_line}\n\n\
         WASD move | Space jump / brake (in vehicle)\n\
         1 medkit | G grenade | Shift dash | Q surge\n\
         E enter/exit vehicle | Tab resume | F5 save | F9 load\n\
         Throw grenades (G) at highlighted boxes to destroy them.\n\
         Walk into the pool (east) to swim; hold Space to rise.\n\n\
         SETTINGS  [ / ] FOV {:.0} | , / . Sensitivity {:.4} | - / = Volume {:.1}{}",
        settings.fov_deg, settings.sensitivity, settings.volume, slots_text
    )
}

/// Nav grid extent for the shipped level (metres, XZ), centred on
/// the terrain footprint with margin.
const NAV_ORIGIN: f32 = -14.0;
const NAV_CELLS: u32 = 28;

fn surface_y(tf: &Heightfield, x: f32, z: f32) -> f32 {
    tf.height_at(x, z).unwrap_or(0.0)
}

struct EnemySpec {
    position: CoreVec3,
    patrol: Vec<CoreVec3>,
}

/// Enemy spawn + patrol points relative to the level spawn,
/// snapped to the terrain surface (+0.5 m drop-in height).
fn enemy_specs(spawn: CoreVec3, tf: &Heightfield) -> Vec<EnemySpec> {
    let at = |dx: f32, dz: f32| {
        let (x, z) = (spawn.x + dx, spawn.z + dz);
        CoreVec3::new(x, surface_y(tf, x, z) + 0.5, z)
    };
    vec![
        EnemySpec {
            position: at(8.0, 2.0),
            patrol: vec![at(8.0, 2.0), at(8.0, -12.0), at(-6.0, -12.0)],
        },
        EnemySpec {
            position: at(-8.0, 2.0),
            patrol: vec![at(-8.0, 2.0), at(-8.0, -14.0)],
        },
    ]
}

fn enemy_config(patrol: Vec<CoreVec3>) -> AiConfig {
    AiConfig {
        perception_range: 18.0,
        fov_cos: 0.2,
        close_range: 2.0,
        memory_ticks: 100,
        move_speed: 2.5,
        attack_range: 1.6,
        attack_damage: 8.0,
        attack_cooldown_ticks: 15,
        repath_interval_ticks: 10,
        patrol_points: patrol,
    }
}

/// Equipment key presses sampled this tick (presentation → input).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct EquipmentKeys {
    medkit: bool,
    grenade: bool,
    dash: bool,
    surge: bool,
    throttle: f32,
    steer: f32,
    brake: bool,
    enter_vehicle: bool,
    exit_vehicle: bool,
    /// Primary fire (edge-triggered) and world-space aim direction.
    fire: bool,
    aim: CoreVec3,
}

fn build_input_frame(accel: CoreVec3, jump: bool, eq: EquipmentKeys) -> InputFrame {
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

fn hud_line(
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

fn load_level() -> LevelData {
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

fn load_terrain() -> Heightfield {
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


/// Posed CHR character (Heads Harry) driven by an
/// Animations.pak CAF clip: presentation-only (never writes
/// sim state). Loaded best-effort at startup; absent game
/// assets leave the world unchanged. Rest normals are kept
/// while posing (documented approximation).
/// Loaded character data. `normals`/`uvs`/`texture` feed future ash
/// material work (the current ash stream draws positions only).
#[allow(dead_code)]
#[derive(Resource)]
struct PosedHarry {
    mesh: Option<Handle<Mesh>>,
    rest_positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    /// Decoded diffuse DDS (width, height, RGBA) if present.
    texture: Option<(u32, u32, Vec<u8>)>,
    skin: cryoxide_core::cgf::UnifiedSkin,
    rests_acdc0: Vec<Option<[f32; 12]>>,
    skeleton: Vec<cryoxide_core::cgf::SkeletonBone>,
    rest_locals: Vec<Option<[f32; 12]>>,
    morphs: Vec<cryoxide_core::cgf::MorphTarget>,
    tracks: Vec<cryoxide_core::cgf::CafTrack>,
    walk_tracks: Vec<cryoxide_core::cgf::CafTrack>,
    run_tracks: Vec<cryoxide_core::cgf::CafTrack>,
    acdc0_map: Vec<Option<usize>>,
    max_tick: u32,
    max_tick_walk: u32,
    max_tick_run: u32,
    tick: u32,
    z_up: bool,
}

impl PosedHarry {
    /// World-space (posed, pre-placement) position of the first bone
    /// whose name contains `name_substr` (case-insensitive): the posed
    /// bone origin is the global affine translation, with the same
    /// z-up swap `posed_positions` applies.
    fn bone_world_position(&self, tick: u32, name_substr: &str) -> Option<[f32; 3]> {
        let needle = name_substr.to_ascii_lowercase();
        let si = self
            .skeleton
            .iter()
            .position(|b| b.name.as_deref().is_some_and(|n| n.to_ascii_lowercase().contains(&needle)))?;
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        let g = globals.get(si).copied().flatten()?;
        let p = [g[3], g[7], g[11]];
        Some(if self.z_up { [p[0], p[2], -p[1]] } else { p })
    }

    /// Skin the rest pose (no animation tracks) — the blend target.
    #[allow(dead_code)]
    fn rest_pose_positions(&self) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &[], 0);
        self.skin_pose(&globals, &self.rest_positions)
    }

    /// Idle clip blended toward the rest pose by `rest_weight`
    /// (0 = pure clip, 1 = pure rest). This skeleton ships no
    /// locomotion clips (census: 0 Harry cafs in Animations.pak), so
    /// the state machine modulates idle amplitude rather than blending
    /// walk/run cycles — documented, not faked.
    #[allow(dead_code)]
    fn blended_positions(&self, tick: u32, rest_weight: f32) -> Vec<[f32; 3]> {
        if rest_weight >= 1.0 {
            return self.rest_pose_positions();
        }
        let posed = self.posed_positions(tick);
        if rest_weight <= 0.0 {
            return posed;
        }
        let rest = self.rest_pose_positions();
        cryoxide_core::anim::blend_pose_positions(&posed, &rest, rest_weight)
    }

    fn posed_positions(&self, tick: u32) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        self.skin_pose(&globals, &self.rest_positions)
    }

    /// True three-clip locomotion blend: skin idle/walk/run poses and
    /// combine with `weights` (idle, walk, run). Missing clips fall
    /// back to the idle pose for their term.
    fn blended_locomotion_positions(&self, tick: u32, weights: [f32; 3]) -> Vec<[f32; 3]> {
        let posed_with = |tracks: &[cryoxide_core::cgf::CafTrack], max_tick: u32| {
            if tracks.is_empty() || max_tick == 0 {
                return self.posed_positions(tick);
            }
            let globals = cryoxide_core::cgf::evaluate_pose(
                &self.skeleton,
                &self.rest_locals,
                tracks,
                tick % max_tick,
            );
            self.skin_pose(&globals, &self.rest_positions)
        };
        let idle = self.posed_positions(tick);
        let walk = posed_with(&self.walk_tracks, self.max_tick_walk);
        let run = posed_with(&self.run_tracks, self.max_tick_run);
        let sum: f32 = weights.iter().sum();
        if !(sum > 0.0) || !sum.is_finite() {
            return idle;
        }
        let (wi, wk, wr) = (weights[0] / sum, weights[1] / sum, weights[2] / sum);
        idle.iter()
            .zip(walk.iter())
            .zip(run.iter())
            .map(|((a, b), c)| [
                a[0] * wi + b[0] * wk + c[0] * wr,
                a[1] * wi + b[1] * wk + c[1] * wr,
                a[2] * wi + b[2] * wk + c[2] * wr,
            ])
            .collect()
    }

    /// Rest positions deformed by named morph targets (weights clamped
    /// to [0, 1]; unknown names are no-ops).
    fn morphed_rest_positions(&self, weights: &[(&str, f32)]) -> Vec<[f32; 3]> {
        let mut out = self.rest_positions.clone();
        for (needle, w) in weights {
            if !w.is_finite() || *w == 0.0 {
                continue;
            }
            let w = w.clamp(0.0, 1.0);
            let needle = needle.trim_start_matches('#').to_ascii_lowercase();
            let Some(target) = self
                .morphs
                .iter()
                .find(|m| m.name.trim_start_matches('#').to_ascii_lowercase().contains(&needle))
            else {
                continue;
            };
            for &(vi, d) in &target.deltas {
                if let Some(p) = out.get_mut(vi as usize) {
                    p[0] += d[0] * w;
                    p[1] += d[1] * w;
                    p[2] += d[2] * w;
                }
            }
        }
        out
    }

    /// Idle clip blended toward the morphed rest pose: morphs deform
    /// rest positions before skinning (correct order).
    fn blended_morphed_positions(
        &self,
        tick: u32,
        rest_weight: f32,
        morph_weights: &[(&str, f32)],
    ) -> Vec<[f32; 3]> {
        let morphed = self.morphed_rest_positions(morph_weights);
        let globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &self.tracks, tick);
        let posed = self.skin_pose(&globals, &morphed);
        if rest_weight <= 0.0 {
            return posed;
        }
        let rest_globals = cryoxide_core::cgf::evaluate_pose(&self.skeleton, &self.rest_locals, &[], 0);
        let rest = self.skin_pose(&rest_globals, &morphed);
        if rest_weight >= 1.0 {
            return rest;
        }
        cryoxide_core::anim::blend_pose_positions(&posed, &rest, rest_weight)
    }

    fn skin_pose(&self, globals: &[Option<[f32; 12]>], positions: &[[f32; 3]]) -> Vec<[f32; 3]> {
        let globals_acdc0: Vec<Option<[f32; 12]>> = self
            .acdc0_map
            .iter()
            .map(|m| m.and_then(|si| globals.get(si).copied().flatten()))
            .collect();
        let posed = cryoxide_core::cgf::skinned_positions_unified(
            positions,
            &self.skin,
            &globals_acdc0,
            &self.rests_acdc0,
        );
        if self.z_up {
            posed.iter().map(|p| [p[0], p[2], -p[1]]).collect()
        } else {
            posed
        }
    }
}

fn load_posed_character(
    game_dir: &std::path::Path,
    chr_path: &str,
    dds_path: &str,
    idle_caf: &str,
    walk_caf: Option<&str>,
    run_caf: Option<&str>,
) -> Option<PosedHarry> {
    use cryoxide_core::cgf;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Objects.pak")).ok()?;
    let data = pak.extract(chr_path).ok()?;
    let cgf_file = cgf::parse_cgf(&data).ok()?;
    let rest_positions = cgf_file.positions(&data).ok()?;
    let normals = cgf_file.normals(&data).ok()?;
    let uvs = cgf_file.uvs(&data).unwrap_or_default();
    let texture = pak
        .extract(dds_path)
        .ok()
        .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        .map(|img| (img.width, img.height, img.rgba));
    let indices: Vec<u32> = cgf_file
        .indices(&data)
        .ok()?
        .iter()
        .map(|&i| i as u32)
        .collect();
    let skin = cgf_file.unified_skin(&data).ok()??;
    let skeleton = cgf_file.skeleton_chr(&data).ok()??;
    let rest_bones = cgf_file.chr_rest_bones(&data).ok()??;
    let names = cgf_file.chr_bone_names(&data).ok()??;
    let rest_locals = cgf::rest_local_matrices(&skeleton, &rest_bones);
    let rests_acdc0: Vec<Option<[f32; 12]>> = names
        .iter()
        .map(|n| {
            let crc = cryoxide_core::hash::crc32(n.as_bytes());
            rest_bones.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
        })
        .collect();
    if rests_acdc0.iter().any(|r| r.is_none()) {
        return None;
    }
    let acdc0_map = cgf::acdc0_to_skeleton_index(&skeleton, &names);
    let anim_pak = PakArchive::open_file(&game_dir.join("Animations.pak")).ok()?;
    let load_tracks = |path: &str| -> Option<(Vec<cgf::CafTrack>, u32)> {
        let caf = anim_pak.extract(path).ok()?;
        let caf_file = cgf::parse_cgf(&caf).ok()?;
        let tracks = caf_file.caf_tracks(&caf).ok()?;
        let max_tick = tracks
            .iter()
            .flat_map(|t| t.rotation_times.iter().chain(t.translation_times.iter()))
            .max()
            .copied()
            .unwrap_or(0);
        Some((tracks, max_tick))
    };
    let (tracks, max_tick) = load_tracks(idle_caf)?;
    let (walk_tracks, max_tick_walk) = match walk_caf {
        Some(path) => load_tracks(path).unwrap_or_default(),
        None => (Vec::new(), 0),
    };
    let (run_tracks, max_tick_run) = match run_caf {
        Some(path) => load_tracks(path).unwrap_or_default(),
        None => (Vec::new(), 0),
    };
    let range = |axis: usize| -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest_positions {
            lo = lo.min(p[axis]);
            hi = hi.max(p[axis]);
        }
        hi - lo
    };
    let z_up = range(2) > range(1) && range(2) > range(0);
    let morphs = cgf_file.morph_targets(&data).unwrap_or_default();
    Some(PosedHarry {
        mesh: None,
        rest_positions,
        indices,
        normals,
        uvs,
        texture,
        skin,
        rests_acdc0,
        skeleton,
        rest_locals,
        morphs,
        tracks,
        walk_tracks,
        run_tracks,
        acdc0_map,
        max_tick,
        max_tick_walk,
        max_tick_run,
        tick: 0,
        z_up,
    })
}

fn load_posed_harry(game_dir: &std::path::Path) -> Option<PosedHarry> {
    load_posed_character(
        game_dir,
        "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.chr",
        "Objects/Characters/Heads/Story/Harry_Cortez/Harry_Cortez.dds",
        "Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf",
        None,
        None,
    )
}

/// Full-body Helena (164 bones) with real idle + combat walk/run clips
/// whose bone tracks join her skeleton (idle 164/164, walk/run 72+).
fn load_posed_helena(game_dir: &std::path::Path) -> Option<PosedHarry> {
    load_posed_character(
        game_dir,
        "Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal.chr",
        "Objects/Characters/Human/story/Helena_Rosenthal/Helena_Rosenthal_diffuse.dds",
        "Animations/human/female/cinematics/fleet/ab1/cineFleet_ab1_FlightDeckHelenaIdle_01.caf",
        Some("Animations/human/female/combat/combat_walk_nw_forward_fast_01.caf"),
        Some("Animations/human/female/combat/combat_run_nw_forward_fast_01.caf"),
    )
}

#[derive(Resource)]
struct PosedHelena(PosedHarry);

fn animate_harry(
    mut posed_res: Option<ResMut<PosedHarry>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(h) = posed_res.as_deref_mut() else { return };
    let Some(handle) = h.mesh.clone() else { return };
    let tick = if h.max_tick > 0 { h.tick % h.max_tick } else { 0 };
    h.tick = h.tick.wrapping_add(1);
    let positions = h.posed_positions(tick);
    if let Some(mesh) = meshes.get_mut(&handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    }
}

/// Posed old-generation character (chicken) driven by an
/// Objects.pak `.caf` clip via `evaluate_pose_old_caf`
/// (euler convention parameterized/inferred — see core docs).
/// Presentation-only, best-effort like `PosedHarry`.
#[allow(dead_code)]
#[derive(Resource)]
struct PosedChicken {
    mesh: Option<Handle<Mesh>>,
    rest_positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    /// Decoded diffuse DDS (width, height, RGBA) if present.
    texture: Option<(u32, u32, Vec<u8>)>,
    skin: cryoxide_core::cgf::UnifiedSkin,
    rests_acdc0: Vec<Option<[f32; 12]>>,
    skeleton: Vec<cryoxide_core::cgf::SkeletonBone>,
    rest_locals: Vec<Option<[f32; 12]>>,
    tracks: Vec<cryoxide_core::cgf::OldCafTrack>,
    acdc0_map: Vec<Option<usize>>,
    max_tick: u32,
    tick: u32,
    z_up: bool,
}

impl PosedChicken {
    fn posed_positions(&self, tick: u32) -> Vec<[f32; 3]> {
        let globals = cryoxide_core::cgf::evaluate_pose_old_caf(
            &self.skeleton,
            &self.rest_locals,
            &self.tracks,
            tick,
            &cryoxide_core::cgf::OldCafPoseParams::DEFAULT,
        );
        let globals_acdc0: Vec<Option<[f32; 12]>> = self
            .acdc0_map
            .iter()
            .map(|m| m.and_then(|si| globals.get(si).copied().flatten()))
            .collect();
        let posed = cryoxide_core::cgf::skinned_positions_unified(
            &self.rest_positions,
            &self.skin,
            &globals_acdc0,
            &self.rests_acdc0,
        );
        if self.z_up {
            posed.iter().map(|p| [p[0], p[2], -p[1]]).collect()
        } else {
            posed
        }
    }
}

fn load_posed_chicken(game_dir: &std::path::Path) -> Option<PosedChicken> {
    use cryoxide_core::cgf;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Objects.pak")).ok()?;
    let dir = "Objects/Characters/animals/Birds/chicken/";
    let chr = pak.extract(&format!("{dir}chicken.chr")).ok()?;
    let cgf_file = cgf::parse_cgf(&chr).ok()?;
    let rest_positions = cgf_file.positions(&chr).ok()?;
    let normals = cgf_file.normals(&chr).ok()?;
    let uvs = cgf_file.uvs(&chr).unwrap_or_default();
    let texture = pak
        .extract(&format!("{dir}chicken.dds"))
        .ok()
        .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        .map(|img| (img.width, img.height, img.rgba));
    let indices: Vec<u32> = cgf_file.indices(&chr).ok()?.iter().map(|&i| i as u32).collect();
    let skin = cgf_file.unified_skin(&chr).ok()??;
    let skeleton = cgf_file.skeleton_chr(&chr).ok()??;
    let rest_bones = cgf_file.chr_rest_bones(&chr).ok()??;
    let names = cgf_file.chr_bone_names(&chr).ok()??;
    let rest_locals = cgf::rest_local_matrices(&skeleton, &rest_bones);
    let rests_acdc0: Vec<Option<[f32; 12]>> = names
        .iter()
        .map(|n| {
            let crc = cryoxide_core::hash::crc32(n.as_bytes());
            rest_bones.iter().find(|r| r.name_crc32 == crc).map(|r| r.matrix)
        })
        .collect();
    if rests_acdc0.iter().any(|r| r.is_none()) {
        return None;
    }
    let acdc0_map = cgf::acdc0_to_skeleton_index(&skeleton, &names);
    let caf_data = pak.extract(&format!("{dir}chicken_idle_01.caf")).ok()?;
    let caf = cgf::parse_old_caf(&caf_data).ok()?;
    let max_tick = caf
        .tracks
        .iter()
        .flat_map(|t| t.keys.iter().map(|k| k.time_ticks))
        .max()
        .unwrap_or(0);
    let range = |axis: usize| -> f32 {
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest_positions {
            lo = lo.min(p[axis]);
            hi = hi.max(p[axis]);
        }
        hi - lo
    };
    let z_up = range(2) > range(1) && range(2) > range(0);
    Some(PosedChicken {
        mesh: None,
        rest_positions,
        indices,
        normals,
        uvs,
        texture,
        skin,
        rests_acdc0,
        skeleton,
        rest_locals,
        tracks: caf.tracks,
        acdc0_map,
        max_tick,
        tick: 0,
        z_up,
    })
}

fn animate_chicken(
    mut chicken_res: Option<ResMut<PosedChicken>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(c) = chicken_res.as_deref_mut() else { return };
    let Some(handle) = c.mesh.clone() else { return };
    let tick = if c.max_tick > 0 { c.tick % c.max_tick } else { 0 };
    c.tick = c.tick.wrapping_add(1);
    let positions = c.posed_positions(tick);
    if let Some(mesh) = meshes.get_mut(&handle) {
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    }
}

/// Coordinate convention for CryEngine (Z-up, right-handed) →
/// CryOxide/Bevy (Y-up): a proper −90° rotation about X,
/// `(x, y, z) → (x, z, −y)` (same mapping the posed characters use).
fn cry_to_bevy_pos(p: [f32; 3]) -> [f32; 3] {
    [p[0], p[2], -p[1]]
}

/// Rotation quaternion under the same mapping: conjugate by
/// q_R = (−√½, 0, 0, √½) so `q' = q_R · q · q_R⁻¹`.
fn cry_to_bevy_quat(q: [f32; 4]) -> [f32; 4] {
    let rin = [-std::f32::consts::FRAC_1_SQRT_2, 0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2];
    fn mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
        [
            a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
            a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
            a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
            a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
        ]
    }
    let conj = [-rin[0], -rin[1], -rin[2], rin[3]];
    mul(mul(rin, q), conj)
}

/// One placed brush from the level's layer files.
#[derive(Debug, Clone)]
struct PlacedBrush {
    guid: String,
    #[allow(dead_code)]
    name: String,
    pos: [f32; 3],
    rot: [f32; 4],
    /// Layer `Material="..."` (e.g.
    /// `Materials/special/collision_proxy_nomaterialset` for
    /// collision-only solids, which retail never renders).
    material: String,
}

/// Collision-proxy brushes are invisible in the reference
/// engine (collision only); rendering them fills the camera
/// with grey when the player stands inside one (the spawn
/// solid is such a proxy).
fn brush_is_collision_proxy(material: &str) -> bool {
    material.to_ascii_lowercase().contains("collision_proxy")
}

/// Solid placements from all layer files
/// (`Levels/island/Layers/*.lyr`, `<Object Type="Solid" Id="{GUID}"
/// Name="..." Pos="x,y,z" Rotate="qx,qy,qz,qw">`).
fn load_solid_placements(game_dir: &std::path::Path) -> Vec<PlacedBrush> {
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
fn load_island_terrain(game_dir: &std::path::Path) -> Option<(Heightfield, f32, f32)> {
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

/// Executed mission FlowGraph state driving the HUD objective.
/// One graph is stepped per Update tick (the graph that was
/// triggered at startup); tokens come from the runtime.
#[derive(Resource)]
struct MissionFlow {
    runtime: cryoxide_core::flow::FlowGraphRuntime,
    graph: Option<cryoxide_core::level::FlowGraph>,
    objective_token: Option<String>,
}

impl MissionFlow {
    fn objective_text(&self) -> String {
        match &self.objective_token {
            Some(tok) => format!(
                "Objective: {}={}",
                tok,
                self.runtime.token(tok).unwrap_or("?")
            ),
            None => String::new(),
        }
    }
}

/// Build the FlowGraph runtime from the island mission: parse graphs
/// and game tokens, seed token state, pick the first objective-named
/// token, and trigger its first `Mission:SetGameToken` node so the
/// HUD reflects executed (not static) state.
fn load_mission_flow(game_dir: &std::path::Path) -> Option<MissionFlow> {
    use cryoxide_core::flow::FlowGraphRuntime;
    use cryoxide_core::level;
    use cryoxide_core::pak::PakArchive;
    let pak = PakArchive::open_file(&game_dir.join("Levels/island/level.pak")).ok()?;
    let mission = pak.extract("mission_mission0.xml").ok()?;
    let mission_text = String::from_utf8_lossy(&mission);
    let graphs = level::parse_flow_graphs(&mission_text).ok()?;
    let mut runtime = FlowGraphRuntime::new();
    // Entity world: mission entities with an EntityId are addressable by
    // id or name from Entity:EntityId / Entity:EntityPos nodes (positions
    // stay in source CryEngine space).
    let mut flow_entities = Vec::new();
    if let Ok(ents) = level::parse_mission_entities(&mission_text) {
        for e in ents {
            if let Some(id) = e.entity_id {
                flow_entities.push(cryoxide_core::flow::FlowEntity {
                    id: id as u64,
                    name: e.name.clone(),
                    position: cryoxide_core::math::Vec3::new(e.pos[0], e.pos[1], e.pos[2]),
                    guid: e.guid.clone(),
                });
            }
        }
    }
    eprintln!("cryoxide: mission flow entity world: {} entities", flow_entities.len());
    runtime.set_entity_world(cryoxide_core::flow::EntityWorld::new(flow_entities));
    // Spatial areas: same-named AreaShape/Box geometry drives
    // AreaTrigger Enter/Leave for the matched triggers.
    let areas = level::parse_mission_areas(&mission_text).unwrap_or_default();
    eprintln!("cryoxide: mission flow spatial areas: {} shapes", areas.len());
    runtime.set_areas(areas);
    for entry in pak.entries() {
        let n = &entry.name;
        if n.starts_with("gametokens/") && n.ends_with(".xml") {
            if let Ok(data) = pak.extract(n) {
                if let Ok(tokens) = level::parse_game_tokens(&String::from_utf8_lossy(&data)) {
                    for t in tokens {
                        runtime.set_token(&t.name, &t.value);
                    }
                }
            }
        }
    }
    // Prefer an objective-named token that a SetGameToken node can
    // actually write (the mission uses "Level."-prefixed tokens).
    let mut objective_token = None;
    let mut graph = None;
    'outer: for g in &graphs {
        for node in &g.nodes {
            if node.class != "Mission:SetGameToken" {
                continue;
            }
            if let Some(tok) = node.input("gametoken_Token") {
                if tok.to_lowercase().contains("objective") {
                    runtime.trigger(node.id, "Trigger");
                    objective_token = Some(tok.to_string());
                    graph = Some(g.clone());
                    break 'outer;
                }
            }
        }
    }
    // Execute the trigger once so the HUD starts from executed state.
    if let Some(g) = &graph {
        runtime.step(g);
    }
    Some(MissionFlow { runtime, graph, objective_token })
}

/// Material texture index meaning "no texture bound" (sentinel;
/// `Vec::get` on it yields `None`). Used for the brush material,
/// whose authored diffuse is the editor `defaultnoUVs.dds`
/// "No UV Map" placeholder — binding it tiled magenta lettering
/// over every solid brush in screenshots.
const NO_TEXTURE: usize = usize::MAX;

/// Material textures used by the static world plus the material
/// index of each geometry group.
struct WorldMaterials {
    textures: Vec<(u32, u32, Vec<u8>)>,
    terrain: usize,
    brush: usize,
    terrain_params: MaterialParams,
    brush_params: MaterialParams,
    /// Brush tangent-space normal map (from `Normalmap`, or converted
    /// from `Bumpmap` height), if the material references one.
    normal_texture: Option<(u32, u32, Vec<u8>)>,
}

/// `.mtl` surface parameters mapped onto Bevy `StandardMaterial`.
///
/// Documented provisional mapping (CryEngine's Illum shader has no
/// direct StandardMaterial equivalent): diffuse RGB → base-color tint,
/// opacity → base-color alpha + blend mode, specular luminance →
/// metallic, shininess → roughness (`1 − shininess/128`, clamped),
/// emissive → emissive color.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MaterialParams {
    diffuse: [f32; 3],
    specular: [f32; 3],
    emissive: [f32; 3],
    opacity: f32,
    shininess: f32,
}

impl Default for MaterialParams {
    fn default() -> Self {
        Self {
            diffuse: [1.0, 1.0, 1.0],
            specular: [0.0, 0.0, 0.0],
            emissive: [0.0, 0.0, 0.0],
            opacity: 1.0,
            shininess: 12.8, // roughness 0.9 under the mapping below
        }
    }
}

impl MaterialParams {
    fn from_mtl(m: &cryoxide_core::mtl::Material) -> Self {
        Self {
            diffuse: m.diffuse,
            specular: m.specular,
            emissive: m.emissive,
            opacity: m.opacity,
            shininess: m.shininess,
        }
    }

    fn roughness(&self) -> f32 {
        (1.0 - (self.shininess / 128.0).clamp(0.0, 1.0)).clamp(0.05, 1.0)
    }

    fn metallic(&self) -> f32 {
        let lum = 0.2126 * self.specular[0] + 0.7152 * self.specular[1] + 0.0722 * self.specular[2];
        lum.clamp(0.0, 1.0)
    }

    fn base_color(&self) -> Color {
        Color::srgba(
            self.diffuse[0].clamp(0.0, 1.0),
            self.diffuse[1].clamp(0.0, 1.0),
            self.diffuse[2].clamp(0.0, 1.0),
            self.opacity.clamp(0.0, 1.0),
        )
    }

    fn emissive_color(&self) -> bevy::color::LinearRgba {
        bevy::color::LinearRgba::from(Color::srgb(
            self.emissive[0].clamp(0.0, 1.0),
            self.emissive[1].clamp(0.0, 1.0),
            self.emissive[2].clamp(0.0, 1.0),
        ))
    }

    fn alpha_mode(&self) -> AlphaMode {
        if self.opacity >= 0.999 {
            AlphaMode::Opaque
        } else {
            AlphaMode::Blend
        }
    }
}

impl WorldMaterials {
    fn empty() -> Self {
        Self {
            textures: Vec::new(),
            terrain: 0,
            brush: NO_TEXTURE,
            terrain_params: MaterialParams::default(),
            brush_params: MaterialParams::default(),
            normal_texture: None,
        }
    }

    #[cfg(test)]
    fn fallback() -> Self {
        Self {
            textures: Vec::new(),
            terrain: 0,
            brush: NO_TEXTURE,
            terrain_params: MaterialParams::default(),
            brush_params: MaterialParams::default(),
            normal_texture: None,
        }
    }
}

/// Locate `<name>.mtl` under the engine root. The original ran on
/// case-insensitive Windows paths; on Linux we try the conventional
/// capitalized directory names first, then lowercase, under both the
/// engine root and the Game directory. Heuristic, documented.
fn find_material_file(game_dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    let root = game_dir.parent().unwrap_or(game_dir);
    let segs: Vec<&str> = name.split('/').filter(|s| !s.is_empty()).collect();
    let (file, dirs) = segs.split_last()?;
    let mut candidates = Vec::new();
    for base in [root.to_path_buf(), game_dir.to_path_buf()] {
        for cap in [true, false] {
            let mut p = base.clone();
            for d in dirs {
                if cap {
                    let mut c = d.chars();
                    let seg = match c.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        None => String::new(),
                    };
                    p.push(seg);
                } else {
                    p.push(*d);
                }
            }
            p.push(format!("{file}.mtl"));
            if !candidates.contains(&p) {
                candidates.push(p);
            }
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Load the static world's material textures (Bevy StandardMaterial): the terrain grass DDS and
/// the brush material's `.mtl` diffuse texture (resolved from the legacy
/// material name through the pak archives). Missing pieces fall back to
/// material 0; an empty texture list means untextured vertex-color materials.
fn load_world_materials(game_dir: &std::path::Path) -> WorldMaterials {
    use cryoxide_core::pak::PakArchive;
    let mut textures: Vec<(u32, u32, Vec<u8>)> = Vec::new();
    let mut terrain = 0;
    if let Ok(pak) = PakArchive::open_file(&game_dir.join("Textures.pak")) {
        if let Some(tex) = pak
            .extract("Textures/Terrain/plains_grass_green.dds")
            .ok()
            .and_then(|dds| cryoxide_core::dds::decode_level(&dds, 0).ok())
        {
            terrain = textures.len();
            textures.push((tex.width, tex.height, tex.rgba));
        }
    }
    let mut brush = NO_TEXTURE;
    let brush_mtl = find_material_file(game_dir, "editor/objects/grid")
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| cryoxide_core::mtl::parse_mtl(&text).ok());
    let brush_params = brush_mtl.as_ref().map(MaterialParams::from_mtl).unwrap_or_default();
    let decode_pak_dds = |file: &str| {
        let pak = PakArchive::open_file(&game_dir.join("Textures.pak")).ok()?;
        let entry = pak
            .entries()
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(file))?
            .name
            .clone();
        let dds = pak.extract(&entry).ok()?;
        cryoxide_core::dds::decode_level(&dds, 0).ok()
    };
    // The island brushes' material (`editor/objects/grid`) references
    // `textures/defaults/defaultnouvs.dds` — the editor placeholder
    // whose pixels literally read "No UV Map" in mauve. Binding it
    // (tiled by brush world-scale UVs) painted magenta crosses over
    // every brush; treat that placeholder as untextured and let the
    // flat .mtl tint + vertex colors carry the brushes instead.
    let brush_texture = brush_mtl
        .as_ref()
        .and_then(|m| m.textures.iter().find(|t| t.map == "Diffuse").map(|t| t.file.clone()))
        .filter(|file| !file.to_lowercase().contains("defaultnouvs"))
        .and_then(|file| decode_pak_dds(&file));
    // Normalmap (direct) or Bumpmap (height -> tangent-space normals).
    let normal_texture = brush_mtl.as_ref().and_then(|m| {
        let direct = m
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("Normalmap"))
            .map(|t| (t.file.clone(), false));
        let bump = m
            .textures
            .iter()
            .find(|t| t.map.eq_ignore_ascii_case("Bumpmap"))
            .map(|t| (t.file.clone(), true));
        let (file, is_bump) = direct.or(bump)?;
        let img = decode_pak_dds(&file)?;
        if is_bump {
            let height = cryoxide_core::mtl::luminance_rgba(&img.rgba, img.width, img.height);
            let normals = cryoxide_core::mtl::height_to_normal(
                &height,
                img.width as usize,
                img.height as usize,
                1.0,
            );
            Some((img.width, img.height, cryoxide_core::mtl::normals_to_rgba(&normals)))
        } else {
            Some((img.width, img.height, img.rgba))
        }
    });
    if let Some(tex) = brush_texture {
        brush = textures.len();
        textures.push((tex.width, tex.height, tex.rgba));
    }
    WorldMaterials {
        textures,
        terrain,
        brush,
        terrain_params: MaterialParams::default(),
        brush_params,
        normal_texture,
    }
}

/// One resolved prop material (.mtl params + optional diffuse).
#[derive(Clone)]
struct PropMaterialDef {
    params: MaterialParams,
    texture: Option<(u32, u32, Vec<u8>)>,
    /// .mtl shader name; "Nodraw" subsets are not rendered.
    shader: String,
}

/// Mission-prop geometry grouped under one resolved prop material.
struct PropBucket {
    mesh: world_mesh::MeshData,
    /// Index into `StaticWorld::prop_materials`.
    material: usize,
}

/// Static world meshes for the Bevy renderer: a terrain grid from the
/// authoritative heightfield plus demo boxes (terrain material), every
/// placed brush (brush material) and bounded mission props — props
/// whose CGF material resolves through prop_materials are bucketed
/// per material; unresolved props land in `props` (flat vertex
/// color). Built once in `setup`; recorded ranges are diagnostics.
struct StaticWorld {
    /// Patch centre (Bevy XZ) the world was built around.
    centre: [f32; 2],
    terrain: world_mesh::MeshData,
    brushes: world_mesh::MeshData,
    props: world_mesh::MeshData,
    ranges: Vec<world_mesh::MeshRange>,
    /// Props with real `_lodN` sibling files: baked per-level meshes +
    /// world center (spawned as individually swapped entities).
    lod_props: Vec<LodPropMesh>,
    /// Per-material prop buckets (material-resolved props only).
    prop_buckets: Vec<PropBucket>,
    prop_materials: Vec<PropMaterialDef>,
    /// Island ocean surface quad at the water level (empty when no
    /// island terrain / no finite water level).
    ocean: world_mesh::MeshData,
    /// Merged ground-cover instances decoded from the heightmap
    /// vegetation tail, filtered to the terrain patch around the
    /// scene centre (empty on non-island scenes).
    veg_cover: world_mesh::MeshData,
    /// Index into `prop_materials` for `veg_cover`, or `NO_TEXTURE`.
    veg_material: usize,
    /// Typed vegetation instances (octree type-2 records) grouped
    /// by S1 type: merged mesh + material index per type.
    veg_objects: Vec<(world_mesh::MeshData, usize)>,
    /// Type-14 distance-cloud quads grouped by section-B material.
    clouds: Vec<(world_mesh::MeshData, usize)>,
    /// Raw decoded cover instances (Bevy pos + yaw) for streaming
    /// rebuilds, plus the cover geom + its material index.
    veg_cover_instances: Vec<([f32; 3], f32)>,
    veg_cover_geom: Option<(VegGeom, usize)>,
    /// Raw typed instances (type, Bevy pos, yaw, scale) and the
    /// per-type geoms (type, geom, material index).
    veg_typed_instances: Vec<(u8, [f32; 3], f32, f32)>,
    veg_type_geoms: Vec<(u8, VegGeom, usize)>,
    /// Static placement decals (octree type-9 records) grouped by
    /// section-B material: merged quads + material index.
    decals: Vec<(world_mesh::MeshData, usize)>,
    /// Static objects (octree type-1 records) grouped by
    /// (section-A model, section-B material): merged meshes +
    /// material index.
    static_objects: Vec<(world_mesh::MeshData, usize)>,
    /// Type-12 strip quads grouped by section-B material,
    /// aligned with `strip_groups`.
    strip_meshes: Vec<(world_mesh::MeshData, usize)>,
    /// Raw decoded octree records + group keys + geoms retained
    /// for terrain-stream rebuilds (moved into `VegStreamData`
    /// at spawn). Groups cover the whole island so streaming
    /// can fill entities that are empty in the initial patch.
    decal_records: Vec<cryoxide_core::heightmap::VegDecal>,
    decal_groups: Vec<u8>,
    static_records: Vec<cryoxide_core::heightmap::VegStaticObject>,
    static_geoms: Vec<((i32, i32), VegGeom, usize)>,
    strip_records: Vec<cryoxide_core::heightmap::VegStripPatch>,
    strip_groups: Vec<i32>,
    terrain_shift: f32,
}

/// One prop with baked LOD levels (level 0 first).
struct LodPropMesh {
    center: [f32; 3],
    levels: Vec<world_mesh::MeshData>,
    /// Index into `StaticWorld::prop_materials`, or `NO_TEXTURE`.
    material: usize,
}

type PropGeom = (Vec<[f32; 3]>, Vec<[f32; 3]>, Vec<[f32; 2]>, Vec<u16>);

fn extract_prop_geom(objects: &cryoxide_core::pak::PakArchive, actual: &str) -> Option<PropGeom> {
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
fn lod_sibling_entries(index: &std::collections::HashMap<String, &str>, actual: &str) -> Vec<String> {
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
fn build_terrain_patch(terrain: &Heightfield, level: &LevelData, center: [f32; 2]) -> world_mesh::MeshData {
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
const VEG_PATCH_HALF: f32 = 1030.0;

/// Deterministic per-instance yaw (record rotation undecoded).
fn veg_hash_yaw(i: usize) -> f32 {
    ((i as u32).wrapping_mul(2654435761) % 628) as f32 / 100.0
}

/// Merge cover instances within ±VEG_PATCH_HALF of `centre`
/// (stride-capped at 6000) using `geom` at 1.5× presentation
/// scale. Used at startup and on terrain-stream rebuilds.
fn build_veg_cover_mesh(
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
fn build_veg_object_mesh(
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
fn build_decal_mesh(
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
fn build_static_object_mesh(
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
fn build_strip_mesh(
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
fn static_object_transform(o: &cryoxide_core::heightmap::VegStaticObject, terrain_shift: f32) -> (Quat, Vec3) {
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
fn suggest_clear_spawn(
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

fn build_world_meshes(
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
fn load_vegetation_model(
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
fn update_vegetation_meshes(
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

fn build_dynamic_mesh(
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
fn build_transparent_mesh(sim: &cryoxide_core::sim::Simulation, eye: [f32; 3]) -> world_mesh::MeshData {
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
fn build_viewmodel_mesh() -> world_mesh::MeshData {
    let mut data = world_mesh::MeshData::default();
    // Mid-grey vertex colors: the previous 0.16/0.10 multiplied the
    // material tint down to a near-black wedge on screen.
    data.push_box([0.0, 0.0, -0.18], [0.045, 0.06, 0.24], [0.52, 0.52, 0.55], 1.0);
    data.push_box([0.0, 0.015, -0.52], [0.018, 0.018, 0.1], [0.38, 0.38, 0.38], 1.0);
    data
}

#[derive(Component)]
struct ViewmodelMesh;

/// Gradient sky dome (recentred on the camera each frame).
#[derive(Component)]
struct SkyDome;

/// Tag on every scene-static presentation entity (despawned on
/// scene transition).
#[derive(Component)]
struct SceneMesh;

/// Tag on the streamed terrain-patch entity (mesh rebuilt as
/// the player travels).
#[derive(Component)]
struct TerrainPatchMesh;

/// Current terrain-patch centre (world XZ the patch was built
/// around; streaming rebuilds past the trigger distance).
#[derive(Resource)]
struct TerrainPatchCentre([f32; 2]);

/// One trampleable vegetation instance (index into the sim's
/// vegetation list, in spawn order).
#[derive(Component)]
struct VegetationMesh(usize);

/// Tag on the merged ground-cover entity (streaming-rebuilt).
#[derive(Component)]
struct VegCoverMesh;

/// Tag on a per-type typed-vegetation entity (streaming-rebuilt).
#[derive(Component)]
struct VegObjectMesh(u8);

/// Tag on a per-material-byte type-9 decal entity (streaming).
/// (`DecalMesh` is the live impact-decal tag.)
#[derive(Component)]
struct StaticDecalMesh(u8);

/// Tag on a per-(model, material) type-1 static-object entity
/// (streaming-rebuilt).
#[derive(Component)]
struct StaticObjectMesh(i32, i32);

/// Tag on a per-material type-12 strip entity (streaming).
#[derive(Component)]
struct StripMesh(i32);

/// Raw decoded vegetation instances + model geometry retained
/// for terrain-stream rebuilds (moved out of `StaticWorld` at
/// spawn; replaced wholesale on scene transitions).
#[derive(Resource)]
struct VegStreamData {
    cover_instances: Vec<([f32; 3], f32)>,
    cover_geom: Option<VegGeom>,
    typed_instances: Vec<(u8, [f32; 3], f32, f32)>,
    type_geoms: Vec<(u8, VegGeom)>,
    /// Type-9 records + resolved material-byte groups.
    decal_records: Vec<cryoxide_core::heightmap::VegDecal>,
    decal_groups: Vec<u8>,
    /// Type-1 records + per-(model, material) geoms.
    static_records: Vec<cryoxide_core::heightmap::VegStaticObject>,
    static_geoms: Vec<((i32, i32), VegGeom)>,
    /// Type-12 strip records + resolved material groups.
    strip_records: Vec<cryoxide_core::heightmap::VegStripPatch>,
    strip_groups: Vec<i32>,
    terrain_shift: f32,
}

impl VegStreamData {
    fn empty() -> Self {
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
fn take_veg_stream_data(world: &mut StaticWorld) -> VegStreamData {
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
struct VegGeom {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

/// Vegetation models + per-instance yaw for the presentation
/// entities. `None` geometry falls back to health-scaled boxes.
#[derive(Resource)]
struct VegetationModels {
    bush: Option<VegGeom>,
    tree: Option<VegGeom>,
    yaws: Vec<f32>,
    bush_mat: Option<Handle<StandardMaterial>>,
    tree_mat: Option<Handle<StandardMaterial>>,
}

/// Which playable scene is loaded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SceneKind {
    Island,
    Demo,
}

#[derive(Resource, Clone, Copy)]
struct CurrentScene(SceneKind);

/// Pending scene transition requested (e.g. by the console),
/// consumed by `apply_scene_transition`.
#[derive(Resource, Default)]
struct SceneTransitionRequest(Option<SceneKind>);

/// New-Game restart: force-rebuild the requested scene even when
/// already there, with default carry (full health/inventory)
/// instead of carrying current player state across.
#[derive(Resource, Default)]
struct SceneRestartRequest(bool);

/// Stable snapshot `scene_id` for a scene kind (island is the
/// historic default 0; demo is 1).
fn scene_id_of(kind: SceneKind) -> u32 {
    match kind {
        SceneKind::Island => 0,
        SceneKind::Demo => 1,
    }
}

fn scene_kind_of(id: u32) -> Option<SceneKind> {
    match id {
        0 => Some(SceneKind::Island),
        1 => Some(SceneKind::Demo),
        _ => None,
    }
}

/// Snapshot load deferred until after a scene transition lands
/// (cross-scene restore): the snapshot path to load into the
/// freshly built target-scene sim.
#[derive(Resource, Default)]
struct PendingSlotLoad(Option<std::path::PathBuf>);

/// Island world materials retained for transition rebuilds.
#[derive(Resource)]
struct WorldMatsRes(WorldMaterials);

/// Player state carried across a scene transition (position is
/// re-anchored at the target scene's spawn; health/equipment
/// persist, matching checkpoint-transition semantics).
struct CarryState {
    health: f32,
    medkits: u32,
    grenades: u32,
}

impl CarryState {
    fn from_sim(sim: &cryoxide_core::sim::Simulation, id: EntityId) -> Self {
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
struct VegSpec {
    kind: cryoxide_core::sim::VegetationKind,
    pos: CoreVec3,
    radius: f32,
    health: f32,
    yaw: f32,
}

/// Populate a fresh simulation for one scene: terrain is set by
/// the caller; this registers level boxes, (island) brush
/// colliders, nav grid, the player with carried state, enemies,
/// demo vehicle, water volumes and vegetation. Returns the
/// player id and the vegetation specs (sim spawn order).
#[allow(clippy::too_many_arguments)]
fn populate_scene_sim(
    sim: &mut SimWorld,
    kind: SceneKind,
    level: &LevelData,
    terrain: &Heightfield,
    spawn: CoreVec3,
    shift: f32,
    game_dir: &std::path::Path,
    water_y: f32,
    carry: &CarryState,
) -> (EntityId, Vec<VegSpec>) {
    sim.0.set_scene_id(scene_id_of(kind));
    register_level_boxes(&mut sim.0, level);
    if kind == SceneKind::Island {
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

/// Grip attachment (grenade pouch): visible while the player carries
/// grenades, positioned at the viewmodel grip socket each frame.
#[derive(Component)]
struct AttachmentMesh;

/// Live impact decals (presentation-only; placement raycasts read sim
/// state, never write it).
#[derive(Resource, Default)]
struct Decals(world_mesh::DecalStore);

#[derive(Component)]
struct DecalMesh;

/// On the same click that fires, raycast read-only and drop a decal at
/// the hit surface. Runs after `player_input` in FixedUpdate so the
/// grab state matches the shot that was queued.
#[allow(clippy::too_many_arguments)]
fn spawn_decals_on_fire(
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
fn update_decal_mesh(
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
fn update_viewmodel(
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
struct LodProp {
    center: Vec3,
    levels: Vec<Handle<Mesh>>,
    tracker: world_mesh::LodTracker,
}

/// Swap prop LOD meshes by camera distance (hysteresis prevents flap).
fn update_lod_props(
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
struct DynamicMesh;

#[derive(Component)]
struct WaterMesh;

/// Refresh the per-frame dynamic/water mesh assets from sim state.
fn update_dynamic_meshes(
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

/// Manual save slot (FPS1 snapshot bytes; parent dir created on save).
const SAVE_PATH: &str = "config/save.snapshot.bin";

/// Write the authoritative sim snapshot to `path`. Returns the tick.
fn save_snapshot_to(sim: &cryoxide_core::sim::Simulation, path: &std::path::Path) -> Result<u64, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
    }
    let snap = cryoxide_core::snapshot::Snapshot::capture(sim);
    let tick = snap.tick;
    std::fs::write(path, snap.to_bytes()).map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(tick)
}

/// Load a snapshot from `path` into `sim` (replacing its state).
/// Corrupt/missing files are typed errors and leave `sim` untouched.
fn load_snapshot_from(sim: &mut cryoxide_core::sim::Simulation, path: &std::path::Path) -> Result<u64, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let snap = cryoxide_core::snapshot::Snapshot::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let tick = snap.tick;
    *sim = snap.restore();
    Ok(tick)
}

/// Checkpoint slot range (1-based, single digit in the filename).
const MAX_SLOT: u32 = 9;

/// Production slot directory (`config/saves/`).
fn slot_dir() -> std::path::PathBuf {
    std::path::Path::new("config").join("saves")
}

fn slot_path(dir: &std::path::Path, slot: u32) -> Result<std::path::PathBuf, String> {
    if slot == 0 || slot > MAX_SLOT {
        return Err(format!("invalid slot {slot} (1..={MAX_SLOT})"));
    }
    Ok(dir.join(format!("slot-{slot}.snapshot.bin")))
}

/// Save to a checkpoint slot; returns the saved tick.
fn save_to_slot(sim: &cryoxide_core::sim::Simulation, dir: &std::path::Path, slot: u32) -> Result<u64, String> {
    save_snapshot_to(sim, &slot_path(dir, slot)?)
}

/// Load from a checkpoint slot; returns the loaded tick.
fn load_from_slot(sim: &mut cryoxide_core::sim::Simulation, dir: &std::path::Path, slot: u32) -> Result<u64, String> {
    load_snapshot_from(sim, &slot_path(dir, slot)?)
}

/// What a snapshot load should do given the current scene.
#[derive(Debug, PartialEq)]
enum LoadRequest {
    /// Snapshot belongs to the current scene: load directly.
    Direct,
    /// Snapshot belongs to another scene: transition there
    /// first, then load (deterministic scene restoration).
    Deferred(SceneKind),
}

/// Decide a snapshot load: peek the snapshot's scene_id and
/// compare with the current scene. Unknown scene ids are an
/// error (never load into the wrong presentation world).
fn decide_load(path: &std::path::Path, current: SceneKind) -> Result<LoadRequest, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let snap = cryoxide_core::snapshot::Snapshot::from_bytes(&bytes).map_err(|e| e.to_string())?;
    match scene_kind_of(snap.scene_id) {
        Some(kind) if kind == current => Ok(LoadRequest::Direct),
        Some(kind) => Ok(LoadRequest::Deferred(kind)),
        None => Err(format!(
            "snapshot scene_id {} is not a known scene",
            snap.scene_id
        )),
    }
}

/// Scene-transition cycle: checkpoint the live state to `slot`, then
/// load it back (the persistence half of a scene transition; presentation
/// state such as FlowGraph tokens is app-side and not restored).
/// Returns (saved_tick, loaded_tick) — equal on success.
fn transition_via_slot(
    sim: &mut cryoxide_core::sim::Simulation,
    dir: &std::path::Path,
    slot: u32,
) -> Result<(u64, u64), String> {
    let saved = save_to_slot(sim, dir, slot)?;
    let loaded = load_from_slot(sim, dir, slot)?;
    Ok((saved, loaded))
}

/// One checkpoint slot's listing entry: tick when readable, else corrupt.
#[derive(Debug, Clone, PartialEq)]
struct SlotInfo {
    slot: u32,
    tick: Option<u64>,
    scene_id: Option<u32>,
}

/// List populated checkpoint slots in `dir` (corrupt files report None).
fn list_slots(dir: &std::path::Path) -> Vec<SlotInfo> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else { return out };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix("slot-").and_then(|r| r.strip_suffix(".snapshot.bin")) else {
            continue;
        };
        let Ok(slot) = rest.parse::<u32>() else { continue };
        // Header-only probe: slot files are ~67 MB island
        // snapshots; listing must never read/parse them whole
        // (the pause-menu refresh stalled on exactly that).
        let probed = {
            use std::io::Read as _;
            let mut buf = vec![0u8; cryoxide_core::snapshot::HEADER_PROBE_LEN];
            match std::fs::File::open(entry.path()) {
                Ok(mut f) => match f.read_exact(&mut buf) {
                    Ok(()) => cryoxide_core::snapshot::probe_header(&buf),
                    Err(_) => None,
                },
                Err(_) => None,
            }
        };
        let (tick, scene_id) = match probed {
            Some((tick, scene_id)) => (Some(tick), Some(scene_id)),
            None => (None, None),
        };
        out.push(SlotInfo { slot, tick, scene_id });
    }
    out.sort_by_key(|s| s.slot);
    out
}

/// Selected checkpoint slot in the pause-menu slot UI.
#[derive(Resource)]
struct SelectedSlot(u32);

/// Transient status line shown in the pause-menu slot section
/// (last save/load result).
#[derive(Resource, Default)]
struct MenuNotice(String);

/// Load checkpoint `slot` into the sim (direct same-scene restore,
/// or deferred through the scene-transition pipeline for
/// cross-scene slots). Shared by the pause hotkeys and the
/// frontend Load/Continue screens.
fn request_slot_load(
    slot: u32,
    sim: &mut cryoxide_core::sim::Simulation,
    scene: SceneKind,
    scene_request: &mut SceneTransitionRequest,
    pending: &mut PendingSlotLoad,
) -> Result<String, String> {
    let path = slot_path(&slot_dir(), slot)?;
    match decide_load(&path, scene) {
        Ok(LoadRequest::Direct) => match load_snapshot_from(sim, &path) {
            Ok(tick) => Ok(format!("loaded slot {slot} (tick {tick})")),
            Err(e) => Err(format!("load failed: {e}")),
        },
        Ok(LoadRequest::Deferred(kind)) => {
            eprintln!("cryoxide: slot {slot} is in scene {kind:?}; transitioning then loading");
            scene_request.0 = Some(kind);
            pending.0 = Some(path);
            Ok(format!("slot {slot} is in {kind:?} — switching scene…"))
        }
        Err(e) => Err(format!("load failed: {e}")),
    }
}

/// Settings keys while the pause menu is open:
/// [ / ] FOV, , / . sensitivity, - / = volume, F5 save, F9 load.
fn settings_input(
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
fn apply_settings(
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

/// Death recovery: once the player entity is dead, reload the latest
/// checkpoint (Continue target) or restart the scene when none exists.
/// Runs once per death (`DeathHandled` resets on respawn).
#[derive(Resource, Default)]
struct DeathHandled(bool);

#[allow(clippy::too_many_arguments)]
fn handle_player_death(
    started: Res<Started>,
    player_id: Option<Res<PlayerId>>,
    mut sim: ResMut<SimWorld>,
    scene: Res<CurrentScene>,
    mut scene_request: ResMut<SceneTransitionRequest>,
    mut restart: ResMut<SceneRestartRequest>,
    mut pending: ResMut<PendingSlotLoad>,
    mut notice: ResMut<MenuNotice>,
    mut handled: ResMut<DeathHandled>,
) {
    let Some(pid) = player_id else { return };
    let dead = sim.0.entity(pid.0).map(|e| !e.alive).unwrap_or(false);
    if !started.0 || !dead {
        if !dead {
            handled.0 = false;
        }
        return;
    }
    if handled.0 {
        return;
    }
    handled.0 = true;
    let slots = list_slots(&slot_dir());
    match latest_populated_slot(&slots) {
        Some(slot) => {
            match request_slot_load(slot, &mut sim.0, scene.0, &mut scene_request, &mut pending) {
                Ok(msg) => {
                    eprintln!("cryoxide: player died - {msg}");
                    notice.0 = format!("YOU DIED - {msg}");
                }
                Err(e) => {
                    eprintln!("cryoxide: player died - {e}");
                    notice.0 = format!("YOU DIED - {e}");
                }
            }
        }
        None => {
            eprintln!("cryoxide: player died - no checkpoint, restarting the scene");
            notice.0 = "YOU DIED - restarting".to_string();
            restart.0 = true;
            scene_request.0 = Some(scene.0);
        }
    }
}

/// Show the crosshair only while playing (not in menus or while loading).
fn update_crosshair(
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

/// Debug damage injection through the sanctioned InputFrame path
/// (`CRYOXIDE_DEBUG_DAMAGE=<amount>`, applied once after loading):
/// lets the death/respawn path be exercised at runtime.
fn debug_damage(
    load: Res<LoadState>,
    mut queue: ResMut<InputQueue>,
    mut applied: Local<bool>,
) {
    if *applied || !load.done {
        return;
    }
    if let Some(amount) = std::env::var("CRYOXIDE_DEBUG_DAMAGE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| *v > 0.0 && v.is_finite())
    {
        eprintln!("cryoxide: injecting {amount} debug damage through InputFrame");
        queue.0.push_back(cryoxide_core::sim::InputFrame { damage: amount, ..Default::default() });
    }
    *applied = true;
}

/// Hold the simulation paused while the start menu is up (the pause
/// menu takes over once started).
fn frontend_gate(started: Res<Started>, mut paused: ResMut<SimPaused>) {
    if !started.0 {
        paused.0 = true;
    }
}

/// Step the triggered mission graph once per Update tick.
fn step_mission_flow(
    mut flow: Option<ResMut<MissionFlow>>,
    player_id: Option<Res<PlayerId>>,
    sim: Res<SimWorld>,
    shift: Res<TerrainShift>,
    scene: Res<CurrentScene>,
) {
    // Mission graphs are island-scoped; the demo scene has none.
    if scene.0 != SceneKind::Island {
        return;
    }
    let Some(f) = flow.as_deref_mut() else { return };
    if let Some(graph) = f.graph.clone() {
        // Spatial AreaTriggers: player sim pos (Bevy Y-up, shifted) back
        // to CE space (x, -z, y+shift) for containment tests.
        if let Some(pid) = player_id.as_ref() {
            if let Some(e) = sim.0.entity(pid.0) {
                let ce = CoreVec3::new(e.position.x, -e.position.z, e.position.y + shift.0);
                f.runtime.update_spatial_areas(&graph, ce);
            }
        }
        f.runtime.step(&graph);
    }
}

/// Max mission props spawned (debug-build budget; the mission has
/// 1,561 archetype entities). Documented bound, not a correctness claim.
const MAX_MISSION_PROPS: usize = 400;


/// Register authoritative brush colliders (ash presents the meshes).
/// Returns (colliders_added, guid_matched).
fn load_brush_colliders(sim: &mut SimWorld, game_dir: &std::path::Path, terrain_shift: f32) -> (usize, usize) {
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

/// Staged startup: heavy asset loading runs one stage per frame while a
/// loading overlay is shown; the start menu is gated until done.
#[derive(Resource, Default, Debug, PartialEq)]
struct LoadState {
    stage: usize,
    total: usize,
    done: bool,
}

impl LoadState {
    const STAGES: usize = 4;

    fn new() -> Self {
        Self { stage: 0, total: Self::STAGES, done: false }
    }

    fn advance(&mut self) {
        self.stage += 1;
        if self.stage >= self.total {
            self.done = true;
        }
    }

    /// Overlay text (empty once loaded).
    fn text(&self) -> String {
        if self.done {
            String::new()
        } else {
            format!("LOADING world... ({}/{})", self.stage.min(self.total), self.total)
        }
    }
}

/// First existing game asset directory, if any.
fn find_game_dir() -> Option<&'static std::path::Path> {
    ["../extracted/game/Game", "extracted/game/Game"]
        .into_iter()
        .map(std::path::Path::new)
        .find(|p| p.exists())
}

/// Execute ONE load stage per Update so the loading overlay renders
/// between stages. Stages: brushes -> mission props/flow -> Harry ->
/// chicken. Missing assets just skip the stage's work.
fn run_load_stage(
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
fn spawn_mission_props_geometry(game_dir: &std::path::Path) -> (usize, usize) {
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

/// Upload an RGBA8 texture with a synthesised mip chain and a
/// REPEAT sampler. Bevy's default sampler clamps to edge, which
/// (with world-scale terrain UVs in the thousands) sampled only
/// border texels and flattened the terrain to one colour in
/// screenshots; the loader decodes level 0 only, so mips are
/// box-generated here. `Image::new` validates level-0 size against
/// the buffer, so construct with level 0 then swap in the full
/// chain (the same post-hoc mutation Bevy's own DDS loader makes).
fn make_image(
    images: &mut Assets<Image>,
    tex: &(u32, u32, Vec<u8>),
    srgb: bool,
) -> Handle<Image> {
    let levels = world_mesh::mip_chain(&tex.2, tex.0, tex.1);
    let mip_count = levels.len() as u32;
    let mut data = Vec::with_capacity(levels.iter().map(|l| l.len()).sum());
    for level in &levels {
        data.extend_from_slice(level);
    }
    let mut image = Image::new(
        bevy::render::render_resource::Extent3d {
            width: tex.0,
            height: tex.1,
            depth_or_array_layers: 1,
        },
        bevy::render::render_resource::TextureDimension::D2,
        levels[0].clone(),
        if srgb {
            bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb
        } else {
            bevy::render::render_resource::TextureFormat::Rgba8Unorm
        },
        bevy_asset::RenderAssetUsages::RENDER_WORLD | bevy_asset::RenderAssetUsages::MAIN_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mip_count;
    image.sampler = bevy::image::ImageSampler::Descriptor(bevy::image::ImageSamplerDescriptor {
        address_mode_u: bevy::image::ImageAddressMode::Repeat,
        address_mode_v: bevy::image::ImageAddressMode::Repeat,
        address_mode_w: bevy::image::ImageAddressMode::Repeat,
        mag_filter: bevy::image::ImageFilterMode::Linear,
        min_filter: bevy::image::ImageFilterMode::Linear,
        mipmap_filter: bevy::image::ImageFilterMode::Linear,
        anisotropy_clamp: 8,
        ..Default::default()
    });
    images.add(image)
}

/// Retail-menu backdrop field (512x288 RGBA): dark CryNet green
/// gradient with a soft centre glow, horizontal scanlines, faint
/// vertical grid lines, one horizontal rule, and a soft island
/// landmass silhouette at centre (sum of fixed gaussians — the
/// retail movie draws the same mass as vector shapes).
fn menu_background_texture() -> (u32, u32, Vec<u8>) {
    let (w, h) = (512u32, 288u32);
    // (cx, cy, rx, ry, weight) island lobes, in UV space.
    const LOBES: [(f32, f32, f32, f32, f32); 7] = [
        (0.46, 0.47, 0.10, 0.10, 1.0),
        (0.53, 0.44, 0.09, 0.08, 0.9),
        (0.50, 0.54, 0.11, 0.09, 0.95),
        (0.55, 0.52, 0.07, 0.07, 0.8),
        (0.47, 0.58, 0.08, 0.06, 0.7),
        (0.58, 0.57, 0.06, 0.06, 0.65),
        (0.42, 0.52, 0.06, 0.07, 0.7),
    ];
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let v = y as f32 / h as f32;
        for x in 0..w {
            let u = x as f32 / w as f32;
            // Vertical gradient: slightly lighter upper-middle.
            let t = (v - 0.15).clamp(0.0, 1.0);
            let mut r = 7.0 - 3.0 * t;
            let mut g = 13.0 - 5.0 * t;
            let mut b = 8.0 - 3.0 * t;
            // Centre glow.
            let glow = (-(((u - 0.52) * 1.6).powi(2) + ((v - 0.48) * 1.9).powi(2))).exp();
            r += 7.0 * glow;
            g += 11.0 * glow;
            b += 7.0 * glow;
            // Island silhouette.
            let mut blob = 0.0f32;
            for &(cx, cy, rx, ry, wt) in &LOBES {
                let d2 = ((u - cx) / rx).powi(2) + ((v - cy) / ry).powi(2);
                blob += wt * (-d2 * 1.6).exp();
            }
            let blob = blob.clamp(0.0, 1.4);
            r += 16.0 * blob;
            g += 26.0 * blob;
            b += 16.0 * blob;
            // Faint vertical grid lines.
            for gx in [0.09f32, 0.285, 0.52, 0.73] {
                if (u - gx).abs() < 0.0015 {
                    r += 12.0;
                    g += 20.0;
                    b += 12.0;
                }
            }
            // Horizontal rule at 71%.
            if (v - 0.71).abs() < 0.002 {
                r += 10.0;
                g += 16.0;
                b += 10.0;
            }
            // Scanlines: every third row darker.
            let scan = if y % 3 == 2 { 0.78 } else { 1.0 };
            let i = ((y * w + x) * 4) as usize;
            rgba[i] = (r * scan).clamp(0.0, 255.0) as u8;
            rgba[i + 1] = (g * scan).clamp(0.0, 255.0) as u8;
            rgba[i + 2] = (b * scan).clamp(0.0, 255.0) as u8;
            rgba[i + 3] = 255;
        }
    }
    (w, h, rgba)
}

/// Even-odd point-in-polygon over one closed path (stage px).
fn point_in_path(path: &[(f32, f32)], x: f32, y: f32) -> bool {
    let mut inside = false;
    for i in 0..path.len() {
        let (x1, y1) = path[i];
        let (x2, y2) = path[(i + 1) % path.len()];
        if (y1 > y) != (y2 > y) && x < (x2 - x1) * (y - y1) / (y2 - y1) + x1 {
            inside = !inside;
        }
    }
    inside
}

/// Rasterize a frame polygon (`outer` minus `inner`, both authored
/// in a `sw`x`sh` stage box) into a `w`x`h` RGBA texture with 2x2
/// supersampling: ring pixels use `frame`, hole pixels use `fill`.
/// Geometry is copied verbatim from the retail SWF shapes (see
/// docs/retail_menu.md).
fn rasterize_frame(
    outer: &[(f32, f32)],
    inner: &[(f32, f32)],
    sw: f32,
    sh: f32,
    w: u32,
    h: u32,
    frame: [u8; 4],
    fill: [u8; 4],
) -> (u32, u32, Vec<u8>) {
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut ring_hits = 0u32;
            let mut fill_hits = 0u32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let px = (x as f32 + 0.25 + 0.5 * sx as f32) * sw / w as f32;
                    let py = (y as f32 + 0.25 + 0.5 * sy as f32) * sh / h as f32;
                    if point_in_path(inner, px, py) {
                        fill_hits += 1;
                    } else if point_in_path(outer, px, py) {
                        ring_hits += 1;
                    }
                }
            }
            if ring_hits + fill_hits == 0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            let (c, hits) = if fill_hits >= 2 {
                (fill, fill_hits)
            } else if ring_hits > 0 {
                (frame, ring_hits)
            } else {
                (fill, fill_hits)
            };
            rgba[i] = c[0];
            rgba[i + 1] = c[1];
            rgba[i + 2] = c[2];
            rgba[i + 3] = (c[3] as u32 * hits / 4) as u8;
        }
    }
    (w, h, rgba)
}

/// Retail menu-button face (256x64 RGBA), rasterized from
/// Menus_StartMenu.swf shape 209 (201x57, fill #557238): outer
/// polygon with the bottom-left chamfer (legs 20.3px) and its
/// 1px-inset inner polygon. Drawn white/grey so the per-state
/// tint in `update_frontend_ui` recolours it: normal tint
/// (0.33, 0.45, 0.22) reproduces #557238 exactly.
fn menu_button_texture() -> (u32, u32, Vec<u8>) {
    let outer: [(f32, f32); 5] = [
        (201.0, 57.0),
        (20.3, 57.0),
        (0.0, 36.7),
        (0.0, 0.0),
        (201.0, 0.0),
    ];
    let inner: [(f32, f32); 5] = [
        (200.0, 56.0),
        (200.0, 1.0),
        (1.0, 1.0),
        (1.0, 36.3),
        (20.7, 56.0),
    ];
    rasterize_frame(
        &outer,
        &inner,
        201.0,
        57.0,
        256,
        64,
        [255, 255, 255, 235],
        [70, 95, 70, 205],
    )
}

/// Retail menu-panel outline (256x640 RGBA), rasterized from
/// Menus_StartMenu.swf shape 203 (209x609, fill #557238): a 1px
/// frame whose top-right corner is chamfered at 45 degrees (legs
/// 48.3px), with a faint dark interior fill.
fn menu_panel_texture() -> (u32, u32, Vec<u8>) {
    let outer: [(f32, f32); 5] = [
        (0.0, 0.0),
        (160.7, 0.0),
        (209.0, 48.3),
        (209.0, 609.0),
        (0.0, 609.0),
    ];
    let inner: [(f32, f32); 5] = [
        (1.0, 1.0),
        (160.3, 1.0),
        (208.0, 48.7),
        (208.0, 609.0),
        (1.0, 609.0),
    ];
    rasterize_frame(
        &outer,
        &inner,
        209.0,
        609.0,
        256,
        640,
        [255, 255, 255, 220],
        [16, 24, 18, 105],
    )
}

/// Rebuild an existing Image's mip chain from RGBA8 pixels
/// (mirrors `make_image`'s post-construction mutation).
fn fill_image_mips(image: &mut Image, width: u32, height: u32, rgba: &[u8]) {
    let levels = world_mesh::mip_chain(rgba, width, height);
    let mut data = Vec::with_capacity(levels.iter().map(|l| l.len()).sum());
    for level in &levels {
        data.extend_from_slice(level);
    }
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = levels.len() as u32;
    image.texture_descriptor.size = bevy::render::render_resource::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    };
}

/// One JPEG frame out of the CRMB container -> (w, h, RGBA8).
fn decode_menu_bg_frame(data: &[u8], off: u64, len: u32) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = data.get(off as usize..off as usize + len as usize)?;
    let sampler = bevy::image::ImageSampler::Descriptor(
        bevy::image::ImageSamplerDescriptor {
            mag_filter: bevy::image::ImageFilterMode::Linear,
            min_filter: bevy::image::ImageFilterMode::Linear,
            ..Default::default()
        },
    );
    let img = Image::from_buffer(
        bytes,
        bevy::image::ImageType::Format(bevy::image::ImageFormat::Jpeg),
        bevy::image::CompressedImageFormats::default(),
        true,
        sampler,
        bevy_asset::RenderAssetUsages::RENDER_WORLD
            | bevy_asset::RenderAssetUsages::MAIN_WORLD,
    )
    .ok()?;
    let size = img.texture_descriptor.size;
    let rgba = img.data?;
    Some((size.width, size.height, rgba))
}

/// Locate assets/menu_bg.crmb (dev tree, exe-dir install, or cwd).
fn menu_bg_video_path() -> Option<std::path::PathBuf> {
    let rel = std::path::Path::new("menu_bg.crmb");
    let mut candidates = vec![
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets").join(rel),
        std::path::PathBuf::from("assets/menu_bg.crmb"),
    ];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets/menu_bg.crmb"));
        }
    }
    candidates.into_iter().find(|p| p.exists())
}

/// Parse the CRMB container (see tools/extract_menu_bg.py) and
/// create the video image from frame 0. `None` when the asset is
/// absent/corrupt (caller falls back to the generated backdrop).
fn load_menu_bg_video(images: &mut Assets<Image>) -> Option<MenuBgVideo> {
    let path = menu_bg_video_path()?;
    let data = std::fs::read(&path).ok()?;
    if data.len() < 32 || &data[0..4] != b"CRMB" {
        return None;
    }
    let rd = |at: usize| -> Option<u32> {
        Some(u32::from_le_bytes(data[at..at + 4].try_into().ok()?))
    };
    if rd(4)? != 1 {
        return None;
    }
    let (fps_num, fps_den, count) = (rd(8)?, rd(12)?, rd(24)?);
    if fps_num == 0 || fps_den == 0 || count == 0 || 32 + 12 * count as usize > data.len() {
        return None;
    }
    let mut frames = Vec::with_capacity(count as usize);
    for i in 0..count as usize {
        let at = 32 + 12 * i;
        let off = u64::from_le_bytes(data[at..at + 8].try_into().ok()?);
        let len = u32::from_le_bytes(data[at + 8..at + 12].try_into().ok()?);
        if off as usize + len as usize > data.len() || len == 0 {
            return None;
        }
        frames.push((off, len));
    }
    let (w, h, rgba) = decode_menu_bg_frame(&data, frames[0].0, frames[0].1)?;
    let handle = make_image(images, &(w, h, rgba), true);
    eprintln!(
        "cryoxide: menu background video {}x{} {} frames @ {}/{} fps",
        w,
        h,
        frames.len(),
        fps_num,
        fps_den
    );
    Some(MenuBgVideo {
        data,
        frames,
        fps: fps_num as f32 / fps_den as f32,
        handle,
        current: 0,
        acc: 0.0,
    })
}

/// Advance the menu background video (looping) while the frontend
/// is visible; decode cost is one small JPEG per displayed frame.
fn update_menu_bg_video(
    time: Res<Time>,
    started: Res<Started>,
    menu: Res<MenuOpen>,
    mut video: Option<ResMut<MenuBgVideo>>,
    mut images: ResMut<Assets<Image>>,
) {
    let Some(v) = video.as_mut() else { return };
    if started.0 && !menu.0 {
        return;
    }
    let step = 1.0 / v.fps.max(1.0);
    v.acc += time.delta_secs();
    if v.acc < step {
        return;
    }
    v.acc %= step;
    let next = (v.current + 1) % v.frames.len();
    let (off, len) = v.frames[next];
    if let Some((w, h, rgba)) = decode_menu_bg_frame(&v.data, off, len) {
        if let Some(img) = images.get_mut(&v.handle) {
            fill_image_mips(img, w, h, &rgba);
        }
        v.current = next;
    }
}

/// Retail CRYSIS logo: decoded at runtime from the authorized
/// `Menus_StartMenu_Texture2.dds` inside GameData.pak through the
/// core pak/DDS decoders (no shipped retail bytes). `None` when
/// the game data is absent (caller falls back to text).
fn load_menu_logo(
    game_dir: &std::path::Path,
    images: &mut Assets<Image>,
) -> Option<Handle<Image>> {
    let pak = cryoxide_core::pak::PakArchive::open_file(game_dir.join("GameData.pak")).ok()?;
    let dds = pak.extract("Libs/UI/Menus_StartMenu_Texture2.dds").ok()?;
    let mut tex = cryoxide_core::dds::decode_level(&dds, 0).ok()?;
    // Retail renders the logo as a flat uniform green silhouette
    // (the SWF colour-transforms the texture to one green); keep
    // only its alpha mask and paint one green (node tint white).
    for px in tex.rgba.chunks_exact_mut(4) {
        px[0] = 145;
        px[1] = 242;
        px[2] = 158;
    }
    Some(make_image(images, &(tex.width, tex.height, tex.rgba), true))
}

/// Genuine Mods-menu backing: count mod folders under
/// `<game>/Mods` (the retail engine loads from the same place).
fn count_mods(game_dir: &std::path::Path) -> usize {
    std::fs::read_dir(game_dir.join("Mods"))
        .map(|rd| rd.filter(|e| e.as_ref().is_ok_and(|e| e.path().is_dir())).count())
        .unwrap_or(0)
}

/// Panel heading per screen (retail chrome wording).
fn menu_header_text(screen: FrontendScreen) -> &'static str {
    match screen {
        FrontendScreen::Loading => "LOADING",
        FrontendScreen::Main | FrontendScreen::Pause => "MENU",
        FrontendScreen::SinglePlayer => "SINGLE PLAYER",
        FrontendScreen::Profile => "PROFILE",
        FrontendScreen::Load => "LOAD GAME",
        FrontendScreen::Settings => "OPTIONS",
        FrontendScreen::Credits => "CREDITS",
        FrontendScreen::Shutdown => "CRYNET SYSTEMS",
    }
}

/// Island player spawn: at the first real Solid placement snapped
/// to the terrain surface, else the level file's spawn point.
fn island_spawn_point(terrain: &Heightfield, game_dir: &std::path::Path, fallback: CoreVec3) -> CoreVec3 {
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
fn register_level_boxes(sim: &mut cryoxide_core::sim::Simulation, level: &LevelData) {
    for (bi, b) in level.boxes.iter().enumerate() {
        let collider_idx = sim.add_collider(b.aabb).expect("level box collider");
        if bi >= 2 {
            sim.set_collider_health(collider_idx, 30.0).expect("set destructible health");
        }
    }
}

/// Nav grid from the registered colliders (authoritative AI input).
fn build_nav_grid(sim: &mut cryoxide_core::sim::Simulation) {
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
fn spawn_enemies_for(sim: &mut cryoxide_core::sim::Simulation, spawn: CoreVec3, terrain: &Heightfield) {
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
fn spawn_demo_vehicle_for(sim: &mut cryoxide_core::sim::Simulation, terrain: &Heightfield, spawn: CoreVec3) {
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

/// Build the terrain + brush StandardMaterials from resolved
/// world materials (textures + mapped .mtl parameters). Shared by
/// startup and scene transitions.
fn make_scene_materials(
    world_materials: &WorldMaterials,
    images: &mut Assets<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> (Handle<StandardMaterial>, Handle<StandardMaterial>) {
    let terrain_tex = world_materials
        .textures
        .get(world_materials.terrain)
        .map(|t| make_image(images, t, true));
    let brush_tex = world_materials
        .textures
        .get(world_materials.brush)
        .map(|t| make_image(images, t, true));
    let tp = &world_materials.terrain_params;
    let terrain_mat = materials.add(StandardMaterial {
        base_color: tp.base_color(),
        base_color_texture: terrain_tex,
        emissive: tp.emissive_color(),
        perceptual_roughness: tp.roughness(),
        metallic: tp.metallic(),
        alpha_mode: tp.alpha_mode(),
        ..Default::default()
    });
    let bp = &world_materials.brush_params;
    // Normal maps are linear data (not sRGB).
    let brush_normal = world_materials
        .normal_texture
        .as_ref()
        .map(|t| make_image(images, t, false));
    let brush_mat = materials.add(StandardMaterial {
        base_color: bp.base_color(),
        base_color_texture: brush_tex,
        normal_map_texture: brush_normal,
        emissive: bp.emissive_color(),
        perceptual_roughness: bp.roughness(),
        metallic: bp.metallic(),
        alpha_mode: bp.alpha_mode(),
        ..Default::default()
    });
    (terrain_mat, brush_mat)
}

/// Spawn one scene's static presentation entities (terrain,
/// brushes, merged + bucketed props, LOD props, ocean), all
/// tagged `SceneMesh` for transition despawn. Shared by startup
/// and scene transitions.
#[allow(clippy::too_many_arguments)]
fn spawn_static_scene(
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

/// Apply a requested scene transition (`scene island|demo`):
/// capture player carry state, build a fresh sim for the target
/// scene, despawn the old scene's presentation entities, spawn
/// the new scene's, and swap sim/player id. Big hitch expected
/// (island world rebuild); logged with elapsed time.
/// A fully-built target scene ready to swap in (phase 1 output).
struct PreparedScene {
    target: SceneKind,
    sim: SimWorld,
    world: StaticWorld,
    veg_specs: Vec<VegSpec>,
    carry: CarryState,
    new_player: EntityId,
    spawn: [f32; 2],
}

#[derive(Resource, Default)]
struct PreparedTransition(Option<PreparedScene>);

/// Phase 1 of a scene transition: build the target scene's sim +
/// static world into `PreparedTransition` (heavy work, no ECS
/// changes yet). Split from `apply_scene_transition` because the
/// combined system exceeded Bevy's per-system parameter limit.
#[allow(clippy::too_many_arguments)]
fn prepare_scene_transition(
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
        &mut fresh, target, &level, &terrain, spawn, shift_v, &game_dir, water_y, &carry,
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
fn apply_scene_transition(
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

fn setup(
    mut commands: Commands,
    level: Res<LevelData>,
    terrain: Res<TerrainRes>,
    shift: Res<TerrainShift>,
    water_level: Res<WaterLevel>,
    mut sim: ResMut<SimWorld>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
    mut view: ResMut<PlayerView>,
) {
    // Authoritative terrain surface.
    sim.0.set_terrain(terrain.0.clone());

    // Player spawn up front: the terrain patch is centred on it.
    let early_game_dir = find_game_dir().unwrap_or_else(|| std::path::Path::new("../extracted/game/Game"));
    let solid_spawn = island_spawn_point(&terrain.0, early_game_dir, level.spawn);
    // CRYOXIDE_SPAWN_LEVEL=1 evaluates the level's own declared spawn
    // point instead of the first Solid placement (the Solid spawn sits
    // inside a type-1 static rock).
    let mut spawn = if std::env::var_os("CRYOXIDE_SPAWN_LEVEL").is_some() {
        level.spawn
    } else {
        solid_spawn
    };
    eprintln!(
        "cryoxide: spawn candidates: solid=({:.1},{:.1},{:.1}) level=({:.1},{:.1},{:.1}) -> using ({:.1},{:.1},{:.1})",
        solid_spawn.x, solid_spawn.y, solid_spawn.z,
        level.spawn.x, level.spawn.y, level.spawn.z,
        spawn.x, spawn.y, spawn.z
    );

    // Face downhill from spawn (toward the water/vista side):
    // the authored spawn previously faced the rising slope
    // head-on, clipping the camera into the hillside (every
    // spawn screenshot). Gradient from the heightfield in the
    // Bevy XZ plane; yaw convention forward=(sin,0,-cos).
    face_downhill(&mut view, &terrain.0, spawn);

    // Sky clear color (screenshot showed a black void without it).
    commands.insert_resource(ClearColor(Color::srgb(0.45, 0.65, 0.9)));

    // Sun + ambient for the Bevy (wgpu/Vulkan) renderer.
    commands.insert_resource(AmbientLight {
        // Physical units: Bevy's default is 80 cd/m2 against a
        // ~4000 lux directional. Our earlier 0.35/0.7 was ~100x too
        // dim — every unlit face (viewmodel sides, shadowed slopes)
        // rendered pure black (2,2,2). 350 gives a readable tropical
        // shade fill at ~9% of sun intensity.
        color: Color::WHITE,
        brightness: 350.0,
        affects_lightmapped_meshes: false,
    });
    commands.spawn((
        DirectionalLight {
            illuminance: 4000.0,
            // CRYOXIDE_SHADOWS=0 disables the shadow pass (the
            // merged static meshes re-render into the shadow map
            // every frame; measurable FPS cost on huge scenes).
            shadows_enabled: std::env::var_os("CRYOXIDE_SHADOWS").is_none_or(|v| v != "0"),
            ..Default::default()
        },
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ, -0.9, -0.5, 0.0)),
    ));

    // Static world as Bevy meshes (terrain+boxes, brushes, props) with
    // decoded DDS diffuse textures resolved through the legacy .mtl.
    let game_dir = find_game_dir().unwrap_or(std::path::Path::new("../extracted/game/Game"));
    let world_materials = load_world_materials(game_dir);
    let (terrain_mat, brush_mat) =
        make_scene_materials(&world_materials, &mut images, &mut materials);
    let mut world = build_world_meshes(&terrain.0, &level, game_dir, shift.0, &world_materials, [spawn.x, spawn.z], water_level.0);
    // Spawn clearance: the first-Solid spawn sits inside a type-1
    // static rock (measured: a model-27 static 2.8 m away at 3.5 m
    // above the eye). Choose the nearest offset with 3D clearance
    // from every decoded static placement instead of a rendering
    // workaround; the terrain patch is far larger than the offset.
    if let Some(p) = suggest_clear_spawn(
        &world.static_records,
        &world.veg_typed_instances,
        &world.veg_cover_instances,
        &terrain.0,
        shift.0,
        water_level.0,
        [spawn.x, spawn.z],
    ) {
        if (p[0] - spawn.x).abs() > 0.5 || (p[2] - spawn.z).abs() > 0.5 {
            eprintln!(
                "cryoxide: spawn clearance: ({:.1},{:.1},{:.1}) -> ({:.1},{:.1},{:.1})",
                spawn.x, spawn.y, spawn.z, p[0], p[1], p[2]
            );
            spawn = CoreVec3::new(p[0], p[1], p[2]);
            // The initial facing was computed for the old spawn;
            // re-aim downhill from the cleared position.
            face_downhill(&mut view, &terrain.0, spawn);
            // Rebuild the patch around the final spawn so the streamed
            // world (and its centre) matches where the player stands.
            drop(world);
            world = build_world_meshes(
                &terrain.0, &level, game_dir, shift.0, &world_materials,
                [spawn.x, spawn.z], water_level.0,
            );
        }
    }
    eprintln!(
        "cryoxide: world meshes: terrain {} verts, brushes {} verts, props {} verts ({} ranges)",
        world.terrain.vertex_count(),
        world.brushes.vertex_count(),
        world.props.vertex_count(),
        world.ranges.len()
    );
    // Props: material-resolved buckets get real StandardMaterials
    // from their .mtl (diffuse texture + mapped parameters);
    // unresolved props keep the flat vertex-color material (they
    // were previously drawn with the terrain grass texture —
    // grass-textured crates — which read far worse).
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
        &mut commands,
        &mut meshes,
        &mut materials,
        &mut images,
        &world,
        terrain_mat,
        brush_mat,
        prop_mat.clone(),
        water_mat.clone(),
    );
    eprintln!("cryoxide: world lod props: {} entities", world.lod_props.len());
    if water_level.0.is_finite() && !world.ocean.is_empty() {
        eprintln!("cryoxide: ocean plane at y={:.1}", water_level.0);
    }
    commands.insert_resource(WorldMatsRes(world_materials));
    commands.insert_resource(TerrainPatchCentre([spawn.x, spawn.z]));
    commands.insert_resource(take_veg_stream_data(&mut world));

    // Per-frame dynamic + water meshes (contents refreshed in Update).
    let dyn_mat = materials.add(StandardMaterial {
        perceptual_roughness: 0.7,
        metallic: 0.0,
        ..Default::default()
    });
    if !hidden_world_category("dynamic") {
    commands.spawn((
        DynamicMesh,
        Mesh3d(meshes.add(world_mesh::MeshData::default().to_mesh())),
        MeshMaterial3d(dyn_mat),
        Transform::IDENTITY,
    ));
    }
    commands.spawn((
        WaterMesh,
        Mesh3d(meshes.add(world_mesh::MeshData::default().to_mesh())),
        MeshMaterial3d(water_mat),
        Transform::IDENTITY,
    ));
    // (Ocean surface entity spawns inside spawn_static_scene.)

    // Automation affordance (mirrors CRYOXIDE_AUDIO_DEBUG): request
    // an initial scene transition for headless/screenshot runs
    // without synthetic keyboard input.
    if let Some(v) = std::env::var_os("CRYOXIDE_AUTO_SCENE") {
        let kind = match v.to_str().map(str::to_ascii_lowercase).as_deref() {
            Some("demo") => Some(SceneKind::Demo),
            Some("island") => Some(SceneKind::Island),
            _ => None,
        };
        if let Some(kind) = kind {
            commands.insert_resource(SceneTransitionRequest(Some(kind)));
        }
    }

    // Staged startup state (heavy loading runs in Update stages).
    commands.insert_resource(LoadState::new());

    // Level boxes: visual is part of the terrain mesh above; Bevy/sim
    // only keeps the authoritative collider.
    register_level_boxes(&mut sim.0, &level);
    build_nav_grid(&mut sim.0);

    // Player in the authoritative simulation (feet position; spawn was
    // computed above so the terrain patch could centre on it).
    let player_id = sim.0.spawn(spawn, 100.0).expect("spawn player");
    // Starting equipment (authoritative state, snapshot-recorded).
    sim.0.give_item(player_id, ItemKind::Medkit, 2).expect("give medkits");
    sim.0.give_item(player_id, ItemKind::Grenade, 2).expect("give grenades");
    commands.insert_resource(PlayerId(player_id));

    // AI enemies: authoritative entities + agents, follower meshes.
    spawn_enemies_for(&mut sim.0, spawn, &terrain.0);
    commands.spawn((
        SimEntity(player_id),
        Transform::from_xyz(spawn.x, spawn.y, spawn.z),
    ));

    // Demo vehicle (authoritative driving in core; E to enter/exit).
    spawn_demo_vehicle_for(&mut sim.0, &terrain.0, spawn);

    // Swim pool water volume + translucent visual (surface y=1.2).
    let pool = cryoxide_core::math::Aabb::new(
        CoreVec3::new(3.0, 0.0, 6.0),
        CoreVec3::new(7.0, 1.2, 10.0),
    );
    if let Err(e) = sim.0.add_water_region(pool) {
        eprintln!("cryoxide: water region failed ({e})");
    }
    // Island ocean volume: everything below the water level over
    // the full terrain extent swims (buoyancy/swim-up in core).
    if water_level.0.is_finite() {
        let t = &terrain.0;
        let ocean_region = cryoxide_core::math::Aabb::new(
            CoreVec3::new(t.origin_x, -50.0, t.origin_z),
            CoreVec3::new(
                t.origin_x + (t.width as f32 - 1.0) * t.cell_size,
                water_level.0,
                t.origin_z + (t.depth as f32 - 1.0) * t.cell_size,
            ),
        );
        if let Err(e) = sim.0.add_water_region(ocean_region) {
            eprintln!("cryoxide: ocean water region failed ({e})");
        }
    }
    // Water is drawn by the translucent Bevy water mesh.

    // Vegetation: two bushes + one banana tree near spawn
    // (trampleable; real CGF models, health-scaled). Offsets are
    // spawn-relative — the previous absolute specs sat near the
    // world origin, ~2 km from the player. Full island vegetation
    // layers await heightmap instance decoding (documented gap).
    let bush_specs = [
        (cryoxide_core::sim::VegetationKind::Bush, 1.8_f32, -7.5_f32, 0.8_f32, 10.0_f32, 0.7_f32),
        (cryoxide_core::sim::VegetationKind::Bush, -6.5, -4.0, 0.8, 10.0, 2.4),
        (cryoxide_core::sim::VegetationKind::Tree, -4.5, -8.5, 1.0, 30.0, 1.3),
    ];
    let mut veg_yaws: Vec<f32> = Vec::new();
    for (kind, dx, dz, radius, health, yaw) in bush_specs {
        let x = spawn.x + dx;
        let z = spawn.z + dz;
        let pos = CoreVec3::new(x, surface_y(&terrain.0, x, z), z);
        match sim.0.spawn_vegetation(kind, pos, radius, health) {
            Ok(_) => veg_yaws.push(yaw),
            Err(e) => eprintln!("cryoxide: vegetation spawn failed ({e})"),
        }
    }
    {
        let mut resolver = prop_materials::PropMaterialResolver::new(game_dir);
        let objects = cryoxide_core::pak::PakArchive::open_file(&game_dir.join("Objects.pak"));
        let load_kind = |entry: &str,
                         resolver: &mut prop_materials::PropMaterialResolver|
         -> (Option<VegGeom>, Option<PropMaterialDef>) {
            match objects.as_ref() {
                Ok(pak) => load_vegetation_model(pak, resolver, entry)
                    .map(|(g, d)| (Some(g), d))
                    .unwrap_or((None, None)),
                Err(_) => (None, None),
            }
        };
        let bush_entry = "Objects/Natural/Plants/Round_Leaves_Plants/RL_bush_a.cgf";
        let tree_entry = "Objects/Natural/Trees/Banana_Tree/Bananatree_med_a.cgf";
        let (bush_geom, bush_def) = load_kind(bush_entry, &mut resolver);
        let (tree_geom, tree_def) = load_kind(tree_entry, &mut resolver);
        let mut veg_material = |def: &Option<PropMaterialDef>| -> Handle<StandardMaterial> {
            match def {
                Some(d) => {
                    let tex = d.texture.as_ref().map(|t| make_image(&mut images, t, true));
                    let p = &d.params;
                    materials.add(StandardMaterial {
                        base_color: p.base_color(),
                        base_color_texture: tex,
                        // Leaf cards need cutout, not blend.
                        alpha_mode: if d.texture.is_some() {
                            AlphaMode::Mask(0.5)
                        } else {
                            p.alpha_mode()
                        },
                        emissive: p.emissive_color(),
                        perceptual_roughness: p.roughness(),
                        metallic: p.metallic(),
                        ..Default::default()
                    })
                }
                None => prop_mat.clone(),
            }
        };
        let bush_mat = veg_material(&bush_def);
        let tree_mat = veg_material(&tree_def);
        if bush_geom.is_some() || tree_geom.is_some() {
            eprintln!(
                "cryoxide: vegetation models bush={} tree={}",
                bush_geom.is_some(),
                tree_geom.is_some()
            );
        }
        for (idx, (kind, _, _, _, _, _)) in bush_specs.iter().enumerate() {
            if idx >= veg_yaws.len() {
                break;
            }
            let mat = match kind {
                cryoxide_core::sim::VegetationKind::Tree => tree_mat.clone(),
                _ => bush_mat.clone(),
            };
            commands.spawn((
                VegetationMesh(idx),
                Mesh3d(meshes.add(world_mesh::MeshData::default().to_mesh())),
                MeshMaterial3d(mat),
                Transform::IDENTITY,
            ));
        }
        commands.insert_resource(VegetationModels {
            bush: bush_geom,
            tree: tree_geom,
            yaws: veg_yaws,
            bush_mat: Some(bush_mat.clone()),
            tree_mat: Some(tree_mat.clone()),
        });
    }

    // Dynamic rigid-body demo ball (authoritative physics in core; it is
    // presented by the dynamic Bevy mesh).
    sim
        .0
        .spawn_body(
            cryoxide_core::math::Vec3::new(2.5, 3.0, -1.0),
            cryoxide_core::math::Vec3::ZERO,
            0.4,
            1.0,
            0.6,
            0.9,
        )
        .expect("spawn demo rigid body");

    // Background music: decode a bounded Vorbis clip from Music.pak with the
    // verified core decoder and play it through the custom audio source.
    // Background music: decode the FULL track from Music.pak on a worker
    // thread with the verified core decoder; a system starts playback when
    // the PCM arrives (never blocks the frame loop).
    if let Some(game_dir) = find_game_dir() {
        if let Ok(pak) = cryoxide_core::pak::PakArchive::open_file(&game_dir.join("Music.pak")) {
            if let Ok(data) = pak.extract("Music/levels/rescue/rescue_boat_fast_2_start .ogg") {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || match cryoxide_core::ogg::decode_vorbis_pcm(&data) {
                    Ok(pcm) => {
                        let frames = pcm.samples.first().map(|c| c.len()).unwrap_or(0);
                        let mut interleaved = Vec::with_capacity(frames * pcm.channels);
                        for i in 0..frames {
                            for ch in 0..pcm.channels {
                                interleaved.push(pcm.samples[ch][i]);
                            }
                        }
                        eprintln!(
                            "cryoxide: Vorbis full-track decode ready: {frames} frames, {} ch @ {} Hz",
                            pcm.channels, pcm.sample_rate
                        );
                        let _ = tx.send(VorbisPcmAudio {
                            samples: std::sync::Arc::new(interleaved),
                            channels: pcm.channels as u16,
                            sample_rate: pcm.sample_rate,
                        });
                    }
                    Err(e) => eprintln!("cryoxide: Vorbis full-track decode failed ({e:?})"),
                });
                commands.insert_resource(MusicDecode(std::sync::Mutex::new(Some(rx))));
            }
        }
    }

    // Audio cue samples + spatial listener on the camera.
    commands.insert_resource(AudioHandles {
        click: asset_server.load(cue_asset_path(cryoxide_core::audio::CueKind::Jump)),
        thud: asset_server.load(cue_asset_path(cryoxide_core::audio::CueKind::Thud)),
        explosion: asset_server.load(cue_asset_path(cryoxide_core::audio::CueKind::Explosion)),
        pickup: asset_server.load(cue_asset_path(cryoxide_core::audio::CueKind::Pickup)),
    });

    // First-person camera (Bevy wgpu/Vulkan is the primary renderer;
    // the archived ash backend is no longer on the runtime path).
    // CRYOXIDE_NO_FOG=1 / CRYOXIDE_NO_SKY=1 are presentation bisect
    // toggles (spawn-view diagnosis), not gameplay settings.
    let fog_off = std::env::var_os("CRYOXIDE_NO_FOG").is_some_and(|v| v == "1");
    let sky_off = std::env::var_os("CRYOXIDE_NO_SKY").is_some_and(|v| v == "1");
    let mut cam = commands.spawn((
        PlayerCamera,
        Camera3d::default(),
        // Realistic ear gap (default 4 m pans/distorts wildly).
        SpatialListener::new(0.2),
        Transform::from_xyz(spawn.x, spawn.y + 1.6, spawn.z),
    ));
    if !fog_off {
        cam.insert(bevy::pbr::DistanceFog {
            color: Color::srgb(0.72, 0.82, 0.92),
            falloff: bevy::pbr::FogFalloff::Exponential { density: 0.0006 },
            ..Default::default()
        });
    }

    // Gradient sky dome (unlit, unfogged; follows the camera in
    // update_player_camera). Replaces the flat clear color, which
    // gave a hard horizon edge in screenshots.
    if !sky_off {
        // Bake the dome gradient into a tiny texture: the unlit
        // StandardMaterial ignores the mesh's vertex colors (measured:
        // flat grey sky at (111,111,111)), so the same zenith/horizon
        // gradient is sampled from a 2x64 image through the dome's v
        // coordinate (v=0 top/zenith, v=1 horizon).
        let (zenith, horizon) = ([0.22f32, 0.46, 0.82], [0.72f32, 0.82, 0.92]);
        let sky_h = 64u32;
        let mut px = Vec::with_capacity((2 * sky_h * 4) as usize);
        for row in 0..sky_h {
            let v = row as f32 / (sky_h - 1) as f32;
            let t = (1.0 - v).powf(0.65);
            for _ in 0..2 {
                for k in 0..3 {
                    px.push(((horizon[k] + (zenith[k] - horizon[k]) * t) * 255.0).round() as u8);
                }
                px.push(255);
            }
        }
        let sky_tex = make_image(&mut images, &(2, sky_h, px), true);
        let sky_mat = materials.add(StandardMaterial {
            base_color: Color::WHITE,
            base_color_texture: Some(sky_tex),
            unlit: true,
            fog_enabled: false,
            cull_mode: None,
            ..Default::default()
        });
        commands.spawn((
            SkyDome,
            Mesh3d(meshes.add(world_mesh::sky_dome_mesh(9000.0).to_mesh())),
            MeshMaterial3d(sky_mat),
            bevy::light::NotShadowCaster,
            Transform::from_xyz(spawn.x, spawn.y + 1.6, spawn.z),
        ));
    }

    // First-person viewmodel (transform follows the rig in Update).
    let vm_mat = materials.add(StandardMaterial {
        // Low metallic: with no environment map, high metallic renders
        // near-black under lights only (screenshot showed a black wedge).
        base_color: Color::srgb(0.75, 0.75, 0.78),
        perceptual_roughness: 0.5,
        metallic: 0.1,
        ..Default::default()
    });
    if !hidden_world_category("viewmodel") {
    commands.spawn((
        ViewmodelMesh,
        Mesh3d(meshes.add(build_viewmodel_mesh().to_mesh())),
        MeshMaterial3d(vm_mat.clone()),
        Transform::IDENTITY,
    ));
    }
    // Impact decals (transparent scorch quads, refreshed per frame).
    let decal_mat = materials.add(StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Blend,
        perceptual_roughness: 1.0,
        metallic: 0.0,
        ..Default::default()
    });
    commands.spawn((
        DecalMesh,
        Mesh3d(meshes.add(world_mesh::MeshData::default().to_mesh())),
        MeshMaterial3d(decal_mat),
        Transform::IDENTITY,
    ));

    // Grip attachment pouch (visible while grenades are carried).
    let mut pouch = world_mesh::MeshData::default();
    pouch.push_box([0.0, 0.0, 0.0], [0.05, 0.07, 0.05], [0.35, 0.38, 0.22], 1.0);
    commands.spawn((
        AttachmentMesh,
        Mesh3d(meshes.add(pouch.to_mesh())),
        MeshMaterial3d(vm_mat),
        Transform::IDENTITY,
    ));

    // Frontend shell: a native reimplementation of the retail
    // CryNet start menu (Menus_StartMenu.swf at 1366x768, scaled
    // to the window): scanline backdrop, CRYSIS logo decoded from
    // the authorized pak, DODnetSYSTEMS chrome bar, USER PROFILE
    // readout, and the chamfered left panel with its button
    // column. Rows are spawned once for every MenuItem;
    // update_frontend toggles visibility, labels, and highlight
    // per screen. Hidden initially; update_frontend drives
    // Display.
    let menu_font: Handle<Font> = asset_server.load("fonts/NotoSans-CondensedBold.ttf");
    let menu_bg_tex = make_image(&mut images, &menu_background_texture(), true);
    // Retail background video when the extracted container is
    // present; the generated field above is the fallback.
    let menu_bg_video = load_menu_bg_video(&mut images);
    let menu_bg_handle = match &menu_bg_video {
        Some(v) => v.handle.clone(),
        None => menu_bg_tex.clone(),
    };
    if let Some(v) = menu_bg_video {
        commands.insert_resource(v);
    }
    let menu_btn_tex = make_image(&mut images, &menu_button_texture(), true);
    let menu_panel_tex = make_image(&mut images, &menu_panel_texture(), true);
    let menu_logo_tex = load_menu_logo(game_dir, &mut images);
    // Scaled chrome text helper data: (text, left%, top%,
    // base_size_at_720p, color).
    let chrome_texts: [(&str, f32, f32, f32, Color); 6] = [
        ("DODnetSYSTEMS", 17.9, 20.4, 21.0, Color::srgba(0.62, 0.95, 0.62, 1.0)),
        (">>", 30.4, 20.2, 20.0, Color::srgba(0.62, 0.95, 0.62, 1.0)),
        ("USER PROFILE", 48.1, 21.1, 14.0, Color::srgba(0.55, 0.85, 0.55, 0.9)),
        ("[", 56.0, 20.3, 22.0, Color::srgba(0.55, 0.85, 0.55, 0.9)),
        ("Default", 61.9, 21.0, 17.0, Color::srgba(0.62, 0.95, 0.62, 1.0)),
        ("]", 70.4, 20.3, 22.0, Color::srgba(0.55, 0.85, 0.55, 0.9)),
    ];
    commands
        .spawn((
            MenuRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                display: Display::None,
                ..Default::default()
            },
            BackgroundColor(Color::srgba(0.015, 0.04, 0.025, 0.85)),
        ))
        .with_children(|parent| {
            // Backdrop field (behind everything).
            parent.spawn((
                MenuBg,
                ImageNode::new(menu_bg_handle.clone()),
                Node {
                    position_type: PositionType::Absolute,
                    width: Val::Percent(100.0),
                    height: Val::Percent(100.0),
                    ..Default::default()
                },
            ));
            // CRYSIS logo (retail texture, CryNet-green tint);
            // text fallback when the game data is absent.
            if let Some(logo) = &menu_logo_tex {
                parent.spawn((
                    ImageNode {
                        image: logo.clone(),
                        color: Color::WHITE,
                        ..Default::default()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(14.2),
                        top: Val::Percent(4.6),
                        width: Val::Percent(28.5),
                        height: Val::Percent(13.5),
                        ..Default::default()
                    },
                ));
            } else {
                parent.spawn((
                    MenuScaledText(64.0),
                    Text::new("CRYSIS®"),
                    TextFont { font: menu_font.clone(), font_size: 64.0, ..Default::default() },
                    TextColor(Color::srgba(0.62, 0.98, 0.62, 1.0)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(14.2),
                        top: Val::Percent(6.0),
                        ..Default::default()
                    },
                ));
            }
            // Chrome bar: thick segment to the DODnetSYSTEMS label,
            // thin continuation to the right edge.
            parent.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(0.0),
                    top: Val::Percent(22.1),
                    width: Val::Percent(17.4),
                    height: Val::Percent(0.95),
                    ..Default::default()
                },
                BackgroundColor(Color::srgba(0.34, 0.6, 0.34, 0.95)),
            ));
            parent.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(17.4),
                    top: Val::Percent(22.5),
                    width: Val::Percent(82.6),
                    height: Val::Percent(0.4),
                    ..Default::default()
                },
                BackgroundColor(Color::srgba(0.22, 0.38, 0.22, 0.65)),
            ));
            for (text, left, top, size, color) in chrome_texts {
                parent.spawn((
                    MenuScaledText(size),
                    Text::new(text),
                    TextFont { font: menu_font.clone(), font_size: size, ..Default::default() },
                    TextColor(color),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(left),
                        top: Val::Percent(top),
                        ..Default::default()
                    },
                ));
            }
            // Left panel outline (chamfered top-right).
            parent.spawn((
                ImageNode {
                    image: menu_panel_tex.clone(),
                    // White frame tex * #557238 tint = retail fill.
                    color: Color::srgba(0.333, 0.447, 0.22, 0.95),
                    ..Default::default()
                },
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(13.5),
                    top: Val::Percent(24.8),
                    width: Val::Percent(15.4),
                    height: Val::Percent(75.2),
                    ..Default::default()
                },
            ));
            // Panel heading (per-screen text, set in update).
            parent.spawn((
                MenuPanelHeader,
                Text::new("MENU"),
                TextFont { font: menu_font.clone(), font_size: 19.0, ..Default::default() },
                TextColor(Color::srgba(0.62, 0.95, 0.62, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(14.3),
                    top: Val::Percent(26.1),
                    ..Default::default()
                },
            ));
            // Pause stats (visible on the Pause screen only).
            parent.spawn((
                PauseStatsText,
                MenuScaledText(13.0),
                Text::new(""),
                TextFont { font: menu_font.clone(), font_size: 13.0, ..Default::default() },
                TextColor(Color::srgba(0.72, 0.92, 0.72, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(14.3),
                    top: Val::Percent(29.8),
                    width: Val::Percent(14.2),
                    display: Display::None,
                    ..Default::default()
                },
            ));
            // Button column: one Button per MenuItem.
            parent.spawn(Node {
                position_type: PositionType::Absolute,
                // Stage-derived (1366x768): StartMenu sprite at
                // (185.6, 191.6), buttons at local (4, 60+60i)
                // sized 201x57 -> left 189.6/1366, top 251.6/768.
                left: Val::Percent(13.88),
                top: Val::Percent(32.76),
                width: Val::Percent(14.72),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(3.0),
                ..Default::default()
            }).with_children(|col| {
                for item in ALL_MENU_ITEMS {
                    col.spawn((
                        MenuButton(*item),
                        Button {},
                        ImageNode::new(menu_btn_tex.clone()),
                        Node {
                            width: Val::Percent(100.0),
                            height: Val::Px(47.0),
                            padding: UiRect { left: Val::Px(10.0), ..Default::default() },
                            align_items: AlignItems::Center,
                            justify_content: JustifyContent::FlexStart,
                            display: Display::None,
                            ..Default::default()
                        },
                        BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.0)),
                        Interaction::None,
                    ))
                    .with_child((
                        MenuButtonText(*item),
                        Text::new(""),
                        TextFont { font: menu_font.clone(), font_size: 20.0, ..Default::default() },
                        TextColor(Color::WHITE),
                    ));
                }
            });
            // Credits block (Credits screen only).
            parent.spawn((
                CreditsText,
                MenuScaledText(16.0),
                Text::new(credits_text()),
                TextFont { font: menu_font.clone(), font_size: 16.0, line_height: bevy::text::LineHeight::Px(22.0), ..Default::default() },
                TextColor(Color::srgba(0.78, 0.92, 0.78, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(31.0),
                    top: Val::Percent(27.0),
                    width: Val::Percent(62.0),
                    display: Display::None,
                    ..Default::default()
                },
            ));
            // Loading progress line (Loading screen only).
            parent.spawn((
                LoadingText,
                MenuScaledText(18.0),
                Text::new("LOADING…"),
                TextFont { font: menu_font.clone(), font_size: 18.0, ..Default::default() },
                TextColor(Color::srgba(0.62, 0.95, 0.62, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(14.3),
                    top: Val::Percent(28.5),
                    display: Display::None,
                    ..Default::default()
                },
            ));
            // Transient notice (save/load results).
            parent.spawn((
                NoticeText,
                MenuScaledText(15.0),
                Text::new(""),
                TextFont { font: menu_font.clone(), font_size: 15.0, ..Default::default() },
                TextColor(Color::srgba(0.95, 0.85, 0.5, 1.0)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(14.3),
                    top: Val::Percent(92.3),
                    width: Val::Percent(70.0),
                    ..Default::default()
                },
            ));
            // Navigation hint.
            parent.spawn((
                MenuScaledText(11.0),
                Text::new("ARROWS SELECT · ENTER/CLICK ACTIVATE · ESC BACK"),
                TextFont { font: menu_font.clone(), font_size: 11.0, ..Default::default() },
                TextColor(Color::srgba(0.42, 0.62, 0.42, 0.85)),
                Node {
                    position_type: PositionType::Absolute,
                    left: Val::Percent(31.0),
                    bottom: Val::Percent(1.3),
                    ..Default::default()
                },
            ));
            // Copyright + version (bottom-right, as retail).
            parent.spawn((
                MenuScaledText(10.0),
                Text::new("© 2007 CRYTEK GMBH. ALL RIGHTS RESERVED."),
                TextFont { font: menu_font.clone(), font_size: 10.0, ..Default::default() },
                TextColor(Color::srgba(0.5, 0.75, 0.5, 0.85)),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Percent(1.2),
                    bottom: Val::Percent(5.4),
                    ..Default::default()
                },
            ));
            parent.spawn((
                MenuScaledText(13.0),
                Text::new("[ 1.1.6156 ]"),
                TextFont { font: menu_font.clone(), font_size: 13.0, ..Default::default() },
                TextColor(Color::srgba(0.62, 0.95, 0.62, 0.95)),
                Node {
                    position_type: PositionType::Absolute,
                    right: Val::Percent(1.2),
                    bottom: Val::Percent(1.6),
                    ..Default::default()
                },
            ));
        });

    // Centre crosshair (two overlapping bars), hidden outside gameplay.
    commands
        .spawn((
            CrosshairRoot,
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                display: Display::None,
                ..Default::default()
            },
        ))
        .with_children(|parent| {
            parent
                .spawn(Node {
                    width: Val::Px(16.0),
                    height: Val::Px(16.0),
                    ..Default::default()
                })
                .with_children(|cross| {
                    for (w, h, l, t) in [(2.0, 16.0, 7.0, 0.0), (16.0, 2.0, 0.0, 7.0)] {
                        cross.spawn((
                            Node {
                                position_type: PositionType::Absolute,
                                width: Val::Px(w),
                                height: Val::Px(h),
                                left: Val::Px(l),
                                top: Val::Px(t),
                                ..Default::default()
                            },
                            BackgroundColor(Color::srgba(1.0, 1.0, 1.0, 0.85)),
                        ));
                    }
                });
        });

    // Top-right FPS readout (smoothed 0.5 s windows).
    commands.spawn((
        HudFps,
        Text::new(fps_label(0.0)),
        TextFont { font: menu_font.clone(), font_size: 15.0, ..Default::default() },
        TextColor(Color::srgba(0.85, 0.95, 0.85, 0.9)),
        Node {
            position_type: PositionType::Absolute,
            right: Val::Px(12.0),
            top: Val::Px(10.0),
            ..Default::default()
        },
    ));

    // HUD line (health/items/cooldowns), refreshed from sim state.
    commands.spawn((
        HudText,
        Text::new(hud_line(100.0, 100.0, 2, 2, 0, 0, "")),
        TextFont { font: menu_font.clone(), font_size: 16.0, ..Default::default() },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(12.0),
            bottom: Val::Px(12.0),
            ..Default::default()
        },
    ));

    // Developer console overlay (` toggles; hidden initially).
    commands
        .spawn((
            ConsoleRoot,
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(0.0),
                left: Val::Px(0.0),
                width: Val::Percent(100.0),
                height: Val::Percent(40.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                display: Display::None,
                ..Default::default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.72)),
        ))
        .with_child((
            ConsoleText,
            Text::new("> _"),
            TextFont { font_size: 14.0, ..Default::default() },
            TextColor(Color::srgb(0.85, 0.95, 0.85)),
        ));
}

fn update_hud(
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

fn forward_xz(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, -yaw.cos())
}

fn right_xz(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, yaw.sin())
}

/// Capture typed text for the developer console (`` ` `` toggles it).
fn console_input(
    keys: Res<ButtonInput<KeyCode>>,
    settings: Res<Settings>,
    mut events: MessageReader<KeyboardInput>,
    mut console: ResMut<DevConsole>,
) {
    if keys.just_pressed(settings.binds.console) {
        console.open = !console.open;
    }
    for ev in events.read() {
        if ev.state != bevy::input::ButtonState::Pressed || ev.key_code == settings.binds.console {
            continue;
        }
        if !console.open {
            continue;
        }
        match ev.key_code {
            KeyCode::Enter => console.submit(),
            KeyCode::Backspace => console.backspace(),
            KeyCode::Escape => console.open = false,
            _ => {
                if let Some(text) = &ev.text {
                    console.type_text(text);
                }
            }
        }
    }
}

/// Apply a submitted console line to the engine state.
fn console_execute(
    mut console: ResMut<DevConsole>,
    mut settings: ResMut<Settings>,
    mut menu: ResMut<MenuOpen>,
    mut sim: ResMut<SimWorld>,
    mut scene_request: ResMut<SceneTransitionRequest>,
    mut exit: MessageWriter<bevy::app::AppExit>,
    scene: Res<CurrentScene>,
    mut pending: ResMut<PendingSlotLoad>,
) {
    let Some(line) = console.pending.take() else { return };
    console.push_log(format!("> {line}"));
    match parse_console_command(&line) {
        ConsoleCommand::Help => console.push_log(
            "help | clear | fov <60-110> | sens <v> | volume <0-1> | bind <action> <key> | binds | save [slot] | load [slot] | slots | transition [slot] | scene <island|demo> | pause | resume | quit",
        ),
        ConsoleCommand::Clear => console.log.clear(),
        ConsoleCommand::Fov(v) => {
            settings.fov_deg = v.clamp(60.0, 110.0);
            console.push_log(format!("fov = {}", settings.fov_deg));
        }
        ConsoleCommand::Sensitivity(v) => {
            settings.sensitivity = v.clamp(0.0005, 0.01);
            console.push_log(format!("sensitivity = {}", settings.sensitivity));
        }
        ConsoleCommand::Volume(v) => {
            settings.volume = v.clamp(0.0, 1.0);
            console.push_log(format!("volume = {}", settings.volume));
        }
        ConsoleCommand::Save => match save_snapshot_to(&sim.0, std::path::Path::new(SAVE_PATH)) {
            Ok(tick) => console.push_log(format!("saved at tick {tick}")),
            Err(e) => console.push_log(format!("save failed: {e}")),
        },
        ConsoleCommand::Load => {
            let path = std::path::Path::new(SAVE_PATH);
            match decide_load(path, scene.0) {
                Ok(LoadRequest::Direct) => match load_snapshot_from(&mut sim.0, path) {
                    Ok(tick) => console.push_log(format!("loaded tick {tick}")),
                    Err(e) => console.push_log(format!("load failed: {e}")),
                },
                Ok(LoadRequest::Deferred(kind)) => {
                    console.push_log(format!("quicksave is in {kind:?} — switching scene…"));
                    scene_request.0 = Some(kind);
                    pending.0 = Some(path.to_path_buf());
                }
                Err(e) => console.push_log(format!("load failed: {e}")),
            }
        }
        ConsoleCommand::SaveSlot(slot) => match save_to_slot(&sim.0, &slot_dir(), slot) {
            Ok(tick) => console.push_log(format!("saved slot {slot} at tick {tick}")),
            Err(e) => console.push_log(format!("save failed: {e}")),
        },
        ConsoleCommand::LoadSlot(slot) => {
            match slot_path(&slot_dir(), slot).and_then(|p| decide_load(&p, scene.0).map(|a| (p, a))) {
                Ok((_, LoadRequest::Direct)) => match load_from_slot(&mut sim.0, &slot_dir(), slot) {
                    Ok(tick) => console.push_log(format!("loaded slot {slot} tick {tick}")),
                    Err(e) => console.push_log(format!("load failed: {e}")),
                },
                Ok((path, LoadRequest::Deferred(kind))) => {
                    console.push_log(format!("slot {slot} is in {kind:?} — switching scene…"));
                    scene_request.0 = Some(kind);
                    pending.0 = Some(path);
                }
                Err(e) => console.push_log(format!("load failed: {e}")),
            }
        }
        ConsoleCommand::Transition(slot) => match transition_via_slot(&mut sim.0, &slot_dir(), slot) {
            Ok((saved, loaded)) => console.push_log(format!("transition via slot {slot}: saved tick {saved}, loaded tick {loaded}")),
            Err(e) => console.push_log(format!("transition failed: {e}")),
        },
        ConsoleCommand::Slots => {
            let infos = list_slots(&slot_dir());
            if infos.is_empty() {
                console.push_log("no checkpoint slots");
            } else {
                for info in infos {
                    match info.tick {
                        Some(t) => console.push_log(format!("slot {}: tick {t}", info.slot)),
                        None => console.push_log(format!("slot {}: corrupt/unreadable", info.slot)),
                    }
                }
            }
        }
        ConsoleCommand::ChangeScene(kind) => {
            scene_request.0 = Some(kind);
            console.push_log(format!("transitioning to {kind:?}..."));
        }
        ConsoleCommand::Pause => {
            menu.0 = true;
            console.push_log("paused");
        }
        ConsoleCommand::Resume => {
            menu.0 = false;
            console.push_log("resumed");
        }
        ConsoleCommand::Quit => {
            exit.write(bevy::app::AppExit::Success);
        }
        ConsoleCommand::Bind { action, key } => match parse_key_name(&key) {
            Some(k) => {
                if settings.binds.set(&action, k) {
                    console.push_log(format!("{action} = {}", key_name(k)));
                } else {
                    console.push_log(format!("unknown action: {action}"));
                }
            }
            None => console.push_log(format!("unknown key: {key}")),
        },
        ConsoleCommand::Binds => {
            let line = Keybinds::ACTIONS
                .iter()
                .filter_map(|a| settings.binds.get(a).map(|k| format!("{a}={}", key_name(k))))
                .collect::<Vec<_>>()
                .join(" ");
            console.push_log(line);
        }
        ConsoleCommand::Unknown(s) => console.push_log(format!("unknown command: {s} (try help)")),
    }
}

/// Show/hide the console overlay and refresh its text.
fn update_console_ui(
    console: Res<DevConsole>,
    mut root: Query<&mut Node, With<ConsoleRoot>>,
    mut text: Query<&mut Text, With<ConsoleText>>,
) {
    if let Ok(mut node) = root.single_mut() {
        node.display = if console.open { Display::Flex } else { Display::None };
    }
    if let Ok(mut t) = text.single_mut() {
        let mut s = String::new();
        for line in &console.log {
            s.push_str(line);
            s.push('\n');
        }
        s.push_str("> ");
        s.push_str(&console.input);
        s.push('_');
        if t.0 != s {
            t.0 = s;
        }
    }
}

fn player_input(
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

/// Static button caption (dynamic rows — slots/settings — are
/// built by `menu_row_label`).
fn menu_row_label(item: MenuItem, settings: &Settings, slot: Option<&SlotInfo>) -> String {
    match item {
        MenuItem::SinglePlayer => "SINGLE PLAYER".to_string(),
        MenuItem::MultiPlayer => "MULTIPLAYER".to_string(),
        MenuItem::Mods => "MODS".to_string(),
        MenuItem::Profile => "PROFILE".to_string(),
        MenuItem::ProfileDefault => "DEFAULT".to_string(),
        MenuItem::NewGame => "NEW GAME".to_string(),
        MenuItem::ContinueGame => "CONTINUE".to_string(),
        MenuItem::SaveCheckpoint => "SAVE CHECKPOINT".to_string(),
        MenuItem::LoadGame => "LOAD GAME".to_string(),
        MenuItem::Settings => "OPTIONS".to_string(),
        MenuItem::Credits => "CREDITS".to_string(),
        MenuItem::Quit => "QUIT".to_string(),
        MenuItem::QuitYes => "YES".to_string(),
        MenuItem::QuitNo => "NO".to_string(),
        MenuItem::Resume => "RESUME".to_string(),
        MenuItem::QuitToMenu => "QUIT TO MENU".to_string(),
        MenuItem::Back => "BACK".to_string(),
        MenuItem::Slot(n) => match slot {
            Some(info) => match info.tick {
                Some(t) => {
                    let scene = info
                        .scene_id
                        .and_then(scene_kind_of)
                        .map(|k| match k {
                            SceneKind::Island => "island",
                            SceneKind::Demo => "demo",
                        })
                        .unwrap_or("?");
                    format!("SLOT {n}   tick {t}  [{scene}]")
                }
                None => format!("SLOT {n}   — corrupt/unreadable"),
            },
            None => format!("SLOT {n}   — empty"),
        },
        MenuItem::SetFov => format!("FIELD OF VIEW      <  {}°  >", settings.fov_deg.round() as i32),
        MenuItem::SetSens => format!("MOUSE SENSITIVITY  <  {:.4}  >", settings.sensitivity),
        MenuItem::SetVolume => format!("VOLUME             <  {}%  >", (settings.volume * 100.0).round() as i32),
        MenuItem::SetShadows => format!(
            "SHADOWS            <  {}  >",
            if settings.shadows { "ON" } else { "OFF" }
        ),
        MenuItem::SetVsync => format!(
            "VSYNC              <  {}  >",
            if settings.vsync { "ON" } else { "OFF" }
        ),
    }
}

/// Latest populated slot by tick (Continue target), if any.
/// Ties on tick resolve to the highest slot number.
fn latest_populated_slot(slots: &[SlotInfo]) -> Option<u32> {
    slots
        .iter()
        .filter(|s| s.tick.is_some())
        .max_by_key(|s| s.tick)
        .map(|s| s.slot)
}

/// Update and return an agent's hysteresis locomotion state (the state
/// machine lives with its per-agent animation phase).
fn anim_state_latch(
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
const FIRE_INTERVAL_TICKS: u64 = 6;

/// Automatic-fire cadence: true on every `interval`-th tick while
/// `held`. A zero interval disables automatic fire.
fn auto_fire_due(held: bool, tick: u64, interval: u64) -> bool {
    held && interval > 0 && tick % interval == 0
}

/// Map a locomotion phase (radians, wrapped) onto a clip timeline of
/// `max_tick` frames: phase 0 = first frame, phase TAU = first frame
/// again. Negative phases wrap; a zero-length clip maps to 0.
fn clip_tick_from_phase(phase: f32, max_tick: u32) -> u32 {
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
struct AgentAnimPhases(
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
fn face_downhill(view: &mut PlayerView, terrain: &Heightfield, spawn: CoreVec3) {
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

fn wrap_delta_angle(mut d: f32) -> f32 {
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

#[derive(bevy::ecs::system::SystemParam)]
struct FrontendInputParams<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    time: Res<'w, Time>,
    load: Res<'w, LoadState>,
    started: ResMut<'w, Started>,
    menu: ResMut<'w, MenuOpen>,
    paused: ResMut<'w, SimPaused>,
    frontend: ResMut<'w, Frontend>,
    settings: ResMut<'w, Settings>,
    sim: ResMut<'w, SimWorld>,
    scene: Res<'w, CurrentScene>,
    scene_request: ResMut<'w, SceneTransitionRequest>,
    restart: ResMut<'w, SceneRestartRequest>,
    pending: ResMut<'w, PendingSlotLoad>,
    selected_slot: ResMut<'w, SelectedSlot>,
    notice: ResMut<'w, MenuNotice>,
    suppress_grab: ResMut<'w, SuppressNextGrab>,
    view: ResMut<'w, PlayerView>,
    exit: MessageWriter<'w, bevy::app::AppExit>,
    cursors: Query<'w, 's, &'static mut CursorOptions, With<PrimaryWindow>>,
    buttons: Query<'w, 's, (&'static Interaction, &'static MenuButton)>,
    lights: Query<'w, 's, &'static mut DirectionalLight>,
    stats_text: Query<'w, 's, &'static mut Text, With<PauseStatsText>>,
    player_id: Option<Res<'w, PlayerId>>,
    debug: Res<'w, FrontendDebug>,
    script: ResMut<'w, FrontendScript>,
}

/// In-app screenshot hook for reproducible runtime evidence:
/// `CRYOXIDE_SCREENSHOT=<prefix>` + `CRYOXIDE_SCREENSHOT_AT="0.5,4,9"`
/// (seconds after loading finishes) captures the primary window
/// through Bevy's own screenshot API, so the image is exactly what the
/// renderer produced and cannot be contaminated by other windows or the
/// compositor (the earlier window-capture composites could).
fn capture_screenshots(
    time: Res<Time>,
    load: Res<LoadState>,
    windows: Query<Entity, With<PrimaryWindow>>,
    mut commands: Commands,
    mut state: Local<Option<(String, Vec<f32>, usize, f32)>>,
) {
    let st = state.get_or_insert_with(|| {
        (
            std::env::var("CRYOXIDE_SCREENSHOT").unwrap_or_default(),
            std::env::var("CRYOXIDE_SCREENSHOT_AT")
                .map(|s| s.split(',').filter_map(|t| t.trim().parse::<f32>().ok()).collect())
                .unwrap_or_else(|_| vec![0.5, 4.0, 9.0]),
            0,
            0.0f32,
        )
    });
    if st.0.is_empty() || !load.done {
        return;
    }
    st.3 += time.delta_secs();
    while st.2 < st.1.len() && st.3 >= st.1[st.2] {
        if let Ok(win) = windows.single() {
            let path = format!("{}_{}.png", st.0, st.2);
            eprintln!("cryoxide: capturing screenshot {path} at {:.1}s", st.3);
            commands
                .spawn(bevy::render::view::window::screenshot::Screenshot::window(win))
                .observe(bevy::render::view::window::screenshot::save_to_disk(path));
        }
        st.2 += 1;
    }
}

/// Presentation bisect for the spawn-view diagnosis
/// (`CRYOXIDE_HIDE_WORLD=props,veg,statics,decals,strips,ocean,dynamic,
/// viewmodel`): skips spawning the listed presentation categories.
/// Default empty = nothing hidden. Diagnostic only, no gameplay effect
/// (sim colliders and entities are untouched).
fn hidden_world_category(cat: &str) -> bool {
    static HIDDEN: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    HIDDEN
        .get_or_init(|| {
            std::env::var("CRYOXIDE_HIDE_WORLD")
                .map(|s| s.split(',').map(|t| t.trim().to_ascii_lowercase()).collect())
                .unwrap_or_default()
        })
        .iter()
        .any(|c| c == cat)
}

/// One-shot spawn-view probe (CRYOXIDE_FRONTEND_DEBUG=1): casts
/// forward rays from the eye against sim statics/terrain/bodies/
/// entities and logs the nearest hit. Presentation-only meshes
/// (props, typed vegetation) are not sim colliders, so this answers
/// the "is the terrain/gully in front?" half of the occlusion
/// bisect directly.
fn log_spawn_view_probe(sim: &cryoxide_core::sim::Simulation, eye: CoreVec3, forward: CoreVec3) {
    let ground_y = sim.config().ground_y;
    for (deg, label) in [(0.0f32, "forward"), (30.0, "right-30"), (-30.0, "left-30")] {
        let (s, c) = deg.to_radians().sin_cos();
        // Rotate the horizontal part of the forward vector around +Y.
        let dir = CoreVec3::new(forward.x * c - forward.z * s, forward.y, forward.x * s + forward.z * c);
        // Start just past the player's own feet-AABB (the eye is inside it).
        let origin = eye + dir * 0.7;
        match cryoxide_core::combat::raycast(
            origin,
            dir,
            60.0,
            sim.colliders(),
            sim.terrain(),
            ground_y,
            sim.bodies(),
            sim.entities(),
        ) {
            Some(hit) => eprintln!(
                "cryoxide: spawn-view probe {label}: {:?} at {:.2} m, point ({:.1},{:.1},{:.1}), collider {:?}, entity {:?}",
                hit.kind, hit.distance, hit.point.x, hit.point.y, hit.point.z, hit.collider_index, hit.entity_id
            ),
            None => eprintln!("cryoxide: spawn-view probe {label}: no hit within 60 m"),
        }
    }
}

/// Frontend shell logic: screen sync, keyboard/mouse navigation,
/// actions (New Game / Continue / Load / Save / Settings / Credits
/// / Quit / Resume). Runs before `update_frontend_ui`.
fn frontend_input(
    mut p: FrontendInputParams,
    mut shadows_applied: Local<Option<bool>>,
    mut last_slots: Local<Option<usize>>,
    mut probed: Local<bool>,
) {
    let visible = !p.started.0 || p.menu.0;
    // Scripted input for headless verification (fires once loading
    // finished; merges with real input via `pressed`).
    p.script.tick(p.load.done);
    let debug = p.debug.0;
    let pressed = {
        let keys = &p.keys;
        let script = &p.script;
        move |k: KeyCode| keys.just_pressed(k) || script.tapped(k)
    };

    // Pause toggle (in game): Tab opens (releases cursor) / closes
    // (stays ungrabbed until an in-window click, by design).
    if p.started.0 && pressed(p.settings.binds.pause) {
        p.menu.0 = !p.menu.0;
        p.paused.0 = p.menu.0;
        if p.menu.0 {
            if let Ok(mut cursor) = p.cursors.single_mut() {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            }
            p.view.cursor_grabbed = false;
        }
    }

    // Screen sync with load/started/menu state.
    let next = synced_screen(p.frontend.screen, p.load.done, p.started.0, p.menu.0);
    p.frontend.show_logged(next, debug);

    // Pause stats line (tick / health / hostiles) from sim state.
    if p.frontend.screen == FrontendScreen::Pause {
        let (hp, max) = p
            .player_id
            .as_ref()
            .and_then(|pid| p.sim.0.entity(pid.0))
            .map(|e| (e.health, e.max_health))
            .unwrap_or((0.0, 0.0));
        let enemies_alive = p
            .sim
            .0
            .agents()
            .iter()
            .filter(|a| p.sim.0.entity(a.entity_id).is_some_and(|e| e.alive))
            .count();
        if let Ok(mut t) = p.stats_text.single_mut() {
            t.0 = format!(
                "TICK {}   HP {}/{}   HOSTILES {}   SLOT {} SELECTED",
                p.sim.0.tick(),
                hp.round(),
                max.round(),
                enemies_alive,
                p.selected_slot.0
            );
        }
    }

    // Slot probe (header-only, cheap): Continue/Load targets.
    let slots = list_slots(&slot_dir());
    let has_continue = latest_populated_slot(&slots).is_some();
    if debug && *last_slots != Some(slots.len()) {
        let summary: Vec<String> = slots
            .iter()
            .map(|s| match s.tick {
                Some(t) => format!("slot {} tick {t}", s.slot),
                None => format!("slot {} corrupt", s.slot),
            })
            .collect();
        eprintln!(
            "cryoxide: frontend slots: {} populated [{}] continue={:?}",
            slots.len(),
            summary.join(", "),
            latest_populated_slot(&slots)
        );
        *last_slots = Some(slots.len());
    }

    // Menu backdrop camera drift (pre-start screens only): slow
    // cinematic pan around the spawn-facing yaw. The sim is paused
    // behind the menu, so this is presentation-only.
    if visible && !p.started.0 && p.frontend.screen != FrontendScreen::Loading {
        let t = p.time.elapsed_secs();
        let sens = p.view.rig.config().sensitivity.max(1e-6);
        let desired_yaw = p.frontend.base_yaw + (t * 0.07).sin() * 0.35;
        let dyaw = wrap_delta_angle(desired_yaw - p.view.rig.target_yaw()) * 0.03;
        let desired_pitch = (t * 0.05).sin() * 0.04;
        let dpitch = wrap_delta_angle(desired_pitch - p.view.rig.target_pitch()) * 0.03;
        p.view.rig.add_mouse(dyaw / sens, dpitch / sens);
    } else if !p.started.0 {
        p.frontend.base_yaw = p.view.rig.target_yaw();
    }

    // Shadows setting → directional light (env CRYOXIDE_SHADOWS=0
    // still forces off, matching startup).
    if *shadows_applied != Some(p.settings.shadows) {
        let env_off = std::env::var_os("CRYOXIDE_SHADOWS").is_some_and(|v| v == "0");
        let on = p.settings.shadows && !env_off;
        for mut light in p.lights.iter_mut() {
            light.shadows_enabled = on;
        }
        *shadows_applied = Some(p.settings.shadows);
    }

    if !visible || p.frontend.screen == FrontendScreen::Loading {
        return;
    }
    // Once, after loading: forward raycast from the eye (occlusion
    // diagnosis, log-only).
    if debug && p.load.done && !*probed {
        *probed = true;
        if let Some(pid) = p.player_id.as_ref() {
            if let Some(e) = p.sim.0.entity(pid.0) {
                let eye = p.view.rig.eye_position(e.position);
                log_spawn_view_probe(&p.sim.0, eye, p.view.rig.forward());
            }
        }
    }
    let items = menu_items_for(p.frontend.screen, has_continue);
    if items.is_empty() {
        return;
    }
    if p.frontend.selected >= items.len() {
        p.frontend.selected = menu_move(p.frontend.selected, items.len(), true).min(items.len() - 1);
    }

    // Mouse hover selects; pressed activates that row.
    let mut mouse_item: Option<MenuItem> = None;
    for (interaction, btn) in p.buttons.iter() {
        if !items.contains(&btn.0) {
            continue;
        }
        match interaction {
            Interaction::Hovered => {
                if let Some(idx) = items.iter().position(|i| *i == btn.0) {
                    p.frontend.selected = idx;
                }
            }
            Interaction::Pressed => mouse_item = Some(btn.0),
            Interaction::None => {}
        }
    }

    // Keyboard navigation + activation.
    let sel_before = p.frontend.selected;
    if pressed(KeyCode::ArrowDown) {
        p.frontend.selected = menu_move(p.frontend.selected, items.len(), true);
    }
    if pressed(KeyCode::ArrowUp) {
        p.frontend.selected = menu_move(p.frontend.selected, items.len(), false);
    }
    let selected_item = items[p.frontend.selected.min(items.len() - 1)];
    if debug && p.frontend.selected != sel_before {
        eprintln!(
            "cryoxide: frontend select [{}] {selected_item:?}",
            p.frontend.selected
        );
    }

    // Settings rows: Left/Right adjust the selected row.
    let adjust_dir: i32 = if p.keys.just_pressed(KeyCode::ArrowRight) {
        1
    } else if p.keys.just_pressed(KeyCode::ArrowLeft) {
        -1
    } else {
        0
    };
    if adjust_dir != 0 && mouse_item.is_none() {
        let up = adjust_dir > 0;
        let action = match selected_item {
            MenuItem::SetFov => Some(if up { SettingAction::FovUp } else { SettingAction::FovDown }),
            MenuItem::SetSens => Some(if up { SettingAction::SenseUp } else { SettingAction::SenseDown }),
            MenuItem::SetVolume => Some(if up { SettingAction::VolumeUp } else { SettingAction::VolumeDown }),
            MenuItem::SetShadows => Some(SettingAction::ShadowsToggle),
            MenuItem::SetVsync => Some(SettingAction::VsyncToggle),
            _ => None,
        };
        if let Some(a) = action {
            p.settings.adjust(a);
            if debug {
                eprintln!("cryoxide: frontend settings {}", settings_summary(&p.settings));
            }
            return;
        }
    }

    let activate: Option<(MenuItem, bool)> = if let Some(item) = mouse_item {
        Some((item, true))
    } else if pressed(KeyCode::Enter) || pressed(KeyCode::Space) {
        Some((selected_item, false))
    } else {
        None
    };
    let back_pressed = pressed(KeyCode::Escape) || pressed(KeyCode::Backspace);

    // Escape/Backspace: back out of sub-screens; in Pause it resumes.
    if back_pressed && mouse_item.is_none() {
        match p.frontend.screen {
            FrontendScreen::Load
            | FrontendScreen::Settings
            | FrontendScreen::Credits
            | FrontendScreen::SinglePlayer
            | FrontendScreen::Shutdown
            | FrontendScreen::Profile => {
                let back_to = if p.started.0 && p.frontend.return_to == FrontendScreen::Main {
                    FrontendScreen::Pause
                } else {
                    p.frontend.return_to
                };
                p.frontend.show_logged(back_to, debug);
            }
            FrontendScreen::Pause => {
                p.menu.0 = false;
                p.paused.0 = false;
            }
            _ => {}
        }
        return;
    }

    let Some((item, via_mouse)) = activate else { return };
    if debug {
        eprintln!("cryoxide: frontend activate {item:?} (mouse={via_mouse})");
    }
    if via_mouse {
        // The activating click must not also grab the cursor.
        p.suppress_grab.0 = true;
    }
    match item {
        MenuItem::SinglePlayer => {
            p.frontend.return_to = FrontendScreen::Main;
            p.frontend.show_logged(FrontendScreen::SinglePlayer, debug);
        }
        MenuItem::MultiPlayer => {
            // No network/multiplayer backend in this build: say so
            // instead of faking a lobby.
            p.notice.0 = "MULTIPLAYER IS NOT AVAILABLE IN THIS BUILD".to_string();
            eprintln!("cryoxide: {}", p.notice.0);
        }
        MenuItem::Mods => {
            let game_dir = find_game_dir().unwrap_or_else(|| std::path::Path::new("../extracted/game/Game"));
            let n = count_mods(game_dir);
            p.notice.0 = if n == 0 {
                "NO MODS FOUND".to_string()
            } else {
                format!("{n} MOD(S) FOUND — LOADING MODS IS NOT SUPPORTED YET")
            };
            eprintln!("cryoxide: {}", p.notice.0);
        }
        MenuItem::Profile => {
            p.frontend.return_to = p.frontend.screen;
            p.frontend.show_logged(FrontendScreen::Profile, debug);
        }
        MenuItem::ProfileDefault => {
            p.notice.0 = "DEFAULT PROFILE ACTIVE".to_string();
            eprintln!("cryoxide: {}", p.notice.0);
        }
        MenuItem::NewGame => {
            let needs_reset = p.sim.0.tick() > 0 || p.scene.0 != SceneKind::Island;
            if needs_reset {
                p.restart.0 = true;
                p.scene_request.0 = Some(SceneKind::Island);
                eprintln!("cryoxide: new game — rebuilding island scene");
            }
            p.notice.0.clear();
            p.started.0 = true;
            p.menu.0 = false;
            p.paused.0 = false;
        }
        MenuItem::ContinueGame => {
            if let Some(slot) = latest_populated_slot(&slots) {
                p.selected_slot.0 = slot;
                match request_slot_load(slot, &mut p.sim.0, p.scene.0, &mut p.scene_request, &mut p.pending) {
                    Ok(msg) => {
                        eprintln!("cryoxide: {msg}");
                        p.notice.0 = msg;
                        p.started.0 = true;
                        p.menu.0 = false;
                        p.paused.0 = false;
                        // Leave the Load screen behind: the next Tab
                        // must reopen Pause, not the stale slot list.
                        p.frontend.show_logged(FrontendScreen::Main, debug);
                    }
                    Err(e) => {
                        p.notice.0 = e.clone();
                        eprintln!("cryoxide: {e}");
                    }
                }
            }
        }
        MenuItem::Slot(n) => {
            p.selected_slot.0 = n;
            let info = slots.iter().find(|s| s.slot == n);
            if info.is_some_and(|i| i.tick.is_some()) {
                match request_slot_load(n, &mut p.sim.0, p.scene.0, &mut p.scene_request, &mut p.pending) {
                    Ok(msg) => {
                        eprintln!("cryoxide: {msg}");
                        p.notice.0 = msg;
                        p.started.0 = true;
                        p.menu.0 = false;
                        p.paused.0 = false;
                        // Leave the Load screen behind: the next Tab
                        // must reopen Pause, not the stale slot list.
                        p.frontend.show_logged(FrontendScreen::Main, debug);
                    }
                    Err(e) => {
                        p.notice.0 = e.clone();
                        eprintln!("cryoxide: {e}");
                    }
                }
            } else {
                p.notice.0 = format!(
                    "slot {n} is empty{}",
                    if p.started.0 { " — press S to save here" } else { "" }
                );
            }
        }
        MenuItem::SaveCheckpoint => {
            let slot = p.selected_slot.0;
            p.notice.0 = match save_to_slot(&p.sim.0, &slot_dir(), slot) {
                Ok(tick) => format!("saved slot {slot} (tick {tick}) [ok]"),
                Err(e) => format!("save failed: {e}"),
            };
            eprintln!("cryoxide: {}", p.notice.0);
        }
        MenuItem::LoadGame => {
            p.frontend.return_to = p.frontend.screen;
            p.frontend.show_logged(FrontendScreen::Load, debug);
        }
        MenuItem::Settings => {
            p.frontend.return_to = p.frontend.screen;
            p.frontend.show_logged(FrontendScreen::Settings, debug);
        }
        MenuItem::Credits => {
            p.frontend.return_to = FrontendScreen::Main;
            p.frontend.show_logged(FrontendScreen::Credits, debug);
        }
        MenuItem::Resume => {
            p.menu.0 = false;
            p.paused.0 = false;
        }
        MenuItem::QuitToMenu => {
            p.started.0 = false;
            p.menu.0 = false;
            p.frontend.return_to = FrontendScreen::Main;
            p.frontend.show_logged(FrontendScreen::Main, debug);
            if let Ok(mut cursor) = p.cursors.single_mut() {
                cursor.grab_mode = CursorGrabMode::None;
                cursor.visible = true;
            }
            p.view.cursor_grabbed = false;
        }
        MenuItem::Quit => {
            // Retail: Quit opens the Shutdown confirmation popup
            // (Startup Btn1_6 -> Shutdown_M "open", QuitOpened=1);
            // it never exits immediately.
            p.frontend.return_to = p.frontend.screen;
            p.notice.0 = "DO YOU WANT TO QUIT?".to_string();
            p.frontend.show_logged(FrontendScreen::Shutdown, debug);
        }
        MenuItem::QuitYes => {
            eprintln!("cryoxide: quit from frontend");
            p.exit.write(bevy::app::AppExit::Success);
        }
        MenuItem::QuitNo => {
            let back_to = p.frontend.return_to;
            p.frontend.show_logged(back_to, debug);
        }
        MenuItem::Back => {
            let back_to = if p.started.0 && p.frontend.return_to == FrontendScreen::Main && p.frontend.screen != FrontendScreen::Credits {
                FrontendScreen::Pause
            } else {
                p.frontend.return_to
            };
            p.frontend.show_logged(back_to, debug);
        }
        MenuItem::SetFov => p.settings.adjust(SettingAction::FovUp),
        MenuItem::SetSens => p.settings.adjust(SettingAction::SenseUp),
        MenuItem::SetVolume => p.settings.adjust(SettingAction::VolumeUp),
        MenuItem::SetShadows => p.settings.adjust(SettingAction::ShadowsToggle),
        MenuItem::SetVsync => p.settings.adjust(SettingAction::VsyncToggle),
    }
    if debug && matches!(item, MenuItem::SetFov | MenuItem::SetSens | MenuItem::SetVolume | MenuItem::SetShadows | MenuItem::SetVsync) {
        eprintln!("cryoxide: frontend settings {}", settings_summary(&p.settings));
    }
}

/// One-line settings summary for frontend debug logs.
fn settings_summary(s: &Settings) -> String {
    format!(
        "fov={:.0} sens={:.4} vol={:.2} shadows={} vsync={}",
        s.fov_deg, s.sensitivity, s.volume, s.shadows, s.vsync
    )
}

#[derive(bevy::ecs::system::SystemParam)]
struct FrontendUiParams<'w, 's> {
    time: Res<'w, Time>,
    started: Res<'w, Started>,
    menu: Res<'w, MenuOpen>,
    load: Res<'w, LoadState>,
    frontend: ResMut<'w, Frontend>,
    settings: Res<'w, Settings>,
    selected_slot: Res<'w, SelectedSlot>,
    notice: Res<'w, MenuNotice>,
    bg_video: Option<Res<'w, MenuBgVideo>>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    // Node accesses: pairwise disjoint through Without filters
    // (Bevy validates this at system init).
    root: Query<
        'w,
        's,
        (&'static mut Node, &'static mut BackgroundColor),
        (
            With<MenuRoot>,
            Without<Button>,
            Without<CreditsText>,
            Without<LoadingText>,
            Without<PauseStatsText>,
            Without<MenuBg>,
        ),
    >,
    bg_image: Query<'w, 's, &'static mut ImageNode, (With<MenuBg>, Without<Button>)>,
    header: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont),
        (With<MenuPanelHeader>, Without<MenuButtonText>, Without<MenuScaledText>),
    >,
    scaled: Query<
        'w,
        's,
        (&'static MenuScaledText, &'static mut TextFont),
        (Without<MenuButtonText>, Without<MenuPanelHeader>),
    >,
    buttons: Query<
        'w,
        's,
        (
            &'static Interaction,
            &'static MenuButton,
            &'static mut Node,
            &'static mut BackgroundColor,
            Option<&'static mut ImageNode>,
        ),
        (
            With<Button>,
            Without<MenuRoot>,
            Without<CreditsText>,
            Without<LoadingText>,
            Without<PauseStatsText>,
            Without<MenuBg>,
        ),
    >,
    blocks: Query<
        'w,
        's,
        (&'static mut Node, Has<CreditsText>, Has<LoadingText>, Has<PauseStatsText>),
        (
            Or<(With<CreditsText>, With<LoadingText>, With<PauseStatsText>)>,
            Without<MenuRoot>,
            Without<Button>,
        ),
    >,
    labels: Query<
        'w,
        's,
        (
            &'static MenuButtonText,
            &'static mut Text,
            &'static mut TextColor,
            &'static mut TextFont,
        ),
        (Without<MenuScaledText>, Without<MenuPanelHeader>),
    >,
    loading_text: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LoadingText>,
            Without<MenuButtonText>,
            Without<NoticeText>,
            Without<MenuPanelHeader>,
        ),
    >,
    notice_text: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<NoticeText>,
            Without<MenuButtonText>,
            Without<LoadingText>,
            Without<MenuPanelHeader>,
        ),
    >,
}

/// Frontend rendering: root visibility/fade, per-screen row
/// visibility + highlight pulse, dynamic labels, credits /
/// loading / notice / pause-stats blocks.
fn update_frontend_ui(mut p: FrontendUiParams) {
    let visible = !p.started.0 || p.menu.0;
    let screen = p.frontend.screen;
    // Fade the backdrop in after each screen change.
    p.frontend.fade = (p.frontend.fade + p.time.delta_secs() * 1.8).min(1.0);
    let fade = p.frontend.fade;
    let pulse = 0.5 + 0.5 * (p.time.elapsed_secs() * 4.0).sin();
    // Retail stage scaling: authored at 720p, scaled by window height.
    let scale = p
        .window
        .single()
        .map(|w| (w.physical_height() as f32 / 720.0).clamp(0.5, 3.0))
        .unwrap_or(1.0);
    let big_rows = matches!(
        screen,
        FrontendScreen::Main
            | FrontendScreen::SinglePlayer
            | FrontendScreen::Profile
            | FrontendScreen::Pause
            | FrontendScreen::Shutdown
    );
    // Retail button height 57 stage px at 768 -> 53.4 at 720p base.
    let row_h = if big_rows { 53.4 } else { 36.0 };
    let label_size = if big_rows { 22.0 } else { 18.0 };

    if let Ok((mut node, mut bg)) = p.root.single_mut() {
        node.display = if visible { Display::Flex } else { Display::None };
        bg.0 = Color::srgba(0.015, 0.04, 0.025, 0.45 + 0.35 * fade);
    }
    if !visible {
        return;
    }
    if let Ok(mut img) = p.bg_image.single_mut() {
        // The retail video is grayscale under a dark CryNet-green
        // multiply (faint, desaturated — measured against the
        // reference frame, not a bright neon wash).
        img.color = if p.bg_video.is_some() {
            Color::srgba(0.32, 0.5, 0.36, 0.3 + 0.7 * fade)
        } else {
            Color::srgba(1.0, 1.0, 1.0, 0.35 + 0.65 * fade)
        };
    }
    if let Ok((mut text, mut font)) = p.header.single_mut() {
        let want = menu_header_text(screen);
        if text.0 != want {
            text.0 = want.to_string();
        }
        font.font_size = 19.0 * scale;
    }
    for (base, mut font) in p.scaled.iter_mut() {
        font.font_size = base.0 * scale;
    }

    let slots = list_slots(&slot_dir());
    let has_continue = latest_populated_slot(&slots).is_some();
    let items = menu_items_for(screen, has_continue);
    let selected_item = items.get(p.frontend.selected).copied();

    for (interaction, btn, mut node, mut bg, mut image) in p.buttons.iter_mut() {
        let shown = items.contains(&btn.0);
        node.display = if shown { Display::Flex } else { Display::None };
        if !shown {
            continue;
        }
        node.height = Val::Px(row_h * scale);
        let is_selected = Some(btn.0) == selected_item;
        let tint = match interaction {
            Interaction::Pressed => Color::srgba(1.0, 1.0, 1.0, 1.0),
            _ if is_selected => {
                Color::srgba(0.6 + 0.22 * pulse, 0.82, 0.64 + 0.18 * pulse, 1.0)
            }
            Interaction::Hovered => Color::srgba(0.45, 0.62, 0.3, 0.98),
            // #557238 exactly (shape 209/203 fill).
            Interaction::None => Color::srgba(0.333, 0.447, 0.22, 0.95),
        };
        if let Some(img) = image.as_deref_mut() {
            img.color = tint;
        }
        bg.0 = Color::srgba(0.01, 0.035, 0.02, 0.85);
    }
    for (label, mut text, mut color, mut font) in p.labels.iter_mut() {
        font.font_size = label_size * scale;
        let item = label.0;
        let slot_info = match item {
            MenuItem::Slot(n) => slots.iter().find(|s| s.slot == n),
            _ => None,
        };
        let new_label = menu_row_label(item, &p.settings, slot_info);
        if text.0 != new_label {
            text.0 = new_label;
        }
        let is_selected = Some(item) == selected_item;
        color.0 = if is_selected {
            Color::srgba(0.85, 1.0, 0.87, 1.0)
        } else if matches!(item, MenuItem::Slot(n) if n == p.selected_slot.0) {
            Color::srgba(0.95, 0.85, 0.5, 1.0)
        } else {
            Color::srgba(0.58, 0.85, 0.58, 1.0)
        };
    }
    for (mut node, is_credits, is_loading, is_stats) in p.blocks.iter_mut() {
        node.display = if (is_credits && screen == FrontendScreen::Credits)
            || (is_loading && screen == FrontendScreen::Loading)
            || (is_stats && screen == FrontendScreen::Pause)
        {
            Display::Flex
        } else {
            Display::None
        };
    }
    if screen == FrontendScreen::Loading {
        if let Ok(mut text) = p.loading_text.single_mut() {
            let stage_names = ["brushes", "props & flow", "characters", "finishing"];
            let stage = p.load.stage.min(p.load.total.saturating_sub(1));
            let pct = if p.load.total > 0 {
                (p.load.stage * 100 / p.load.total).min(100)
            } else {
                100
            };
            let name = stage_names.get(stage).copied().unwrap_or("finishing");
            text.0 = format!("LOADING {name}…  {}%", pct);
        }
    }
    if let Ok(mut text) = p.notice_text.single_mut() {
        if text.0 != p.notice.0 {
            text.0 = p.notice.0.clone();
        }
    }
}

#[allow(dead_code)]
fn toggle_menu(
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

/// Cursor grab decision: grab+hide only on a click, release on Escape
/// (release wins if both happen in one tick); otherwise keep state.
fn next_cursor_state(clicked: bool, released: bool, currently_grabbed: bool) -> (bool, bool) {
    if released {
        (false, false)
    } else if clicked {
        (true, true)
    } else {
        (currently_grabbed, currently_grabbed)
    }
}

#[allow(dead_code)]
fn update_menu(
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

/// Consume new telemetry events as positional audio cues (core
/// `cue_for_event`). Without an audio backend the cues are only
/// logged when CRYOXIDE_AUDIO_DEBUG=1 (hooks, not playback).
fn update_audio_hooks(
    mut commands: Commands,
    sim: Res<SimWorld>,
    player_id: Option<Res<PlayerId>>,
    view: Res<PlayerView>,
    mut cursor: ResMut<AudioCursor>,
    debug: Res<AudioDebug>,
    handles: Option<Res<AudioHandles>>,
) {
    let Some(pid) = player_id else { return };
    let Some(entity) = sim.0.entity(pid.0) else { return };
    let listener = view.rig.eye_position(entity.position);
    let forward = view.rig.forward();
    // Snapshot load / scene transition replaces the sim (tick
    // goes backwards, events vec resets): resync the cursor.
    if sim.0.tick() < cursor.tick {
        cursor.index = 0;
    }
    cursor.tick = sim.0.tick();
    let events = sim.0.events();
    let start = cursor.index.min(events.len());
    for ev in &events[start..] {
        let Some(cue) = cryoxide_core::audio::cue_for_event(
            ev,
            sim.0.entities(),
            sim.0.bodies(),
            listener,
            forward,
            25.0,
        ) else {
            continue;
        };
        if cue.volume <= 0.01 {
            continue;
        }
        if debug.0 {
            eprintln!(
                "cryoxide: audio cue {:?} vol {:.2} pan {:.2} at tick {}",
                cue.kind, cue.volume, cue.pan, ev.tick
            );
        }
        if let Some(handles) = handles.as_ref() {
            let mut settings = PlaybackSettings {
                mode: PlaybackMode::Despawn,
                spatial: true,
                // Rodio owns distance falloff (1/d^2 per ear);
                // scale world distances 0.1x so a 25 m source is
                // still audible. Feed BASE volume — stacking the
                // core linear attenuation on top made distant
                // cues inaudible (audit D1). Core `volume` still
                // gates culling above.
                spatial_scale: Some(SpatialScale::new(0.1)),
                ..Default::default()
            };
            settings.volume = Volume::Linear(cue.base_volume);
            settings.speed = cue_speed(cue.kind);
            commands.spawn((
                AudioPlayer::new(handles.for_kind(cue.kind).clone()),
                settings,
                Transform::from_translation(Vec3::new(
                    cue.position.x,
                    cue.position.y,
                    cue.position.z,
                )),
            ));
        }
    }
    cursor.index = events.len();
}

/// Env-gated FPS logger state (`CRYOXIDE_FPS_LOG=1` prints
/// average FPS + frame time every ~2 s of simulated time).
#[derive(Default)]
struct FpsLog {
    frames: u32,
    acc: f32,
    enabled: Option<bool>,
}

/// Bundled mesh queries for terrain-stream rebuilds (keeps
/// `follow_camera_and_player` under Bevy's system-param limit).
#[derive(SystemParam)]
struct StreamMeshQueries<'w, 's> {
    patch: Query<'w, 's, &'static Mesh3d, With<TerrainPatchMesh>>,
    cover: Query<'w, 's, &'static Mesh3d, With<VegCoverMesh>>,
    objects: Query<'w, 's, (&'static Mesh3d, &'static VegObjectMesh)>,
    decals: Query<'w, 's, (&'static Mesh3d, &'static StaticDecalMesh)>,
    statics: Query<'w, 's, (&'static Mesh3d, &'static StaticObjectMesh)>,
    strips: Query<'w, 's, (&'static Mesh3d, &'static StripMesh)>,
}

fn follow_camera_and_player(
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

/// Sample native CPUID leaves and log the recovered-semantics
/// detection result (x86_64 only; no-op elsewhere).
#[cfg(target_arch = "x86_64")]
fn log_native_cpu() {
    use std::arch::x86_64::__cpuid_count;
    let l0 = __cpuid_count(0, 0);
    let l1 = __cpuid_count(1, 0);
    let leaves = cryoxide_core::cpu::CpuidLeaves {
        leaf0_ebx: l0.ebx,
        leaf0_edx: l0.edx,
        leaf0_ecx: l0.ecx,
        leaf1_eax: l1.eax,
        leaf1_ecx: l1.ecx,
    };
    let f = cryoxide_core::cpu::detect_cpu_features(&leaves);
    eprintln!(
        "cryoxide: cpu vendor={:?} family={} model={} stepping={} flags={:#x} mmx={} sse={} 3dnow={} fpu_on_chip={}",
        f.vendor, f.family, f.model, f.stepping, f.flags, f.mmx, f.sse, f.three_d_now, f.fpu_on_chip
    );
}

#[cfg(not(target_arch = "x86_64"))]
fn log_native_cpu() {}

/// Load the bundled UI click sample through the legacy WAV loader
/// (proves the loader path in the executable; playback hooks use
/// cue data, samples arrive with the future audio backend).
fn log_ui_click() {
    let candidates = [
        std::path::PathBuf::from("assets/ui_click.wav"),
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("assets/ui_click.wav")))
            .unwrap_or_default(),
    ];
    for path in &candidates {
        if let Ok(bytes) = std::fs::read(path) {
            match cryoxide_core::wav::parse_wav(&bytes) {
                Ok(w) => eprintln!(
                    "cryoxide: ui_click.wav {} Hz, {} frames ({:.2}s)",
                    w.sample_rate,
                    w.frames(),
                    w.duration_secs()
                ),
                Err(e) => eprintln!("cryoxide: ui_click.wav parse failed ({e})"),
            }
            return;
        }
    }
}

fn main() {
    log_native_cpu();
    log_ui_click();
    // Primary renderer: Bevy (wgpu on Vulkan). The ash backend is
    // archived under archive/cryoxide_vk and is not on the runtime path.
    let config = EngineConfig::default();
    let tick_duration = Duration::from_secs_f64(1.0 / config.tick_rate_hz as f64);
    let level = load_level();
    // Load the map once: full island terrain + its height shift.
    let (terrain, terrain_shift, water_y) = ["../extracted/game/Game", "extracted/game/Game"]
        .iter()
        .find_map(|c| load_island_terrain(std::path::Path::new(c)))
        .unwrap_or_else(|| (load_terrain(), 0.0, f32::NEG_INFINITY));

    let mut app = App::new();
    app.add_plugins(
        // Point the asset server at the workspace assets/ dir
        // (compile-time CARGO_MANIFEST_DIR/../..): the default
        // base is the executable directory (target/debug/assets),
        // which made every bundled cue sample fail to load
        // ("Path not found") when launched from the workspace
        // root — UI/thud/explosion cues were silently inaudible.
        // Dev-build convenience; packaged builds must ship assets
        // alongside.
        DefaultPlugins.set(bevy::asset::AssetPlugin {
            file_path: format!("{}/../../assets", env!("CARGO_MANIFEST_DIR")),
            ..Default::default()
        })
        .set(WindowPlugin {
            primary_window: Some(Window {
                title: "Cryoxide".to_string(),
                resolution: (1280, 720).into(),
                // CRYOXIDE_VSYNC=0 disables presentation vsync
                // (the default AutoVsync caps at half the panel
                // refresh under this compositor, ~72 fps).
                present_mode: if std::env::var_os("CRYOXIDE_VSYNC").is_some_and(|v| v == "0") {
                    bevy::window::PresentMode::AutoNoVsync
                } else {
                    bevy::window::PresentMode::AutoVsync
                },
                ..Default::default()
            }),
            ..Default::default()
        }),
    )
    .add_plugins(cryoxide_bevy::FpsEnginePlugin::new(config))
    .add_audio_source::<VorbisPcmAudio>()
    .insert_resource(level)
    .insert_resource(TerrainRes(terrain))
    .insert_resource(TerrainShift(terrain_shift))
    .insert_resource(WaterLevel(water_y))
    .insert_resource(CurrentScene(SceneKind::Island))
    .insert_resource(SceneTransitionRequest::default())
    .insert_resource(SceneRestartRequest::default())
    .insert_resource(Frontend::default())
    .insert_resource(SuppressNextGrab::default())
    .insert_resource(FrontendDebug(std::env::var_os("CRYOXIDE_FRONTEND_DEBUG").is_some_and(|v| v != "0")))
    .insert_resource(FrontendScript::default())
    .insert_resource(AgentAnimPhases::default())
    .insert_resource(DeathHandled::default())
    .insert_resource(FpsMeter::default())
    .insert_resource(PendingSlotLoad::default())
    .insert_resource(PreparedTransition::default())
    .insert_resource(VegStreamData::empty())
    .insert_resource(SelectedSlot(1))
    .insert_resource(MenuNotice::default())
    .insert_resource(PlayerView::default())
    .insert_resource(MenuOpen::default())
    .insert_resource(DevConsole::default())
    .insert_resource(Started::default())
    .insert_resource(
        std::fs::read_to_string(SETTINGS_PATH)
            .map(|t| settings_from_text(&t))
            .unwrap_or_default(),
    )
    .insert_resource(Decals::default())
    .insert_resource(MusicHandle::default())
    .insert_resource(FaceSync::default())
    .insert_resource(MusicDecode::default())
    .insert_resource(AudioCursor::default())
    .insert_resource(AudioDebug(std::env::var_os("CRYOXIDE_AUDIO_DEBUG").is_some()))
    .add_systems(Startup, setup)
    .add_systems(FixedUpdate, (player_input, spawn_decals_on_fire).chain())
    .add_systems(
        Update,
        (
            run_load_stage,
            start_music_when_ready,
            update_dynamic_meshes,
            update_decal_mesh,
            update_viewmodel,
            (prepare_scene_transition, apply_scene_transition).chain(),
            update_vegetation_meshes,
            update_lod_props,
            follow_camera_and_player,
            update_hud,
            step_mission_flow,
            animate_harry,
            animate_chicken,
            (frontend_input, update_frontend_ui, update_menu_bg_video).chain(),
            capture_screenshots,
            frontend_gate,
            settings_input,
            apply_settings,
            update_audio_hooks,
            (console_input, console_execute, update_console_ui).chain(),
        ),
    )
    .add_systems(Update, (debug_damage, handle_player_death, update_crosshair, update_fps_hud));

    // Drive Bevy's FixedUpdate schedule at the simulation tick rate so
    // one FixedUpdate == one authoritative sim tick.
    app.world_mut().resource_mut::<Time<Fixed>>().set_timestep(tick_duration);

    app.run();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equipment_keys_map_to_input_frame() {
        let frame = build_input_frame(
            CoreVec3::new(1.0, 0.0, 0.0),
            true,
            EquipmentKeys {
                medkit: true,
                grenade: false,
                dash: true,
                surge: false,
                throttle: 0.5,
                steer: -1.0,
                brake: true,
                enter_vehicle: false,
                exit_vehicle: true,
                fire: true,
                aim: CoreVec3::new(0.0, 0.0, -1.0),
            },
        );
        assert_eq!(frame.accel, CoreVec3::new(1.0, 0.0, 0.0));
        assert!(frame.jump);
        assert_eq!(frame.damage, 0.0);
        assert!(frame.use_medkit && frame.dash);
        assert!(!frame.throw_grenade && !frame.surge);
        assert_eq!(frame.vehicle_throttle, 0.5);
        assert_eq!(frame.vehicle_steer, -1.0);
        assert!(frame.vehicle_brake && frame.exit_vehicle && !frame.enter_vehicle);
        assert!(frame.fire);
        assert_eq!(frame.aim, CoreVec3::new(0.0, 0.0, -1.0));
        let idle = build_input_frame(CoreVec3::ZERO, false, EquipmentKeys::default());
        assert_eq!(idle, InputFrame::default());
    }

    #[test]
    fn enemy_specs_snap_to_terrain_and_stay_in_nav_bounds() {
        let tf = Heightfield::new(-20.0, -20.0, 2.0, 21, 21, vec![2.0; 441]).unwrap();
        let specs = enemy_specs(CoreVec3::new(0.0, 1.0, 6.0), &tf);
        assert_eq!(specs.len(), 2);
        for spec in &specs {
            assert_eq!(spec.position.y, 2.5); // flat terrain 2.0 + 0.5 drop-in
            assert!(!spec.patrol.is_empty());
            for p in spec.patrol.iter().chain(std::iter::once(&spec.position)) {
                assert_eq!(p.y, 2.5);
                assert!(
                    p.x >= NAV_ORIGIN && p.x < NAV_ORIGIN + NAV_CELLS as f32
                        && p.z >= NAV_ORIGIN && p.z < NAV_ORIGIN + NAV_CELLS as f32,
                    "spec point {p:?} outside nav extent"
                );
            }
        }
        // Outside the terrain footprint the surface falls back to y=0.
        let small = Heightfield::new(0.0, 0.0, 2.0, 2, 2, vec![5.0; 4]).unwrap();
        assert_eq!(surface_y(&small, 100.0, 100.0), 0.0);
        assert_eq!(surface_y(&small, 0.5, 0.5), 5.0);
    }

    #[test]
    fn cue_asset_and_speed_mapping() {
        use cryoxide_core::audio::CueKind as K;
        assert_eq!(cue_asset_path(K::Thud), "thud.wav");
        assert_eq!(cue_asset_path(K::Land), "thud.wav");
        assert_eq!(cue_asset_path(K::Died), "thud.wav");
        assert_eq!(cue_asset_path(K::Explosion), "explosion.wav");
        assert_eq!(cue_asset_path(K::Pickup), "pickup.wav");
        assert_eq!(cue_asset_path(K::Jump), "ui_click.wav");
        assert_eq!(cue_asset_path(K::Ability), "ui_click.wav");
        assert_eq!(cue_speed(K::Died), 0.7);
        assert_eq!(cue_speed(K::Jump), 1.4);
        assert_eq!(cue_speed(K::Land), 0.8);
        assert_eq!(cue_speed(K::Ability), 1.2);
        assert_eq!(cue_speed(K::Explosion), 1.0);
    }

    #[test]
    fn menu_text_contains_stats_and_controls() {
        let s = menu_text(1234, 87.0, 100.0, 2, Some(12.34), &Settings::default(), "");
        assert!(s.starts_with("PAUSED"), "{s}");
        assert!(s.contains("Tick 1234"), "{s}");
        assert!(s.contains("HP 87/100"), "{s}");
        assert!(s.contains("Enemies alive: 2"), "{s}");
        assert!(s.contains("Vehicle speed 12.3 m/s"), "{s}");
        assert!(s.contains("Tab resume"), "{s}");
        let on_foot = menu_text(0, 100.0, 100.0, 0, None, &Settings::default(), "");
        assert!(on_foot.contains("Enemies alive: 0"), "{on_foot}");
    }

    #[test]
    fn slots_menu_text_lists_marks_and_notice() {
        let slots = vec![
            SlotInfo { slot: 1, tick: Some(42), scene_id: Some(0) },
            SlotInfo { slot: 3, tick: None, scene_id: None },
        ];
        let s = slots_menu_text(&slots, 2, "");
        assert!(s.contains("> 2: empty"), "{s}");
        assert!(s.contains("  1: tick 42"), "{s}");
        assert!(s.contains("  3: corrupt/unreadable"), "{s}");
        assert!(s.contains("[S] save here"), "{s}");
        let noted = slots_menu_text(&slots, 1, "saved slot 1 (tick 42) [ok]");
        assert!(noted.contains("saved slot 1"), "{noted}");
        assert!(noted.contains("> 1: tick 42"), "{noted}");
    }

    #[test]
    fn hud_line_formats_counts_and_cooldowns() {
        let line = hud_line(87.4, 100.0, 2, 1, 0, 12, "");
        assert!(line.starts_with("HP 87/100"), "{line}");
        assert!(line.contains("Medkit x2"), "{line}");
        assert!(line.contains("Grenade x1"), "{line}");
        assert!(line.contains("Dash ready"), "{line}");
        assert!(line.contains("Surge CD 12"), "{line}");
        let full = hud_line(100.0, 100.0, 0, 0, 0, 0, "");
        assert!(full.contains("Medkit x0") && full.contains("Surge ready"), "{full}");
        let driving = hud_line(100.0, 100.0, 0, 0, 0, 0, "[E] exit vehicle");
        assert!(driving.ends_with("| [E] exit vehicle"), "{driving}");
    }

    #[test]
    fn posed_harry_loads_and_animates() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Some(h) = load_posed_harry(&base) else {
            eprintln!("skipping: game assets absent at {}", base.display());
            return;
        };
        assert_eq!(h.rest_positions.len(), 2359);
        assert_eq!(h.skin.bones.len(), 2359);
        assert_eq!(h.indices.len(), 11772);
        // Real diffuse texture decoded from the companion DDS.
        assert_eq!(h.uvs.len(), 2359);
        let (tw, th, rgba) = h.texture.as_ref().expect("Harry diffuse DDS");
        assert!(*tw > 0 && *th > 0);
        assert_eq!(rgba.len(), (*tw as usize) * (*th as usize) * 4);
        assert!(h.max_tick > 0);
        let rest = h.posed_positions(0);
        assert!(rest.iter().all(|p| p.iter().all(|v| v.is_finite())));
        // Height axis ends up as +Y with a sane character height.
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest {
            lo = lo.min(p[1]);
            hi = hi.max(p[1]);
        }
        // Heads Harry is a head-only model (~0.33 m tall).
        assert!((0.15..0.6).contains(&(hi - lo)), "height {}", hi - lo);
        // Mid-clip pose differs from frame 0 on a visible fraction.
        let mid = h.posed_positions(h.max_tick / 2);
        let moved = rest
            .iter()
            .zip(&mid)
            .filter(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-4))
            .count();
        assert!(moved > 23, "moved verts {moved}/2359");
        assert!(mid.iter().all(|p| p.iter().all(|v| v.is_finite())));
        // Head-bone attachment anchor lies within the posed head model's
        // bounds (it is a head-only character, so near the top).
        let head = h.bone_world_position(0, "head").expect("head bone resolves");
        assert!(head.iter().all(|v| v.is_finite()));
        assert!(head[1] >= lo - 0.3 && head[1] <= hi + 0.3, "head y={} in [{lo}, {hi}]", head[1]);
        // Blend endpoints: w=0 is the pure clip, w=1 the pure rest pose.
        assert_eq!(h.blended_positions(0, 0.0), h.posed_positions(0));
        assert_eq!(h.blended_positions(0, 1.0), h.rest_pose_positions());
        // Morphs: 89 targets loaded; jaw weight deforms posed verts.
        assert_eq!(h.morphs.len(), 89);
        let unmorphed = h.blended_morphed_positions(0, 0.0, &[("jaw_dropper", 0.0)]);
        assert_eq!(unmorphed, h.posed_positions(0));
        let morphed = h.blended_morphed_positions(0, 0.0, &[("jaw_dropper", 1.0)]);
        let moved = unmorphed
            .iter()
            .zip(&morphed)
            .filter(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-5))
            .count();
        assert!(moved > 100, "jaw morph moves {moved} verts");
        assert!(morphed.iter().all(|p| p.iter().all(|v| v.is_finite())));
        let half = h.blended_positions(0, 0.5);
        assert_eq!(half.len(), rest.len());
        assert!(half.iter().all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn helena_locomotion_blend_differs_by_state() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Some(h) = load_posed_helena(&base) else {
            eprintln!("skipping: game assets absent at {}", base.display());
            return;
        };
        assert!(h.max_tick > 0 && h.max_tick_walk > 0 && h.max_tick_run > 0, "all three clips loaded");
        assert!(!h.walk_tracks.is_empty() && !h.run_tracks.is_empty());
        let idle = h.blended_locomotion_positions(10, [1.0, 0.0, 0.0]);
        let walk = h.blended_locomotion_positions(10, [0.0, 1.0, 0.0]);
        let run = h.blended_locomotion_positions(10, [0.0, 0.0, 1.0]);
        assert_eq!(idle.len(), h.rest_positions.len());
        assert!(idle.iter().all(|p| p.iter().all(|v| v.is_finite())));
        let moved = |a: &[[f32; 3]], b: &[[f32; 3]]| {
            a.iter().zip(b.iter()).filter(|(x, y)| (0..3).any(|k| (x[k] - y[k]).abs() > 1e-4)).count()
        };
        assert!(moved(&idle, &walk) > 100, "walk differs from idle: {}", moved(&idle, &walk));
        assert!(moved(&idle, &run) > 100, "run differs from idle: {}", moved(&idle, &run));
        // Pure idle weight equals the unblended pose exactly.
        assert_eq!(idle, h.posed_positions(10));
    }

    #[test]
    fn cry_to_bevy_mapping_is_consistent() {
        // Position mapping: (x, y, z) -> (x, z, -y).
        assert_eq!(cry_to_bevy_pos([1.0, 2.0, 3.0]), [1.0, 3.0, -2.0]);
        // Conjugation maps rotations: identity CE stays identity
        // in Bevy space (the coordinate change applies to positions).
        let q = cry_to_bevy_quat([0.0, 0.0, 0.0, 1.0]);
        let expect = [0.0, 0.0, 0.0, 1.0];
        assert!((0..4).all(|k| (q[k] - expect[k]).abs() < 1e-6), "{q:?}");
        // CE up/north map through the position mapping.
        assert_eq!(cry_to_bevy_pos([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]);
        assert_eq!(cry_to_bevy_pos([0.0, 1.0, 0.0]), [0.0, 0.0, -1.0]);
        // Consistency for a non-trivial CE rotation (yaw 35° about CE z):
        // rotating in CE space then mapping == mapping then rotating by the
        // converted quaternion. Tests arbitrary vector alignment.
        let half = 35f32.to_radians() / 2.0;
        let (s, c) = half.sin_cos();
        let (sy, cy) = (35f32.to_radians()).sin_cos();
        let qce = [0.0, 0.0, s, c];
        let qb = cry_to_bevy_quat(qce);
        let rotb = Quat::from_xyzw(qb[0], qb[1], qb[2], qb[3]).normalize();
        let rot_ce = |v: [f32; 3]| [cy * v[0] - sy * v[1], sy * v[0] + cy * v[1], v[2]];
        for v in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.3, -2.0, 5.0]] {
            let a = cry_to_bevy_pos(rot_ce(v));
            let r = rotb * Vec3::new(cry_to_bevy_pos(v)[0], cry_to_bevy_pos(v)[1], cry_to_bevy_pos(v)[2]);
            let b = [r.x, r.y, r.z];
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-5, "v={v:?} k={k} {a:?} vs {b:?}");
            }
        }
    }

    #[test]
    fn terrain_patch_matches_python_oracle() {
        // Independent differential: tools/terrain_patch_oracle.py
        // reimplements the patch spec in float64 (snap, bilinear
        // height_at clamping, grid mesh normals/winding, world offset,
        // world-XZ UV mapping). Regenerate with
        // `python3 tools/terrain_patch_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/terrain_patch_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("terrain patch fixture {}: {e}", path.display()));
        let (mut w, mut d, mut cell, mut cx, mut cz) = (0usize, 0usize, 0f32, 0f32, 0f32);
        let (mut ox, mut oz, mut base) = (0f32, 0f32, 0f32);
        let mut pos: Vec<(usize, [f32; 3])> = Vec::new();
        let mut nrm: Vec<(usize, [f32; 3])> = Vec::new();
        let mut uv: Vec<(usize, [f32; 2])> = Vec::new();
        let mut idx: Vec<(usize, [u32; 3])> = Vec::new();
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || t[0].starts_with('#') {
                continue;
            }
            let f = |i: usize| t[i].parse::<f32>().unwrap();
            match t[0] {
                "config" => {
                    w = t[1].parse().unwrap();
                    d = t[2].parse().unwrap();
                    cell = f(3);
                    cx = f(4);
                    cz = f(5);
                }
                "patch" => {
                    ox = f(1);
                    oz = f(2);
                    base = f(3);
                }
                "pos" => pos.push((t[1].parse().unwrap(), [f(2), f(3), f(4)])),
                "nrm" => nrm.push((t[1].parse().unwrap(), [f(2), f(3), f(4)])),
                "uv" => uv.push((t[1].parse().unwrap(), [f(2), f(3)])),
                "idx" => idx.push((
                    t[1].parse().unwrap(),
                    [t[2].parse().unwrap(), t[3].parse().unwrap(), t[4].parse().unwrap()],
                )),
                other => panic!("unknown terrain patch record {other}"),
            }
        }
        let heights: Vec<f32> = (0..w * d)
            .map(|i| ((i as u32 * 37) % 101) as f32 * 0.25)
            .collect();
        let tf = Heightfield::new(0.0, 0.0, cell, w as u32, d as u32, heights).unwrap();
        let p = build_terrain_patch(&tf, &LevelData::default(), [cx, cz]);
        assert!((p.positions[0][0] - ox).abs() <= 1e-3, "origin x {} vs {ox}", p.positions[0][0]);
        assert!((p.positions[0][1] - base).abs() <= 1e-3, "base {} vs {base}", p.positions[0][1]);
        assert!((p.positions[0][2] - oz).abs() <= 1e-3, "origin z {} vs {oz}", p.positions[0][2]);
        for (i, want) in &pos {
            for k in 0..3 {
                assert!(
                    (p.positions[*i][k] - want[k]).abs() <= 1e-3,
                    "pos[{i}][{k}] {} vs {}",
                    p.positions[*i][k],
                    want[k]
                );
            }
        }
        for (i, want) in &nrm {
            for k in 0..3 {
                assert!(
                    (p.normals[*i][k] - want[k]).abs() <= 1e-5,
                    "nrm[{i}][{k}] {} vs {}",
                    p.normals[*i][k],
                    want[k]
                );
            }
        }
        for (i, want) in &uv {
            for k in 0..2 {
                assert!(
                    (p.uvs[*i][k] - want[k]).abs() <= 1e-3,
                    "uv[{i}][{k}] {} vs {}",
                    p.uvs[*i][k],
                    want[k]
                );
            }
        }
        for (i, want) in &idx {
            let iz = (*i / 257).min(255);
            let ix = (*i % 257).min(255);
            let off = (iz * 256 + ix) * 6;
            for c in 0..3 {
                assert_eq!(p.indices[off + c], want[c], "idx[{i}] component {c}");
            }
        }
    }

    fn screen_from_name(name: &str) -> FrontendScreen {
        match name {
            "Loading" => FrontendScreen::Loading,
            "Main" => FrontendScreen::Main,
            "SinglePlayer" => FrontendScreen::SinglePlayer,
            "Profile" => FrontendScreen::Profile,
            "Load" => FrontendScreen::Load,
            "Settings" => FrontendScreen::Settings,
            "Credits" => FrontendScreen::Credits,
            "Pause" => FrontendScreen::Pause,
            "Shutdown" => FrontendScreen::Shutdown,
            other => panic!("unknown screen {other}"),
        }
    }

    #[test]
    fn frontend_matches_python_oracle() {
        // Independent differential: tools/frontend_oracle.py
        // reimplements the menu/settings logic in float64 from the
        // spec (see its docstring). Regenerate with
        // `python3 tools/frontend_oracle.py`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../analysis/fixtures/frontend_oracle.txt");
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("frontend fixture {}: {e}", path.display()));
        let close = |got: f32, want: f32, ctx: &str| {
            assert!(
                (got - want).abs() <= 1e-6 * want.abs().max(1.0),
                "{ctx}: {got} vs {want}"
            );
        };
        let mut checked = 0usize;
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            if t.is_empty() || t[0].starts_with('#') {
                continue;
            }
            match t[0] {
                "adjust" => {
                    let n: usize = t[1].parse().unwrap();
                    let mut s = Settings::default();
                    for a in &t[2..2 + n] {
                        let action = match *a {
                            "fovup" => SettingAction::FovUp,
                            "fovdown" => SettingAction::FovDown,
                            "senseup" => SettingAction::SenseUp,
                            "sensedown" => SettingAction::SenseDown,
                            "volup" => SettingAction::VolumeUp,
                            "voldown" => SettingAction::VolumeDown,
                            "shadows" => SettingAction::ShadowsToggle,
                            other => panic!("adjust action {other}"),
                        };
                        s.adjust(action);
                    }
                    let v: Vec<f32> = t[2 + n..].iter().map(|x| x.parse().unwrap()).collect();
                    close(s.fov_deg, v[0], "adjust fov");
                    close(s.sensitivity, v[1], "adjust sens");
                    close(s.volume, v[2], "adjust vol");
                    assert_eq!(s.shadows, v[3] != 0.0, "adjust shadows");
                    checked += 1;
                }
                "clamp" => {
                    let v: Vec<f32> = t[1..].iter().map(|x| x.parse().unwrap()).collect();
                    let s = Settings {
                        fov_deg: v[0],
                        sensitivity: v[1],
                        volume: v[2],
                        ..Settings::default()
                    }
                    .normalized();
                    close(s.fov_deg, v[3], "clamp fov");
                    close(s.sensitivity, v[4], "clamp sens");
                    close(s.volume, v[5], "clamp vol");
                    checked += 1;
                }
                "parse" => {
                    let text = t[1].replace('~', " ").replace('|', "\n");
                    let s = settings_from_text(&text);
                    let v: Vec<f32> = t[2..].iter().map(|x| x.parse().unwrap()).collect();
                    close(s.fov_deg, v[0], "parse fov");
                    close(s.sensitivity, v[1], "parse sens");
                    close(s.volume, v[2], "parse vol");
                    assert_eq!(s.shadows, v[3] != 0.0, "parse shadows ({text})");
                    checked += 1;
                }
                "canon" => {
                    let v: Vec<f32> = t[1..4].iter().map(|x| x.parse().unwrap()).collect();
                    let shadows = t[4] != "0";
                    let want = t[5].replace('~', " ");
                    let s = Settings {
                        fov_deg: v[0],
                        sensitivity: v[1],
                        volume: v[2],
                        shadows,
                        ..Settings::default()
                    };
                    let got = settings_to_text(&s);
                    let got = got.trim_end_matches('\n').replace('\n', "|");
                    assert_eq!(got, want, "canonical settings text");
                    checked += 1;
                }
                "screen" => {
                    let cur = screen_from_name(t[1]);
                    let got = synced_screen(cur, t[2] == "1", t[3] == "1", t[4] == "1");
                    assert_eq!(format!("{got:?}"), t[5], "screen sync {}", t[1]);
                    checked += 1;
                }
                "move" => {
                    let got = menu_move(t[1].parse().unwrap(), t[2].parse().unwrap(), t[3] == "1");
                    assert_eq!(got, t[4].parse::<usize>().unwrap());
                    checked += 1;
                }
                "items" => {
                    let screen = screen_from_name(t[1]);
                    let its = menu_items_for(screen, t[2] == "1");
                    let got: Vec<String> = its.iter().map(|i| format!("{i:?}")).collect();
                    let want: Vec<String> = if t[3] == "none" {
                        vec![]
                    } else {
                        t[3..].iter().map(|s| s.to_string()).collect()
                    };
                    assert_eq!(got, want, "items {} {}", t[1], t[2]);
                    checked += 1;
                }
                "latest" => {
                    let slots: Vec<SlotInfo> = if t[1] == "none" {
                        vec![]
                    } else {
                        t[1..t.len() - 1]
                            .iter()
                            .map(|s| {
                                let (slot, tick) = s.split_once(':').unwrap();
                                SlotInfo {
                                    slot: slot.parse().unwrap(),
                                    tick: if tick == "corrupt" {
                                        None
                                    } else {
                                        Some(tick.parse().unwrap())
                                    },
                                    scene_id: None,
                                }
                            })
                            .collect()
                    };
                    let exp = t[t.len() - 1];
                    match (latest_populated_slot(&slots), exp) {
                        (Some(g), e) => assert_eq!(g.to_string(), e, "latest"),
                        (None, "none") => {}
                        (n, e) => panic!("latest {n:?} vs {e}"),
                    }
                    checked += 1;
                }
                "script" => {
                    let text = if t[1] == "empty" {
                        String::new()
                    } else {
                        t[1].replace('~', " ")
                    };
                    let got: Vec<String> = parse_frontend_script(&text)
                        .iter()
                        .filter_map(|t| t.key)
                        .map(|k| format!("{k:?}"))
                        .collect();
                    let want: Vec<String> = if t[2] == "none" {
                        vec![]
                    } else {
                        t[2..].iter().map(|s| s.to_string()).collect()
                    };
                    assert_eq!(got, want, "script {}", t[1]);
                    checked += 1;
                }
                "hud" => {
                    let health: f32 = t[1].parse().unwrap();
                    let max: f32 = t[2].parse().unwrap();
                    let med: u32 = t[3].parse().unwrap();
                    let gre: u32 = t[4].parse().unwrap();
                    let dash: u64 = t[5].parse().unwrap();
                    let surge: u64 = t[6].parse().unwrap();
                    let vehicle = if t[7] == "none" {
                        String::new()
                    } else {
                        t[7].replace('~', " ")
                    };
                    let want = t[8].replace('~', " ");
                    assert_eq!(hud_line(health, max, med, gre, dash, surge, &vehicle), want, "hud");
                    checked += 1;
                }
                "input" => {
                    let f = |i: usize| t[i].parse::<f32>().unwrap();
                    let eq = EquipmentKeys {
                        medkit: t[9] == "1",
                        grenade: t[10] == "1",
                        dash: t[11] == "1",
                        surge: t[12] == "1",
                        throttle: f(13),
                        steer: f(14),
                        brake: t[15] == "1",
                        enter_vehicle: t[16] == "1",
                        exit_vehicle: t[17] == "1",
                        fire: t[5] == "1",
                        aim: CoreVec3::new(f(6), f(7), f(8)),
                    };
                    let fr = build_input_frame(CoreVec3::new(f(1), f(2), f(3)), t[4] == "1", eq);
                    let bit = |b: bool| if b { 1.0 } else { 0.0 };
                    let got = [
                        fr.accel.x, fr.accel.y, fr.accel.z, bit(fr.jump), fr.damage,
                        bit(fr.fire), fr.aim.x, fr.aim.y, fr.aim.z, bit(fr.use_medkit),
                        bit(fr.throw_grenade), bit(fr.dash), bit(fr.surge),
                        fr.vehicle_throttle, fr.vehicle_steer, bit(fr.vehicle_brake),
                        bit(fr.enter_vehicle), bit(fr.exit_vehicle),
                    ];
                    let want: Vec<f32> = t[18..].iter().map(|x| x.parse().unwrap()).collect();
                    assert_eq!(want.len(), 18, "input record width");
                    for k in 0..18 {
                        close(got[k], want[k], "input frame");
                    }
                    checked += 1;
                }
                other => panic!("unknown frontend record {other}"),
            }
        }
        assert!(checked > 50, "frontend oracle records checked: {checked}");
    }

    #[test]
    fn collision_proxy_material_detection() {
        assert!(brush_is_collision_proxy(
            "Materials/special/collision_proxy_nomaterialset"
        ));
        assert!(brush_is_collision_proxy("COLLISION_PROXY"));
        assert!(!brush_is_collision_proxy("Materials/terrain/rock"));
        assert!(!brush_is_collision_proxy(""));
    }

    #[test]
    fn layer_solid_placements_match_brushes() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        if !base.join("Levels/island/Layers").exists() {
            eprintln!("skipping: island layers absent");
            return;
        }
        let placements = load_solid_placements(&base);
        assert!(placements.len() >= 100, "solids {}", placements.len());
        // Every placement has a finite world position and unit rotation.
        for p in &placements {
            assert!(p.pos.iter().all(|v| v.is_finite()));
            let n = p.rot.iter().map(|v| v * v).sum::<f32>();
            assert!((n - 1.0).abs() < 1e-3, "quat norm {n} for {}", p.name);
        }
        // The known Crouch_solid GUID is placed.
        assert!(placements.iter().any(|p| p.guid == "a3bbd61d-e70e-4e2a-aa39-29bf0295190d"));
        // Layer materials are parsed; the spawn solid (Solid78) is a
        // collision proxy (not rendered), pinned by name + material.
        let proxies = placements
            .iter()
            .filter(|p| brush_is_collision_proxy(&p.material))
            .count();
        assert!(proxies > 0, "collision-proxy solids present: {proxies}");
        assert!(
            placements
                .iter()
                .any(|p| p.name == "Solid78" && brush_is_collision_proxy(&p.material)),
            "spawn Solid78 is a parsed collision proxy"
        );
    }

    #[test]
    fn mission_flow_executes_and_drives_objective_text() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        if !base.join("Levels/island/level.pak").exists() {
            eprintln!("skipping: game assets absent");
            return;
        }
        let mut flow = load_mission_flow(&base).expect("mission flow");
        assert!(
            flow.runtime.entity_world().entities().len() > 3000,
            "mission entity world populated: {}",
            flow.runtime.entity_world().entities().len()
        );
        // Real AreaTrigger linkage: node GUID {8B4ECFDC-8714-46E7-...}
        // resolves to the "Save05" AreaTrigger entity (id 2528).
        let save05 = flow
            .runtime
            .entity_world()
            .resolve_guid("{8B4ECFDC-8714-46E7-A95D-DCE1B11C7D11}")
            .expect("Save05 resolves by GUID");
        assert_eq!((save05.id, save05.name.as_str()), (2528, "Save05"));
        // Spatial areas parsed from the same mission text.
        assert!(flow.runtime.areas().len() >= 170, "areas: {}", flow.runtime.areas().len());
        assert!(
            flow.runtime.areas().iter().any(|a| a.name == "Strength_jump2" && a.points.len() >= 3),
            "Strength_jump2 shape with polygon"
        );
        let tok = flow.objective_token.clone().expect("objective token");
        // The trigger executed at load: the token equals the Set node's Value.
        let graph = flow.graph.clone().expect("triggered graph");
        let set_value = graph
            .nodes
            .iter()
            .find(|n| n.class == "Mission:SetGameToken" && n.input("gametoken_Token") == Some(tok.as_str()))
            .and_then(|n| n.input("Value"))
            .expect("set node value")
            .to_string();
        assert_eq!(flow.runtime.token(&tok), Some(set_value.as_str()));
        let text = flow.objective_text();
        assert!(text.starts_with("Objective: ") && text.contains('='), "{text}");
        // Further stepping is stable (no pending work changes it back).
        for _ in 0..4 {
            step_mission_flow_once(&mut flow);
        }
        assert_eq!(flow.runtime.token(&tok), Some(set_value.as_str()));
    }

    fn step_mission_flow_once(f: &mut MissionFlow) {
        if let Some(g) = &f.graph {
            f.runtime.step(g);
        }
    }

    #[test]
    fn static_object_transform_matches_record_bbox() {
        // Differential for the type-1 affine convention: the
        // model geometry transformed by `static_object_transform`
        // (row-vector convention) must reproduce the record's
        // world bbox far better than the transposed convention.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extracted/game/Game");
        let level_pak_path = base.join("Levels/island/level.pak");
        if !level_pak_path.exists() {
            eprintln!("skipping static-object bbox differential: extracted game absent");
            return;
        }
        let level_pak = cryoxide_core::pak::PakArchive::open_file(&level_pak_path).unwrap();
        let data = level_pak.extract("terrain/heightmap.dat").unwrap();
        let sections = cryoxide_core::heightmap::parse_heightmap_sections(&data).unwrap();
        let end = cryoxide_core::heightmap::after_b_stream_end(&data, sections.after_b_offset);
        let statics = cryoxide_core::heightmap::vegetation_static_objects(&data[end..]).unwrap();
        let objects = cryoxide_core::pak::PakArchive::open_file(&base.join("Objects.pak")).unwrap();
        let index: std::collections::HashMap<String, String> = objects
            .entries()
            .iter()
            .map(|e| (e.name.to_lowercase(), e.name.clone()))
            .collect();
        let mut resolver = prop_materials::PropMaterialResolver::new(&base);
        // Bevy->CE inverse map for bbox comparison.
        let to_ce = |v: Vec3| [v.x, -v.z, v.y];
        let bbox_err = |geom: &VegGeom, o: &cryoxide_core::heightmap::VegStaticObject, transpose: bool| -> f32 {
            let (quat, t) = if transpose {
                let l = |r: [f32; 3]| Vec3::new(r[0], r[2], -r[1]);
                let m = Mat3::from_cols(
                    Vec3::new(l(o.rotation_rows[0]).x, l(o.rotation_rows[1]).x, l(o.rotation_rows[2]).x),
                    Vec3::new(l(o.rotation_rows[0]).y, l(o.rotation_rows[1]).y, l(o.rotation_rows[2]).y),
                    Vec3::new(l(o.rotation_rows[0]).z, l(o.rotation_rows[1]).z, l(o.rotation_rows[2]).z),
                );
                (Quat::from_mat3(&m), Vec3::new(o.position[0], o.position[2], -o.position[1]))
            } else {
                static_object_transform(o, 0.0)
            };
            let mut mn = [f32::MAX; 3];
            let mut mx = [f32::MIN; 3];
            for v in &geom.positions {
                let w = to_ce(quat * (Vec3::new(v[0], v[1], v[2]) * o.scale) + t);
                for i in 0..3 {
                    mn[i] = mn[i].min(w[i]);
                    mx[i] = mx[i].max(w[i]);
                }
            }
            let mut err = 0f32;
            for i in 0..3 {
                err = err.max((mn[i] - o.bbox_min[i]).abs());
                err = err.max((mx[i] - o.bbox_max[i]).abs());
            }
            err
        };
        let mut tried = 0usize;
        let mut best: Option<(f32, f32)> = None;
        let mut seen_models = std::collections::HashSet::new();
        for o in &statics {
            if tried >= 6 {
                break;
            }
            if o.model_idx < 0 || !seen_models.insert(o.model_idx) {
                continue;
            }
            let Some(arec) = sections.a_records.get(o.model_idx as usize) else { continue };
            let Some(actual) = index.get(&arec.name.to_lowercase()) else { continue };
            let Some((geom, _)) = load_vegetation_model(&objects, &mut resolver, actual.as_str()) else { continue };
            if geom.positions.is_empty() {
                continue;
            }
            tried += 1;
            let ea = bbox_err(&geom, o, false);
            let eb = bbox_err(&geom, o, true);
            let diag = (0..3).map(|i| o.bbox_max[i] - o.bbox_min[i]).fold(0f32, |a, x| a + x * x).sqrt();
            eprintln!("model {} record bbox err: row-vector={:.3} transposed={:.3} diag={:.1}", arec.name, ea, eb, diag);
            if best.is_none() || ea < best.unwrap().0 {
                best = Some((ea, eb));
            }
            let _ = diag;
        }
        let (ea, eb) = best.expect("at least one loadable static-object model");
        assert!(ea < eb, "row-vector convention must beat transposed: {ea} vs {eb}");
        assert!(ea < 5.0, "transformed bbox within 5m of record bbox: {ea}");
    }

    #[test]
    fn strip_ribbon_matches_entry_strip() {
        use cryoxide_core::heightmap::VegStripPatch;
        use std::collections::BTreeSet;
        let to_bevy = |e: [f32; 3]| Vec3::new(e[0], e[2] + 0.05, -e[1]);
        let tri_area = |a: Vec3, b: Vec3, c: Vec3| (b - a).cross(c - a).length() * 0.5;
        let tri_key = |a: Vec3, b: Vec3, c: Vec3| {
            // Bit-pattern keys: exact copies in the file must
            // match bit-for-bit through the Bevy conversion.
            let bits = |v: Vec3| v.to_array().map(f32::to_bits);
            let mut v = [bits(a), bits(b), bits(c)];
            v.sort();
            v
        };
        // Synthetic stream with the editor dup-section pattern:
        // S0,S1,S1,S2,S2 (S0 not duplicated, last not duplicated).
        let sec = |x: f32, y: f32| [[x, y, 100.0], [x + 10.0, y, 100.0]];
        let s0 = sec(0.0, 0.0);
        let s1 = sec(2.0, -10.0);
        let s2 = sec(4.0, -20.0);
        let entries: Vec<[f32; 3]> = [s0, s1, s1, s2, s2].into_iter().flatten().collect();
        let strip = VegStripPatch {
            bbox_min: [0.0; 3],
            bbox_max: [0.0; 3],
            field32: 0.0,
            flags36: 0,
            byte40: 35,
            byte41: 100,
            word43: 7,
            matrix47: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            position: [0.0; 3],
            material_idx: 19,
            field99: 1.0,
            field103: 0.5,
            tail111: [0.0; 11],
            entries: entries.clone(),
        };
        let (mesh, n) = build_strip_mesh(std::slice::from_ref(&strip), [0.0, 0.0], 0.0, 19);
        assert_eq!(n, 2, "two ribbon quads from three unique sections");
        // Expected: non-degenerate strip triangles over raw stream.
        let bev: Vec<Vec3> = entries.iter().map(|e| to_bevy(*e)).collect();
        let mut expected = BTreeSet::new();
        for w in bev.windows(3) {
            if tri_area(w[0], w[1], w[2]) > 1e-6 {
                expected.insert(tri_key(w[0], w[1], w[2]));
            }
        }
        let mut got = BTreeSet::new();
        for t in mesh.indices.chunks_exact(3) {
            let p: Vec<Vec3> = t.iter().map(|&i| Vec3::from_array(mesh.positions[i as usize])).collect();
            assert!(tri_area(p[0], p[1], p[2]) > 1e-6, "no degenerate ribbon triangles");
            got.insert(tri_key(p[0], p[1], p[2]));
        }
        assert_eq!(got, expected, "ribbon triangles == non-degenerate entry-strip triangles");

        // Real island: every strip ribbons to uniqueSections-1
        // quads with vertices drawn from its own entries.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extracted/game/Game");
        let level_pak_path = base.join("Levels/island/level.pak");
        if !level_pak_path.exists() {
            eprintln!("skipping real strip differential: extracted game absent");
            return;
        }
        let level_pak = cryoxide_core::pak::PakArchive::open_file(&level_pak_path).unwrap();
        let data = level_pak.extract("terrain/heightmap.dat").unwrap();
        let sections = cryoxide_core::heightmap::parse_heightmap_sections(&data).unwrap();
        let end = cryoxide_core::heightmap::after_b_stream_end(&data, sections.after_b_offset);
        let strips = cryoxide_core::heightmap::vegetation_strip_patches(&data[end..]).unwrap();
        assert_eq!(strips.len(), 24);
        let mut total_quads = 0usize;
        for s in &strips {
            let mut uniq = 0usize;
            let mut prev: Option<([f32; 3], [f32; 3])> = None;
            for pair in s.entries.chunks_exact(2) {
                let sec = (pair[0], pair[1]);
                if prev != Some(sec) {
                    uniq += 1;
                    prev = Some(sec);
                }
            }
            let centre = [s.position[0], -s.position[1]];
            let (m, n) = build_strip_mesh(std::slice::from_ref(s), centre, 0.0, s.material_idx);
            assert_eq!(n, uniq - 1, "strip at {:?} ribbons fully", s.position);
            total_quads += n;
            let entry_set: BTreeSet<[u32; 3]> =
                s.entries.iter().map(|e| to_bevy(*e).to_array().map(f32::to_bits)).collect();
            assert!(
                m.positions.iter().all(|p| entry_set.contains(&p.map(f32::to_bits))),
                "ribbon verts come from entries"
            );
            for t in m.indices.chunks_exact(3) {
                let p: Vec<Vec3> = t.iter().map(|&i| Vec3::from_array(m.positions[i as usize])).collect();
                assert!(tri_area(p[0], p[1], p[2]) > 1e-6);
            }
        }
        assert_eq!(total_quads, 244, "20 strips x 10 quads + 4 strips x 11 quads");
    }

    #[test]
    fn field32_model_diag() {
        // Type-2 field32 formula (verified island-wide):
        //   field32 = 0.155 * byte40 * scale * S1tail6 * CGFheaderBboxDiag
        // where S1tail6 is the f32 at S1 record tail+24 (values
        // 0.2..2.0 acting as a per-type view-distance multiplier;
        // implied diag / header diag = tail6 * 31/60 exactly).
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extracted/game/Game");
        let level_pak_path = base.join("Levels/island/level.pak");
        if !level_pak_path.exists() {
            eprintln!("skipping field32 model-diag differential: extracted game absent");
            return;
        }
        let level_pak = cryoxide_core::pak::PakArchive::open_file(&level_pak_path).unwrap();
        let data = level_pak.extract("terrain/heightmap.dat").unwrap();
        let sections = cryoxide_core::heightmap::parse_heightmap_sections(&data).unwrap();
        let end = cryoxide_core::heightmap::after_b_stream_end(&data, sections.after_b_offset);
        let insts = cryoxide_core::heightmap::vegetation_octree_instances(&data[end..]).unwrap();
        let objects = cryoxide_core::pak::PakArchive::open_file(&base.join("Objects.pak")).unwrap();
        let index: std::collections::HashMap<String, String> = objects
            .entries()
            .iter()
            .map(|e| (e.name.to_lowercase(), e.name.clone()))
            .collect();
        let diag3 = |a: [f32; 3], b: [f32; 3]| {
            ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
        };
        let mut implied: std::collections::HashMap<u8, Vec<f32>> = std::collections::HashMap::new();
        for i in &insts {
            if i.scale > 0.0 && i.byte40 > 0 {
                implied.entry(i.type_idx).or_default().push(i.field32 / (0.3 * i.byte40 as f32 * i.scale));
            }
        }
        let mut checked = 0usize;
        for (ty, vals) in implied.iter() {
            let Some(rec) = sections.s1.get(*ty as usize) else { continue };
            if rec.name.is_empty() {
                continue;
            }
            let Some(actual) = index.get(&rec.name.to_lowercase()) else { continue };
            let Ok(cgf_bytes) = objects.extract(actual) else { continue };
            let Ok(cgf) = cryoxide_core::cgf::parse_cgf(&cgf_bytes) else { continue };
            let Some(hdr) = cgf.bounding_box(&cgf_bytes).ok().flatten().map(|(a, b)| diag3(a, b)) else {
                continue;
            };
            if hdr <= 0.0 {
                continue;
            }
            let Some(t6b) = rec.tail_bytes.get(24..28) else { continue };
            let tail6 = f32::from_le_bytes([t6b[0], t6b[1], t6b[2], t6b[3]]);
            // Implied diag (median over instances) must match
            // headerDiag * tail6 * 31/60 to float rounding.
            let mut sor = vals.clone();
            sor.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let med = sor[sor.len() / 2];
            let pred = hdr * tail6 * (31.0 / 60.0);
            assert!(
                (med - pred).abs() <= pred * 1e-4 + 1e-4,
                "type {ty} implied diag {med} pred {pred} (tail6 {tail6})"
            );
            checked += 1;
        }
        assert!(checked >= 70, "formula verified on >=70 types, got {checked}");
    }

    #[test]
    fn stream_layer_builders_filter_by_patch_and_recenter() {
        use cryoxide_core::heightmap::{VegDecal, VegStaticObject, VegStripPatch};
        // Type-9 decals: one in-patch (byte 7), one far (byte 7),
        // one in-patch wrong byte. Bevy centre = [x, -y_ce].
        let decal = |center: [f32; 3], byte: u8| VegDecal {
            center,
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            half: [2.0, 3.0],
            material_byte: byte,
            material_word: byte as u32,
        };
        let decals = vec![
            decal([100.0, -100.0, 50.0], 7),
            decal([5000.0, 0.0, 50.0], 7),
            decal([50.0, 50.0, 50.0], 9),
        ];
        let (m, n) = build_decal_mesh(&decals, [0.0, 0.0], 10.0, 7);
        assert_eq!(n, 1);
        assert_eq!(m.positions.len(), 4);
        assert!(m.positions.iter().all(|p| (p[1] - 40.0).abs() < 6.0), "shift applied: {:?}", m.positions[0]);
        let (m2, n2) = build_decal_mesh(&decals, [5000.0, 0.0], 10.0, 7);
        assert_eq!(n2, 1, "recenter picks up the far decal");
        assert!((m2.positions[0][0] - 5000.0).abs() < 3.0);
        let (_, n3) = build_decal_mesh(&decals, [0.0, 0.0], 0.0, 9);
        assert_eq!(n3, 1);

        // Type-1 statics: identity rotation, scale 2.
        let stat = |position: [f32; 3], model_idx: i32, material_idx: i32| VegStaticObject {
            bbox_min: position,
            bbox_max: position,
            position,
            rotation_rows: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            scale: 2.0,
            field32: 0.0,
            flags36: 0,
            byte40: 0,
            byte41: 0,
            material_idx,
            model_idx,
            field123: 0,
            byte131: 0,
        };
        let geom = VegGeom {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            indices: vec![0, 1, 2],
        };
        let statics = vec![
            stat([10.0, -20.0, 30.0], 1, 2),
            stat([5000.0, 0.0, 30.0], 1, 2),
            stat([10.0, 0.0, 30.0], 9, 2),
        ];
        let (m, n) = build_static_object_mesh(&statics, &geom, [0.0, 0.0], 0.0, 1, 2);
        assert_eq!(n, 1);
        assert_eq!(m.positions.len(), 3);
        let (m2, n2) = build_static_object_mesh(&statics, &geom, [5000.0, 0.0], 0.0, 1, 2);
        assert_eq!(n2, 1, "recenter picks up the far static");
        assert!((m2.positions[0][0] - 5000.0).abs() < 0.01);
        let (_, n3) = build_static_object_mesh(&statics, &geom, [0.0, 0.0], 0.0, 9, 2);
        assert_eq!(n3, 1);

        // Type-12 strips: entries in/out of patch, two materials.
        let strip = |material_idx: i32, entries: Vec<[f32; 3]>| VegStripPatch {
            bbox_min: [0.0; 3],
            bbox_max: [0.0; 3],
            field32: 0.0,
            flags36: 0,
            byte40: 35,
            byte41: 100,
            word43: 0,
            matrix47: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]],
            position: [0.0; 3],
            material_idx,
            field99: 1.0,
            field103: 0.5,
            tail111: [0.0; 11],
            entries,
        };
        // Ribbon: strip 19 = sections S0,S0(dup),S1,S1(dup) near
        // origin + a far strip at x=9000; strip 3 near origin.
        let strips = vec![
            strip(
                19,
                vec![
                    [0.0, 0.0, 100.0], [10.0, 0.0, 100.0],
                    [0.0, 0.0, 100.0], [10.0, 0.0, 100.0],
                    [0.0, -10.0, 100.0], [10.0, -10.0, 100.0],
                    [0.0, -10.0, 100.0], [10.0, -10.0, 100.0],
                ],
            ),
            strip(
                19,
                vec![
                    [9000.0, 0.0, 100.0], [9010.0, 0.0, 100.0],
                    [9000.0, -10.0, 100.0], [9010.0, -10.0, 100.0],
                ],
            ),
            strip(
                3,
                vec![
                    [20.0, 0.0, 100.0], [30.0, 0.0, 100.0],
                    [20.0, -10.0, 100.0], [30.0, -10.0, 100.0],
                ],
            ),
        ];
        let (m, n) = build_strip_mesh(&strips, [0.0, 0.0], 0.0, 19);
        assert_eq!(n, 1, "one ribbon quad (dup sections collapse)");
        assert_eq!(m.positions.len(), 4);
        assert!(m.positions.iter().all(|p| (0.0..=10.0).contains(&p[0])));
        let (m2, n2) = build_strip_mesh(&strips, [9005.0, 0.0], 0.0, 19);
        assert_eq!(n2, 1, "recenter picks up the far strip ribbon");
        assert!(m2.positions.iter().all(|p| p[0] > 8000.0));
        let (_, n3) = build_strip_mesh(&strips, [0.0, 0.0], 0.0, 3);
        assert_eq!(n3, 1);
    }

    #[test]
    fn terrain_patch_snaps_and_covers_centre() {
        // Flat synthetic terrain: patch is 257x257@8m snapped to
        // the 8m grid; sub-grid centre offsets snap identically.
        let tf = Heightfield::new(0.0, 0.0, 2.0, 512, 512, vec![3.0; 512 * 512]).unwrap();
        let level = LevelData::default();
        let a = build_terrain_patch(&tf, &level, [1000.0, 2000.0]);
        let b = build_terrain_patch(&tf, &level, [1003.0, 2007.0]);
        assert_eq!(a, b, "sub-grid centre offsets snap to the same patch");
        assert_eq!(a.positions.len(), 257 * 257 + level.boxes.len() * 24);
        let c = build_terrain_patch(&tf, &level, [3000.0, 2000.0]);
        assert_ne!(a.positions[0], c.positions[0]);
        // Grid vertices come first (boxes appended after): the
        // first vertex is the snapped patch corner.
        let corner = c.positions[0];
        assert!(corner[0] >= 3000.0 - 1024.0 - 8.0 && corner[0] <= 3000.0 - 1024.0 + 8.0, "corner x {}", corner[0]);
        let last_grid = c.positions[257 * 257 - 1];
        assert!(last_grid[0] <= 3000.0 + 1024.0 + 8.0, "far corner x {}", last_grid[0]);
    }

    #[test]
    fn scene_populate_round_trip_carries_player_state() {
        use cryoxide_core::math::Aabb as CAabb;
        // Synthetic flat terrain + one-box level (no assets needed:
        // island brush colliders resolve to zero under /nonexistent).
        let tf = Heightfield::new(0.0, 0.0, 2.0, 32, 32, vec![0.0; 32 * 32]).unwrap();
        let level = LevelData {
            spawn: CoreVec3::new(0.0, 1.0, 6.0),
            boxes: vec![level::LevelBox {
                aabb: CAabb::new(CoreVec3::new(-3.0, 0.2, -2.0), CoreVec3::new(0.0, 2.2, 1.0)),
                rgb: (10, 20, 30),
            }],
        };
        let cfg = cryoxide_core::config::EngineConfig::default();
        // Island populate with default carry.
        let mut sim_a = SimWorld(cryoxide_core::sim::Simulation::new(cfg.clone()));
        sim_a.0.set_terrain(tf.clone());
        let carry0 = CarryState { health: 100.0, medkits: 2, grenades: 2 };
        let (pid_a, veg_a) = populate_scene_sim(
            &mut sim_a, SceneKind::Island, &level, &tf, level.spawn, 0.0,
            std::path::Path::new("/nonexistent"), f32::NEG_INFINITY, &carry0,
        );
        assert_eq!(veg_a.len(), 3);
        assert_eq!(sim_a.0.vegetation().len(), 3);
        assert_eq!(sim_a.0.vehicles().len(), 1);
        assert!(sim_a.0.colliders().len() >= 1, "level box collider registered");
        // Simulate damage + pickup use, then carry into the demo scene.
        // (Medkit heals on use; damage first so the carry health is
        // below max and the medkit count drops 2 -> 1.)
        sim_a.0.apply_damage(pid_a, 80.0).unwrap();
        assert!(sim_a.0.use_item(pid_a, ItemKind::Medkit, CoreVec3::ZERO).is_ok());
        let carry = CarryState::from_sim(&sim_a.0, pid_a);
        // 100 - 80 damage + 50 medkit heal = 70.
        assert_eq!(carry.health, 70.0);
        assert_eq!(carry.medkits, 1);
        assert_eq!(carry.grenades, 2);
        let mut sim_b = SimWorld(cryoxide_core::sim::Simulation::new(cfg));
        sim_b.0.set_terrain(tf.clone());
        let (pid_b, veg_b) = populate_scene_sim(
            &mut sim_b, SceneKind::Demo, &level, &tf, level.spawn, 0.0,
            std::path::Path::new("/nonexistent"), f32::NEG_INFINITY, &carry,
        );
        let eb = sim_b.0.entity(pid_b).expect("player in demo scene");
        assert_eq!(eb.health, 70.0);
        assert_eq!(eb.position, level.spawn);
        assert_eq!(sim_b.0.item_count(pid_b, ItemKind::Medkit).unwrap(), 1);
        assert_eq!(sim_b.0.item_count(pid_b, ItemKind::Grenade).unwrap(), 2);
        assert_eq!(veg_b.len(), 3);
        assert_eq!(sim_b.0.vehicles().len(), 1);
    }

    #[test]
    fn dynamic_geometry_covers_agents_vehicles_and_characters() {
        use cryoxide_core::math::Vec3 as V;
        use cryoxide_core::vehicle::VehicleConfig;
        let cfg = cryoxide_core::config::EngineConfig::default();
        let mut sim = cryoxide_core::sim::Simulation::new(cfg);
        assert!(build_dynamic_mesh(None, None, None, &sim, None, &mut Default::default(), 0.0).is_empty());
        let id = sim.spawn(V::new(1.0, 0.0, 1.0), 100.0).unwrap();
        sim.add_ai_agent(id, enemy_config(vec![]), V::new(1.0, 0.0, 0.0)).unwrap();
        sim.spawn_vehicle(V::new(5.0, 0.0, 5.0), 0.0, VehicleConfig::default()).unwrap();
        let data = build_dynamic_mesh(None, None, None, &sim, None, &mut Default::default(), 0.0);
        // One agent box + vehicle (body+cabin+4 wheels = 6 boxes):
        // 24 vertices / 36 indices per box.
        assert_eq!(data.positions.len(), 24 + 6 * 24);
        assert_eq!(data.indices.len(), 36 + 6 * 36);
        sim.spawn_pickup(V::new(2.0, 0.5, 2.0), cryoxide_core::combat::PickupKind::Health, 25.0, 0.6).unwrap();
        sim.spawn_vegetation(cryoxide_core::sim::VegetationKind::Bush, V::new(3.0, 0.0, 3.0), 0.8, 10.0).unwrap();
        sim.spawn_body(V::new(4.0, 1.0, 4.0), V::ZERO, 0.4, 1.0, 0.6, 0.9).unwrap();
        sim.add_water_region(cryoxide_core::math::Aabb::new(V::new(3.0, 0.0, 6.0), V::new(7.0, 1.2, 10.0))).unwrap();
        let data2 = build_dynamic_mesh(None, None, None, &sim, None, &mut Default::default(), 0.0);
        // Presentation is a pure function of sim state (incl. anim bob).
        assert_eq!(build_dynamic_mesh(None, None, None, &sim, None, &mut Default::default(), 0.0), data2);
        // Vegetation no longer joins the dynamic box mesh (dedicated
        // per-instance entities); pickup + body boxes remain.
        assert_eq!(data2.positions.len(), 24 + 6 * 24 + 24 * 2, "pickup + body boxes");
        assert_eq!(data2.indices.len(), 36 + 6 * 36 + 2 * 36);
        assert!(data2.indices.iter().all(|&i| (i as usize) < data2.positions.len()));
        assert!(data2.positions.iter().all(|v| v.iter().all(|f| f.is_finite())));
        // Attribute streams stay parallel.
        assert_eq!(data2.normals.len(), data2.positions.len());
        assert_eq!(data2.uvs.len(), data2.positions.len());
        assert_eq!(data2.colors.len(), data2.positions.len());
        // Water is translucent (alpha < 1 in the vertex colors).
        let water = build_transparent_mesh(&sim, [0.0, 0.0, 0.0]);
        assert_eq!((water.positions.len(), water.indices.len()), (24, 36), "one water box");
        assert!(water.colors.iter().all(|c| c[3] > 0.0 && c[3] < 1.0));
        assert!(water.indices.iter().all(|&i| (i as usize) < water.positions.len()));
        // Far-to-near ordering: with a second nearer region, the far box's
        // vertices come first when viewed from the origin.
        sim.add_water_region(cryoxide_core::math::Aabb::new(V::new(0.0, 0.0, 0.0), V::new(1.0, 1.0, 1.0))).unwrap();
        let sorted = build_transparent_mesh(&sim, [0.0, 0.0, 0.0]);
        assert_eq!(sorted.positions.len(), 48);
        assert!(
            sorted.positions[0][2] > sorted.positions[24][2],
            "far box first: z0={} z24={}",
            sorted.positions[0][2],
            sorted.positions[24][2]
        );
        // Converts to a Bevy mesh with matching attributes.
        let mesh = data2.to_mesh();
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len(), data2.positions.len());
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap().len(), data2.positions.len());
    }

    #[test]
    fn world_geometry_includes_terrain_and_brushes() {
        let heights: Vec<f32> = (0..64 * 64).map(|i| ((i as f32) * 0.01).sin() * 3.0).collect();
        let tf = Heightfield::new(0.0, 0.0, 2.0, 64, 64, heights).unwrap();
        let level = LevelData::default();
        let nbox = level.boxes.len();
        let materials = WorldMaterials::fallback();
        let world = build_world_meshes(&tf, &level, std::path::Path::new("/nonexistent"), 0.0, &materials, [0.0, 0.0], 50.0);
        // Ocean quad at the requested water level, centred on the
        // patch centre, CCW seen from above (+Y triangle normals).
        assert_eq!(world.ocean.positions.len(), 4);
        assert_eq!(world.ocean.indices.len(), 6);
        assert!(world.ocean.positions.iter().all(|p| p[1] == 50.0));
        {
            let p: Vec<[f32; 3]> = world.ocean.indices.iter().map(|&i| world.ocean.positions[i as usize]).collect();
            let e1 = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
            let e2 = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
            let ny = e1[2] * e2[0] - e1[0] * e2[2];
            assert!(ny > 0.0, "ocean triangle faces +Y");
        }
        // Terrain grid + one 24-vertex/36-index cuboid per demo level box.
        assert_eq!(world.terrain.positions.len(), 257 * 257 + nbox * 24);
        assert_eq!(world.terrain.indices.len(), 256 * 256 * 6 + nbox * 36);
        assert!(world.terrain.positions.iter().all(|v| v.iter().all(|f| f.is_finite())));
        assert!(world.terrain.indices.iter().all(|&i| (i as usize) < world.terrain.positions.len()));
        assert_eq!(world.terrain.normals.len(), world.terrain.positions.len());
        assert_eq!(world.terrain.uvs.len(), world.terrain.positions.len());
        assert_eq!(world.terrain.colors.len(), world.terrain.positions.len());
        // Terrain converts to a mesh; synthetic ground boxes are indices only.
        let terrain_mesh = world.terrain.to_mesh();
        assert_eq!(
            terrain_mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len(),
            world.terrain.positions.len()
        );
        // With real assets the placed brushes add vertices and ranges.
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../extracted/game/Game");
        if base.join("Levels/island/level.pak").exists() {
            let real = load_world_materials(&base);
            // grid.mtl's diffuse is the editor `defaultnoUVs.dds`
            // placeholder ("No UV Map"), deliberately not bound: the
            // brush material is untextured (sentinel index).
            assert_eq!(real.brush, NO_TEXTURE, "placeholder brush texture skipped: {:?}", real.brush);
            assert_eq!(real.textures.len(), 1, "terrain texture only");
            // Real grid.mtl parameters: Diffuse 1,1,1 / Specular 0 /
            // Shininess 10 / Opacity 1 (Editor/Objects/grid.mtl).
            assert_eq!(real.brush_params.diffuse, [1.0, 1.0, 1.0]);
            assert_eq!(real.brush_params.specular, [0.0, 0.0, 0.0]);
            assert_eq!(real.brush_params.opacity, 1.0);
            assert!((real.brush_params.roughness() - (1.0 - 10.0 / 128.0)).abs() < 1e-6);
            // grid.mtl references no Normalmap/Bumpmap (only a BumpOffset param).
            assert!(real.normal_texture.is_none(), "grid.mtl has no normal/bump map");
            let world2 = build_world_meshes(&tf, &LevelData::default(), &base, 0.0, &real, [1024.0, -1024.0], f32::NEG_INFINITY);
            assert!(world2.ocean.is_empty(), "no ocean without a finite water level");
            // Every GUID-matched island solid (103/103, runtime-logged)
            // carries Material=collision_proxy_nomaterialset: the
            // level solids are collision-only geometry (retail does not
            // draw them), so the brush mesh is empty and no brush
            // material range exists. Colliders are registered
            // separately from the same placements.
            assert!(world2.brushes.positions.is_empty(), "collision-proxy brushes not rendered");
            assert!(!world2.ranges.iter().any(|r| r.material == real.brush), "no brush range");
            assert!(!world2.ranges.is_empty(), "terrain/prop ranges present");
            assert!(
                world2.lod_props.iter().all(|p| p.levels.len() >= 2),
                "every LOD prop has at least 2 baked levels ({} props)",
                world2.lod_props.len()
            );
            if !world2.brushes.is_empty() {
                let brush_mesh = world2.brushes.to_mesh();
                assert_eq!(
                    brush_mesh.attribute(Mesh::ATTRIBUTE_UV_0).unwrap().len(),
                    world2.brushes.uvs.len()
                );
            }
            // Per-prop materials: every bucket/LOD material index
            // must be valid, bucket indices must stay inside their
            // vertex streams, and at least some real props resolve
            // (the island prop set is known to carry .mtl materials
            // in GameData/Objects paks).
            assert!(
                world2.prop_buckets.iter().all(|b| b.material < world2.prop_materials.len()),
                "bucket material indices valid ({} materials)",
                world2.prop_materials.len()
            );
            assert!(
                world2.lod_props.iter().all(|p| p.material == NO_TEXTURE || p.material < world2.prop_materials.len()),
                "LOD prop material indices valid"
            );
            for b in &world2.prop_buckets {
                assert!(b.mesh.indices.iter().all(|&i| (i as usize) < b.mesh.positions.len()));
                assert_eq!(b.mesh.normals.len(), b.mesh.positions.len());
                assert_eq!(b.mesh.uvs.len(), b.mesh.positions.len());
            }
            let textured = world2.prop_materials.iter().filter(|m| m.texture.is_some()).count();
            eprintln!(
                "prop materials: {} resolved, {} textured, {} buckets, {} unresolved verts",
                world2.prop_materials.len(),
                textured,
                world2.prop_buckets.len(),
                world2.props.vertex_count()
            );
            assert!(!world2.prop_buckets.is_empty(), "some props resolve to .mtl materials");
            assert!(
                world2.clouds.iter().map(|(m, _)| m.vertex_count()).sum::<usize>() > 0,
                "decoded distance clouds spawn quads"
            );
        }
    }

    #[test]
    fn console_parses_commands_and_edits_buffer() {
        assert_eq!(parse_console_command("help"), ConsoleCommand::Help);
        assert_eq!(parse_console_command(" FOV 90 "), ConsoleCommand::Fov(90.0));
        assert_eq!(parse_console_command("sens 0.002"), ConsoleCommand::Sensitivity(0.002));
        assert_eq!(parse_console_command("volume 0.5"), ConsoleCommand::Volume(0.5));
        assert_eq!(parse_console_command("quit"), ConsoleCommand::Quit);
        assert_eq!(parse_console_command("fov"), ConsoleCommand::Unknown("fov".into()));
        assert_eq!(parse_console_command("bogus 1"), ConsoleCommand::Unknown("bogus 1".into()));
        assert_eq!(
            parse_console_command("scene demo"),
            ConsoleCommand::ChangeScene(SceneKind::Demo)
        );
        assert_eq!(
            parse_console_command("scene ISLAND"),
            ConsoleCommand::ChangeScene(SceneKind::Island)
        );
        assert_eq!(parse_console_command("scene mars"), ConsoleCommand::Unknown("scene mars".into()));
        let mut c = DevConsole::default();
        c.type_text("fov 9");
        c.type_text("0\n");
        c.backspace();
        c.submit();
        assert_eq!(c.pending.as_deref(), Some("fov 9"));
        assert_eq!(c.history, vec!["fov 9".to_string()]);
        assert!(c.input.is_empty());
        c.pending = None;
        c.submit();
        assert_eq!(c.history.len(), 1, "empty line ignored");
        for i in 0..20 {
            c.push_log(format!("line {i}"));
        }
        assert_eq!(c.log.len(), 12, "bounded console history");
        assert_eq!(c.log.last().unwrap(), "line 19");
    }

    #[test]
    fn keybinds_parse_and_persist() {
        // Every action maps to a stable key name and back.
        let binds = Keybinds::default();
        for a in Keybinds::ACTIONS {
            let k = binds.get(a).unwrap();
            let name = key_name(k);
            assert_ne!(name, "?", "{a} has a stable name");
            assert_eq!(parse_key_name(name), Some(k));
        }
        assert_eq!(key_name(KeyCode::Backquote), "GRAVE");
        assert_eq!(parse_key_name("nope"), None);
        // Settings text round-trips bindings and numeric settings.
        let mut s = Settings::default();
        assert!(s.binds.set("forward", KeyCode::KeyK));
        assert!(!s.binds.set("bogus", KeyCode::KeyK));
        s.fov_deg = 90.0;
        let text = settings_to_text(&s);
        assert!(text.contains("bind_forward = K"), "{text}");
        let back = settings_from_text(&text);
        assert_eq!(back.binds.forward, KeyCode::KeyK);
        assert_eq!(back.fov_deg, 90.0);
        // Unknown keys/actions and malformed numbers are ignored.
        let parsed = settings_from_text("bind_forward = NOPE\nbind_bogus = W\nfov_deg = abc\nvolume = 0.5\n");
        assert_eq!(parsed.binds.forward, KeyCode::KeyW);
        assert_eq!(parsed.volume, 0.5);
        // Console routes bind/binds.
        assert_eq!(
            parse_console_command("bind forward K"),
            ConsoleCommand::Bind { action: "forward".into(), key: "K".into() }
        );
        assert_eq!(parse_console_command("binds"), ConsoleCommand::Binds);
        assert_eq!(parse_console_command("bind forward"), ConsoleCommand::Unknown("bind forward".into()));
    }

    #[test]
    fn save_load_roundtrip_and_tamper_rejection() {
        let dir = std::env::temp_dir().join(format!("cryoxide-saveload-{}", std::process::id()));
        let path = dir.join("slot.snapshot.bin");
        let cfg = cryoxide_core::config::EngineConfig::default();
        let mut sim = cryoxide_core::sim::Simulation::new(cfg);
        let id = sim
            .spawn(cryoxide_core::math::Vec3::new(1.0, 0.0, 2.0), 100.0)
            .unwrap();
        for _ in 0..5 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let before = cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint();
        let tick = save_snapshot_to(&sim, &path).expect("save");
        assert_eq!(tick, sim.tick());
        // Mutate live state, then load: state returns exactly.
        for _ in 0..3 {
            sim.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        }
        assert_ne!(cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint(), before);
        let loaded = load_snapshot_from(&mut sim, &path).expect("load");
        assert_eq!(loaded, tick);
        assert_eq!(cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint(), before);
        assert_eq!(sim.entity(id).unwrap().position, cryoxide_core::math::Vec3::new(1.0, 0.0, 2.0));
        // Tampered bytes are rejected and leave state untouched.
        let mut bytes = std::fs::read(&path).unwrap();
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xff;
        std::fs::write(&path, &bytes).unwrap();
        assert!(load_snapshot_from(&mut sim, &path).is_err());
        assert_eq!(cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint(), before);
        // Missing file is a typed error, not a panic.
        assert!(load_snapshot_from(&mut sim, &dir.join("absent.bin")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
        // Console routes save/load.
        assert_eq!(parse_console_command("save"), ConsoleCommand::Save);
        assert_eq!(parse_console_command("load"), ConsoleCommand::Load);
    }

    #[test]
    fn mtl_params_map_to_standard_material_fields() {
        // Synthetic .mtl through the real parser -> documented mapping.
        let text = "<Material Diffuse=\"1,0.5,0.25\" Specular=\"0.6,0.6,0.6\" Emissive=\"0.1,0,0\" Shininess=\"64\" Opacity=\"0.5\">\
            <Textures><Texture Map=\"Diffuse\" File=\"textures/x.dds\"/></Textures></Material>";
        let m = cryoxide_core::mtl::parse_mtl(text).unwrap();
        let p = MaterialParams::from_mtl(&m);
        assert_eq!(p.diffuse, [1.0, 0.5, 0.25]);
        assert!((p.roughness() - 0.5).abs() < 1e-6, "roughness {}", p.roughness());
        assert!((p.metallic() - 0.6).abs() < 1e-5, "metallic {}", p.metallic());
        assert_eq!(p.alpha_mode(), AlphaMode::Blend);
        let c = p.base_color();
        assert!((c.alpha() - 0.5).abs() < 1e-6);
        // Opaque material: no blending, roughness clamped range.
        let solid = MaterialParams { opacity: 1.0, shininess: 0.0, ..Default::default() };
        assert_eq!(solid.alpha_mode(), AlphaMode::Opaque);
        assert!((solid.roughness() - 1.0).abs() < 1e-6);
        let _ = p.emissive_color();
    }

    #[test]
    fn viewmodel_mesh_is_two_boxes_forward_of_origin() {
        let data = build_viewmodel_mesh();
        assert_eq!(data.positions.len(), 48, "receiver + barrel boxes (24 verts each)");
        assert_eq!(data.indices.len(), 72);
        assert!(data.positions.iter().all(|p| p.iter().all(|f| f.is_finite())));
        // Barrel extends further forward (-Z) than the receiver.
        let min_z = data.positions.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min);
        assert!(min_z < -0.6, "barrel tip z={min_z}");
        let mesh = data.to_mesh();
        assert_eq!(mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().len(), 48);
    }

    #[test]
    fn checkpoint_slots_and_transition_roundtrip() {
        let dir = std::env::temp_dir().join(format!("cryoxide-slots-{}", std::process::id()));
        let cfg = cryoxide_core::config::EngineConfig::default();
        let mut sim = cryoxide_core::sim::Simulation::new(cfg);
        let id = sim.spawn(cryoxide_core::math::Vec3::new(3.0, 0.0, 4.0), 100.0).unwrap();
        for _ in 0..4 {
            sim.step(&InputFrame::default()).unwrap();
        }
        let before = cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint();
        // Invalid slots rejected.
        assert!(save_to_slot(&sim, &dir, 0).is_err());
        assert!(save_to_slot(&sim, &dir, MAX_SLOT + 1).is_err());
        assert_eq!(save_to_slot(&sim, &dir, 2).unwrap(), 4);
        // Mutate, then transition (save current -> load back) preserves
        // the mutated state exactly through disk.
        for _ in 0..2 {
            sim.step(&InputFrame { jump: true, ..Default::default() }).unwrap();
        }
        let mutated = cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint();
        let (saved, loaded) = transition_via_slot(&mut sim, &dir, 3).unwrap();
        assert_eq!(saved, 6);
        assert_eq!(loaded, 6);
        assert_eq!(cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint(), mutated);
        // Listing sees both slots with ticks; slot 2 restores tick 4.
        let infos = list_slots(&dir);
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0], SlotInfo { slot: 2, tick: Some(4), scene_id: Some(0) });
        assert_eq!(infos[1], SlotInfo { slot: 3, tick: Some(6), scene_id: Some(0) });
        assert_eq!(load_from_slot(&mut sim, &dir, 2).unwrap(), 4);
        assert_eq!(cryoxide_core::snapshot::Snapshot::capture(&sim).fingerprint(), before);
        assert_eq!(sim.entity(id).unwrap().position, cryoxide_core::math::Vec3::new(3.0, 0.0, 4.0));
        // Corrupt slot lists as unreadable.
        let bad = slot_path(&dir, 5).unwrap();
        std::fs::write(&bad, b"not a snapshot").unwrap();
        assert!(list_slots(&dir).iter().any(|i| i.slot == 5 && i.tick.is_none()));
        let _ = std::fs::remove_dir_all(&dir);
        // Console parsing.
        assert_eq!(parse_console_command("save"), ConsoleCommand::Save);
        assert_eq!(parse_console_command("save 2"), ConsoleCommand::SaveSlot(2));
        assert_eq!(parse_console_command("load 3"), ConsoleCommand::LoadSlot(3));
        assert_eq!(parse_console_command("transition"), ConsoleCommand::Transition(1));
        assert_eq!(parse_console_command("transition 2"), ConsoleCommand::Transition(2));
        assert_eq!(parse_console_command("slots"), ConsoleCommand::Slots);
        assert_eq!(parse_console_command("save x"), ConsoleCommand::Unknown("save x".into()));
    }

    #[test]
    fn cross_scene_slot_load_decides_transition() {
        // Deterministic scene restoration: a snapshot taken in
        // scene 1 must not load directly into scene 0's sim;
        // decide_load defers to a transition, after which the
        // restored sim carries scene_id 1 and the exact state.
        let dir = std::env::temp_dir().join(format!("cryoxide-xscene-{}", std::process::id()));
        let cfg = cryoxide_core::config::EngineConfig::default();
        let mut demo = cryoxide_core::sim::Simulation::new(cfg);
        demo.set_scene_id(scene_id_of(SceneKind::Demo));
        demo.spawn(cryoxide_core::math::Vec3::new(1.0, 2.0, 3.0), 80.0).unwrap();
        for _ in 0..3 {
            demo.step(&InputFrame::default()).unwrap();
        }
        let demo_fp = cryoxide_core::snapshot::Snapshot::capture(&demo).fingerprint();
        save_to_slot(&demo, &dir, 4).unwrap();
        let path = slot_path(&dir, 4).unwrap();
        // Cross-scene: deferred to Demo.
        assert_eq!(
            decide_load(&path, SceneKind::Island).unwrap(),
            LoadRequest::Deferred(SceneKind::Demo)
        );
        // Same-scene (after the transition lands): direct.
        assert_eq!(decide_load(&path, SceneKind::Demo).unwrap(), LoadRequest::Direct);
        // Listing carries the scene.
        let infos = list_slots(&dir);
        assert_eq!(infos[0].scene_id, Some(scene_id_of(SceneKind::Demo)));
        // Post-transition restore reproduces the demo state exactly.
        let mut island = cryoxide_core::sim::Simulation::new(cfg);
        island.set_scene_id(scene_id_of(SceneKind::Island));
        load_snapshot_from(&mut island, &path).unwrap();
        assert_eq!(island.scene_id(), scene_id_of(SceneKind::Demo));
        assert_eq!(
            cryoxide_core::snapshot::Snapshot::capture(&island).fingerprint(),
            demo_fp
        );
        // Unknown scene ids are refused, never loaded sideways.
        let mut weird = cryoxide_core::sim::Simulation::new(cfg);
        weird.set_scene_id(99);
        weird.spawn(cryoxide_core::math::Vec3::ZERO, 100.0).unwrap();
        save_to_slot(&weird, &dir, 5).unwrap();
        assert!(decide_load(&slot_path(&dir, 5).unwrap(), SceneKind::Island).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn lod_sibling_entries_find_contiguous_levels() {
        let mut index: std::collections::HashMap<String, &str> = std::collections::HashMap::new();
        index.insert("objects/props/barrel.cgf".into(), "Objects/Props/Barrel.CGF");
        index.insert("objects/props/barrel_lod1.cgf".into(), "Objects/Props/Barrel_LOD1.cgf");
        index.insert("objects/props/barrel_lod2.cgf".into(), "Objects/Props/Barrel_LOD2.CGF");
        index.insert("objects/props/crate_lod2.cgf".into(), "Objects/Props/Crate_LOD2.cgf");
        let sibs = lod_sibling_entries(&index, "Objects/Props/Barrel.CGF");
        assert_eq!(sibs, vec!["Objects/Props/Barrel_LOD1.cgf", "Objects/Props/Barrel_LOD2.CGF"]);
        // Gap at _lod1 stops the chain (crate only has _lod2).
        index.insert("objects/props/crate.cgf".into(), "Objects/Props/Crate.cgf");
        assert!(lod_sibling_entries(&index, "Objects/Props/Crate.cgf").is_empty());
    }

    #[test]
    fn settings_adjust_and_clamp() {
        let mut s = Settings::default();
        for _ in 0..20 {
            s.adjust(SettingAction::FovUp);
        }
        assert_eq!(s.fov_deg, 110.0);
        for _ in 0..20 {
            s.adjust(SettingAction::FovDown);
        }
        assert_eq!(s.fov_deg, 60.0);
        for _ in 0..40 {
            s.adjust(SettingAction::SenseUp);
        }
        assert_eq!(s.sensitivity, 0.01);
        for _ in 0..40 {
            s.adjust(SettingAction::SenseDown);
        }
        assert_eq!(s.sensitivity, 0.0005);
        for _ in 0..15 {
            s.adjust(SettingAction::VolumeDown);
        }
        assert_eq!(s.volume, 0.0);
        for _ in 0..15 {
            s.adjust(SettingAction::VolumeUp);
        }
        assert_eq!(s.volume, 1.0);
        // Settings appear in the pause text.
        let t = menu_text(0, 100.0, 100.0, 0, None, &Settings { fov_deg: 90.0, sensitivity: 0.005, volume: 0.5, ..Settings::default() }, "");
        assert!(t.contains("FOV 90") && t.contains("Sensitivity 0.0050") && t.contains("Volume 0.5"), "{t}");
    }

    #[test]
    fn settings_round_trip_and_clamped_load() {
        let s = Settings { fov_deg: 90.0, sensitivity: 0.005, volume: 0.5, ..Settings::default() };
        let text = settings_to_text(&s);
        assert_eq!(settings_from_text(&text), s);
        // Out-of-range values clamp; malformed/unknown lines are ignored.
        let odd = "fov_deg = 500\nsensitivity = notanumber\nvolume = -3\nfoo = 1\ngarbage line\n";
        let loaded = settings_from_text(odd);
        assert_eq!(loaded.fov_deg, 110.0);
        assert_eq!(loaded.sensitivity, 0.0025); // default kept
        assert_eq!(loaded.volume, 0.0);
        // Empty text -> defaults.
        assert_eq!(settings_from_text(""), Settings::default());
    }

    #[test]
    fn music_decode_channel_polls_without_blocking() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut slot = Some(rx);
        assert!(take_ready(&mut slot).is_none(), "empty");
        assert!(slot.is_some());
        tx.send(VorbisPcmAudio {
            samples: std::sync::Arc::new(vec![0.5]),
            channels: 1,
            sample_rate: 8000,
        })
        .unwrap();
        let got = take_ready(&mut slot).expect("delivered");
        assert_eq!(*got.samples, vec![0.5]);
        assert!(slot.is_none(), "slot cleared after delivery");
        // Disconnected sender clears the slot too.
        let (tx2, rx2) = std::sync::mpsc::channel::<VorbisPcmAudio>();
        let mut slot2 = Some(rx2);
        drop(tx2);
        assert!(take_ready(&mut slot2).is_none());
        assert!(slot2.is_none());
    }

    #[test]
    fn vorbis_pcm_source_iterates_interleaved_samples() {
        // 2 channels x 3 frames interleaved.
        let audio = VorbisPcmAudio {
            samples: std::sync::Arc::new(vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]),
            channels: 2,
            sample_rate: 44100,
        };
        let mut src = audio.decoder();
        assert_eq!(src.channels(), 2);
        assert_eq!(src.sample_rate(), 44100);
        let got: Vec<f32> = (&mut src).collect();
        assert_eq!(got, vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]);
        let dur = audio.decoder().total_duration().unwrap();
        assert!((dur.as_secs_f64() - 3.0 / 44100.0).abs() < 1e-9);
    }

    #[test]
    fn load_state_stages_to_done() {
        let mut l = LoadState::new();
        assert!(!l.done);
        assert!(l.text().contains("LOADING world"));
        assert!(l.text().contains(&format!("0/{}", LoadState::STAGES)));
        for k in 1..LoadState::STAGES {
            l.advance();
            assert!(!l.done);
            assert!(l.text().contains(&format!("{k}/{}", LoadState::STAGES)));
        }
        l.advance();
        assert!(l.done);
        assert_eq!(l.text(), "");
        l.advance(); // idempotent past the end
        assert!(l.done && l.stage == LoadState::STAGES + 1);
    }

    #[test]
    fn frontend_navigation_wraps_and_screens_are_ordered() {
        // Wrap-around selection.
        assert_eq!(menu_move(0, 5, true), 1);
        assert_eq!(menu_move(4, 5, true), 0);
        assert_eq!(menu_move(0, 5, false), 4);
        assert_eq!(menu_move(0, 0, true), 0, "empty list");
        // Retail Main order; New/Continue/Load live on Single Player.
        assert_eq!(
            menu_items_for(FrontendScreen::Main, false),
            vec![
                MenuItem::SinglePlayer,
                MenuItem::MultiPlayer,
                MenuItem::Mods,
                MenuItem::Profile,
                MenuItem::Settings,
                MenuItem::Credits,
                MenuItem::Quit
            ]
        );
        assert_eq!(
            menu_items_for(FrontendScreen::SinglePlayer, false),
            vec![MenuItem::NewGame, MenuItem::LoadGame, MenuItem::Back]
        );
        assert_eq!(menu_items_for(FrontendScreen::SinglePlayer, true)[1], MenuItem::ContinueGame);
        assert_eq!(
            menu_items_for(FrontendScreen::Profile, false),
            vec![MenuItem::ProfileDefault, MenuItem::Back]
        );
        // Load lists every slot 1..=9 then Back.
        let load = menu_items_for(FrontendScreen::Load, true);
        assert_eq!(load.len(), MAX_SLOT as usize + 1);
        assert_eq!(load[0], MenuItem::Slot(1));
        assert_eq!(load[MAX_SLOT as usize], MenuItem::Back);
        // Settings rows include the shadows toggle; Pause has Resume first.
        assert!(menu_items_for(FrontendScreen::Settings, true).contains(&MenuItem::SetShadows));
        assert_eq!(menu_items_for(FrontendScreen::Pause, false)[0], MenuItem::Resume);
        assert!(menu_items_for(FrontendScreen::Loading, true).is_empty());
        // Show resets selection + fade on an actual change.
        let mut f = Frontend::default();
        f.selected = 3;
        f.fade = 1.0;
        f.show(FrontendScreen::Load);
        assert_eq!((f.screen, f.selected, f.fade), (FrontendScreen::Load, 0, 0.0));
        f.fade = 1.0;
        f.show(FrontendScreen::Load);
        assert_eq!(f.fade, 1.0, "same screen keeps state");
    }

    #[test]
    fn retail_menu_textures_have_the_chamfers() {
        let (bw, bh, btn) = menu_button_texture();
        let at = |x: u32, y: u32| btn[((y * bw + x) * 4 + 3) as usize];
        // Bottom-left corner is cut away; top-right is solid.
        assert_eq!(at(2, bh - 2), 0, "button bottom-left chamfer");
        assert!(at(bw - 3, 2) > 0, "button top-right solid");
        assert!(at(bw / 2, bh / 2) > 0, "button interior filled");
        let (pw, _ph, panel) = menu_panel_texture();
        let pat = |x: u32, y: u32| panel[((y * pw + x) * 4 + 3) as usize];
        assert_eq!(pat(pw - 3, 2), 0, "panel top-right chamfer");
        assert!(pat(2, 2) > 0, "panel top-left border");
        let (bgw, bgh, bg) = menu_background_texture();
        assert_eq!(bg.len(), (bgw * bgh * 4) as usize);
        let row = |y: u32| bg[((y * bgw) * 4 + 1) as usize] as i32;
        assert!(row(2) < row(3), "scanline row darker than previous");
    }

    #[test]
    fn count_mods_counts_only_directories() {
        let base = std::env::temp_dir().join(format!("cryoxide-mods-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("Mods/alpha")).unwrap();
        std::fs::create_dir_all(base.join("Mods/beta")).unwrap();
        std::fs::write(base.join("Mods/readme.txt"), b"x").unwrap();
        assert_eq!(count_mods(&base), 2);
        assert_eq!(count_mods(&base.join("missing")), 0);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn frontend_script_parses_tokens_and_fires_in_order() {
        let toks = parse_frontend_script(
            " Down,down , ENTER,escape,tab,bogus,space,right,left,up,w*3,fire ",
        );
        let keys: Vec<Option<KeyCode>> = toks.iter().map(|t| t.key).collect();
        assert_eq!(
            keys,
            vec![
                Some(KeyCode::ArrowDown),
                Some(KeyCode::ArrowDown),
                Some(KeyCode::Enter),
                Some(KeyCode::Escape),
                Some(KeyCode::Tab),
                Some(KeyCode::Space),
                Some(KeyCode::ArrowRight),
                Some(KeyCode::ArrowLeft),
                Some(KeyCode::ArrowUp),
                Some(KeyCode::KeyW),
                None,
            ]
        );
        assert_eq!(toks[9].frames, 3, "w*3 holds for 3 frames");
        assert!(toks[10].fire, "fire token");
        assert!(parse_frontend_script("").is_empty());
        // Hold semantics: w*3 is down for exactly 3 frames and edges once.
        let mut sc = FrontendScript {
            tokens: parse_frontend_script("w*3,space"),
            next: 0,
            remaining: 0,
            wait: 0,
            gap: 2,
            current: None,
            just: false,
            done: false,
        };
        let (mut held, mut edges) = (0, 0);
        for _ in 0..12 {
            sc.tick(true);
            if sc.held(KeyCode::KeyW) {
                held += 1;
            }
            if sc.tapped(KeyCode::KeyW) {
                edges += 1;
            }
        }
        assert_eq!((held, edges), (3, 1), "w held 3 frames, one edge");
    }

    #[test]
    fn frontend_screen_sync_gating() {
        use FrontendScreen as S;
        // Loading gates until assets are in.
        assert_eq!(synced_screen(S::Main, false, false, false), S::Loading);
        assert_eq!(synced_screen(S::Settings, false, true, true), S::Loading);
        // Pre-start: Loading/Pause collapse to Main; sub-screens stay.
        assert_eq!(synced_screen(S::Loading, true, false, false), S::Main);
        assert_eq!(synced_screen(S::Pause, true, false, false), S::Main);
        assert_eq!(synced_screen(S::Settings, true, false, false), S::Settings);
        assert_eq!(synced_screen(S::Load, true, false, false), S::Load);
        // In game: opening pause pulls Main/Loading/Credits into Pause;
        // dedicated sub-screens are preserved.
        assert_eq!(synced_screen(S::Main, true, true, true), S::Pause);
        assert_eq!(synced_screen(S::Credits, true, true, true), S::Pause);
        assert_eq!(synced_screen(S::Settings, true, true, true), S::Settings);
        assert_eq!(synced_screen(S::Load, true, true, true), S::Load);
        // Closed pause menu keeps the current screen.
        assert_eq!(synced_screen(S::Pause, true, true, false), S::Pause);
        assert_eq!(synced_screen(S::Main, true, true, false), S::Main);
    }

    #[test]
    fn frontend_labels_render_slot_and_settings_state() {
        let s = Settings::default();
        assert_eq!(menu_row_label(MenuItem::NewGame, &s, None), "NEW GAME");
        assert_eq!(menu_row_label(MenuItem::Slot(3), &s, None), "SLOT 3   — empty");
        let corrupt = SlotInfo { slot: 2, tick: None, scene_id: None };
        assert!(menu_row_label(MenuItem::Slot(2), &s, Some(&corrupt)).contains("corrupt"));
        let saved = SlotInfo { slot: 4, tick: Some(1234), scene_id: Some(0) };
        let label = menu_row_label(MenuItem::Slot(4), &s, Some(&saved));
        assert!(label.contains("tick 1234") && label.contains("[island]"), "{label}");
        assert!(menu_row_label(MenuItem::SetShadows, &s, None).contains("ON"));
        let mut off = s.clone();
        off.shadows = false;
        assert!(menu_row_label(MenuItem::SetShadows, &off, None).contains("OFF"));
        // Continue targets the highest-tick populated slot.
        let slots = vec![
            SlotInfo { slot: 1, tick: Some(10), scene_id: Some(0) },
            corrupt.clone(),
            SlotInfo { slot: 5, tick: Some(999), scene_id: Some(1) },
        ];
        assert_eq!(latest_populated_slot(&slots), Some(5));
        assert_eq!(latest_populated_slot(&[corrupt]), None);
        // Shadows round-trips through the settings file text.
        let mut custom = Settings::default();
        custom.shadows = false;
        custom.fov_deg = 90.0;
        let text = settings_to_text(&custom);
        assert!(text.contains("shadows = false"), "{text}");
        let back = settings_from_text(&text);
        assert!(!back.shadows);
        assert_eq!(back.fov_deg, 90.0);
        // Angle wrap helper keeps the menu camera on the short arc.
        assert!((wrap_delta_angle(std::f32::consts::TAU + 0.1) - 0.1).abs() < 1e-5);
        assert!((wrap_delta_angle(-std::f32::consts::TAU - 0.1) + 0.1).abs() < 1e-5);
        assert!((wrap_delta_angle(3.0) - 3.0).abs() < 1e-5);
    }

    #[test]
    fn start_menu_text_and_pause_flow() {
        let t = start_menu_text();
        assert!(t.starts_with("CRYOXIDE\n\nPress Enter to start"), "{t}");
        assert!(t.contains("Tab pause menu"));
        // The pause text remains distinct and keeps its stats lines.
        let paused = menu_text(10, 100.0, 100.0, 0, None, &Settings::default(), "");
        assert!(paused.starts_with("PAUSED"));
        assert!(!paused.contains("Press Enter to start"));
        // Frontend default: not started (sim gated).
        assert!(!Started::default().0);
    }

    #[test]
    fn cursor_grabs_only_on_click() {
        // Startup (no click): never grab.
        assert_eq!(next_cursor_state(false, false, false), (false, false));
        // Click grabs and hides.
        assert_eq!(next_cursor_state(true, false, false), (true, true));
        // Stays grabbed without input.
        assert_eq!(next_cursor_state(false, false, true), (true, true));
        // Escape releases.
        assert_eq!(next_cursor_state(false, true, true), (false, false));
        // Release wins over a simultaneous click.
        assert_eq!(next_cursor_state(true, true, true), (false, false));
    }

    #[test]
    fn island_terrain_loads_real_heights() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Some((tf, _shift, water_y)) = load_island_terrain(&base) else {
            eprintln!("skipping: game assets absent at {}", base.display());
            return;
        };
        // Full map: 4096² samples at 2 m covering 8192 m.
        assert_eq!((tf.width, tf.depth), (4096, 4096));
        assert_eq!(tf.cell_size, 2.0);
        assert!(tf.heights.iter().all(|h| h.is_finite()));
        let min = tf.heights.iter().cloned().fold(f32::INFINITY, f32::min);
        assert!(min.abs() < 1e-3, "min shifted to 0, got {min}");
        let max = tf.heights.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
        // ~92 m of real island relief between ocean floor and peaks.
        assert!(max > 50.0, "real island relief, max {max}");
        // Ocean: header water level (100 CE) minus the min-height
        // shift; finite and below the peaks, above the floor.
        assert!(water_y.is_finite() && water_y > 0.0 && water_y < max, "water_y {water_y} vs relief max {max}");
        // Y-up mapping: the grid spans z ∈ [−8192, 0].
        assert!(tf.height_at(4096.0, -4096.0).is_some());
        assert!(tf.height_at(4096.0, 4096.0).is_none());
        // Mapping correctness: our (x, z) = (CE x, −CE y). The terrain at
        // the world center equals the node field there (minus the shift).
        use cryoxide_core::heightmap;
        use cryoxide_core::pak::PakArchive;
        let pak = PakArchive::open_file(&base.join("Levels/island/level.pak")).unwrap();
        let data = pak.extract("terrain/heightmap.dat").unwrap();
        let sections = heightmap::parse_heightmap_sections(&data).unwrap();
        let nodes = heightmap::parse_after_b_nodes(&data, sections.after_b_offset).unwrap();
        let ce_center = heightmap::height_at(&nodes, 4096.0, 4096.0).expect("center height");
        let min = tf.heights.iter().cloned().fold(f32::INFINITY, f32::min);
        let app_center = tf.height_at(4096.0, -4096.0).unwrap();
        assert!((app_center - (ce_center - min)).abs() < 0.01, "center {app_center} vs {ce_center} - {min}");
        // And a non-symmetric point (x offset) to catch axis swaps.
        let ce_p = heightmap::height_at(&nodes, 5120.0, 3000.0).expect("point height");
        let app_p = tf.height_at(5120.0, -3000.0).unwrap();
        assert!((app_p - (ce_p - min)).abs() < 0.01, "point {app_p} vs {ce_p} - {min}");
    }

    #[test]
    fn posed_chicken_loads_and_animates() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../extracted/game/Game");
        let Some(c) = load_posed_chicken(&base) else {
            eprintln!("skipping: game assets absent at {}", base.display());
            return;
        };
        assert_eq!(c.rest_positions.len(), 1028);
        assert_eq!(c.skin.bones.len(), 1028);
        assert!(c.max_tick > 0);
        assert_eq!(c.uvs.len(), 1028);
        let (tw, th, rgba) = c.texture.as_ref().expect("chicken diffuse DDS");
        assert_eq!(rgba.len(), (*tw as usize) * (*th as usize) * 4);
        let rest = c.posed_positions(160);
        assert!(rest.iter().all(|p| p.iter().all(|v| v.is_finite())));
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for p in &rest {
            lo = lo.min(p[1]);
            hi = hi.max(p[1]);
        }
        assert!((0.2..1.0).contains(&(hi - lo)), "height {}", hi - lo);
        let mid = c.posed_positions(c.max_tick / 2);
        assert!(mid.iter().all(|p| p.iter().all(|v| v.is_finite())));
        let moved = rest
            .iter()
            .zip(&mid)
            .filter(|(a, b)| (0..3).any(|k| (a[k] - b[k]).abs() > 1e-4))
            .count();
        assert!(moved > 10, "moved verts {moved}/1028");
    }

    #[test]
    fn clip_tick_maps_phase_into_clip_range() {
        use std::f32::consts::TAU;
        assert_eq!(clip_tick_from_phase(0.0, 100), 0);
        assert_eq!(clip_tick_from_phase(TAU, 100), 0, "wraps at full cycle");
        assert_eq!(clip_tick_from_phase(TAU * 0.5, 100), 50);
        assert_eq!(clip_tick_from_phase(-TAU * 0.5, 100), 50, "negative wraps");
        assert_eq!(clip_tick_from_phase(1.0, 0), 0, "empty clip");
        assert_eq!(clip_tick_from_phase(f32::NAN, 100), 0);
        assert!(clip_tick_from_phase(TAU * 0.999, 100) < 100, "stays in range");
    }

    #[test]
    fn auto_fire_cadence() {
        assert!(auto_fire_due(true, 0, 6));
        assert!(auto_fire_due(true, 6, 6));
        assert!(!auto_fire_due(true, 5, 6));
        assert!(!auto_fire_due(false, 6, 6), "released");
        assert!(!auto_fire_due(true, 6, 0), "zero interval disables");
    }

    #[test]
    fn fps_label_formats_and_guards() {
        assert_eq!(fps_label(71.9), "FPS 72");
        assert_eq!(fps_label(0.4), "FPS 0");
        assert_eq!(fps_label(0.0), "FPS --");
        assert_eq!(fps_label(-3.0), "FPS --");
        assert_eq!(fps_label(f32::NAN), "FPS --");
    }
}
