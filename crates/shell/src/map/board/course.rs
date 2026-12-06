//! The pin the player tracks, as this board's copy of its map has it: where it lies, the way from the player, and the
//! unfound pins to take next. `Maps` owns what is tracked; each board holds it to draw.

use client::map::route::{self, Course};
use gpui_kit::Context;
use model::Point;

use super::{Board, BoardEvent, Pinned, Place, Spot, plane};
use crate::Load;

/// The tracked pin on a board: its place in the map's list, found once per copy.
pub(super) struct Route {
    spot: Spot,
    index: Option<usize>,
}

/// A pin as a board has it.
pub struct Located<'a> {
    pub name: &'a str,
    pub at: Point,
    position: Option<[f64; 3]>,
    pub found: bool,
    /// Its group's place in the layers.
    pub group: Option<(usize, usize)>,
    pub place: Place,
}

impl Board {
    /// What `Maps` tracks, drawn here while this board shows its map.
    pub(in crate::map) fn set_route(&mut self, spot: Option<Spot>, cx: &mut Context<Self>) {
        if self.route.as_ref().map(|route| &route.spot) != spot.as_ref() {
            self.route = spot.map(|spot| Route { spot, index: None });
            self.index_route();
            cx.notify();
        }
    }

    /// After a new copy of the map: the tracked pin's place in it.
    pub(super) fn index_route(&mut self) {
        let (Load::Ready(map), Some(route)) = (&self.map, &mut self.route) else { return };
        route.index = match &route.spot.pin {
            Pinned::Map(id) => map.pins.iter().position(|pin| *pin.id == **id),
            Pinned::Mine(_) => None,
        };
    }

    /// The tracked pin, while this board shows its map.
    pub fn route(&self) -> Option<&Pinned> {
        self.routed_by().map(|route| &route.spot.pin)
    }

