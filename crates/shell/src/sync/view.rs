//! The SYNC tab: the account, how the last round went, and the choice of rounds by themselves.

use gpui_kit::{
    Context, Entity, IntoElement, Render, SharedString, Window,
    component::{h_flex, v_flex},
    prelude::*,
};
use model::FailureKind;
use tweak_ui::{
    Role, tokens,
    widgets::{Press, Size, Variant, button, eyebrow, hint, switch, title},
};

use super::{Status, Syncer};
use crate::{
    settings::row,
    ui::{key, text::t},
};

pub struct SyncView {
    sync: Entity<Syncer>,
}

impl SyncView {
    pub fn new(sync: Entity<Syncer>, cx: &mut Context<Self>) -> Self {
        cx.observe(&sync, |_, _, cx| cx.notify()).detach();
        Self { sync }
    }
}

impl Render for SyncView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tk = tokens(cx);
        let (status, email, refused) = {
            let sync = self.sync.read(cx);
            (sync.status(), sync.email().map(str::to_owned), sync.refused())
        };
        let action =
            |id: &'static str, caption: gpui_kit::SharedString, variant: Variant| button(id, caption, variant, Role::Neutral, Size::Sm, cx);
        let page = v_flex().px(tk.u(4.5)).py(tk.u(2.5)).gap(tk.u(1.5));
        let Some(email) = email.filter(|_| status != Status::Waiting) else {
            // Not connected, or the browser has the sign-in.
            let waiting = status == Status::Waiting;
            let controls = if waiting {
                h_flex()
                    .gap(tk.u(2.))
                    .child(hint(t(cx, key::SYNC_WAITING), cx))
                    .child(action("sync-again", t(cx, key::SYNC_OPEN_AGAIN), Variant::Outline).on_press(cx.listener(|view, _, _, cx| {
                        view.sync.update(cx, |sync, cx| sync.reopen(cx));
                    })))
                    .child(action("sync-cancel", t(cx, key::SYNC_CANCEL), Variant::Ghost).on_press(cx.listener(|view, _, _, cx| {
                        view.sync.update(cx, |sync, cx| sync.cancel(cx));
                    })))
            } else {
                let caption = if status == Status::SignedOut { key::SYNC_RECONNECT } else { key::SYNC_CONNECT };
                let connect = button("sync-connect", t(cx, caption), Variant::Solid, Role::Accent, Size::Sm, cx);
                h_flex().gap(tk.u(2.)).child(connect.on_press(cx.listener(|view, _, _, cx| {
                    view.sync.update(cx, |sync, cx| sync.connect(cx));
                })))
            };
            let said = |text: gpui_kit::SharedString| hint(text, cx).text_color(tk.color.warning.ink);
            return page
                .child(title(t(cx, key::SYNC_TITLE), cx))
                .child(hint(t(cx, key::SYNC_INTRO), cx))
                .when(status == Status::SignedOut, |page| page.child(said(t(cx, key::SYNC_STATUS_SIGNED_OUT_HINT))))
                .when_some(refused, |page, kind| {
                    let text = match kind {
                        FailureKind::Refused => key::SYNC_REFUSED,
                        FailureKind::Offline => key::SYNC_UNREACHABLE,
                        _ => key::SYNC_NOT_CONNECTED,
                    };
                    page.child(said(t(cx, text)))
                })
                .child(controls.py(tk.u(2.)))
                .child(hint(t(cx, key::SYNC_NOTE_FOLDER), cx))
                .child(hint(t(cx, key::SYNC_NOTE_NEWEST), cx))
                .child(hint(t(cx, key::SYNC_NOTE_DISCONNECT), cx))
                .child(eyebrow(t(cx, key::SYNC_KEPT), cx).pt(tk.u(3.)))
                .child(row(t(cx, key::SYNC_KIND_MAPS), t(cx, key::SYNC_KIND_MAPS_HINT), cx).border_b_0())
                .into_any_element();
        };
        let (about, button_caption): (SharedString, Option<_>) = match status {
            Status::Syncing => (t(cx, key::SYNC_STATUS_SYNCING), None),
            Status::Offline => (t(cx, key::SYNC_STATUS_OFFLINE), Some(key::SYNC_NOW)),
            Status::SignedOut => (t(cx, key::SYNC_STATUS_SIGNED_OUT), Some(key::SYNC_RECONNECT)),
            Status::Full => (t(cx, key::SYNC_STATUS_FULL), Some(key::SYNC_NOW)),
            Status::Failed => (t(cx, key::SYNC_STATUS_FAILED), Some(key::SYNC_NOW)),
            _ => (t(cx, key::SYNC_STATUS_SYNCED), Some(key::SYNC_NOW)),
        };
        let reconnect = status == Status::SignedOut;
        let status_row = row(t(cx, key::SYNC_STATUS), about, cx).children(button_caption.map(|caption| {
            action("sync-now", t(cx, caption), Variant::Outline).on_press(cx.listener(move |view, _, _, cx| {
                view.sync.update(cx, |sync, cx| if reconnect { sync.connect(cx) } else { sync.sync_now(cx) });
            }))
        }));
        let auto = self.sync.read(cx).auto(cx);
        let settings = self.sync.read(cx).settings().clone();
        page.child(row(email, t(cx, key::SYNC_CONNECTED), cx).child(
            action("sync-disconnect", t(cx, key::SYNC_DISCONNECT), Variant::Outline).on_press(cx.listener(|view, _, _, cx| {
                view.sync.update(cx, |sync, cx| sync.disconnect(cx));
            })),
        ))
        .child(status_row)
        .child(row(t(cx, key::SYNC_AUTO), t(cx, key::SYNC_AUTO_HINT), cx).child(
            switch("sync-auto", t(cx, key::SYNC_AUTO), auto, cx).on_press(move |_, _, cx| {
                settings.update(cx, |settings, cx| settings.edit(|prefs| prefs.sync.auto = !auto, cx));
            }),
        ))
        .child(eyebrow(t(cx, key::SYNC_KEPT), cx).pt(tk.u(3.)))
        .child(row(t(cx, key::SYNC_KIND_MAPS), t(cx, key::SYNC_KIND_MAPS_HINT), cx).border_b_0())
        .child(hint(t(cx, key::SYNC_STAYS), cx).pt(tk.u(2.)))
        .into_any_element()
    }
}
