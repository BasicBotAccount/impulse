//! A pin named by id on a map that may still be on its way: its card opened, or marked found, now or as it comes in.

use std::rc::Rc;

use client::map::state::Tally;
use gpui_kit::{Context, SharedString};
use model::Ref;

use super::{Board, BoardEvent, Place};
use crate::Load;

/// A pin `Then::Found` marked: its name, and its group with the group's count after.
#[derive(Clone)]
pub struct Found {
    pub name: SharedString,
    pub group: Option<SharedString>,
    pub tally: Option<Tally>,
}

/// A pin on its map, by id: what MARK FOUND, SHOW ON MAP and tracking act on, after the toast too.
#[derive(Clone, PartialEq, Debug)]
pub struct Spot {
    pub(in crate::map) map: Ref,
    pub(in crate::map) pin: Pinned,
}

/// A pin by id: another copy of its map may hold it at another index.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pinned {
    Map(Rc<str>),
    Mine(Rc<str>),
}

impl Pinned {
    pub fn id(&self) -> &str {
        let (Pinned::Map(id) | Pinned::Mine(id)) = self;
        id
    }
}

pub enum Then {
    /// Its card, the camera on it.
    Open(Pinned),
    Found(Pinned),
}

impl Board {
    /// Does `then` on the map `map` asked for last, now or once it is in; another map asked for drops it.
    pub fn then(&mut self, map: &Ref, then: Then, cx: &mut Context<Self>) {
        if self.id.as_ref() != Some(map) {
            return;
        }
        self.waiting = Some(then);
        self.waited(cx);
    }

    pub(super) fn waited(&mut self, cx: &mut Context<Self>) {
        let Load::Ready(map) = &self.map else { return };
        let Some(then) = self.waiting.take() else { return };
        match then {
            Then::Open(Pinned::Map(id)) => self.select_id(&id, cx),
            Then::Open(Pinned::Mine(id)) => self.select_mark(id, true, cx),
            Then::Found(pin) => {
                let place = match pin {
                    Pinned::Map(id) => map.pins.iter().position(|pin| *pin.id == *id).map(Place::Map),
                    Pinned::Mine(id) => Some(Place::Mine(id)),
                };
                let Some(place) = place else { return };
                self.set_found(std::slice::from_ref(&place), true, cx);
                if let Some(found) = self.found(&place) {
                    cx.emit(BoardEvent::Found(found));
                }
            }
        }
    }

    fn found(&self, place: &Place) -> Option<Found> {
        let Load::Ready(map) = &self.map else { return None };
        let (name, group) = match place {
            Place::Map(index) => (&map.pins[*index].name, Some(map.pins[*index].group)),
            Place::Mine(id) => {
                let pin = self.saved.pin(id)?;
                (&pin.name, self.layers.group_of(pin))
            }
        };
        let group = group.map(|at| self.layers.group(at));
        Some(Found {
            name: name.clone().into(),
            group: group.map(|group| group.name.clone().into()),
            tally: group.map(|group| group.tally),
        })
    }
}
