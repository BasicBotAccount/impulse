//! Which pin the player came near, and what the Nearby toast does about it. Distances are fractions of the map plane, as
//! `heading`'s.

use std::time::Duration;

use model::Point;
use serde::{Deserialize, Serialize};

/// About a metre as a share of the map plane (right on a 10 km map): a share holds on any engine, whose units may be
/// metres or centimetres, so the radius is told as approximate.
const PER_METRE: f64 = 1e-4;

/// What the user may pick for `Settings::hide_after`, in seconds; 0 keeps the popup.
pub const HIDE_AFTER: [u8; 4] = [0, 5, 10, 30];

/// What the user may pick for `Settings::radius`, in metres.
pub const RADII: [u16; 5] = [10, 25, 50, 100, 200];

/// The Nearby toast's choices, one for all games.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub picture: bool,
    pub description: bool,
    /// The MARK FOUND key's hint.
    pub hotkey: bool,
    /// Seconds the toast's popup shows over the game, one of `HIDE_AFTER`; 0 while its pin is near.
    pub hide_after: u8,
    /// Metres, one of `RADII`.
    pub radius: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self { picture: true, description: true, hotkey: true, hide_after: 10, radius: 25 }
    }
}

impl Settings {
    pub fn reach(&self) -> f64 {
        f64::from(self.radius) * PER_METRE
    }

    pub fn hide_after(&self) -> Option<Duration> {
        (self.hide_after > 0).then(|| Duration::from_secs(self.hide_after.into()))
    }
}

/// The closest of `pins` within `reach` of `here` that `keep` takes; `keep` is asked only of those that could win.
pub fn nearest<T>(here: Point, reach: f64, pins: impl IntoIterator<Item = (Point, T)>, keep: impl Fn(&T) -> bool) -> Option<T> {
    let mut best = None;
    let mut bound = reach * reach;
    for (at, pin) in pins {
        let distance = squared(at, here);
        if distance <= bound && keep(&pin) {
            (best, bound) = (Some(pin), distance);
        }
    }
    best
}

/// Whether `at` is within `reach` of `here`.
pub fn within(at: Point, here: Point, reach: f64) -> bool {
    squared(at, here) <= reach * reach
}

fn squared(at: Point, here: Point) -> f64 {
    let (x, y) = (at.x - here.x, at.y - here.y);
    x * x + y * y
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn the_closest_kept_pin_within_reach_wins() {
        let reach = Settings::default().reach();
        let pins = [(at(0.5, 0.502), 'a'), (at(0.5, 0.501), 'b'), (at(0.5, 0.5005), 'c'), (at(0.6, 0.6), 'd')];
        assert_eq!(nearest(at(0.5, 0.5), reach, pins, |_| true), Some('c'));
        assert_eq!(nearest(at(0.5, 0.5), reach, pins, |&pin| pin != 'c'), Some('b'));
        assert_eq!(nearest(at(0.7, 0.7), reach, pins, |_| true), None);
    }

    #[test]
    fn a_wider_radius_reaches_a_farther_pin() {
        let (here, pin) = (at(0.5, 0.5), at(0.5, 0.509));
        let reach = |radius| Settings { radius, ..Settings::default() }.reach();
        assert!(!within(pin, here, reach(50)));
        assert!(within(pin, here, reach(100)));
    }

    #[test]
    fn no_seconds_means_the_toast_stays() {
        let hide = |hide_after| Settings { hide_after, ..Settings::default() }.hide_after();
        assert_eq!(hide(0), None);
        assert_eq!(hide(30), Some(Duration::from_secs(30)));
    }

    #[test]
    fn an_older_file_without_the_choices_gets_the_defaults() {
        let read: Settings = serde_json::from_str(r#"{"picture":false}"#).unwrap();
        assert_eq!(read, Settings { picture: false, ..Settings::default() });
    }
}
