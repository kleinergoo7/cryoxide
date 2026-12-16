#!/usr/bin/env python3
"""Independent frontend oracle for cryoxide_app's menu logic.

Reimplements from the documented spec (no shared code with the Rust,
float64 for the settings arithmetic):

- Settings::normalized: fov clamp [60, 110], sensitivity [0.0005, 0.01],
  volume [0, 1].
- Settings::adjust: FOV +/-5 clamped, sensitivity *1.25 or /1.25
  clamped, volume +/-0.1 clamped, shadows toggled.
- settings file format: "# CryOxide settings (written by the settings
  screen)" header, then `fov_deg = <f32>`, `sensitivity = <f32>`,
  `volume = <f32>`, `shadows = <true|false>`, then `bind_<action> =
  <KEY>` lines. Parsing ignores unknown/malformed lines, accepts
  `shadows` as true/false/1/0 (other text -> false is NOT the spec:
  only "true"/"1" enable), clamps numeric fields on load.
- menu_items_for(screen, has_continue): Main (retail order) =
  SinglePlayer, MultiPlayer, Mods, Profile, Settings, Credits,
  Quit; SinglePlayer = NewGame, [ContinueGame if has_continue],
  LoadGame, Back; Profile = ProfileDefault, Back;
  Pause = Resume, SaveCheckpoint, LoadGame, Settings, QuitToMenu,
  Quit; Load = Slot(1..9), Back; Settings = SetFov, SetSens,
  SetVolume, SetShadows, Back; Credits = Back; Loading = empty.
- synced_screen(current, load_done, started, menu_open): Loading gates
  everything; before start Loading/Pause collapse to Main (other
  sub-screens stay); after start, menu_open pulls Main/Loading/Credits
  into Pause; otherwise current.
- menu_move(selected, len, down): wrap-around, 0 for an empty list.
- latest_populated_slot(slots): highest tick among readable slots.

Names in this fixture are the Rust `Debug` spellings (e.g. `Slot(3)`,
`ArrowDown`, `Settings`).

Fixture: analysis/fixtures/frontend_oracle.txt, one record per line,
`#` comments, tokens whitespace-separated (spaces inside a token are
encoded as `~`; `none` = no items / no slot):
  adjust <n> <action:n> <exp_fov> <exp_sens> <exp_vol> <exp_shadows:0|1>
      actions: fovup fovdown senseup sensedown volup voldown shadows
      (replayed from Settings::default: 75, 0.0025, 1.0, shadows on)
  clamp <fov> <sens> <vol> <exp_fov> <exp_sens> <exp_vol>
  parse <text~with~pipes~for~newlines> <exp_fov> <exp_sens> <exp_vol> <exp_shadows:0|1>
  canon <fov> <sens> <vol> <shadows:0|1> <expected_text_with_|_for_newlines>
  screen <current> <load_done:0|1> <started:0|1> <menu_open:0|1> <expect>
  move <selected> <len> <down:0|1> <expect>
  items <screen> <has_continue:0|1> <item...|none>
  latest <slot:tick|slot:corrupt ...|none> <expect_slot|none>
  script <text> <key...>

Regenerate with: python3 tools/frontend_oracle.py
"""
import math

FOV_RANGE = (60.0, 110.0)
SENS_RANGE = (0.0005, 0.01)
VOL_RANGE = (0.0, 1.0)


def fmt(v):
    if isinstance(v, bool):
        return "1" if v else "0"
    if isinstance(v, float):
        if v == 0.0:
            return "0"
        return f"{v:.9g}"
    return str(v)


def clamp(v, lo, hi):
    return min(max(v, lo), hi)


def normalized(fov, sens, vol):
    return (clamp(fov, *FOV_RANGE), clamp(sens, *SENS_RANGE), clamp(vol, *VOL_RANGE))


def adjust(settings, action):
    fov, sens, vol, shadows = settings
    if action == "fovup":
        fov = min(fov + 5.0, FOV_RANGE[1])
    elif action == "fovdown":
        fov = max(fov - 5.0, FOV_RANGE[0])
    elif action == "senseup":
        sens = min(sens * 1.25, SENS_RANGE[1])
    elif action == "sensedown":
        sens = max(sens / 1.25, SENS_RANGE[0])
    elif action == "volup":
        vol = min(vol + 0.1, VOL_RANGE[1])
    elif action == "voldown":
        vol = max(vol - 0.1, VOL_RANGE[0])
    elif action == "shadows":
        shadows = not shadows
    else:
        raise ValueError(action)
    return (fov, sens, vol, shadows)


