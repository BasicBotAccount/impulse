//! A hotkey's cap, the OVERLAY tab's, the HUD cog's and the map's: the key, PRESS KEYS while it is being bound, a press binds it. A
//! chord the overlay, another extra or a cheat holds is refused: the old key stays. And a `key_hint`: what it does, its key.

use gpui_kit::{
    AnyElement, AnyView, App, AppContext as _, Context, ElementId, Entity, IntoElement, Render, SharedString, Window, component::h_flex,
    prelude::*, px,
};
use i18n::Key as Message;
use keyhook::{Key, Outcome};
use model::Chord;
use tweak_ui::{
    Role, Text, tokens,
    widgets::{Press, Size, Variant, clipped, keycap, keycap_button, pressable},
};

use super::{Layer, Slot, keys};
use crate::{
    hotkeys::{Hotkeys, Target},
    trainer::Trainers,
    ui::{key, text::t},
};

pub struct KeyCap {
    layer: Entity<Layer>,
    hotkeys: Entity<Hotkeys>,
    trainers: Entity<Trainers>,
    // `None`: the overlay's own.
    slot: Option<Slot>,
    small: bool,
}

impl KeyCap {
    /// `small`: the kit's own size, as a menu's keycaps; else a Settings row's.
    pub(super) fn make(
        slot: Option<Slot>,
        small: bool,
        layer: &Entity<Layer>,
        hotkeys: &Entity<Hotkeys>,
        trainers: &Entity<Trainers>,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            cx.observe(layer, |_, _, cx| cx.notify()).detach();
            cx.observe(hotkeys, |_, _, cx| cx.notify()).detach();
            Self { layer: layer.clone(), hotkeys: hotkeys.clone(), trainers: trainers.clone(), slot, small }
        })
    }

    pub(super) fn slot(&self) -> Option<Slot> {
        self.slot
    }

    fn bind(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = spec(self.slot).0;
        let Some(outcome) = self.hotkeys.update(cx, |hotkeys, cx| hotkeys.capture(target, window, cx)) else { return };
        cx.spawn(async move |cap, cx| {
            let Ok(outcome) = outcome.await else { return };
            cap.update(cx, |cap, cx| cap.rebind(outcome, cx)).ok();
        })
        .detach();
    }

    fn rebind(&mut self, outcome: Outcome, cx: &mut Context<Self>) {
        let key = match (outcome, self.slot) {
            (Outcome::Bound(chord), _) => match Key::from_vks(chord.vks()) {
                Some(key) => Some(key),
                None => return,
            },
            (Outcome::Reset, None) => Some(keys::DEFAULT),
            (Outcome::Reset, Some(slot)) => Some(slot.default_key()),
            // The overlay's own is required.
            (Outcome::Unbound, Some(_)) => None,
            (Outcome::Unbound | Outcome::Cancelled, _) => return,
        };
        let layer = self.layer.read(cx);
        let taken = key.is_some_and(|key| {
            let others = Slot::ALL.into_iter().any(|slot| Some(slot) != self.slot && layer.key(slot) == Some(key));
            let overlay = self.slot.is_some() && key == layer.hotkey();
            let cheats =
                self.trainers.read(cx).sheets().any(|sheet| sheet.hotkeys.iter().flatten().flatten().any(|&bound| key.clashes(bound)));
            others || overlay || cheats
        });
        if taken {
            return;
        }
        match (self.slot, key) {
            (None, Some(key)) => self.layer.update(cx, |layer, cx| layer.set_hotkey(key, cx)),
            (Some(slot), key) => self.layer.update(cx, |layer, cx| layer.set_key(slot, key, cx)),
            (None, None) => {}
        }
    }
}

impl Render for KeyCap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (target, id, name) = spec(self.slot);
        let layer = self.layer.read(cx);
        let key = self.slot.map_or(Some(layer.hotkey()), |slot| layer.key(slot));
        let held = self.hotkeys.read(cx).held(&target);
        let text: SharedString = match held {
            Some(held) => held.map_or_else(|| t(cx, key::HOTKEYS_PRESS_KEYS), |chord| chord.to_string().into()),
            None => key_text(key),
        };
        let tk = tokens(cx);
        let (accent_edge, accent_ink) = (tk.color.accent.base, tk.color.accent.ink);
        keycap_button(id, text, t(cx, name), cx)
            // A long preview while binding truncates instead of covering the label.
            .max_w(px(220.))
            .when(!self.small, |cap| cap.px(tk.u(2.5)).py(tk.u(1.25)))
            .when(held.is_some(), |cap| {
                cap.border_color(accent_edge)
                    .text_color(accent_ink)
                    .on_mouse_down_out(cx.listener(|cap, _, _, cx| cap.hotkeys.update(cx, |hotkeys, cx| hotkeys.cancel(cx))))
            })
            .on_press(cx.listener(|cap, _, window, cx| cap.bind(window, cx)))
    }
}

