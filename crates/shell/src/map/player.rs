//! How the player shows on every map and the minimap: one choice for all, LAYERS' PLAYER, kept in `player.json`.

use client::{
    map::player::Marker,
    storage::{Paths, Stored},
};
use gpui_kit::{App, BorrowAppContext, Global};

pub struct PlayerMarker(Stored<Marker>);

impl Global for PlayerMarker {}

impl PlayerMarker {
    pub fn init(paths: &Paths, cx: &mut App) {
        cx.set_global(Self(Stored::load(paths.player())));
    }

    pub fn get(cx: &App) -> Marker {
        cx.try_global::<Self>().map_or_else(Marker::default, |marker| *marker.0)
    }

    /// Changes it, saves it and repaints whoever observes it.
    pub fn edit(change: impl FnOnce(&mut Marker), cx: &mut App) {
        cx.update_global::<Self, _>(|marker, _| marker.0.edit(change));
    }
}
