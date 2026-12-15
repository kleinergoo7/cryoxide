# Retail main menu — native reimplementation notes

The retail start menu is the Scaleform movie `Libs/UI/Menus_StartMenu.swf`
(GameData.pak; stage 1366×768 @ 30 fps, 1 frame root). This port
reimplements it natively in Bevy UI from measured stage geometry —
no Flash runtime, no screenshot tracing.

## Measured geometry (stage px, 1366×768)

Extracted with FFDec (shape SVG export + PlaceObject2/3 placement
decoding; PlaceObject2 flags: 0x02 character, 0x04 matrix, 0x08
colour transform, 0x10 ratio, 0x20 name, 0x40 clip depth; PO3 has a
second flags byte, then depth, character, matrix…).

- `MainMenu` sprite (1690) is placed in the root; inside it:
  - `StartMenu` sprite (405) at **(185.6, 191.6)**.
  - Logo sprite (202) at (385.2, 82.0) with internal negative
    offsets; the placed logo bitmap frame is **401×129**.
  - Version text (28) at (1094, 688).
- Inside `StartMenu` (405), the seven buttons settle at local
  **x=4, y=60+60·i** (i=0..6), each **201×57** — button sprites
  328/332/336/340/344/… at depths 15/38/61/84/107/130 after the
  intro tween (they start at y=503 and slide in).
- Panel shape **203** (209×609, fill `#557238`): 1 px even-odd
  frame; top-right chamfer legs **48.3 px** (160.7,0)→(209,48.3);
  path points are used verbatim in `menu_panel_texture`.
- Button shape **209** (201×57, fill `#557238`): outer
  (201,57)(20.3,57)(0,36.7)(0,0)(201,0); inner inset 1 px.
  Rasterized verbatim in `menu_button_texture` (normal tint
  (0.333, 0.447, 0.220) reproduces `#557238` exactly).
- Button texture `Menus_StartMenu_Texture2.dds` (512×128) is the
  CRYSIS logotype (silver); retail colour-transforms it to a flat
  green silhouette — reproduced by keeping only its alpha mask
  with constant RGB (145, 242, 158).

Layout math: stage coordinates map to window percents as
`left% = x/1366·100`, `top% = y/768·100`, sizes likewise; text
sizes scale with window height/720 (authored base at 720p).

## Behaviour (decompiled ActionScript, sprite 405 frame 36)

- Buttons `Btn1_1…Btn1_6`, focus ids `"1.1"…"1.6"`, `_focusrect=false`.
- Hover (`on(rollOver)`) → neighbour sprite `gotoAndPlay("over")`
  + `fscommand("menu_highlight")`. Here: hover selects the row
  (same selection state the keyboard arrows move).
- Release (`onRelease`) → exactly one submenu visible
  (`SinglePlayer`/`MultiPlayer`/`Profile`/`Options`/
  `CreditsDemo`), the others hidden, pressed button
  `gotoAndPlay("over")`, `StartBtnPressed = n`,
  `gotoAndStop("min")` (start panel minimizes) + `play()`.
  Credits hides the whole root and loads `Menus_Credits.gfx`.
- Quit (`Btn1_6`) → `QuitOpened = 1`, `Shutdown_M.gotoAndPlay("open")`:
  a **confirmation popup**, never an immediate exit. Reproduced
  as the `Shutdown` screen (YES → exit, NO/Esc → back).
- `fscommand("MenuOpened")` on open.

Our state machine (`menu_items_for`/`menu_move`/activation in
`crates/cryoxide_app/src/main.rs`, oracle-checked by
`tools/frontend_oracle.py`) implements: wrap-around selection,
hover=select, Enter/click=activate, Esc=back, one submenu at a
time, quit confirmation.

## Background video

`Game/Localized/Video/bg.sfd` (MPEG-1, 720×488, **29.97 fps** from
the sequence header, ~115 s, loops) is the world-map→island zoom
behind the menu. `tools/extract_menu_bg.py` repacks every frame
(native rate — 10/20 fps resampling visibly stepped) as JPEGs into
`assets/menu_bg.crmb`; the app decodes and swaps frames while the
frontend is visible, under the dark green multiply measured
against the retail frame (tint 0.32/0.50/0.36 — the earlier bright
0.42/0.95/0.5 wash was wrong and was re-measured).

## Documented deviations (not faked)

- Submenu screens now use the retail layout: the start panel
  minimizes to its empty outline (`gotoAndStop("min")` end state)
  and content moves to the right-side panel (stage 243.5,131.5,
  819x505, chamfered top-left). The intro/outro slide tweens
  themselves are replaced by our fade. Button "over" state is the
  retail orange fill (shape 215, #ee8d0b) with a `»` marker.
- Difficulty select (Easy/Normal/Hard/Delta) is present and the
  choice is persisted (`config/difficulty.cfg`, shown as [SET]);
  it has no gameplay effect yet (no difficulty scaling in sim).
- MULTIPLAYER shows an honest "not available" notice (no network
  backend exists); MODS reports the genuine count of
  `<game>/Mods` folders but loading mods is unsupported.
- PROFILE exposes only the persisted Default profile (our
  settings file); retail profile creation/deletion does not exist.
- Single Player difficulty choice is stored but not yet applied
  to gameplay (no difficulty scaling in sim).
- Typeface is Noto Sans Condensed Bold (OFL, bundled) — the
  closest free match to Agency FB; glyph metrics differ slightly.
