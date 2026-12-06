//! The Nearby toast: the pin the player came near, its 16:9 picture over its name, group, description and the keys that
//! mark it found and show it on the map. Over the game its window takes no input, so the keys act; in the HUD's dock each
//! hint is also a click, and with no pin near a sample keeps the card's place and shows what the settings change. The card
//! is as tall as what it says: its window and its dock leave the rest of their place clear.

use std::{rc::Rc, sync::Arc};

use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, IntoElement, Render, RenderImage, Window,
    component::{h_flex, v_flex},
    div, img,
    prelude::*,
    px, relative,
};
use i18n::Key;
use tweak_ui::{
    Role, Text, tokens,
    widgets::{Press, Size, Variant, clipped, icon, keycap, panel, pressable, rule, text},
};

use super::{Layer, Slot, caps::key_text};
use crate::{
    map::{Face, KeptPictures, Maps, Picture, faint, fill, picture},
    ui::{assets::Icon, key, text::t},
};

// The card's width in a dock and in the window, borders out; the picture 16:9 across it.
const WIDTH: f32 = 318.;
const PICTURE: f32 = 178.;
/// Taller than a card that says all: what its window and its dock make room for.
pub(super) const TALLEST: f32 = 380.;

pub(super) struct NearbyToast {
    maps: Entity<Maps>,
    layer: Entity<Layer>,
    // In the HUD's dock, whose frame is its face: hints take a click, and with no toast a sample shows.
    docked: bool,
    pictures: Entity<KeptPictures>,
    // The user's picture it draws, by name; what it drew before, for its window to let go of.
    kept: Option<Rc<str>>,
    stale: Vec<Arc<RenderImage>>,
}

impl NearbyToast {
    pub fn new(maps: Entity<Maps>, layer: Entity<Layer>, docked: bool, cx: &mut Context<Self>) -> Self {
        let nearby = maps.read(cx).live_map().read(cx).nearby().clone();
        cx.observe(&nearby, |_, _, cx| cx.notify()).detach();
        cx.observe(&layer, |_, _, cx| cx.notify()).detach();
        let pictures = maps.read(cx).pictures().clone();
        cx.observe(&pictures, |_, _, cx| cx.notify()).detach();
        let view = cx.entity_id();
        cx.on_release(move |toast: &mut Self, cx| toast.pictures.update(cx, |pictures, cx| pictures.release(view, cx))).detach();
        Self { maps, layer, docked, pictures, kept: None, stale: Vec::new() }
    }

    /// The user's picture it draws from now on: wanted, and the one before leaves its window unless drawn there still.
    fn follow(&mut self, kept: Option<Rc<str>>, window: &Window, cx: &mut Context<Self>) {
        if kept == self.kept {
            return;
        }
        let (view, at, names) = (cx.entity_id(), window.window_handle().window_id(), kept.iter().cloned().collect());
        let gone = self.pictures.update(cx, |pictures, cx| pictures.want(view, at, names, cx));
        self.stale.extend(gone);
        self.kept = kept;
    }

    /// Not drawn: its picture leaves the window.
    pub fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.follow(None, window, cx);
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
    }

    /// The pin's picture over a stand-in, as on the map: until it is in, or when none loads. A map's decoded picture goes
    /// once no frame draws this pin's; a kept one's small copy is `KeptPictures`'.
    fn picture_of(&self, face: &Face, cx: &App) -> impl IntoElement + use<> {
        let stand_in = faint(face.color, icon(Icon::Pin.path(), 40., face.color));
        let (id, layer) = match &face.picture {
            Some(Picture::Url(url)) => (ElementId::from(url.clone()), Some(fill(img(url.clone()), "nearby-picture"))),
            Some(Picture::Kept(name)) => {
                ("nearby-kept".into(), self.pictures.read(cx).get(name).map(|small| fill(img(small), "nearby-picture")))
            }
            None => ("nearby-sample".into(), None),
        };
        picture(id, stand_in, layer, (WIDTH, PICTURE))
    }

    fn sample_face(cx: &Context<Self>) -> Face {
        Face {
            name: t(cx, key::OVERLAY_NEARBY_SAMPLE_NAME),
            group: Some(t(cx, key::OVERLAY_NEARBY_SAMPLE_GROUP)),
            color: tokens(cx).color.accent.base,
            picture: None,
            description: Some(t(cx, key::OVERLAY_NEARBY_SAMPLE_NOTE)),
        }
    }

    fn hint(&self, slot: Slot, label: Key, live: bool, cx: &Context<Self>) -> Option<AnyElement> {
        hint(&self.layer, slot, slot_id(slot), label, (self.docked, live), cx)
    }
}

