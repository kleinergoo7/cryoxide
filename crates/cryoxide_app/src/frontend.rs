//! Frontend shell: retail-style menus (Main / Single Player /
//! Profile / Load / Options / Credits / Pause / Shutdown),
//! scripted-input hooks, menu texture/video assets, and the
//! save-slot core they drive. Extracted from `main.rs` in the
//! Phase-2 decomposition (see ARCHITECTURE.md); presentation only —
//! sim writes go through `request_slot_load` (deferred restore
//! paths) and queued `InputFrame`s.

use bevy::prelude::*;
use bevy::window::CursorGrabMode;
use cryoxide_bevy::{SimPaused, SimWorld};

use crate::tex::{fill_image_mips, make_image};
use bevy::window::{CursorOptions, PrimaryWindow};
use crate::{CurrentScene, SceneKind, SceneRestartRequest, SceneTransitionRequest, find_game_dir,
    ASPECT_LABELS, LoadState, PendingSlotLoad, PlayerId, PlayerView, SettingAction, Settings, Started, WindowMode,
    log_spawn_view_probe, scene_kind_of, wrap_delta_angle};
#[allow(unused_imports)]
use crate::world_mesh;

#[derive(Component)]
pub(crate) struct MenuRoot;

#[derive(Component)]
pub(crate) struct MenuText;

/// Frontend screens (military sci-fi shell over the live 3D scene).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum FrontendScreen {
    Loading,
    #[default]
    Main,
    /// Retail "SINGLE PLAYER" sub-menu (New/Continue/Load).
    SinglePlayer,
    /// Retail "PROFILE" sub-menu (single persisted default profile).
    Profile,
    /// Retail difficulty select (Easy/Normal/Hard/Delta), shown
    /// after New Game in the Single Player panel.
    Difficulty,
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
pub(crate) enum MenuItem {
    /// Retail top-level rows (Main screen, in retail order).
    SinglePlayer,
    MultiPlayer,
    Mods,
    Profile,
    ProfileDefault,
    DiffEasy,
    DiffNormal,
    DiffHard,
    DiffDelta,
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
    SetResolution,
    SetWindowMode,
    SetAspectRatio,
    /// Starts the C++ SDK client with the current display settings and a
    /// direct level start, so its Flash start menu is never shown.
    LaunchSdk,
}

/// Every row that gets a spawned button entity (visibility is
/// per-screen; see `menu_items_for`).
pub(crate) const ALL_MENU_ITEMS: &[MenuItem] = &[
    MenuItem::SinglePlayer,
    MenuItem::MultiPlayer,
    MenuItem::Mods,
    MenuItem::Profile,
    MenuItem::ProfileDefault,
    MenuItem::DiffEasy,
    MenuItem::DiffNormal,
    MenuItem::DiffHard,
    MenuItem::DiffDelta,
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
    MenuItem::SetResolution,
    MenuItem::SetWindowMode,
    MenuItem::SetAspectRatio,
    MenuItem::LaunchSdk,
];