def parse_settings(text):
    fov, sens, vol, shadows, vsync = 75.0, 0.0025, 1.0, True, True
    for line in text.split("\n"):
        line = line.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            continue
        k, v = (p.strip() for p in line.split("=", 1))
        if k.startswith("bind_"):
            continue
        if k == "shadows":
            shadows = v in ("true", "1")
            continue
        if k == "vsync":
            vsync = v in ("true", "1")
            continue
        try:
            num = float(v)
        except ValueError:
            continue
        if not math.isfinite(num):
            continue
        if k == "fov_deg":
            fov = num
        elif k == "sensitivity":
            sens = num
        elif k == "volume":
            vol = num
    return normalized(fov, sens, vol) + (shadows, vsync)


def canon_settings(fov, sens, vol, shadows, vsync=True):
    lines = [
        "# CryOxide settings (written by the settings screen)",
        f"fov_deg = {fmt(fov)}",
        f"sensitivity = {fmt(sens)}",
        f"volume = {fmt(vol)}",
        f"shadows = {'true' if shadows else 'false'}",
        f"vsync = {'true' if vsync else 'false'}",
        "resolution = 1920x1080",
        "window_mode = windowed",
        "aspect_ratio = 4",
    ]
    for action in ["forward", "back", "left", "right", "jump", "medkit",
                   "grenade", "dash", "surge", "use", "pause", "console"]:
        lines.append(f"bind_{action} = {DEFAULT_BINDS[action]}")
    return lines


DEFAULT_BINDS = {
    "forward": "W", "back": "S", "left": "A", "right": "D", "jump": "SPACE",
    "medkit": "1", "grenade": "G", "dash": "SHIFT", "surge": "Q",
    "use": "E", "pause": "TAB", "console": "GRAVE",
}


def items(screen, has_continue):
    if screen == "Loading":
        return []
    if screen == "Main":
        return ["SinglePlayer", "MultiPlayer", "Mods", "Profile",
                "Settings", "Credits", "LaunchSdk", "Quit"]
    if screen == "SinglePlayer":
        out = ["NewGame"]
        if has_continue:
            out.append("ContinueGame")
        return out + ["LoadGame", "Back"]
    if screen == "Profile":
        return ["ProfileDefault", "Back"]
    if screen == "Difficulty":
        return ["DiffEasy", "DiffNormal", "DiffHard", "DiffDelta", "Back"]
    if screen == "Pause":
        return ["Resume", "SaveCheckpoint", "LoadGame", "Settings", "QuitToMenu", "Quit"]
    if screen == "Load":
        return [f"Slot({n})" for n in range(1, 10)] + ["Back"]
    if screen == "Settings":
        return ["SetFov", "SetSens", "SetVolume", "SetShadows", "SetVsync",
                "SetResolution", "SetWindowMode", "SetAspectRatio", "Back"]
    if screen == "Credits":
        return ["Back"]
    if screen == "Shutdown":
        return ["QuitYes", "QuitNo"]
    raise ValueError(screen)


def synced(current, load_done, started, menu_open):
    if not load_done:
        return "Loading"
    if not started:
        return "Main" if current in ("Loading", "Pause") else current
    if menu_open and current in ("Loading", "Main", "Credits"):
        return "Pause"
    return current


def menu_move(selected, length, down):
    if length == 0:
        return 0
    return (selected + 1) % length if down else (selected + length - 1) % length


def latest(slots):
    """Latest slot by tick; ties resolve to the highest slot number."""
    readable = [(tick, slot) for slot, tick in slots if tick is not None]
    return max(readable)[1] if readable else None


def hud_line(health, max_health, medkits, grenades, dash, surge, vehicle):
    """HUD text spec: rounded HP, item counts, cooldown-or-ready,
    optional vehicle status appended after ' | '."""
    def ready(rem):
        return "ready" if rem == 0 else f"CD {rem}"

    base = (
        f"HP {health:.0f}/{max_health:.0f} | [1] Medkit x{medkits}  [G] Grenade x{grenades} | "
        f"[Shift] Dash {ready(dash)}  [Q] Surge {ready(surge)}"
    )
    return base if vehicle == "" else f"{base} | {vehicle}"