/// `slot`'s key beside what it does, plain. Over the game only a bound key says anything; in a dock the hint is a click,
/// a sample's (not `live`) excepted.
pub(super) fn hint(
    layer: &Entity<Layer>,
    slot: Slot,
    id: &'static str,
    label: Key,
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

fn slot_id(slot: Slot) -> &'static str {
    match slot {
        Slot::MarkNearby => "nearby-found",
        Slot::TeleportNearby => "nearby-teleport",
        _ => "nearby-show",
    }
}

impl Render for NearbyToast {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let nearby = self.maps.read(cx).live_map().read(cx).nearby().read(cx);
        let settings = *nearby.settings();
        // The dock shows the pin while it is near; over the game the popup goes after `hide_after`, its window with it.
        let toast = if self.docked { nearby.toast() } else { nearby.popup() };
        let shown = match toast {
            Some(toast) => Some((toast.face.clone(), true)),
            None if self.docked => Some((Self::sample_face(cx), false)),
            None => None,
        };
        let kept = shown.as_ref().and_then(|(face, _)| match &face.picture {
            Some(Picture::Kept(name)) if settings.picture => Some(name.clone()),
            _ => None,
        });
        self.follow(kept, window, cx);
        for image in self.stale.drain(..) {
            let _ = window.drop_image(image);
        }
        let Some((face, live)) = shown else { return div() };
        let tk = tokens(cx);
        // Its window has no root to give it the text's color.
        let card = if self.docked { div() } else { panel(cx) };
        let card = card.w_full().flex().flex_col().overflow_hidden().text_color(tk.color.text_1);
        // A pin without a picture takes no room for one; the sample shows where it goes.
        let picture = (settings.picture && (face.picture.is_some() || !live)).then(|| self.picture_of(&face, cx));
        let note = face.description.filter(|_| settings.description);
        let marks = !live || self.maps.read(cx).marks_nearby(cx);
        let hints: Vec<_> = match settings.hotkey {
            true => [
                marks.then(|| self.hint(Slot::MarkNearby, key::MAP_MARK_FOUND, live, cx)).flatten(),
                self.hint(Slot::ShowNearby, key::MAP_SHOW_ON_MAP, live, cx),
                (!live || self.maps.read(cx).teleports_nearby(cx))
                    .then(|| self.hint(Slot::TeleportNearby, key::MAP_TELEPORT, live, cx))
                    .flatten(),
            ]
            .into_iter()
            .flatten()
            .collect(),
            false => Vec::new(),
        };
        // The marker's color, as a dock's title has its own.
        let group = h_flex()
            .flex_none()
            .max_w(relative(0.5))
            .items_center()
            .gap(tk.u(1.5))
            .child(div().size(px(7.)).flex_none().bg(face.color))
            .children(face.group.map(|group| clipped("nearby-group", Text::Meta, group).min_w_0().text_color(tk.color.text_3)));
        let head = h_flex()
            .min_w_0()
            .items_center()
            .gap(tk.u(3.))
            .child(clipped("nearby-name", Text::Name, face.name).flex_1().min_w_0())
            .child(group);
        card.children(picture)
            .child(
                v_flex()
                    .min_w_0()
                    .gap(tk.u(1.))
                    .p(tk.u(3.))
                    .child(head)
                    .children(note.map(|note| text(Text::Hint, note, cx).line_clamp(2).text_color(tk.color.text_3))),
            )
            .when(!hints.is_empty(), |card| {
                card.child(rule(cx).my_0()).child(v_flex().gap(tk.u(1.5)).px(tk.u(3.)).py(tk.u(2.5)).children(hints))
            })
    }
}