/// A cap's capture target, id and name.
pub(super) fn spec(slot: Option<Slot>) -> (Target, &'static str, Message) {
    let target = |name| Target::Key { name, required: slot.is_none() };
    match slot {
        None => (target("overlay"), "overlay-hotkey", key::OVERLAY_HOTKEY),
        Some(Slot::Minimap) => (target("minimap"), "minimap-hotkey", key::OVERLAY_MINIMAP_HOTKEY),
        Some(Slot::ZoomIn) => (target("zoom-in"), "zoom-in-hotkey", key::OVERLAY_ZOOM_IN_HOTKEY),
        Some(Slot::ZoomOut) => (target("zoom-out"), "zoom-out-hotkey", key::OVERLAY_ZOOM_OUT_HOTKEY),
        Some(Slot::PinHere) => (target("pin-here"), "pin-here-hotkey", key::MAP_PIN_HERE),
        Some(Slot::PinShot) => (target("pin-shot"), "pin-shot-hotkey", key::MAP_PIN_SHOT),
        Some(Slot::MarkNearby) => (target("mark-nearby"), "mark-nearby-hotkey", key::OVERLAY_MARK_NEARBY_HOTKEY),
        Some(Slot::ShowNearby) => (target("show-nearby"), "show-nearby-hotkey", key::OVERLAY_SHOW_NEARBY_HOTKEY),
        Some(Slot::TeleportNearby) => (target("teleport-nearby"), "teleport-nearby-hotkey", key::OVERLAY_TELEPORT_NEARBY_HOTKEY),
        Some(Slot::TeleportBack) => (target("teleport-back"), "teleport-back-hotkey", key::OVERLAY_TELEPORT_BACK_HOTKEY),
        Some(Slot::TrackNext) => (target("track-next"), "track-next-hotkey", key::OVERLAY_TRACK_NEXT_HOTKEY),
    }
}

/// PIN HERE's and PIN HERE WITH A SHOT's caps, for the map's `⋯`.
pub fn pin_caps(layer: &Entity<Layer>, hotkeys: &Entity<Hotkeys>, trainers: &Entity<Trainers>, cx: &mut App) -> [AnyView; 2] {
    [Slot::PinHere, Slot::PinShot].map(|slot| KeyCap::make(Some(slot), true, layer, hotkeys, trainers, cx).into())
}

/// The overlay's hotkey as the hero shows it.
pub fn overlay_hotkey(layer: &Layer) -> SharedString {
    key_text(Some(layer.hotkey()))
}

pub(super) fn key_text(key: Option<Key>) -> SharedString {
    let vks: Vec<u16> = key.map(|key| key.vks().map(u16::from).collect()).unwrap_or_default();
    Chord::from_vks(&vks).map_or_else(|| "-".into(), |chord| chord.to_string().into())
}

/// `slot`'s key beside what it does, plain. Over the game only a bound key says anything; in a dock the hint is a click,
/// a sample's (not `live`) excepted.
pub(super) fn key_hint(
    layer: &Entity<Layer>,
    slot: Slot,
    id: &'static str,
    label: Message,
    (docked, live): (bool, bool),
    cx: &App,
) -> Option<AnyElement> {
    let keys = layer.read(cx).key(slot).map(|keys| key_text(Some(keys)));
    if keys.is_none() && !docked {
        return None;
    }
    let label = t(cx, label);
    // What it does at the start, its key at the end.
    let row = h_flex()
        .w_full()
        .min_w_0()
        .items_center()
        .justify_between()
        .gap(tokens(cx).u(2.))
        .child(clipped((ElementId::from(id), "label"), Text::Label, label.clone()).min_w_0())
        .children(keys.map(|keys| keycap((ElementId::from(id), "key"), keys, cx)));
    if !(docked && live) {
        return Some(row.text_color(tokens(cx).color.text_2).into_any_element());
    }
    let layer = layer.clone();
    // A link has no face, so the hint stays in line with the text. Occluding, its press never also drags the dock.
    let click = pressable(id, label, Variant::Link, Role::Neutral, Size::Sm, cx)
        .occlude()
        .w_full()
        .child(row)
        .on_press(move |_, _, cx| layer.read(cx).press(slot));
    Some(click.into_any_element())
}
