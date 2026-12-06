//! The pin the player came near on the live map: what the overlay's NEARBY toast draws. Only while the toast is wanted;
//! how near, how long and what it shows are `Settings`.

use std::rc::Rc;

use client::map::{
    media,
    nearby::{Settings, nearest, within},
    state::{Saved, UserPin},
};
use gpui_kit::{Context, Entity, EntityId, Hsla, SharedString, Task, rgb};
use model::{Map, Point, Ref};

use super::{
    board::{Board, BoardEvent, Marks, Pinned, plane},
    plain,
};
use crate::Load;

/// What a toast says of its pin.
#[derive(Clone)]
pub struct Face {
    pub name: SharedString,
    pub group: Option<SharedString>,
    /// Its marker's.
    pub color: Hsla,
    pub picture: Option<Picture>,
    /// The first paragraph, as plain text.
    pub description: Option<SharedString>,
}

/// A pin's picture: the map's at its URL, or one the user kept, by name.
#[derive(Clone)]
pub enum Picture {
    Url(SharedString),
    Kept(Rc<str>),
}

/// A pin on its map, by id: what MARK FOUND and SHOW ON MAP act on, after the toast too.
#[derive(Clone)]
pub struct Spot {
    pub(super) map: Ref,
    pub(super) pin: Pinned,
}

pub struct Toast {
    pub face: Face,
    pub(super) spot: Spot,
    at: Point,
}

enum Near<'a> {
    Map(usize),
    Mine(&'a UserPin),
}

/// A pin told: not told again while the player stays around it.
struct Told {
    pin: Pinned,
    at: Point,
}

pub struct Nearby {
    board: Entity<Board>,
    on: bool,
    settings: Settings,
    // The run whose pins were told: its tracker.
    run: Option<EntityId>,
    told: Vec<Told>,
    // The pin near now: the dock's card, the minimap's mark, the keys' target.
    toast: Option<Toast>,
    // Its popup over the game, until `hide_after` runs out.
    popup: bool,
    _hide: Task<()>,
}

impl Nearby {
    pub(super) fn new(board: Entity<Board>, cx: &mut Context<Self>) -> Self {
        // A lost player keeps the last position: no toast comes from it.
        cx.subscribe(&board, |nearby, _, event: &BoardEvent, cx| match event {
            BoardEvent::Moved { fix: true } => nearby.moved(cx),
            BoardEvent::Filtered | BoardEvent::Installed { .. } => nearby.refiltered(cx),
            _ => {}
        })
        .detach();
        Self {
            board,
            on: false,
            settings: Settings::default(),
            run: None,
            told: Vec::new(),
            toast: None,
            popup: false,
            _hide: Task::ready(()),
        }
    }

    /// A pin found goes, and is told again once it is not; the shown one is read again, from a new copy of the map too
    /// (moved, edited, hidden, found or gone), and goes out of reach of the last position; what shows now may be near.
    fn refiltered(&mut self, cx: &mut Context<Self>) {
        let reach = self.settings.reach();
        let board = self.board.read(cx);
        let saved = board.saved.clone();
        self.told.retain(|told| !found(&saved, &told.pin));
        let now = match (&board.map, board.id(), &self.toast) {
            (Load::Ready(map), Some(id), Some(toast)) if toast.spot.map == *id => {
                let marks = board.marks(map);
                let near = match &toast.spot.pin {
                    Pinned::Map(pin) => map.pins.iter().position(|kept| kept.id == **pin).map(Near::Map),
                    Pinned::Mine(pin) => saved.pin(pin).map(Near::Mine),
                };
                let here = map.frame.as_ref().zip(board.player).map(|(frame, player)| frame.to_map(player));
                let near = near.filter(|near| open(board, &marks, map, near)).map(|near| toast_of(board, map, id, near));
                Some(near.filter(|toast| here.is_none_or(|here| within(toast.at, here, reach))))
            }
            _ => None,
        };
        match now {
            Some(Some(toast)) => {
                if let Some(told) = self.told.iter_mut().find(|told| told.pin.id() == toast.spot.pin.id()) {
                    told.at = toast.at;
                }
                self.toast = Some(toast);
                cx.notify();
            }
            Some(None) => self.dismiss(cx),
            None => {}
        }
        self.look(cx);
    }

    /// Looks around the player at once, not at the next move, while the tracker places them.
    fn look(&mut self, cx: &mut Context<Self>) {
        if self.board.read(cx).fixed {
            self.moved(cx);
        }
    }

    pub fn toast(&self) -> Option<&Toast> {
        self.toast.as_ref()
    }

    /// The toast while its popup shows over the game.
    pub fn popup(&self) -> Option<&Toast> {
        self.toast.as_ref().filter(|_| self.popup)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// A new `hide_after` counts from now.
    pub fn set_settings(&mut self, settings: Settings, cx: &mut Context<Self>) {
        if settings == self.settings {
            return;
        }
        let rearm = settings.hide_after != self.settings.hide_after;
        self.settings = settings;
        if rearm && self.popup().is_some() {
            self.arm(cx);
        }
        cx.notify();
        self.look(cx);
    }

    pub(super) fn set_on(&mut self, on: bool, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.on, on);
        match on {
            false => self.dismiss(cx),
            true if !was => self.look(cx),
            true => {}
        }
    }

