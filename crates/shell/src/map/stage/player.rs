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
        .child(pick(
            "map-player-size",
            key::MAP_PLAYER_SIZE,
            SIZES,
            at(&Size::ALL, marker.size),
            |marker, at| marker.size = Size::ALL[at],
            cx,
        ))
        .child(pick(
            "map-player-shape",
            key::MAP_PLAYER_SHAPE,
            SHAPES,
            at(&Shape::ALL, marker.shape),
            |marker, at| marker.shape = Shape::ALL[at],
            cx,
        ))
        .child(pick(
            "map-player-cone",
            key::MAP_PLAYER_CONE,
            CONES,
            at(&Cone::ALL, marker.cone),
            |marker, at| marker.cone = Cone::ALL[at],
            cx,
        ))
}

const SIZES: [Key; 3] = [key::MAP_PLAYER_SMALL, key::MAP_PLAYER_MEDIUM, key::MAP_PLAYER_LARGE];
const SHAPES: [Key; 3] = [key::MAP_PLAYER_CROSSHAIR, key::MAP_PLAYER_ARROW, key::MAP_PLAYER_DOT];
const CONES: [Key; 3] = [key::MAP_PLAYER_CONE_OFF, key::MAP_PLAYER_CONE_SHORT, key::MAP_PLAYER_CONE_LONG];

fn at<T: PartialEq>(all: &[T], current: T) -> usize {
    all.iter().position(|one| *one == current).unwrap_or_default()
}

/// A setting's name over its options.
fn pick(id: &'static str, name: Key, options: [Key; 3], current: usize, set: fn(&mut Marker, usize), cx: &App) -> Div {
    let tk = tokens(cx);
    let name = t(cx, name);
    let options = options.map(|option| t(cx, option));
    let choice =
        segmented(id, name.clone(), options, current, move |at, _: &mut Window, cx| PlayerMarker::edit(|marker| set(marker, at), cx));
    v_flex().gap(tk.u(1.)).px(tk.u(2.5)).pb(tk.u(1.5)).child(text(Text::Label, name, cx).text_color(tk.color.text_2)).child(choice)
}
