---
paths:
  - "crates/shell/src/overlay/**"
---

# shell overlay

`overlay/`: `Layer` (window mode; `over.rs` the way over the game and back, `inside.rs` its IN-GAME side), `InGame`, `Hud`, `Glance`, `Notes`, `Docks`, the OVERLAY tab.

## Surface
- `Layer`: `toggle`, `enter`, `leave`, `press(Slot)` (a click as the key), `is_over`, `exclusive`, `hotkey`, `key(Slot)`, setters. Emits `Playing` (on change only) and `Pressed(Slot)`; tells `Input` its `input::Hud` (`Off`, `Over`, `Inside` once the layer takes keys in the game, cleared first on the way out).
- `InGame`: the one owner of the live run's canvas and the one resolution of its mode (`mode`: the game's `GameProfile::overlay`, else the tab's; OVER THE GAME reads as IN-GAME under Wine). Emits `InGameEvent`; `veil` hides its layers for a shot (a `Veiled` guard). Layer 0 is the HUD's, 1 the minimap's, 2 the Nearby toast's, 3 the notes'. `coming`: IN-GAME with the canvas on its way; `Stalled` says it will not come.
- `Hud`: the overlay's view, drawn by the page in its place while `Layer::is_over`; makes the `Docks`, the dock's `Minimap`, the `Glance` and the `Warning`; emits `Entered`.
- `Glance`: the windows over the game while Impulse is behind it, a `PopUp` per pane (the minimap, the Nearby toast, the notes) at its dock's place, that never takes input; the toast's goes with its popup (`Nearby::popup`), the notes' while none is left; the dock shows the toast while its pin is near.
- `Notes` (`notes.rs`): the one owner of the notes over the game, the kit's `EdgeToasts` in the TOASTS dock's place (`EDGE_AREA`) on its side. "Overlay ready" with its key once per run, which `Glance` asks for as the game is first in front once the overlay can go in as it will (`InGame::coming` is over; under Wine only into the canvas), not once it has opened; and the map's `MapsEvent::{Teleported, Found, Pinned}`; Teleported shows TELEPORT BACK's key while it can go back. A kind replaces its own shown. Each kind on or off and how long is `prefs.toasts` (the dock's cog); none is pushed while the overlay is up, and all go as it comes up or the run ends. The TOASTS dock shows a sample of the kinds on, never the live stack; hidden, the notes still show.
- `NearbyToast` (`toast.rs`): the toast's view, in its window (a `panel`) and the NEARBY dock (the dock's frame is its face). A 16:9 picture (only a pin that has one, over the map's stand-in while it loads; a user's pin its first kept picture, `KeptPictures`') over the name with its group and marker's color on one line, the description, a full-width `rule`, then the MARK FOUND, SHOW ON MAP and TELEPORT keys (TELEPORT only where it reaches the pin), each its words with its plain `keycap` at the row's end, never on a plate; in the dock also a click (a `Link` pressable, in line with the text; `Layer::press`). What shows is `client::map::nearby::Settings` (`prefs.nearby`, one for all games). With no pin near, the dock shows a sample pin: its size and what the settings change.
- The card is as tall as what it says: its dock `fits` (`Spec::fits`: as tall as its content, at most its size) and its window is the dock's whole place below the header, transparent where the card ends. No brackets on a HUD card: themes differ in rounding.
- A dock's settings are `Tweaks` (`docks/tweaks.rs`: `switch_row`, `stops_row`, `key_row`, `list`, `pref` a row's write to the prefs), opened by a cog in its header; which are open is `Docks::tweaking`, one at a time, closed as the overlay leaves or the dock hides. Each dock's live in its own file under `hud/` (`mods.rs`, `minimap.rs`, `nearby.rs`, `toasts.rs`); the HUD's own cog (`gear.rs`) holds the overlay's key alone.
- A new dock is a `Spec` static listed in `DOCKS` (`hud/layout.rs`) and an arm in `Hud::render`, its `Tweaks` another. An `edge` dock is flush with the screen's left or right edge, the half it is dropped in, kept in `docks.json` (`Docks::on_left`).

