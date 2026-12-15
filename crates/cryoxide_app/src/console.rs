//! Developer console: typed commands, bounded log, overlay systems.

use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use cryoxide_bevy::SimWorld;
use crate::frontend::{LoadRequest, SAVE_PATH, decide_load,
    load_snapshot_from, save_snapshot_to, slot_path};
use crate::settings::{Keybinds, key_name, parse_key_name};
use crate::{CurrentScene, MenuOpen, PendingSlotLoad, SceneKind, SceneTransitionRequest,
    Settings, list_slots, load_from_slot, save_to_slot, slot_dir, transition_via_slot};

#[derive(Resource, Default)]
pub(crate) struct DevConsole {
    pub(crate) open: bool,
    pub(crate) input: String,
    /// Line submitted this frame, drained by the executor.
    pub(crate) pending: Option<String>,
    pub(crate) history: Vec<String>,
    pub(crate) log: Vec<String>,
}

impl DevConsole {
    pub(crate) fn type_text(&mut self, text: &str) {
        for c in text.chars() {
            if !c.is_control() {
                self.input.push(c);
            }
        }
    }

    pub(crate) fn backspace(&mut self) {
        self.input.pop();
    }

    /// Move the current line to `pending` (empty lines are ignored).
    pub(crate) fn submit(&mut self) {
        let line = std::mem::take(&mut self.input);
        if line.trim().is_empty() {
            return;
        }
        self.history.push(line.clone());
        self.pending = Some(line);
    }

    pub(crate) fn push_log(&mut self, line: impl Into<String>) {
        self.log.push(line.into());
        while self.log.len() > 12 {
            self.log.remove(0);
        }
    }
}

#[derive(Component)]
pub(crate) struct ConsoleRoot;

#[derive(Component)]
pub(crate) struct ConsoleText;

/// One parsed console line.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ConsoleCommand {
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

pub(crate) fn parse_console_command(line: &str) -> ConsoleCommand {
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


/// Capture typed text for the developer console (`` ` `` toggles it).
pub(crate) fn console_input(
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
pub(crate) fn console_execute(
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
pub(crate) fn update_console_ui(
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

