//! The user's map data on disk, as RESOURCES deletes and tidies it.

use blocking::unblock;
use client::map::{state, unused};
use gpui_kit::{App, Context, Task};
use model::Ref;

use super::Maps;

impl Maps {
    /// Whether a board shows map `id` now, or a live trainer's minimap does: its data is not deleted under it.
    pub fn in_use(&self, id: &Ref, cx: &App) -> bool {
        self.board.read(cx).on_screen(id) || self.live.is_some() && self.live_map.read(cx).board.read(cx).id() == Some(id)
    }

    /// DELETE: map `id`'s data goes from this PC, as tombstones a later sync carries. A board still holding the map
    /// lets go of it first (it saved as it closed), so nothing writes it back; the map loads fresh when next opened.
    pub fn erase(&mut self, id: Ref, cx: &mut Context<Self>) -> Task<()> {
        if self.in_use(&id, cx) {
            return Task::ready(());
        }
        if self.board.read(cx).id() == Some(&id) {
            self._load = Task::ready(());
            self.board.update(cx, |board, _| board.forget());
        }
        self.held.take_if(|(held, _)| *held == id);
        let live = self.live_map.read(cx).board.clone();
        if live.read(cx).id() == Some(&id) {
            live.update(cx, |board, _| board.forget());
        }
        let paths = self.paths.clone();
        cx.spawn(async move |_, _| {
            if let Err(e) = unblock(move || state::erase(&paths, &id)).await {
                log::warn!("a map's data not deleted: {e:#}");
            }
        })
    }

    /// CLEAN UP: the pictures and clips no state file names go. The board writes what it holds first, so a pin just
    /// given one counts.
    pub fn clean_up(&mut self, cx: &mut Context<Self>) -> Task<()> {
        self.board.update(cx, |board, _| board.save());
        let paths = self.paths.clone();
        cx.spawn(async move |_, _| {
            if let Err(e) = unblock(move || unused::clean_up(&paths)).await {
                log::warn!("unused pictures and clips not removed: {e:#}");
            }
        })
    }
}
