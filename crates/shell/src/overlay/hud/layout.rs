//! The docks: their ids, the toolbar's order and where each opens first.

use gpui_kit::{Bounds, Pixels, Size, point, px, size};
use tweak_ui::widgets::EDGE_AREA;

use crate::{
    overlay::{
        docks::{self, Spec},
        toast, track,
    },
    ui::{assets::Icon, key},
};

pub(super) const MODS: &str = "mods";
pub(super) const MAP: &str = "map";
pub(super) const SESSION: &str = "session";
pub(super) const MINIMAP: &str = "minimap";
pub(super) const NEARBY: &str = "nearby";
pub(super) const TOASTS: &str = "toasts";
pub(super) const TRACKING: &str = "tracking";
// The top bar's height, where the docks start; the screen edge's margin; the first columns' widths.
pub(super) const TOP: f32 = 88.;
pub(super) const EDGE: f32 = 24.;
pub(super) const GAP: f32 = 16.;
const LIST: f32 = 560.;
const SIDE: f32 = 320.;

pub(super) static MODS_DOCK: Spec = Spec {
    id: MODS,
    title: key::OVERLAY_DOCK_MODS,
    icon: Icon::Mods,
    first: list_first,
    smallest: Some(size(px(420.), px(240.))),
    shown: true,
    body_moves: false,
    fits: false,
    edge: false,
};

pub(super) static MAP_DOCK: Spec = Spec {
    id: MAP,
    title: key::OVERLAY_DOCK_MAP,
    icon: Icon::Map,
    first: map_first,
    smallest: Some(size(px(360.), px(280.))),
    shown: true,
    body_moves: false,
    fits: false,
    edge: false,
};

pub(super) static SESSION_DOCK: Spec = Spec {
    id: SESSION,
    title: key::OVERLAY_DOCK_SESSION,
    icon: Icon::Clock,
    first: side_first,
    smallest: None,
    shown: true,
    body_moves: false,
    fits: false,
    edge: false,
};

// Also over the game while Impulse is behind it.
pub(in crate::overlay) static MINIMAP_DOCK: Spec = Spec {
    id: MINIMAP,
    title: key::OVERLAY_DOCK_MINIMAP,
    icon: Icon::Player,
    first: minimap_first,
    smallest: Some(size(px(200.), px(200.))),
    shown: false,
    body_moves: true,
    fits: false,
    edge: false,
};

// Also over the game while Impulse is behind it, while a pin is near. As tall as the toast, which says more or less.
pub(in crate::overlay) static NEARBY_DOCK: Spec = Spec {
    id: NEARBY,
    title: key::OVERLAY_DOCK_NEARBY,
    icon: Icon::Pin,
    first: nearby_first,
    smallest: None,
    shown: false,
    body_moves: true,
    fits: true,
    edge: false,
};

// Over the game while Impulse is behind it, while a note shows: where the notes slide in. Moved up and down by its body.
pub(in crate::overlay) static TOASTS_DOCK: Spec = Spec {
    id: TOASTS,
    title: key::OVERLAY_DOCK_TOASTS,
    icon: Icon::Bell,
    first: toasts_first,
    smallest: None,
    shown: false,
    body_moves: true,
    fits: false,
    edge: true,
};

// Over the game while Impulse is behind it, while a pin is tracked. As tall as its strip.
pub(in crate::overlay) static TRACKING_DOCK: Spec = Spec {
    id: TRACKING,
    title: key::OVERLAY_DOCK_TRACKING,
    icon: Icon::Navigation,
    first: tracking_first,
    smallest: None,
    shown: false,
    body_moves: true,
    fits: true,
    edge: false,
};

/// The toolbar's order.
pub(in crate::overlay) static DOCKS: [&Spec; 7] =
    [&MODS_DOCK, &MAP_DOCK, &SESSION_DOCK, &MINIMAP_DOCK, &NEARBY_DOCK, &TRACKING_DOCK, &TOASTS_DOCK];

fn list_first(screen: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(point(px(EDGE), px(TOP)), size(px(LIST), screen.height - px(TOP + EDGE)))
}

fn map_first(screen: Size<Pixels>) -> Bounds<Pixels> {
    let left = px(EDGE + LIST + GAP);
    Bounds::new(point(left, px(TOP)), size(screen.width - left - px(SIDE + GAP + EDGE), screen.height - px(TOP + EDGE)))
}

fn side_first(screen: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(point(screen.width - px(SIDE + EDGE), px(TOP)), size(px(SIDE), px(250.)))
}

fn minimap_first(_: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(point(px(EDGE), px(TOP)), size(px(SIDE), px(SIDE)))
}

/// Under the session, on the right.
fn tracking_first(screen: Size<Pixels>) -> Bounds<Pixels> {
    let session = side_first(screen);
    Bounds::new(point(session.origin.x, session.bottom() + px(GAP)), size(session.size.width, docks::tall(track::TALLEST)))
}

fn nearby_first(_: Size<Pixels>) -> Bounds<Pixels> {
    Bounds::new(point(px(EDGE), px(TOP + SIDE + GAP)), size(px(SIDE), docks::tall(toast::TALLEST)))
}

/// The notes' box, its border around: on the right, under the top bar.
fn toasts_first(screen: Size<Pixels>) -> Bounds<Pixels> {
    let width = EDGE_AREA.width + px(2.);
    Bounds::new(point(screen.width - width, px(TOP)), size(width, docks::tall(f32::from(EDGE_AREA.height))))
}
