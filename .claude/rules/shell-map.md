---
paths:
  - "crates/shell/src/map/**"
---

# shell map

The map's model, the modal, the minimap and their parts. The `Tracker` and the `Run` they follow are `run`'s. The state and heading are `client::map`.

## Surface
- `Maps`: the open game's offers, the chosen map, its load, the runs both boards follow; `is_open`, `mapped`, `live_map`, `pictures`, `set_wanted`, `pin_here`, `mark_nearby`, `nearby_spot`, `reveal`, `teleport_nearby`, `teleport_back`, `track`, `stop_tracking`, `track_next`, `tracking`, `refresh`, `import`. Emits `MapsEvent` (`Retile`, `PinWithShot`, `Imported`, and the keys' answers: `Teleported`, `Found`, `Pinned`).
- `Titles`: every source's titles in the content locale; `ready`, `refresh`.
- `MapView`: the modal (`show`, `hide`, `set_docked`), `linker` (LINK A MAP), `make_room` (the map tour's route); emits `MapEvent` (`Close`, `Up`, `Tour`). `map_panel` is the page's preview.
- `picture`, `fill`, `faint`: a pin's picture over its stand-in, its decoded image freed once no frame draws it; the Nearby toast's too.
- `KeptPictures` (`Maps::pictures`): the one small copy (640 px, `ui::art::small`) of each of the user's kept pictures, for the card and the Nearby toast. A view says what it draws in its window (`want`, by its id; none once not drawn: `Card::hide`, `NearbyToast::hide`; `release` as it goes) and reads `get`; a picture no view wants goes, one that failed loads again as a view asks anew. `want` gives back what the window draws no more, for the view to drop there: a window's atlas holds one copy for all its views.
- `Board`: one map's model, shared by its parts. `Minimap`: a mini `Stage` over the live board. `LiveMap`: the live game's map for it, and its `Nearby`: the pin the player came near.
- `Tracker` (`run/`): `next_fix`, a `Lease`. `bind_keys`.

## Owners and flow
- `Maps` follows `RunEvent`s itself; `map` never names the overlay. It gathers offers on `LibraryEvent`, `TitlesEvent` and a language change, asks a source again only when the game, the title or the locale changed, and replaces the task so nothing of another game lands.
- A link wins over a match unless its source is gone; a game with maps of its own takes a link only. A match waits for `Titles` `ready` in the content locale. The chosen map is kept by `Ref`; one withdrawn while open closes.
- `Titles` reads the disk copies alone at start and on a language change; `refresh` goes past them. On `SourcesChanged` it drops a gone source's titles before `Maps` gathers; a changed source's open map loads again, else `MapsEvent::Retile`.
- Each part is its own entity drawn `cached`, observing the `Board`. The board notifies on what a person does, never per frame; the player's moves are `BoardEvent::Moved` (`fix: false` when the tracker lost the player and the last position stays), which only the stage and `Nearby` hear. The camera is the stage's; `Maps` keeps it on the board before the board lets go of the map.
- Dialogs (packs, views, groups, LINK A MAP) send `Board`'s commands; the board does the file work off the UI thread and acts only on the map the dialog opened on (`Board::map_target`, `shown`), waiting while it loads again.

## State
- Only the big board writes the user's state: `Board::live` (the minimap's) has `saves` off and adopts the big board's `Rc<Saved>`. Map state is written blocking, on each change, in order. A board saves before it swaps or closes a map; `forget` does not.
- Sync merges through `Maps::merge` only (documents as bytes, answering a `Merged`), deciding who holds the map when it is asked: the big board with the map up takes the documents into its memory (`Board::merge`, written before it answers; a failed write is an error, so the round does not count them taken); any other map is merged in its files off the UI thread behind `state::claim`, which `Maps::erase` takes too (waiting for it off the UI thread) and `Saved::load` waits for, so no board loads or deletes half of it; the minimap's board then reads it again (`Board::reload`) when documents came in. A map whose files are claimed answers an error and waits for the next round. `Maps::files_came` (files brought by sync: its `FilesCame`, through `Page`) makes `KeptPictures` and both boards' My icons load again what failed. `MapsEvent::Edited` says the big board wrote marks or records (`BoardEvent::Edited` from `Board::save`; a view, a camera or a filter is no news), a delete too, never a merge.
- The user's pins are addressed by id, never by index; a deleted one is a tombstone `Saved::pins` skips.
- A pack is a layer: a change reaches My map's records only (`target_pin`, the Alt drag, the group picker leave a pack's alone); its pin is read-only with MAKE MY OWN COPY. Import takes a pack only on the map it opened on, one at a time. COMPARE ON MAP's ORIGINAL (`Saved::set_original`) is memory only.
- The counts are `Layers`', made again on every state change (`Board::recount`). A user group's index lies past the map's; icons go by `Face`, never a group's index.
- A hidden map pin never shows, not even to a search, and leaves its group's count; its copy (`clone_pin`) stands in for it and its FOUND is the original's.
- An account import (`Board::import`) lands only while that map is on screen. Media go through `Board::attach` with a `Target` taken when asked, off the UI thread, only while the board holds that map and the pin lives.
- `Nearby`: on each fix, the closest pin within `Settings::reach` that shows, is not found and was not told; only while wanted. It looks at once (`Board::fixed`: the tracker places the player now) as it is turned on, its settings change or what shows changes. A told pin is told again once the player went twice the reach away, or once it was found (un-found, it may show again); a new run tells every pin again. The toast (the pin near: the dock's card, the minimap's mark, the keys' target) stays while its pin is in reach and goes as the player leaves, once its pin is found, hidden or deleted, or with its map; it is read again on every change of what shows (a pin moved or edited) and every new copy of the map (another language), against the last position even without a fix; a pin in reach replaces a toast left behind. `hide_after` (0: never) ends only its popup over the game (`popup`). The overlay gives it the settings (`set_settings`).
- The toast's pin is a `Spot` (its map and its id). MARK FOUND and SHOW ON MAP (`reveal`) act through the big board on the spot's map, only one of the listed game's, chosen when the board holds another (MARK FOUND only while it is closed), as `Board::then`: done when the map is in, dropped when another map is asked for. Another copy of the map shown keeps the open card, its pin found by id. TELEPORT goes through the live board, which holds the run while the map is closed, with the live game's TELEPORT HEIGHT.
- PIN HERE writes on the big board only, for the live run of the game whose maps are listed, at the tracker's next fix for the same run, map and frame; once placed, `MapsEvent::Pinned` with a small copy of its shot.
- The keys' answers: `Teleported` says where a TELEPORT key took the player (`Went`: the pin taken at the press, or back; the live board moves the player for them alone) and whether TELEPORT BACK can return; `Found` comes from the big board's `Then::Found` (`BoardEvent::Found`: the pin, its group and the group's count after).
- TELEPORT BACK is the live run's, whatever page shows and whether a board follows the run: from either board's last teleport (`BoardEvent::Teleported`'s `from`, the tracker's last fix with its height at the press) it goes exactly to `from` through the run's session, then forth to `to`, back and forth.
- Tracking a pin: `Maps` owns the one `Tracked` (a `Spot` and its group's `Link`, which outlives the pin); each board holds a `Route` projection (`Board::set_route`), valid while it holds that map, and the stage, the card, the list and the strip read it. Commands are board methods that emit `BoardEvent::Track` and `TrackNext`; `Maps` hears the big board. It needs a live run and ends with it. A found target moves it to the nearest unfound pin of its group (none: it ends); one deleted ends it (`reconcile`). The live map holds the tracked map first (`LiveMap::prefer`), so the HUD reads the way to it. Distances are game units, never metres; the strip, the list's Nearest sort and the HUD's TRACKING dock read `reading`.
- NEXT UNFOUND from a key needs a fix, so the live map must follow the run: one of the MINIMAP, NEARBY or TRACKING docks shown. A list sorted by Nearest orders again on each fix and keeps its length; TRACK NEAREST UNFOUND takes the nearest of the places it lists.
- The minimap draws a tracked pin alone: no other pin, mark or rise, and the route's line.
- A closed map forgets its pins after 3 minutes unless a trainer is live in its game; `open` cancels that.

## Loading
- Snapshots reach a board through `board::show`; a `Cached` one is skipped when the board holds a shared copy. A copy is shared only between the same map and locale (`asked`); a board taking the other's copy before it `settled` loads its own too.
- Tiles, icon sheets and clips load through `client::media`. A tile is asked only when `Tiles::covers` it; the backdrop first, then the view from the middle out. `Absent` (403, 404, 410, bad bytes) is not asked again while the map shows; `Retry` waits from 1 s doubling to 64 s, with no timer.
- The stage drops its tiles when `View::tile_set` changes. `Tiles` and `Images` drop the least recently drawn, never what the last frame drew or needed or a load just brought, through `window.drop_image` in the window it was drawn in (`hide(window)`).
- Picture icons are cut once per copy (`Icons`) and travel with it; views make device-sized images in `Images` by `Face`.
- The `Tracker` asks only while a `Lease` is held or a `next_fix` waited for, one question at a time. The board holds its lease only while open with a tracker and a map with a `Frame`. The minimap follows a record's maps only.

## Rules
- What needs the trainer to place the player or teleport shows only where the open game's copy can (`Board::tracks`, `teleports`) and works only while the game runs (`Board::running`), saying why. TELEPORT HEIGHT and TELEPORTABLE ONLY work without a run. A map without a `Frame` teleports to a pin's own position only, unraised: TELEPORT HEIGHT shows only with one (`Board::lifts`).
- The map's keys are fixed (`keys.rs`): Escape, Ctrl+F, Ctrl+B anywhere in it; the rest only on the canvas's layer, so a field never takes them. Escape closes the top thing first (menus, card, group, search, compare, then the map).
- A right-click menu row names itself (`MenuTarget`); each item is offered only while it changes something; a delete asks first (`ui::dialog::ask`).
- The camera turns about the view's middle (`Camera::angle`, kept per map): tiles are laid upright and drawn under one turn (`paint_image_transformed`, D3D11 only), pins, labels and regions stay upright through `to_view`. Ctrl or middle-button drag, Q/E and N turn the big map; the minimap turns with the heading only while `LiveMap::heading_up`, asking for every tile of its circle.
- The minimap draws the Nearby toast's pin as a selected one while `LiveMap::accents_nearby` (kept with its zoom); its index is found once per pin and copy, never per frame.
- Paint allocates nothing per pin or label: per-map data is made once (`Shown::of`, `Images`). Ask for frames only while something moves (`animate`).
- Anything laid over the stage calls `occlude()`: pins hover only while the stage's own hitbox is hovered. `Stage::mini` takes the wheel only.
- Clips decode with `video` on the window's D3D11 device and paint with `paint_surface`, never the atlas; one no frame asked for stops.
- Pin links: only `http(s)` opens; any other, `wemod:` included, does nothing.
- A lightbox takes the focus as it opens and gives it back as it shuts.

## Traps
- The tracker keeps the heading for the whole run on the leaseholder's `Frame`; a lease with another frame starts it over.
- Tiles are decoded with a 1 px border: the atlas filters across an image's edge.
- Closed, a board shows the tracker's last fix; its bearing goes stale.
- Hidden regions are saved by `Region::id`, groups by id; titles older builds saved are `hidden_labels` until `View::resolve` names them.
