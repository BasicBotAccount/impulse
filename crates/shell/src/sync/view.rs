//! The SYNC tab: the account, how the sync stands and what it is doing, what it keeps and the choice of rounds by
//! themselves.

use std::time::Duration;

use gpui_kit::{
    App, Context, Div, Entity, IntoElement, Render, SharedString, Task, Window,
    component::{h_flex, v_flex},
    div,
    prelude::*,
    px,
};
use i18n::Arg;
use model::FailureKind;
use tweak_ui::{
    Role, Text, tokens,
    widgets::{
        Press, Shade, Size, Variant, button, button_with_icon, callout, clipped, hint, icon, progress, spinner, switch, text as drawn,
        title,
    },
};

use super::{Status, Syncer};
use crate::{
    resources::{entry, sized},
    settings::{label, row},
    ui::{
        assets::Icon,
        key,
        text::{t, tf},
    },
};

pub struct SyncView {
    sync: Entity<Syncer>,
    /// Redraws the age at its next minute while it shows.
    _tick: Task<()>,
}

impl SyncView {
    pub fn new(sync: Entity<Syncer>, cx: &mut Context<Self>) -> Self {
        cx.observe(&sync, |_, _, cx| cx.notify()).detach();
        Self { sync, _tick: Task::ready(()) }
    }
}

/// "Synced 2 min ago": the age worded to the minute, the hour past an hour.
fn synced(cx: &App, age: Duration) -> SharedString {
    match age.as_secs() / 60 {
        0 => t(cx, key::SYNC_STATE_SYNCED_NOW),
        minutes if minutes < 60 => tf(cx, key::SYNC_STATE_SYNCED_MINUTES, &[("n", Arg::Num(minutes as f64))]),
        minutes => tf(cx, key::SYNC_STATE_SYNCED_HOURS, &[("n", Arg::Num((minutes / 60) as f64))]),
    }
}

/// What the tab keeps, in the one color the maps' kind has in the bar and the legend.
fn maps_shade(cx: &App) -> Shade {
    Shade::Solid(tokens(cx).color.series[0])
}

