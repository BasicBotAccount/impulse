//! The MODS dock: its body, drawn cached (the map and minimap docks redraw the `Hud` as they move, and the cheat list
//! would be made again with it), and its settings: what a row shows beside a mod's name.

use gpui_kit::{Context, Entity, IntoElement, Render, Window, component::scroll::ScrollableElement, div, prelude::*};

use super::MODS;
use crate::{
    cheats::CheatList,
    overlay::docks::{Tweaks, pref, switch_row},
    settings::Settings,
    ui::key,
};

pub struct Mods(pub Entity<CheatList>);

impl Render for Mods {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        // The dock frames the list: no margin of its own.
        div().id(MODS).size_full().overflow_y_scrollbar().child(self.0.clone())
    }
}

pub(super) fn tweaks(settings: &Entity<Settings>) -> Tweaks {
    let settings = settings.clone();
    Tweaks::new(move |cx| {
        let now = settings.read(cx).prefs().mods;
        let numbers = pref(&settings, |prefs, on| prefs.mods.numbers = on);
        let hotkeys = pref(&settings, |prefs, on| prefs.mods.hotkeys = on);
        vec![
            switch_row("mods-numbers", key::OVERLAY_MODS_NUMBERS, now.numbers, numbers, cx),
            switch_row("mods-hotkeys", key::OVERLAY_MODS_HOTKEYS, now.hotkeys, hotkeys, cx),
        ]
    })
}