def input_frame(accel, jump, fire, aim, medkit, grenade, dash, surge,
                throttle, steer, brake, enter, exit_):
    """InputFrame mapping spec: every gameplay flag copied to its
    documented field, damage always 0 (projectiles set it)."""
    return [accel[0], accel[1], accel[2], jump, 0.0, fire, aim[0], aim[1], aim[2],
            medkit, grenade, dash, surge, throttle, steer, brake, enter, exit_]


def script_keys(text):
    m = {
        "up": "ArrowUp", "down": "ArrowDown", "left": "ArrowLeft",
        "right": "ArrowRight", "enter": "Enter", "return": "Enter",
        "space": "Space", "escape": "Escape", "esc": "Escape", "tab": "Tab",
    }
    return [m[t.strip().lower()] for t in text.split(",") if t.strip().lower() in m]


def main():
    lines = [
        "# frontend_oracle.txt -- independent frontend/menu oracle.",
        "# Generated by tools/frontend_oracle.py (float64 spec reimplementation).",
        "# Format: see the docstring in tools/frontend_oracle.py.",
    ]
    # adjust sequences
    seqs = [
        ["fovup", "fovup", "fovup", "fovup", "fovup", "fovup", "fovup", "fovup"],
        ["fovdown"] * 5,
        ["senseup"] * 8,
        ["sensedown"] * 12,
        ["volup"] * 12,
        ["voldown"] * 12,
        ["shadows", "shadows", "shadows"],
        ["fovup", "senseup", "volup", "shadows", "fovdown", "sensedown", "voldown"],
    ]
    for seq in seqs:
        s = (75.0, 0.0025, 1.0, True)
        for a in seq:
            s = adjust(s, a)
        lines.append(
            f"adjust {len(seq)} {' '.join(seq)} {fmt(s[0])} {fmt(s[1])} {fmt(s[2])} {fmt(s[3])}"
        )
    # clamp on load
    for fov, sens, vol in [(500.0, 2.0, 5.0), (-5.0, 0.0, -1.0), (75.0, 0.0025, 1.0)]:
        e = normalized(fov, sens, vol)
        lines.append(f"clamp {fmt(fov)} {fmt(sens)} {fmt(vol)} {fmt(e[0])} {fmt(e[1])} {fmt(e[2])}")
    # parse cases (newlines -> |)
    parse_cases = [
        "# only a header\nfov_deg = 90\nsensitivity = 0.005\nvolume = 0.5\nshadows = false",
        "fov_deg = 500\nsensitivity = notanumber\nvolume = -3\nfoo = 1\ngarbage line\n",
        "shadows = 1\nshadows = 0\nfov_deg = 61.5",
        "fov_deg = nan\nsensitivity = inf\nvolume = 0.25\nshadows = maybe",
        "fov_deg = 70\nbind_forward = W\nsensitivity = 0.001",
    ]
    for text in parse_cases:
        e = parse_settings(text.replace("|", "\n"))
        lines.append(
            f"parse {text.replace(' ', '~').replace(chr(10), '|')} {fmt(e[0])} {fmt(e[1])} {fmt(e[2])} {fmt(e[3])}"
        )
    # canonical serialisation (exact text; only exactly-representable values)
    for fov, sens, vol, sh in [(75.0, 0.0025, 1.0, True), (80.0, 0.005, 0.5, False), (60.0, 0.01, 0.0, True)]:
        canon = canon_settings(fov, sens, vol, sh)
        encoded = '|'.join(canon).replace(' ', '~')
        lines.append(f"canon {fmt(fov)} {fmt(sens)} {fmt(vol)} {fmt(sh)} {encoded}")
    # screen sync
    screens = ["Loading", "Main", "SinglePlayer", "Profile", "Difficulty", "Load", "Settings", "Credits", "Pause", "Shutdown"]
    for cur in screens:
        for load_done in (0, 1):
            for started in (0, 1):
                for menu_open in (0, 1):
                    if not load_done and (started or menu_open):
                        continue  # unreachable combinations kept out
                    e = synced(cur, bool(load_done), bool(started), bool(menu_open))
                    lines.append(f"screen {cur} {load_done} {started} {menu_open} {e}")
    # navigation
    for sel, ln, down in [(0, 5, 1), (4, 5, 1), (0, 5, 0), (3, 5, 0), (0, 0, 1), (2, 1, 1), (2, 1, 0)]:
        lines.append(f"move {sel} {ln} {down} {menu_move(sel, ln, bool(down))}")
    # item lists
    for screen in screens:
        for hc in (0, 1):
            its = items(screen, bool(hc))
            lines.append(f"items {screen} {hc} {' '.join(its) if its else 'none'}")
    # latest populated slot
    latest_cases = [
        ([], None),
        ([(1, 10), (2, None), (3, 99)], 3),
        ([(4, None)], None),
        ([(5, 7), (6, 7)], 6),  # ties resolve to the highest slot number
        ([(7, 1000), (2, 3)], 7),
    ]
    for slots, exp in latest_cases:
        enc = " ".join(f"{s}:{'corrupt' if t is None else t}" for s, t in slots) or "none"
        lines.append(f"latest {enc} {'none' if exp is None else exp}")
    # script parsing
    for text in [
        "down,down,enter,escape,tab,bogus,space,right,left,up",
        " Down , DOWN , return , Esc ",
        "",
        "enter,,",
    ]:
        keys = script_keys(text)
        enc = text.replace(" ", "~") if text else "empty"
        lines.append(f"script {enc} {' '.join(keys) if keys else 'none'}")
    # HUD line formatting (spaces encoded as ~; none = no vehicle).
    hud_cases = [
        (87.4, 100.0, 2, 1, 0, 12, ""),
        (100.0, 100.0, 0, 0, 35, 0, ""),
        (0.4, 100.0, 99, 99, 1200, 7, "Vehicle speed 12.3 m/s"),
    ]
    for health, mx, med, gre, dash, surge, veh in hud_cases:
        exp = hud_line(health, mx, med, gre, dash, surge, veh)
        lines.append(
            f"hud {fmt(health)} {fmt(mx)} {med} {gre} {dash} {surge} "
            f"{veh.replace(' ', '~') or 'none'} {exp.replace(' ', '~')}"
        )
    # Input-frame mapping (1 = true; expected 18 values).
    input_cases = [
        ((0.0, 0.0, 0.0), 0, dict(fire=0, aim=(0.0, 0.0, 0.0), medkit=0, grenade=0,
                                 dash=0, surge=0, throttle=0.0, steer=0.0, brake=0,
                                 enter=0, exit=0)),
        ((3.0, 0.0, -1.5), 1, dict(fire=1, aim=(0.6, 0.0, -0.8), medkit=1, grenade=1,
                                 dash=1, surge=1, throttle=0.5, steer=-0.25, brake=1,
                                 enter=1, exit=0)),
        ((0.0, 0.0, 0.0), 0, dict(fire=0, aim=(-1.0, 0.2, 0.3), medkit=0, grenade=1,
                                 dash=0, surge=1, throttle=-1.0, steer=1.0, brake=0,
                                 enter=0, exit=1)),
    ]
    for accel, jump, c in input_cases:
        exp = input_frame(accel, jump, c["fire"], c["aim"], c["medkit"], c["grenade"],
                          c["dash"], c["surge"], c["throttle"], c["steer"], c["brake"],
                          c["enter"], c["exit"])
        lines.append(
            f"input {fmt(accel[0])} {fmt(accel[1])} {fmt(accel[2])} {jump} "
            f"{c['fire']} {fmt(c['aim'][0])} {fmt(c['aim'][1])} {fmt(c['aim'][2])} "
            f"{c['medkit']} {c['grenade']} {c['dash']} {c['surge']} "
            f"{fmt(c['throttle'])} {fmt(c['steer'])} {c['brake']} {c['enter']} {c['exit']} "
            f"{' '.join(fmt(v) for v in exp)}"
        )
    dest = "analysis/fixtures/frontend_oracle.txt"
    with open(dest, "w") as f:
        f.write("\n".join(lines) + "\n")
    print(f"wrote {dest} ({len(lines) - 3} records)")


if __name__ == "__main__":
    main()
