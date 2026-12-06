//! The TRACKING dock's settings: its key.

use gpui_kit::{App, Entity};

use crate::{
    hotkeys::Hotkeys,
    overlay::{
        Layer, Slot,
        caps::KeyCap,
        docks::{Tweaks, key_row},
    },
    trainer::Trainers,
};

pub(super) fn tweaks(layer: &Entity<Layer>, hotkeys: &Entity<Hotkeys>, trainers: &Entity<Trainers>, cx: &mut App) -> Tweaks {
    let cap = KeyCap::make(Some(Slot::TrackNext), true, layer, hotkeys, trainers, cx);
    Tweaks::new(move |cx| vec![key_row(&cap, cx)])
}