impl Render for SyncView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tk = tokens(cx);
        let sync = self.sync.read(cx);
        let (status, email, refused) = (sync.status(), sync.email().map(str::to_owned), sync.refused());
        let page = v_flex().px(tk.u(4.5)).py(tk.u(2.5)).gap(tk.u(1.5));
        let Some(email) = email.filter(|_| status != Status::Waiting) else {
            self._tick = Task::ready(());
            return self.disconnected(status, refused, page, cx).into_any_element();
        };
        let (progress_now, age, stored, auto) = (sync.progress(), sync.age(), sync.stored(), sync.auto(cx));
        let quota = sync.quota();
        let settings = sync.settings().clone();
        // The age is worded to the minute: the next minute draws it again, while it shows.
        self._tick = match age.filter(|_| status == Status::Synced) {
            Some(age) => {
                let wait = Duration::from_secs(61 - age.as_secs() % 60);
                cx.spawn(async move |view, cx| {
                    cx.background_executor().timer(wait).await;
                    view.update(cx, |_, cx| cx.notify()).ok();
                })
            }
            None => Task::ready(()),
        };

        let initial = email.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        let tone = tk.color.tone(Role::Accent);
        let avatar = div()
            .size(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tone.soft)
            .border_1()
            .border_color(tone.edge)
            .child(drawn(Text::Heading, initial, cx).text_color(tone.ink));
        let lead = h_flex()
            .gap(tk.u(3.))
            .pb(tk.u(3.))
            .border_b_1()
            .border_color(tk.color.stroke_1)
            .child(avatar)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(clipped("sync-address", Text::Body, email).text_color(tk.color.text_1))
                    .child(hint(t(cx, key::SYNC_CONNECTED), cx)),
            )
            .child(button("sync-disconnect", t(cx, key::SYNC_DISCONNECT), Variant::Ghost, Role::Neutral, Size::Sm, cx).on_press(
                cx.listener(|view, _, _, cx| {
                    view.sync.update(cx, |sync, cx| sync.disconnect(cx));
                }),
            ));

        // What the line says and the tone of its mark. A retry that waits for a timer says so only while one runs.
        let either = |by_itself, by_hand| t(cx, if auto { by_itself } else { by_hand });
        let (about, mark) = match status {
            Status::Syncing => {
                let about = match progress_now {
                    Some(step) => {
                        let args = [("done", Arg::Num((step.done + 1) as f64)), ("of", Arg::Num(step.of as f64))];
                        tf(cx, key::SYNC_ABOUT_PROGRESS, &args)
                    }
                    None => t(cx, key::SYNC_ABOUT_CHECKING),
                };
                (about, Role::Info)
            }
            Status::Offline => (either(key::SYNC_ABOUT_OFFLINE, key::SYNC_ABOUT_OFFLINE_MANUAL), Role::Neutral),
            Status::SignedOut | Status::Full => (SharedString::default(), Role::Warning),
            Status::Failed => (either(key::SYNC_ABOUT_FAILED, key::SYNC_ABOUT_FAILED_MANUAL), Role::Danger),
            Status::Unchecked => (either(key::SYNC_ABOUT_PENDING, key::SYNC_ABOUT_UNCHECKED), Role::Neutral),
            _ => (either(key::SYNC_ABOUT_SYNCED, key::SYNC_ABOUT_MANUAL), Role::Accent),
        };
        let name = match age {
            Some(age) if status == Status::Synced => synced(cx, age),
            _ => status.caption().map(|key| t(cx, key)).unwrap_or_default(),
        };
        let (busy, reconnect) = (status == Status::Syncing, status == Status::SignedOut);
        let offer = if reconnect {
            button("sync-now", t(cx, key::SYNC_RECONNECT), Variant::Solid, Role::Accent, Size::Sm, cx)
        } else {
            button_with_icon("sync-now", t(cx, key::SYNC_NOW), Icon::Sync.path(), Variant::Outline, Role::Neutral, Size::Sm, cx)
        };
        let line = h_flex()
            .min_h(px(52.))
            .gap(tk.u(3.))
            .border_b_1()
            .border_color(tk.color.stroke_1)
            .child(div().size(px(8.)).flex_none().bg(tk.color.tone(mark).ink))
            .child(label(name, about, cx).flex_1().min_w_0())
            .child(offer.on_press_unless(
                busy,
                cx.listener(move |view, _, _, cx| {
                    view.sync.update(cx, |sync, cx| if reconnect { sync.connect(cx) } else { sync.sync_now(cx) });
                }),
            ));
        // A round that lists the store has no end in sight; once it goes map by map, it has one.
        let bar = busy.then(|| {
            let bar = progress(
                "sync-progress",
                t(cx, key::SYNC_STATE_SYNCING),
                // The maps behind it: the one it is at is not done.
                progress_now.map_or(0., |step| step.done as f32 / step.of.max(1) as f32),
            );
            let bar = bar.role(Role::Info).thin().mt(tk.u(1.));
            if progress_now.is_none() { bar.indeterminate() } else { bar }
        });
        let note = |title, about| callout(Role::Warning, t(cx, title)).description(t(cx, about)).mt(tk.u(1.5));
        let warning = match status {
            Status::SignedOut => Some(note(key::SYNC_SIGNED_OUT_TITLE, key::SYNC_SIGNED_OUT_HINT)),
            Status::Full => Some(note(key::SYNC_FULL_TITLE, key::SYNC_FULL_HINT)),
            _ => None,
        };

        // What the store holds, as a bar of its kinds and a legend: each kind with its size and whether it goes.
        let kept_of = match quota {
            Some(bytes) => tf(cx, key::SYNC_IN_DRIVE_OF, &[("size", Arg::Str(&sized(cx, bytes)))]),
            None => t(cx, key::SYNC_IN_DRIVE_HINT),
        };
        let held =
            row(t(cx, key::SYNC_IN_DRIVE), kept_of, cx).mt(tk.u(2.)).border_b_0().children(stored.map(|bytes| title(sized(cx, bytes), cx)));
        let bar_of_kinds = stored.map(|_| progress("sync-held", t(cx, key::SYNC_IN_DRIVE), 0.).parts([(1., maps_shade(cx))]).mb(tk.u(1.)));
        let size = stored.map(|bytes| sized(cx, bytes)).unwrap_or_default();
        let maps = entry(Some(maps_shade(cx)), t(cx, key::SYNC_KIND_MAPS), t(cx, key::SYNC_KIND_MAPS_HINT), size, cx)
            .child(switch("sync-kind-maps", t(cx, key::SYNC_KIND_MAPS), true, cx).disabled(true));
        page.child(lead)
            .child(line)
            .children(bar)
            .children(warning)
            .child(held)
            .children(bar_of_kinds)
            .child(maps)
            .child(row(t(cx, key::SYNC_AUTO), t(cx, key::SYNC_AUTO_HINT), cx).border_b_0().child(
                switch("sync-auto", t(cx, key::SYNC_AUTO), auto, cx).on_press(move |_, _, cx| {
                    settings.update(cx, |settings, cx| settings.edit(|prefs| prefs.sync.auto = !auto, cx));
                }),
            ))
            .into_any_element()
    }
}

