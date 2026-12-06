//! A course as the strips and lists word it: the distance in the game's units, the side, and the height above or below.

use client::map::route::{Course, Side};
use gpui_kit::{App, SharedString};
use i18n::Key;

use crate::ui::{
    key,
    text::{digits, t},
};

/// A height under this many units is level: not told.
const LEVEL: f64 = 1.;

pub fn reading(course: &Course, cx: &App) -> SharedString {
    let mut words = format!("{} · {}", digits(cx, &format!("{:.0}", course.distance)), t(cx, side(course.side)));
    if let Some(rise) = course.rise.filter(|rise| rise.abs() >= LEVEL) {
        let arrow = if rise > 0. { '▲' } else { '▼' };
        words.push_str(&format!(" · {arrow}{}", digits(cx, &format!("{:.0}", rise.abs()))));
    }
    words.into()
}

fn side(side: Side) -> Key {
    match side {
        Side::North => key::MAP_SIDE_N,
        Side::NorthEast => key::MAP_SIDE_NE,
        Side::East => key::MAP_SIDE_E,
        Side::SouthEast => key::MAP_SIDE_SE,
        Side::South => key::MAP_SIDE_S,
        Side::SouthWest => key::MAP_SIDE_SW,
        Side::West => key::MAP_SIDE_W,
        Side::NorthWest => key::MAP_SIDE_NW,
    }
}