    /// Another run tells every pin again; the same one taken up again does not.
    pub(super) fn follow(&mut self, run: EntityId, cx: &mut Context<Self>) {
        if self.run.replace(run) != Some(run) {
            self.told.clear();
            self.dismiss(cx);
        }
    }

    pub(super) fn dismiss(&mut self, cx: &mut Context<Self>) {
        (self._hide, self.popup) = (Task::ready(()), false);
        if self.toast.take().is_some() {
            cx.notify();
        }
    }

    /// While the shown pin is in reach it stays; out of it, it goes, and the closest pin in reach that shows, is not found
    /// and was not told yet takes its place. A pin is told again once the player went twice the reach away.
    fn moved(&mut self, cx: &mut Context<Self>) {
        if !self.on {
            return;
        }
        let reach = self.settings.reach();
        let next = {
            let board = self.board.read(cx);
            let (Load::Ready(map), Some(player), Some(id)) = (&board.map, board.player, board.id()) else { return };
            let Some(frame) = &map.frame else { return };
            let here = frame.to_map(player);
            let saved = &board.saved;
            self.told.retain(|told| within(told.at, here, 2. * reach));
            // A toast of the map the board showed before is gone with it.
            if self.toast.as_ref().is_some_and(|toast| toast.spot.map == *id && within(toast.at, here, reach)) {
                return;
            }
            let (told, marks) = (&self.told, board.marks(map));
            let fresh = |pin: &str| !told.iter().any(|told| told.pin.id() == pin);
            let pins = map.pins.iter().enumerate().map(|(index, pin)| (pin.at, Near::Map(index)));
            let mine = saved.pins().map(|pin| (plane(pin.at), Near::Mine(pin)));
            let near = nearest(here, reach, pins.chain(mine), |near| {
                let pin = match near {
                    Near::Map(index) => &map.pins[*index].id,
                    Near::Mine(pin) => &*pin.id,
                };
                fresh(pin) && open(board, &marks, map, near)
            });
            near.map(|near| toast_of(board, map, id, near))
        };
        let Some(toast) = next else { return self.dismiss(cx) };
        self.told.push(Told { pin: toast.spot.pin.clone(), at: toast.at });
        (self.toast, self.popup) = (Some(toast), true);
        self.arm(cx);
        cx.notify();
    }

    /// Starts the countdown to the popup's end, if it has one: the pin stays near.
    fn arm(&mut self, cx: &mut Context<Self>) {
        self._hide = match self.settings.hide_after() {
            None => Task::ready(()),
            Some(after) => cx.spawn(async move |nearby, cx| {
                cx.background_executor().timer(after).await;
                nearby
                    .update(cx, |nearby, cx| {
                        nearby.popup = false;
                        cx.notify();
                    })
                    .ok();
            }),
        };
    }
}

/// `near` shows on `map` and is not found.
fn open(board: &Board, marks: &Marks, map: &Map, near: &Near) -> bool {
    match near {
        Near::Map(index) => !board.saved.found(&map.pins[*index].id) && board.shows(map, *index),
        Near::Mine(pin) => !board.saved.found_mine(pin) && marks.shows(pin),
    }
}

/// What the toast says of `near`, as the board has it now.
fn toast_of(board: &Board, map: &Map, id: &Ref, near: Near) -> Toast {
    let layers = &board.layers;
    let about = |text: &str| Some(plain(text)).filter(|text| !text.trim().is_empty()).map(SharedString::from);
    match near {
        Near::Map(index) => {
            let pin = &map.pins[index];
            let face = Face {
                name: pin.name.clone().into(),
                group: Some(layers.group(pin.group).name.clone().into()),
                color: rgb(map.categories[pin.group.0].color).into(),
                picture: pin.image.as_ref().map(|image| Picture::Url(image.preview.clone().into())),
                description: about(&pin.description),
            };
            Toast { face, spot: Spot { map: id.clone(), pin: Pinned::Map(pin.id.as_str().into()) }, at: pin.at }
        }
        Near::Mine(pin) => {
            let face = Face {
                name: pin.name.clone().into(),
                group: layers.group_of(pin).map(|at| layers.group(at).name.clone().into()),
                color: rgb(pin.color).into(),
                picture: pin.media.iter().find(|name| !media::is_clip(name)).map(|name| Picture::Kept(name.as_str().into())),
                description: about(&pin.description),
            };
            let at = plane(pin.at);
            Toast { face, spot: Spot { map: id.clone(), pin: Pinned::Mine(pin.id.clone()) }, at }
        }
    }
}

fn found(saved: &Saved, pin: &Pinned) -> bool {
    match pin {
        Pinned::Map(id) => saved.found(id),
        Pinned::Mine(id) => saved.pin(id).is_some_and(|pin| saved.found_mine(pin)),
    }
}