impl SyncView {
    /// No account, or the browser has the sign-in: what this is and what it takes, one button.
    fn disconnected(&self, status: Status, refused: Option<FailureKind>, page: Div, cx: &mut Context<Self>) -> Div {
        let tk = tokens(cx);
        let tone = tk.color.tone(Role::Accent);
        let controls = if status == Status::Waiting {
            let wait = h_flex()
                .gap(tk.u(2.))
                .items_center()
                .child(spinner(Icon::Sync.path(), 14., tk.color.tone(Role::Info).ink, cx))
                .child(hint(t(cx, key::SYNC_WAITING), cx));
            let again = button("sync-again", t(cx, key::SYNC_OPEN_AGAIN), Variant::Ghost, Role::Neutral, Size::Sm, cx)
                .on_press(cx.listener(|view, _, _, cx| view.sync.update(cx, |sync, cx| sync.reopen(cx))));
            let cancel = button("sync-cancel", t(cx, key::SYNC_CANCEL), Variant::Outline, Role::Neutral, Size::Sm, cx)
                .on_press(cx.listener(|view, _, _, cx| view.sync.update(cx, |sync, cx| sync.cancel(cx))));
            v_flex().gap(tk.u(3.)).child(wait).child(h_flex().gap(tk.u(2.)).child(again).child(cancel))
        } else {
            let connect = button("sync-connect", t(cx, key::SYNC_CONNECT), Variant::Solid, Role::Accent, Size::Lg, cx);
            v_flex().child(connect.on_press(cx.listener(|view, _, _, cx| view.sync.update(cx, |sync, cx| sync.connect(cx)))))
        };
        let said = |text: SharedString| hint(text, cx).text_color(tk.color.warning.ink);
        let tile = div()
            .size(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(tone.soft)
            .border_1()
            .border_color(tone.edge)
            .child(icon(Icon::Cloud.path(), 22., tone.ink));
        let head = h_flex().gap(tk.u(4.)).items_start().child(tile).child(
            v_flex()
                .gap(tk.u(1.))
                .min_w_0()
                .child(title(t(cx, key::SYNC_TITLE), cx))
                .child(hint(t(cx, key::SYNC_INTRO), cx))
                .when_some(refused, |column, kind| {
                    let text = match kind {
                        FailureKind::Refused => key::SYNC_REFUSED,
                        FailureKind::Offline => key::SYNC_UNREACHABLE,
                        _ => key::SYNC_NOT_CONNECTED,
                    };
                    column.child(said(t(cx, text)))
                })
                .child(controls.mt(tk.u(3.))),
        );
        // Each a promise the sync keeps: a check before it.
        let facts = v_flex().gap(tk.u(2.)).py(tk.u(3.)).children(
            [key::SYNC_NOTE_FOLDER, key::SYNC_NOTE_NEWEST, key::SYNC_NOTE_DISCONNECT].map(|text| {
                h_flex()
                    .gap(tk.u(2.5))
                    .items_start()
                    .child(icon(Icon::Check.path(), 14., tone.ink).mt(px(2.)))
                    .child(drawn(Text::Hint, t(cx, text), cx).text_color(tk.color.text_3))
            }),
        );
        let kinds = entry(Some(maps_shade(cx)), t(cx, key::SYNC_KIND_MAPS), t(cx, key::SYNC_KIND_MAPS_HINT), SharedString::default(), cx);
        page.child(head)
            .child(facts)
            .child(drawn(Text::Eyebrow, t(cx, key::SYNC_KEPT), cx).text_color(tk.color.text_4).pt(tk.u(2.)))
            .child(kinds.border_b_0())
            .child(hint(t(cx, key::SYNC_STAYS), cx).pt(tk.u(2.)))
    }
}