/// Ordered rows shown on a screen. `Continue` appears only when a
/// populated slot exists; slot rows always list 1..=9. The Main
/// screen mirrors the retail start menu order (Single Player /
/// Multiplayer / Mods / Profile / Options / Credits / Quit);
/// New/Continue/Load live on the Single Player sub-screen, as in
/// the retail `SinglePlayer.swf`.
pub(crate) fn menu_items_for(screen: FrontendScreen, has_continue: bool) -> Vec<MenuItem> {
    match screen {
        FrontendScreen::Loading => Vec::new(),
        FrontendScreen::Main => vec![
            MenuItem::SinglePlayer,
            MenuItem::MultiPlayer,
            MenuItem::Mods,
            MenuItem::Profile,
            MenuItem::Settings,
            MenuItem::Credits,
            MenuItem::LaunchSdk,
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
        FrontendScreen::Difficulty => vec![
            MenuItem::DiffEasy,
            MenuItem::DiffNormal,
            MenuItem::DiffHard,
            MenuItem::DiffDelta,
            MenuItem::Back,
        ],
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
            MenuItem::SetResolution,
            MenuItem::SetWindowMode,
            MenuItem::SetAspectRatio,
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
pub(crate) fn synced_screen(current: FrontendScreen, load_done: bool, started: bool, menu_open: bool) -> FrontendScreen {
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
pub(crate) fn menu_move(selected: usize, len: usize, down: bool) -> usize {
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
pub(crate) struct MenuButton(pub(crate) MenuItem);

#[derive(Component, Clone, Copy)]
pub(crate) struct MenuButtonText(pub(crate) MenuItem);

#[derive(Component)]
pub(crate) struct CreditsText;

#[derive(Component)]
pub(crate) struct LoadingText;

#[derive(Component)]
pub(crate) struct NoticeText;

#[derive(Component)]
pub(crate) struct PauseStatsText;

/// Full-screen retail-menu backdrop image (scanline field).
#[derive(Component)]
pub(crate) struct MenuBg;

/// Retail menu background video (bg.sfd frames, see
/// tools/extract_menu_bg.py): JPEG frames in one container,
/// decoded and swapped into `handle` while the frontend is up.
#[derive(Resource)]
pub(crate) struct MenuBgVideo {
    pub(crate) data: Vec<u8>,
    pub(crate) frames: Vec<(u64, u32)>,
    pub(crate) fps: f32,
    pub(crate) handle: Handle<Image>,
    pub(crate) current: usize,
    pub(crate) acc: f32,
}

/// Panel heading text ("MENU" / "OPTIONS" / ... per screen).
#[derive(Component)]
pub(crate) struct MenuPanelHeader;

/// Right-side submenu panel image (shown when a submenu is open;
/// the left start panel is then minimized to its empty outline,
/// matching the retail "min" state).
#[derive(Component)]
pub(crate) struct MenuRightPanel;

/// Heading text inside the right-side submenu panel.
#[derive(Component)]
pub(crate) struct MenuRightHeaderText;

/// The button column node (relocated left/right per screen).
#[derive(Component)]
pub(crate) struct MenuButtonColumn;

/// Static frontend text whose font size scales with the window
/// height (base size authored at 720p, like the retail 1366x768
/// stage scaled to the display).
#[derive(Component)]
pub(crate) struct MenuScaledText(pub(crate) f32);

/// Frontend (main-menu shell) state.
#[derive(Resource)]
pub(crate) struct Frontend {
    pub(crate) screen: FrontendScreen,
    /// Screen Back returns to (Pause from in-game, Main otherwise).
    pub(crate) return_to: FrontendScreen,
    pub(crate) selected: usize,
    /// 0→1 fade-in timer after each screen change.
    pub(crate) fade: f32,
    /// Menu-camera drift base yaw (captured when frontend becomes
    /// visible pre-start).
    pub(crate) base_yaw: f32,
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
    pub(crate) fn show(&mut self, screen: FrontendScreen) {
        self.show_logged(screen, false);
    }

    /// `show` with an optional transition log line
    /// (`CRYOXIDE_FRONTEND_DEBUG=1`) covering every screen change,
    /// whether it came from the gating sync or a menu action.
    pub(crate) fn show_logged(&mut self, screen: FrontendScreen, debug: bool) {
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
pub(crate) struct SuppressNextGrab(pub(crate) bool);

#[derive(Resource, Default)]
pub(crate) struct MenuOpen(pub(crate) bool);

/// Env-gated frontend diagnostics (`CRYOXIDE_FRONTEND_DEBUG=1`):
/// logs screen changes, selection moves, activations, slot probes,
/// settings changes and scripted input. Log-only, no behavior change.
#[derive(Resource, Default)]
pub(crate) struct FrontendDebug(pub(crate) bool);

/// One scripted input token: an optional key held for `frames`
/// frames and/or a one-shot fire edge (`key*frames` holds, plain
/// tokens are one frame).
#[derive(Clone, Copy, PartialEq, Debug)]

pub(crate) struct ScriptToken {
    pub(crate) key: Option<KeyCode>,
    pub(crate) fire: bool,
    pub(crate) frames: u32,
}

/// Scripted input for headless verification
/// (`CRYOXIDE_FRONTEND_SCRIPT="enter,w*40,space,g,tab,down,enter"`):
/// tokens drive the frontend AND gameplay (movement is held, actions
/// are one-shot edges), so recorded sessions can exercise the real
/// gameplay loop without sending synthetic keyboard events to the
/// desktop. Tokens: up/down/left/right/enter/space/escape/tab plus
/// gameplay w/a/s/d/fire/g/medkit(1)/dash(shift)/surge(q)/use(e).
#[derive(Resource)]
pub(crate) struct FrontendScript {
    pub(crate) tokens: Vec<ScriptToken>,
    pub(crate) next: usize,
    /// Frames the current token has left to be held.
    pub(crate) remaining: u32,
    /// Inter-token pause so a menu transition can settle.
    pub(crate) wait: u32,
    pub(crate) gap: u32,
    pub(crate) current: Option<ScriptToken>,
    /// True only on the first frame of the current token.
    pub(crate) just: bool,
    pub(crate) done: bool,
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
    pub(crate) fn tick(&mut self, enabled: bool) {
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
    pub(crate) fn held(&self, key: KeyCode) -> bool {
        self.current.is_some_and(|t| t.key == Some(key))
    }

    /// Key edge this frame (real "just_pressed" semantics).
    pub(crate) fn tapped(&self, key: KeyCode) -> bool {
        self.just && self.current.is_some_and(|t| t.key == Some(key))
    }

    /// Primary-fire edge this frame.
    pub(crate) fn fire(&self) -> bool {
        self.just && self.current.is_some_and(|t| t.fire)
    }

    /// Fire token currently held (repeats at the weapon cadence).
    pub(crate) fn held_fire(&self) -> bool {
        self.current.is_some_and(|t| t.fire)
    }
}

/// Parse the comma-separated script tokens (`key` or `key*frames`);
/// unknown tokens are skipped, whitespace and case are ignored.
pub(crate) fn parse_frontend_script(text: &str) -> Vec<ScriptToken> {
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

/// Credits screen text (original production credits).
pub(crate) fn credits_text() -> &'static str {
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
pub(crate) fn start_menu_text() -> &'static str {
    "CRYOXIDE\n\nPress Enter to start\n\n\
     WASD move | Space jump | mouse look (click to capture mouse)\n\
     1 medkit | G grenade | Shift dash | Q surge | E vehicle\n\
     Tab pause menu | Escape releases the mouse"
}

/// Checkpoint-slot section of the pause menu (pure text builder):
/// one line per slot 1-9 with selection marker, then controls.
pub(crate) fn slots_menu_text(slots: &[SlotInfo], selected: u32, notice: &str) -> String {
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

pub(crate) fn menu_text(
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

/// Retail-menu backdrop field (512x288 RGBA): dark CryNet green
/// gradient with a soft centre glow, horizontal scanlines, faint
/// vertical grid lines, one horizontal rule, and a soft island
/// landmass silhouette at centre (sum of fixed gaussians — the
/// retail movie draws the same mass as vector shapes).
pub(crate) fn menu_background_texture() -> (u32, u32, Vec<u8>) {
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
pub(crate) fn point_in_path(path: &[(f32, f32)], x: f32, y: f32) -> bool {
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
pub(crate) fn rasterize_frame(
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
pub(crate) fn menu_button_texture() -> (u32, u32, Vec<u8>) {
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

/// Retail button "over" (hover/selected) face (256x64 RGBA):
/// shape 215 solid fill `#ee8d0b` (200x52 polygon, bottom-left
/// chamfer legs 20px) under the shape-209 frame ring, as rendered
/// by the retail button sprite's "over" frame (FFDec sprite
/// renders). Authored in final colours; node tint stays white.
pub(crate) fn menu_over_texture() -> (u32, u32, Vec<u8>) {
    let fill_poly: [(f32, f32); 5] = [
        (200.0, 52.0),
        (20.0, 52.0),
        (0.0, 32.0),
        (0.0, 0.0),
        (200.0, 0.0),
    ];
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
    let (w, h) = (256u32, 64u32);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        for x in 0..w {
            let mut fill_hits = 0u32;
            let mut ring_hits = 0u32;
            for sy in 0..2 {
                for sx in 0..2 {
                    let px = (x as f32 + 0.25 + 0.5 * sx as f32) * 201.0 / w as f32;
                    let py = (y as f32 + 0.25 + 0.5 * sy as f32) * 57.0 / h as f32;
                    if point_in_path(&outer, px, py) && !point_in_path(&inner, px, py) {
                        ring_hits += 1;
                    } else if point_in_path(&fill_poly, px, py) {
                        fill_hits += 1;
                    }
                }
            }
            if ring_hits + fill_hits == 0 {
                continue;
            }
            let i = ((y * w + x) * 4) as usize;
            if ring_hits >= fill_hits {
                rgba[i] = 255;
                rgba[i + 1] = 255;
                rgba[i + 2] = 240;
                rgba[i + 3] = (255 * ring_hits / 4) as u8;
            } else {
                rgba[i] = 238;
                rgba[i + 1] = 141;
                rgba[i + 2] = 11;
                rgba[i + 3] = (255 * fill_hits / 4) as u8;
            }
        }
    }
    (w, h, rgba)
}

/// Button face textures swapped per state in `update_frontend_ui`
/// (retail button sprite states: normal frame vs orange "over").
#[derive(Resource)]
pub(crate) struct MenuButtonTextures {
    pub(crate) normal: Handle<Image>,
    pub(crate) over: Handle<Image>,
}

/// Retail submenu (right-side) panel frame (512x316 RGBA),
/// rasterized from the SinglePlayer.swf panel sprite (stage
/// 819x505 at (243.5, 131.5), frame with chamfered top-left
/// corner). Outer/inner rings inset 3 stage px.
pub(crate) fn menu_right_panel_texture() -> (u32, u32, Vec<u8>) {
    let outer: [(f32, f32); 5] = [
        (48.0, 0.0),
        (819.0, 0.0),
        (819.0, 505.0),
        (0.0, 505.0),
        (0.0, 48.0),
    ];
    let inner: [(f32, f32); 5] = [
        (48.0, 3.0),
        (816.0, 3.0),
        (816.0, 502.0),
        (3.0, 502.0),
        (3.0, 48.0),
    ];
    rasterize_frame(
        &outer,
        &inner,
        819.0,
        505.0,
        512,
        316,
        [255, 255, 255, 220],
        [16, 24, 18, 105],
    )
}

/// Retail menu-panel outline (256x640 RGBA), rasterized from
/// Menus_StartMenu.swf shape 203 (209x609, fill #557238): a 1px
/// frame whose top-right corner is chamfered at 45 degrees (legs
/// 48.3px), with a faint dark interior fill.
pub(crate) fn menu_panel_texture() -> (u32, u32, Vec<u8>) {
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

/// One JPEG frame out of the CRMB container -> (w, h, RGBA8).
pub(crate) fn decode_menu_bg_frame(data: &[u8], off: u64, len: u32) -> Option<(u32, u32, Vec<u8>)> {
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
pub(crate) fn menu_bg_video_path() -> Option<std::path::PathBuf> {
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
pub(crate) fn load_menu_bg_video(images: &mut Assets<Image>) -> Option<MenuBgVideo> {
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
pub(crate) fn update_menu_bg_video(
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
pub(crate) fn load_menu_logo(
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
pub(crate) fn count_mods(game_dir: &std::path::Path) -> usize {
    std::fs::read_dir(game_dir.join("Mods"))
        .map(|rd| rd.filter(|e| e.as_ref().is_ok_and(|e| e.path().is_dir())).count())
        .unwrap_or(0)
}

/// Panel heading per screen (retail chrome wording).
pub(crate) fn menu_header_text(screen: FrontendScreen) -> &'static str {
    match screen {
        FrontendScreen::Loading => "LOADING",
        FrontendScreen::Main | FrontendScreen::Pause => "MENU",
        FrontendScreen::SinglePlayer => "SINGLE PLAYER",
        FrontendScreen::Profile => "PROFILE",
        FrontendScreen::Difficulty => "SINGLE PLAYER",
        FrontendScreen::Load => "LOAD GAME",
        FrontendScreen::Settings => "OPTIONS",
        FrontendScreen::Credits => "CREDITS",
        FrontendScreen::Shutdown => "CRYNET SYSTEMS",
    }
}

// ---------------------------------------------------------------------------
// Extracted systems (Phase 2): input handling + UI update + slots.
// ---------------------------------------------------------------------------

/// Manual save slot (FPS1 snapshot bytes; parent dir created on save).
pub(crate) const SAVE_PATH: &str = "config/save.snapshot.bin";

/// Write the authoritative sim snapshot to `path`. Returns the tick.
pub(crate) fn save_snapshot_to(sim: &cryoxide_core::sim::Simulation, path: &std::path::Path) -> Result<u64, String> {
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
pub(crate) fn load_snapshot_from(sim: &mut cryoxide_core::sim::Simulation, path: &std::path::Path) -> Result<u64, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let snap = cryoxide_core::snapshot::Snapshot::from_bytes(&bytes).map_err(|e| e.to_string())?;
    let tick = snap.tick;
    *sim = snap.restore();
    Ok(tick)
}

/// Checkpoint slot range (1-based, single digit in the filename).
pub(crate) const MAX_SLOT: u32 = 9;

/// Production slot directory (`config/saves/`).
pub(crate) fn slot_dir() -> std::path::PathBuf {
    std::path::Path::new("config").join("saves")
}

pub(crate) fn slot_path(dir: &std::path::Path, slot: u32) -> Result<std::path::PathBuf, String> {
    if slot == 0 || slot > MAX_SLOT {
        return Err(format!("invalid slot {slot} (1..={MAX_SLOT})"));
    }
    Ok(dir.join(format!("slot-{slot}.snapshot.bin")))
}

/// Save to a checkpoint slot; returns the saved tick.
pub(crate) fn save_to_slot(sim: &cryoxide_core::sim::Simulation, dir: &std::path::Path, slot: u32) -> Result<u64, String> {
    save_snapshot_to(sim, &slot_path(dir, slot)?)
}

/// Load from a checkpoint slot; returns the loaded tick.
pub(crate) fn load_from_slot(sim: &mut cryoxide_core::sim::Simulation, dir: &std::path::Path, slot: u32) -> Result<u64, String> {
    load_snapshot_from(sim, &slot_path(dir, slot)?)
}

/// What a snapshot load should do given the current scene.
#[derive(Debug, PartialEq)]
pub(crate) enum LoadRequest {
    /// Snapshot belongs to the current scene: load directly.
    Direct,
    /// Snapshot belongs to another scene: transition there
    /// first, then load (deterministic scene restoration).
    Deferred(SceneKind),
}

/// Decide a snapshot load: peek the snapshot's scene_id and
/// compare with the current scene. Unknown scene ids are an
/// error (never load into the wrong presentation world).
pub(crate) fn decide_load(path: &std::path::Path, current: SceneKind) -> Result<LoadRequest, String> {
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
pub(crate) fn transition_via_slot(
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
pub(crate) struct SlotInfo {
    pub(crate) slot: u32,
    pub(crate) tick: Option<u64>,
    pub(crate) scene_id: Option<u32>,
}

/// List populated checkpoint slots in `dir` (corrupt files report None).
pub(crate) fn list_slots(dir: &std::path::Path) -> Vec<SlotInfo> {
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
pub(crate) struct SelectedSlot(pub(crate) u32);

/// Transient status line shown in the pause-menu slot section
/// (last save/load result).
#[derive(Resource, Default)]
pub(crate) struct MenuNotice(pub(crate) String);

/// Load checkpoint `slot` into the sim (direct same-scene restore,
/// or deferred through the scene-transition pipeline for
/// cross-scene slots). Shared by the pause hotkeys and the
/// frontend Load/Continue screens.
pub(crate) fn request_slot_load(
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


/// Static button caption (dynamic rows — slots/settings — are
/// built by `menu_row_label`).
/// Persisted difficulty (config/difficulty.cfg, 0=Easy..3=Delta,
/// default Normal=1). Written by the difficulty select; shown as
/// [SET] on the chosen row. No gameplay effect yet (documented).
pub(crate) const DIFFICULTY_PATH: &str = "config/difficulty.cfg";

pub(crate) fn read_difficulty() -> u8 {
    std::fs::read_to_string(DIFFICULTY_PATH)
        .ok()
        .and_then(|t| t.trim().parse::<i64>().ok())
        .map(|v| v.clamp(0, 3) as u8)
        .unwrap_or(1)
}

fn diff_label(name: &str, idx: u8, current: u8) -> String {
    if idx == current {
        format!("{name}  [SET]")
    } else {
        name.to_string()
    }
}

pub(crate) fn menu_row_label(
    item: MenuItem,
    settings: &Settings,
    slot: Option<&SlotInfo>,
    difficulty: u8,
) -> String {
    match item {
        MenuItem::SinglePlayer => "SINGLE PLAYER".to_string(),
        MenuItem::MultiPlayer => "MULTIPLAYER".to_string(),
        MenuItem::Mods => "MODS".to_string(),
        MenuItem::Profile => "PROFILE".to_string(),
        MenuItem::ProfileDefault => "DEFAULT".to_string(),
        MenuItem::DiffEasy => diff_label("EASY", 0, difficulty),
        MenuItem::DiffNormal => diff_label("NORMAL", 1, difficulty),
        MenuItem::DiffHard => diff_label("HARD", 2, difficulty),
        MenuItem::DiffDelta => diff_label("DELTA", 3, difficulty),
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
        MenuItem::SetResolution => format!(
            "RESOLUTION         <  {} x {}  >",
            settings.resolution.0, settings.resolution.1
        ),
        MenuItem::SetWindowMode => format!("WINDOW MODE        <  {}  >", settings.window_mode.label()),
        MenuItem::SetAspectRatio => format!(
            "ASPECT RATIO       <  {}  >",
            ASPECT_LABELS[(settings.aspect_ratio as usize).min(ASPECT_LABELS.len() - 1)]
        ),
        MenuItem::LaunchSdk => "LAUNCH SDK CLIENT".to_string(),
    }
}

/// Latest populated slot by tick (Continue target), if any.
/// Ties on tick resolve to the highest slot number.
pub(crate) fn latest_populated_slot(slots: &[SlotInfo]) -> Option<u32> {
    slots
        .iter()
        .filter(|s| s.tick.is_some())
        .max_by_key(|s| s.tick)
        .map(|s| s.slot)
}


#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct FrontendInputParams<'w, 's> {
    pub(crate) keys: Res<'w, ButtonInput<KeyCode>>,
    pub(crate) time: Res<'w, Time>,
    pub(crate) load: Res<'w, LoadState>,
    pub(crate) started: ResMut<'w, Started>,
    pub(crate) menu: ResMut<'w, MenuOpen>,
    pub(crate) paused: ResMut<'w, SimPaused>,
    pub(crate) frontend: ResMut<'w, Frontend>,
    pub(crate) settings: ResMut<'w, Settings>,
    pub(crate) sim: ResMut<'w, SimWorld>,
    pub(crate) scene: Res<'w, CurrentScene>,
    pub(crate) scene_request: ResMut<'w, SceneTransitionRequest>,
    pub(crate) restart: ResMut<'w, SceneRestartRequest>,
    pub(crate) pending: ResMut<'w, PendingSlotLoad>,
    pub(crate) selected_slot: ResMut<'w, SelectedSlot>,
    pub(crate) notice: ResMut<'w, MenuNotice>,
    pub(crate) suppress_grab: ResMut<'w, SuppressNextGrab>,
    pub(crate) view: ResMut<'w, PlayerView>,
    pub(crate) exit: MessageWriter<'w, bevy::app::AppExit>,
    pub(crate) cursors: Query<'w, 's, &'static mut CursorOptions, With<PrimaryWindow>>,
    pub(crate) buttons: Query<'w, 's, (&'static Interaction, &'static MenuButton)>,
    pub(crate) lights: Query<'w, 's, &'static mut DirectionalLight>,
    pub(crate) stats_text: Query<'w, 's, &'static mut Text, With<PauseStatsText>>,
    pub(crate) player_id: Option<Res<'w, PlayerId>>,
    pub(crate) debug: Res<'w, FrontendDebug>,
    pub(crate) script: ResMut<'w, FrontendScript>,
}


/// Frontend shell logic: screen sync, keyboard/mouse navigation,
/// actions (New Game / Continue / Load / Save / Settings / Credits
/// / Quit / Resume). Runs before `update_frontend_ui`.
pub(crate) fn frontend_input(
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
            MenuItem::SetResolution => Some(if up {
                SettingAction::ResolutionNext
            } else {
                SettingAction::ResolutionPrev
            }),
            MenuItem::SetWindowMode => Some(if up {
                SettingAction::WindowModeNext
            } else {
                SettingAction::WindowModePrev
            }),
            MenuItem::SetAspectRatio => Some(if up {
                SettingAction::AspectNext
            } else {
                SettingAction::AspectPrev
            }),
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
            | FrontendScreen::Difficulty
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
        // Retail flow: New Game opens the difficulty select; the
        // chosen difficulty is persisted, then the game starts.
        MenuItem::NewGame => {
            p.frontend.return_to = FrontendScreen::SinglePlayer;
            p.frontend.show_logged(FrontendScreen::Difficulty, debug);
        }
        MenuItem::DiffEasy | MenuItem::DiffNormal | MenuItem::DiffHard | MenuItem::DiffDelta => {
            let idx: u8 = match item {
                MenuItem::DiffEasy => 0,
                MenuItem::DiffNormal => 1,
                MenuItem::DiffHard => 2,
                _ => 3,
            };
            let names = ["EASY", "NORMAL", "HARD", "DELTA"];
            if let Err(e) = std::fs::write(DIFFICULTY_PATH, format!("{idx}\n")) {
                eprintln!("cryoxide: difficulty write failed ({e})");
            }
            p.notice.0 = format!("difficulty set: {}", names[idx as usize]);
            let needs_reset = p.sim.0.tick() > 0 || p.scene.0 != SceneKind::Island;
            if needs_reset {
                p.restart.0 = true;
                p.scene_request.0 = Some(SceneKind::Island);
                eprintln!("cryoxide: new game — rebuilding island scene");
            }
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
        MenuItem::SetResolution => p.settings.adjust(SettingAction::ResolutionNext),
        MenuItem::SetWindowMode => p.settings.adjust(SettingAction::WindowModeNext),
        MenuItem::SetAspectRatio => p.settings.adjust(SettingAction::AspectNext),
        MenuItem::LaunchSdk => {
            p.notice.0 = match launch_sdk_client(&p.settings) {
                Ok(pid) => format!("SDK CLIENT STARTED (pid {pid})"),
                Err(e) => format!("SDK CLIENT FAILED: {e}"),
            };
            eprintln!("cryoxide: {}", p.notice.0);
        }
    }
    if debug && matches!(item, MenuItem::SetFov | MenuItem::SetSens | MenuItem::SetVolume | MenuItem::SetShadows | MenuItem::SetVsync | MenuItem::SetResolution | MenuItem::SetWindowMode | MenuItem::SetAspectRatio) {
        eprintln!("cryoxide: frontend settings {}", settings_summary(&p.settings));
    }
}

/// One-line settings summary for frontend debug logs.
pub(crate) fn settings_summary(s: &Settings) -> String {
    format!(
        "fov={:.0} sens={:.4} vol={:.2} shadows={} vsync={} res={}x{} mode={} aspect={}",
        s.fov_deg,
        s.sensitivity,
        s.volume,
        s.shadows,
        s.vsync,
        s.resolution.0,
        s.resolution.1,
        s.window_mode.name(),
        s.aspect_ratio
    )
}


#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct FrontendUiParams<'w, 's> {
    pub(crate) time: Res<'w, Time>,
    pub(crate) started: Res<'w, Started>,
    pub(crate) menu: Res<'w, MenuOpen>,
    pub(crate) load: Res<'w, LoadState>,
    pub(crate) frontend: ResMut<'w, Frontend>,
    pub(crate) settings: Res<'w, Settings>,
    pub(crate) selected_slot: Res<'w, SelectedSlot>,
    pub(crate) notice: Res<'w, MenuNotice>,
    pub(crate) bg_video: Option<Res<'w, MenuBgVideo>>,
    pub(crate) btn_textures: Res<'w, MenuButtonTextures>,
    pub(crate) window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    // Node accesses: pairwise disjoint through Without filters
    // (Bevy validates this at system init).
    pub(crate) root: Query<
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
            Without<MenuButtonColumn>,
            Without<MenuRightPanel>,
        ),
    >,
    pub(crate) bg_image: Query<'w, 's, &'static mut ImageNode, (With<MenuBg>, Without<Button>)>,
    pub(crate) column: Query<
        'w,
        's,
        &'static mut Node,
        (With<MenuButtonColumn>, Without<MenuRoot>, Without<Button>),
    >,
    pub(crate) right_panel: Query<
        'w,
        's,
        &'static mut Node,
        (
            With<MenuRightPanel>,
            Without<MenuRoot>,
            Without<Button>,
            Without<MenuButtonColumn>,
        ),
    >,
    pub(crate) header: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut Node),
        (
            With<MenuPanelHeader>,
            Without<MenuButtonText>,
            Without<MenuScaledText>,
            Without<Button>,
            Without<MenuButtonColumn>,
            Without<MenuRightPanel>,
            Without<CreditsText>,
            Without<LoadingText>,
            Without<PauseStatsText>,
            Without<MenuRightHeaderText>,
            Without<MenuRoot>,
        ),
    >,
    pub(crate) right_header: Query<
        'w,
        's,
        (&'static mut Text, &'static mut TextFont, &'static mut Node),
        (
            With<MenuRightHeaderText>,
            Without<MenuButtonText>,
            Without<MenuScaledText>,
            Without<Button>,
            Without<MenuButtonColumn>,
            Without<MenuRightPanel>,
            Without<CreditsText>,
            Without<LoadingText>,
            Without<PauseStatsText>,
            Without<MenuPanelHeader>,
            Without<MenuRoot>,
        ),
    >,
    pub(crate) scaled: Query<
        'w,
        's,
        (&'static MenuScaledText, &'static mut TextFont),
        (Without<MenuButtonText>, Without<MenuPanelHeader>, Without<MenuRightHeaderText>),
    >,
    pub(crate) buttons: Query<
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
            Without<MenuButtonColumn>,
        ),
    >,
    pub(crate) blocks: Query<
        'w,
        's,
        (&'static mut Node, Has<CreditsText>, Has<LoadingText>, Has<PauseStatsText>),
        (
            Or<(With<CreditsText>, With<LoadingText>, With<PauseStatsText>)>,
            Without<MenuRoot>,
            Without<Button>,
            Without<MenuPanelHeader>,
            Without<MenuRightHeaderText>,
            Without<MenuButtonColumn>,
            Without<MenuRightPanel>,
        ),
    >,
    pub(crate) labels: Query<
        'w,
        's,
        (
            &'static MenuButtonText,
            &'static mut Text,
            &'static mut TextColor,
            &'static mut TextFont,
        ),
        (Without<MenuScaledText>, Without<MenuPanelHeader>, Without<MenuRightHeaderText>),
    >,
    pub(crate) loading_text: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<LoadingText>,
            Without<MenuButtonText>,
            Without<NoticeText>,
            Without<MenuPanelHeader>,
            Without<MenuRightHeaderText>,
        ),
    >,
    pub(crate) notice_text: Query<
        'w,
        's,
        &'static mut Text,
        (
            With<NoticeText>,
            Without<MenuButtonText>,
            Without<LoadingText>,
            Without<MenuPanelHeader>,
            Without<MenuRightHeaderText>,
        ),
    >,
}

/// Frontend rendering: root visibility/fade, per-screen row
/// visibility + highlight pulse, dynamic labels, credits /
/// loading / notice / pause-stats blocks.
pub(crate) fn update_frontend_ui(mut p: FrontendUiParams) {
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
            | FrontendScreen::Difficulty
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
    // Retail "min" state: while a submenu is open the start
    // panel is minimized to its empty outline and the submenu
    // lives in the right-side panel (stage 243.5,131.5 819x505).
    let right_open = matches!(
        screen,
        FrontendScreen::SinglePlayer
            | FrontendScreen::Profile
            | FrontendScreen::Settings
            | FrontendScreen::Load
            | FrontendScreen::Difficulty
    );
    if let Ok(mut node) = p.column.single_mut() {
        if right_open {
            node.left = Val::Percent(20.0);
            node.top = Val::Percent(28.5);
            node.width = Val::Percent(24.0);
        } else {
            node.left = Val::Percent(13.88);
            node.top = Val::Percent(32.76);
            node.width = Val::Percent(14.72);
        }
    }
    if let Ok(mut node) = p.right_panel.single_mut() {
        node.display = if right_open { Display::Flex } else { Display::None };
    }
    if let Ok((mut text, mut font, mut node)) = p.right_header.single_mut() {
        node.display = if right_open { Display::Flex } else { Display::None };
        let want = menu_header_text(screen);
        if text.0 != want {
            text.0 = want.to_string();
        }
        font.font_size = 19.0 * scale;
    }
    if let Ok((mut text, mut font, mut node)) = p.header.single_mut() {
        node.display = if right_open { Display::None } else { Display::Flex };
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
        // Retail button states: "over" (hover/selected) shows the
        // orange fill texture; normal shows the #557238 frame.
        let over = is_selected || matches!(interaction, Interaction::Hovered | Interaction::Pressed);
        let tint = match interaction {
            Interaction::Pressed => Color::srgba(0.82, 0.82, 0.82, 1.0),
            _ if over => Color::WHITE,
            _ => Color::srgba(0.333, 0.447, 0.22, 0.95),
        };
        let _ = pulse;
        if let Some(img) = image.as_deref_mut() {
            img.color = tint;
            img.image = if over {
                p.btn_textures.over.clone()
            } else {
                p.btn_textures.normal.clone()
            };
        }
        bg.0 = Color::srgba(0.01, 0.035, 0.02, 0.85);
    }
    let difficulty = read_difficulty();
    for (label, mut text, mut color, mut font) in p.labels.iter_mut() {
        font.font_size = label_size * scale;
        let item = label.0;
        let slot_info = match item {
            MenuItem::Slot(n) => slots.iter().find(|s| s.slot == n),
            _ => None,
        };
        let is_selected = Some(item) == selected_item;
        let mut new_label = menu_row_label(item, &p.settings, slot_info, difficulty);
        if is_selected && big_rows {
            new_label.push_str(" \u{00bb}");
        }
        if text.0 != new_label {
            text.0 = new_label;
        }
        color.0 = if is_selected && big_rows {
            // Dark text on the retail orange "over" fill.
            Color::srgba(0.08, 0.07, 0.05, 1.0)
        } else if is_selected {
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


pub(crate) fn spawn_frontend_shell(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    asset_server: &AssetServer,
    game_dir: &std::path::Path,
) {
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
        let menu_bg_tex = make_image(images, &menu_background_texture(), true);
        // Retail background video when the extracted container is
        // present; the generated field above is the fallback.
        let menu_bg_video = load_menu_bg_video(images);
        let menu_bg_handle = match &menu_bg_video {
            Some(v) => v.handle.clone(),
            None => menu_bg_tex.clone(),
        };
        if let Some(v) = menu_bg_video {
            commands.insert_resource(v);
        }
        let menu_btn_tex = make_image(images, &menu_button_texture(), true);
        let menu_over_tex = make_image(images, &menu_over_texture(), true);
        commands.insert_resource(MenuButtonTextures {
            normal: menu_btn_tex.clone(),
            over: menu_over_tex,
        });
        let menu_panel_tex = make_image(images, &menu_panel_texture(), true);
        let menu_right_panel_tex = make_image(images, &menu_right_panel_texture(), true);
        let menu_logo_tex = load_menu_logo(game_dir, images);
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
                // Right-side submenu panel (hidden until a submenu
                // opens; stage 243.5,131.5 size 819x505).
                parent.spawn((
                    MenuRightPanel,
                    ImageNode {
                        image: menu_right_panel_tex.clone(),
                        color: Color::srgba(0.333, 0.447, 0.22, 0.95),
                        ..Default::default()
                    },
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(17.83),
                        top: Val::Percent(17.12),
                        width: Val::Percent(59.96),
                        height: Val::Percent(65.75),
                        display: Display::None,
                        ..Default::default()
                    },
                ));
                parent.spawn((
                    MenuRightHeaderText,
                    Text::new("SINGLE PLAYER"),
                    TextFont { font: menu_font.clone(), font_size: 19.0, ..Default::default() },
                    TextColor(Color::srgba(0.62, 0.95, 0.62, 1.0)),
                    Node {
                        position_type: PositionType::Absolute,
                        left: Val::Percent(19.3),
                        top: Val::Percent(23.4),
                        display: Display::None,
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
                parent.spawn((
                    MenuButtonColumn,
                    Node {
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
                })).with_children(|col| {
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

}


/// Command line for the C++ SDK client. The Rust frontend is the menu, so the
/// client is started with the chosen display settings and a direct level start
/// (`+map`), which bypasses its Flash start menu.
pub(crate) fn sdk_client_args(settings: &Settings, map: &str) -> Vec<String> {
    let fullscreen = settings.window_mode == WindowMode::Fullscreen;
    let borderless = settings.window_mode != WindowMode::Windowed;
    vec![
        "+r_Fullscreen".to_string(),
        if fullscreen { "1" } else { "0" }.to_string(),
        "+r_Width".to_string(),
        settings.resolution.0.to_string(),
        "+r_Height".to_string(),
        settings.resolution.1.to_string(),
        "+r_AspectRatio".to_string(),
        settings.aspect_ratio.to_string(),
        "+r_Borderless".to_string(),
        if borderless { "1" } else { "0" }.to_string(),
        "+map".to_string(),
        map.to_string(),
    ]
}

/// Spawns the SDK client. The executable and the level can be overridden with
/// `CRYOXIDE_SDK_CLIENT` and `CRYOXIDE_SDK_MAP`.
pub(crate) fn launch_sdk_client(settings: &Settings) -> Result<u32, String> {
    let client = std::env::var("CRYOXIDE_SDK_CLIENT").unwrap_or_else(|_| {
        "tools/sdk_build/build/linux-gcc-release/CrysisClient".to_string()
    });
    let map = std::env::var("CRYOXIDE_SDK_MAP").unwrap_or_else(|_| "island".to_string());
    let mut cmd = std::process::Command::new(&client);
    cmd.args(sdk_client_args(settings, &map))
        .env("CRYSIS_WIDTH", settings.resolution.0.to_string())
        .env("CRYSIS_HEIGHT", settings.resolution.1.to_string())
        .env("CRYSIS_BORDERLESS", if settings.window_mode == WindowMode::Windowed { "0" } else { "1" });
    let child = cmd.spawn().map_err(|e| format!("cannot start {client}: {e}"))?;
    Ok(child.id())
}

#[cfg(test)]
mod frontend_tests {
    use super::*;
    use crate::settings::{Settings, WindowMode};

    #[test]
    fn sdk_client_args_carry_display_settings() {
        let mut s = Settings::default();
        s.resolution = (1600, 900);
        s.window_mode = WindowMode::Borderless;
        s.aspect_ratio = 4;
        assert_eq!(
            sdk_client_args(&s, "island"),
            vec![
                "+r_Fullscreen", "0", "+r_Width", "1600", "+r_Height", "900",
                "+r_AspectRatio", "4", "+r_Borderless", "1", "+map", "island"
            ]
        );
        s.window_mode = WindowMode::Fullscreen;
        assert_eq!(sdk_client_args(&s, "island")[1], "1");
        s.window_mode = WindowMode::Windowed;
        assert_eq!(sdk_client_args(&s, "island")[9], "0");
    }
}
