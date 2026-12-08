//! LAYERS' PLAYER: the player's marker on every map and the minimap.

use client::map::player::{Cone, Marker, Shape, Size};
use gpui_kit::{
    App, Context, Div, Window,
    component::{h_flex, v_flex},
    prelude::*,
};
use i18n::Key;
use tweak_ui::{
    Text, tokens,
    widgets::{Press, rule, segmented, swatch, text},
};

use super::Stage;
use crate::{
    map::{groups::swatches, player::PlayerMarker},
    ui::{key, menu::menu_title, text::t},
};

/// Its color (the accent or the palette's), size, shape and cone.
pub(super) fn player_menu(cx: &Context<Stage>) -> Div {
    let (tk, marker) = (tokens(cx), PlayerMarker::get(cx));
    let accent = swatch("map-player-accent", t(cx, key::MAP_PLAYER_ACCENT), tk.color.accent.base, marker.color.is_none(), cx)
        .on_press(|_, _, cx| PlayerMarker::edit(|marker| marker.color = None, cx));
    let colors = swatches("map-player-color", marker.color, |_, color, cx| PlayerMarker::edit(|marker| marker.color = Some(color), cx), cx);
    let palette = h_flex().flex_wrap().gap(tk.u(1.5)).px(tk.u(2.5)).pb(tk.u(1.5)).child(accent).children(colors);
    v_flex()
        .child(rule(cx))
        .child(menu_title(key::MAP_PLAYER, cx))
        .child(palette)
        .child(pick("map-player-size", key::MAP_PLAYER_SIZE, &SIZES, marker.size, |marker, size| marker.size = size, cx))
        .child(pick("map-player-shape", key::MAP_PLAYER_SHAPE, &SHAPES, marker.shape, |marker, shape| marker.shape = shape, cx))
        .child(pick("map-player-cone", key::MAP_PLAYER_CONE, &CONES, marker.cone, |marker, cone| marker.cone = cone, cx))
}

const SIZES: [(Size, Key); 3] =
    [(Size::Small, key::MAP_PLAYER_SMALL), (Size::Medium, key::MAP_PLAYER_MEDIUM), (Size::Large, key::MAP_PLAYER_LARGE)];
const SHAPES: [(Shape, Key); 3] =
    [(Shape::Crosshair, key::MAP_PLAYER_CROSSHAIR), (Shape::Arrow, key::MAP_PLAYER_ARROW), (Shape::Dot, key::MAP_PLAYER_DOT)];
const CONES: [(Cone, Key); 3] =
    [(Cone::Off, key::MAP_PLAYER_CONE_OFF), (Cone::Short, key::MAP_PLAYER_CONE_SHORT), (Cone::Long, key::MAP_PLAYER_CONE_LONG)];

/// A setting's name over its options.
fn pick<T: Copy + PartialEq + 'static>(
    id: &'static str,
    name: Key,
    options: &'static [(T, Key); 3],
    current: T,
    set: fn(&mut Marker, T),
    cx: &App,
) -> Div {
    let tk = tokens(cx);
    let name = t(cx, name);
    let at = options.iter().position(|(value, _)| *value == current).unwrap_or_default();
    let labels = options.map(|(_, option)| t(cx, option));
    let choice =
        segmented(id, name.clone(), labels, at, move |at, _: &mut Window, cx| PlayerMarker::edit(|marker| set(marker, options[at].0), cx));
    v_flex().gap(tk.u(1.)).px(tk.u(2.5)).pb(tk.u(1.5)).child(text(Text::Label, name, cx).text_color(tk.color.text_2)).child(choice)
}