    pub fn routed(&self) -> Option<Located<'_>> {
        let route = self.routed_by()?;
        self.locate_at(&route.spot.pin, route.index)
    }

    fn routed_by(&self) -> Option<&Route> {
        self.route.as_ref().filter(|route| self.id.as_ref() == Some(&route.spot.map))
    }

    /// `pin` on this board's map; `None` while another map shows or the pin is gone.
    pub fn locate(&self, pin: &Pinned) -> Option<Located<'_>> {
        self.locate_at(pin, None)
    }

    fn locate_at(&self, pin: &Pinned, index: Option<usize>) -> Option<Located<'_>> {
        let Load::Ready(map) = &self.map else { return None };
        match pin {
            Pinned::Map(id) => {
                let index = index.filter(|index| map.pins.get(*index).is_some_and(|pin| *pin.id == **id));
                let index = index.or_else(|| map.pins.iter().position(|pin| *pin.id == **id))?;
                let pin = &map.pins[index];
                let (found, group) = (self.saved.found(&pin.id), Some(pin.group));
                Some(Located { name: &pin.name, at: pin.at, position: pin.position, found, group, place: Place::Map(index) })
            }
            Pinned::Mine(id) => {
                let pin = self.saved.pin(id)?;
                let (at, found, group) = (plane(pin.at), self.saved.found_mine(pin), self.layers.group_of(pin));
                Some(Located { name: &pin.name, at, position: pin.position, found, group, place: Place::Mine(pin.id.clone()) })
            }
        }
    }

    /// The way from the player to `to`, while the trainer places the player now.
    pub fn course(&self, to: &Located) -> Option<Course> {
        self.course_by(to.at, to.position)
    }

    fn course_by(&self, at: Point, position: Option<[f64; 3]>) -> Option<Course> {
        let (Load::Ready(map), Some(player)) = (&self.map, self.player.filter(|_| self.fixed)) else { return None };
        Some(route::course(map.frame.as_ref()?, player, self.here, at, position))
    }

    /// The way from the player to a listed place.
    pub fn course_to_place(&self, place: &Place) -> Option<Course> {
        let Load::Ready(map) = &self.map else { return None };
        let (at, position) = match place {
            Place::Map(index) => (map.pins[*index].at, map.pins[*index].position),
            Place::Mine(id) => {
                let pin = self.saved.pin(id)?;
                (plane(pin.at), pin.position)
            }
        };
        self.course_by(at, position)
    }

    /// The pin to track after `current`, by distance from `player` around the unfound ones: those in `group` that no
    /// filter hides, or all on show when none.
    pub fn next_unfound(&self, player: [f64; 3], group: Option<(usize, usize)>, current: Option<&Pinned>) -> Option<Pinned> {
        let Load::Ready(map) = &self.map else { return None };
        let frame = map.frame.as_ref()?;
        let marks = self.marks(map);
        let away = |at: Point| route::course(frame, player, false, at, None).distance;
        let pins = map.pins.iter().enumerate().filter(|(index, pin)| {
            !self.saved.found(&pin.id)
                && match group {
                    Some(group) => pin.group == group && !self.layers.hides(*index),
                    None => self.shows(map, *index),
                }
        });
        let pins = pins.map(|(index, pin)| (away(pin.at), Place::Map(index)));
        let mine = self.saved.pins().filter(|pin| {
            !self.saved.found_mine(pin)
                && match group {
                    Some(group) => self.layers.group_of(pin) == Some(group),
                    None => marks.shows(pin),
                }
        });
        let mine = mine.map(|pin| (away(plane(pin.at)), Place::Mine(pin.id.clone())));
        let current = current.map(|pin| match pin {
            Pinned::Map(id) => map.pins.iter().position(|pin| *pin.id == **id).map_or(Place::Mine(id.clone()), Place::Map),
            Pinned::Mine(id) => Place::Mine(id.clone()),
        });
        let next = route::next(pins.chain(mine).collect(), current.as_ref())?;
        Some(match next {
            Place::Map(index) => Pinned::Map(map.pins[index].id.as_str().into()),
            Place::Mine(id) => Pinned::Mine(id),
        })
    }

    /// Whether a pin can be tracked here: the trainer places the player on this map, and the game runs.
    pub fn can_track(&self) -> bool {
        matches!(&self.map, Load::Ready(map) if self.tracks(map)) && self.running()
    }

    /// TRACK THIS PIN: `Maps` takes it up.
    pub fn track(&mut self, pin: Pinned, cx: &mut Context<Self>) {
        cx.emit(BoardEvent::Track(Some(pin)));
    }

    pub fn untrack(&mut self, cx: &mut Context<Self>) {
        cx.emit(BoardEvent::Track(None));
    }

    pub fn track_next(&mut self, cx: &mut Context<Self>) {
        cx.emit(BoardEvent::TrackNext);
    }

    /// TRACK NEAREST UNFOUND among the places a list shows.
    pub fn track_nearest(&mut self, among: &[Place], cx: &mut Context<Self>) {
        let Load::Ready(map) = &self.map else { return };
        if !self.can_track() {
            return;
        }
        let unfound = |place: &&Place| match place {
            Place::Map(index) => !self.saved.found(&map.pins[*index].id),
            Place::Mine(id) => self.saved.pin(id).is_some_and(|pin| !self.saved.found_mine(pin)),
        };
        let near = among.iter().filter(unfound).filter_map(|place| Some((self.course_to_place(place)?.distance, place)));
        let Some((_, place)) = near.min_by(|a, b| a.0.total_cmp(&b.0)) else { return };
        let pin = match place {
            Place::Map(index) => Pinned::Map(map.pins[*index].id.as_str().into()),
            Place::Mine(id) => Pinned::Mine(id.clone()),
        };
        self.track(pin, cx);
    }

    /// R: the open card's pin or mark; again, stops.
    pub fn track_selected(&mut self, cx: &mut Context<Self>) {
        let (Load::Ready(map), true) = (&self.map, self.can_track()) else { return };
        let pin = match (&self.mark, self.selected) {
            (Some(id), _) => Pinned::Mine(id.clone()),
            (None, Some(index)) => Pinned::Map(map.pins[index].id.as_str().into()),
            (None, None) => return,
        };
        match self.route() == Some(&pin) {
            true => self.untrack(cx),
            false => self.track(pin, cx),
        }
    }
}