## Rules
- Hotkey, foreground events, activation loss and UI asks are `Ask`s run one at a time by the one `switch` task. Win32 calls that move, show, raise, lower or cloak our window run there (or in `Glance`'s call task), never inside a GPUI update: they run GPUI's callbacks at once.
- The window stays cloaked until a frame of the new layout shows (`reveal`, 500 ms at most).
- The overlay goes over the live game only, never the desktop or another app; a window hidden or minimized before goes back so as it leaves. If it does not get the foreground, it leaves again.
- Its keys (`Slot`s too) are bound in `Input` as `Scope::Hud`: they act, hidden from other apps, only while the live game is in front or the HUD is up. A `KeyCap` binds them through `Hotkeys`' capture; refused when another overlay key or a cheat holds the chord.
- The same keys work in both modes: over the game the HUD has the focus; inside, `Input` sends each key to `inside::type_keys`, which makes a keystroke in the game's layout and dispatches it outside any update. While typing the window is held active (`hold_active`). Key-ups, IME and dead keys do not come.
- OFF: no canvas, no keys bound, no entering, `Glance` hidden.
- `InGame` asks for the canvas (`Registry::enter`) off the UI thread on `Live` or a switch to IN-GAME; any `Err` falls back to over the game quietly. The first ask waits (60 s at most) for the game's window to be of a game's size: an Unreal game holds a hidden window in front while it loads. A generation number bumps whenever the canvas drops, so a late answer is dropped; one ask at a time, and one that lands stale asks again for the run live then.
- Inside: the main window, cloaked and never activated, sits frameless right behind the game at its client origin, mirrored into layer 0 with the global block. The game keeps the focus. Mouse input is posted (`topmost::post_input`), which carries no modifiers.
- Under Wine the overlay never goes over the game (no input, no transparency there): it waits for the canvas's size, and a canvas refused or not ready 10 s after it came is the `Unavailable` dialog and OFF for that game.
- `Glance` alone tells the live map to follow the player (`set_shown`): while the game is in front and a map pane's dock shows (`Kind::mapped`), never on a toast or the notes. Each pane's window is `pass_through` before its first show; a new one earns IN-GAME with a frame of its own. It draws inside the game's frame when the canvas is `Ready`, else as a topmost window: it stays topmost until a frame reached the canvas; leaving stops the mirror, hides the layer, then uncloaks. Its rect is read on the mirror's start, `Resized` and `Playing` changes, never per frame. Mode, rect and visibility are placed together.
- `exclusive` is read once per entry, before our window covers the game (Windows answers for the whole session, seconds late).
- Entering closes the cheat list's menu, editor and capture; the page closes its parts on `Entered`. The `Hud` takes the focus back from a closed dialog, never from one still open (`Dialogs::refocus`).
- The MODS dock shows the page's `CheatList`, docked while the HUD is up (`set_docked`): the dock frames it, its rows go edge to edge (`rows().flush()`), with numbers and hotkeys as `prefs.mods` says.
- The MAP dock shows the page's `MapView`; the `Hud` places it on each `Docks` and `Maps` change, so the focus never stays in a gone map. The overlay tells `Maps` whether the MINIMAP and NEARBY docks show (`set_wanted`).
- PIN HERE WITH A SHOT: the `Hud` gives `Maps::pin_here` the shot (`shot.rs`), so the map never names the overlay; the layers are veiled 120 ms before the capture.
- SHOW ON MAP's `Spot` is taken at the press and kept in the `Hud` (`hud/pins.rs`) until `Maps::reveal` takes it in the MAP dock. PIN HERE from a key keeps the game in front: a note says the pin is saved.
- Dock layout is one for all games (`docks.json`), saved on toggle, raise and release; `fit` keeps a dock's whole place on screen. A press raises the dock it lands on through a last, non-blocking child of its frame, so a popup or a dock above keeps it. A dock's settings write their owners' state (prefs, `LiveMap`, `Layer`'s keys), never a copy.

## Traps
- Windows refuses `SetForegroundWindow` without the last input, and a hooked press gives none: `take_input` sends an empty input and attaches to the front window's input for the call.
- Raise only after GPUI's fullscreen switch, or the layer's rect is saved for the way back. Restore first: a minimized or hidden window has no rect. The switch is set, never toggled blind. `lower` never goes behind a topmost window.
- Never read the foreground from a foreground event: it may be late; `switch` reads `topmost::foreground()`.
- `give_back` restores a minimized game with `ShowWindowAsync`: a hung game must not hang the caller.
- Windows skips our keyboard hook while we are in front if we registered raw input: tao's raw input stays off (`DeviceEventFilter::Always` in `wand`'s webview).
- Over the game the window is transparent and the kit's `Surface` paints a background too: `see_through` clears both.
- GPUI's `update_in` and `*_in` callbacks run in the window that drew the entity last, not the task's. The `Glance` popups read `Layer`, and have no kit root (`Surface`, its text color): `Layer` is updated through `update_layer`, the task's own window.
