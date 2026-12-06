//! The RESOURCES tab: what takes how much, each cache's CLEAR, the media limit, the user's own data.

use gpui_kit::{
    App, Context, Entity, Hsla, IntoElement, Render, SharedString, Window,
    component::{h_flex, v_flex},
    div,
    prelude::*,
    px,
};
use i18n::{Arg, Key};
use model::{Clear, Ref};
use tweak_ui::{
    Role, Text, tokens,
    widgets::{Press, Size, Variant, button, button_with_icon, eyebrow, hint, progress, segmented, text as drawn, title},
};

use super::Resources;
use crate::{
    hotkeys::Hotkeys,
    settings::{label, row},
    ui::{
        assets::Icon,
        dialog::ask,
        key,
        text::{digits, t, text, tf},
    },
};

const LIMITS: [(Key, Option<u64>); 5] = [
    (key::RESOURCES_LIMIT_500M, Some(500 << 20)),
    (key::RESOURCES_LIMIT_1G, Some(1 << 30)),
    (key::RESOURCES_LIMIT_2G, Some(2 << 30)),
    (key::RESOURCES_LIMIT_5G, Some(5 << 30)),
    (key::RESOURCES_LIMIT_NONE, None),
];
const UNITS: [Key; 4] = [key::RESOURCES_BYTES, key::RESOURCES_KILOBYTES, key::RESOURCES_MEGABYTES, key::RESOURCES_GIGABYTES];

pub struct ResourcesView {
    resources: Entity<Resources>,
    hotkeys: Entity<Hotkeys>,
}

impl ResourcesView {
    pub fn new(resources: Entity<Resources>, hotkeys: Entity<Hotkeys>, cx: &mut Context<Self>) -> Self {
        cx.observe(&resources, |_, _, cx| cx.notify()).detach();
        cx.observe(&hotkeys, |_, _, cx| cx.notify()).detach();
        Self { resources, hotkeys }
    }
}

impl Render for ResourcesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tk = tokens(cx);
        let body = v_flex().px(tk.u(4.5)).py(tk.u(2.5));
        let resources = self.resources.read(cx);
        let Some(usage) = &resources.usage else {
            return body.child(hint(t(cx, key::RESOURCES_READING), cx)).into_any_element();
        };
        // One per cache, in the bar and beside its row.
        let color = |index: usize| tk.color.series[index % tk.color.series.len()];
        let kept = usage.progress + usage.hotkeys + usage.logs;
        let total: u64 = usage.caches.iter().map(|store| store.bytes).sum::<u64>() + kept;
        let share = |bytes: u64| if total == 0 { 0. } else { bytes as f32 / total as f32 };
        let bar = progress("resources-bar", t(cx, key::RESOURCES_IN_USE), 0.).parts(
            usage
                .caches
                .iter()
                .enumerate()
                .map(|(index, store)| (share(store.bytes), color(index)))
                .chain([(share(kept), tk.color.text_4)]),
        );
        let summary = v_flex()
            .gap(tk.u(2.5))
            .pb(tk.u(3.5))
            .border_b_1()
            .border_color(tk.color.stroke_1)
            .child(row(t(cx, key::RESOURCES_IN_USE), t(cx, key::RESOURCES_IN_USE_HINT), cx).border_b_0().child(title(sized(cx, total), cx)))
            .child(bar);
        let clearing = |id: &'static str, index: usize, caption: Key, ids: Vec<Ref>| {
            button((id, index), t(cx, caption), Variant::Outline, Role::Neutral, Size::Sm, cx)
                .on_press(cx.listener(move |view, _, _, cx| view.clear(ids.clone(), cx)))
                .into_any_element()
        };
        let caches = usage.caches.iter().enumerate().map(|(index, store)| {
            let ids = vec![store.id.clone()];
            let action = match store.clear {
                _ if store.bytes == 0 => None,
                Clear::Now => Some(clearing("clear", index, key::RESOURCES_CLEAR, ids)),
                Clear::NextStart { asked: false } => Some(clearing("clear", index, key::RESOURCES_ON_RESTART, ids)),
                Clear::NextStart { asked: true } => {
                    Some(drawn(Text::Meta, t(cx, key::RESOURCES_CLEARS_ON_RESTART), cx).text_color(tk.color.accent.ink).into_any_element())
                }
            };
            entry(Some(color(index)), text(cx, &store.name), text(cx, &store.hint), sized(cx, store.bytes), cx).children(action)
        });
        let clearable: Vec<Ref> = usage
            .caches
            .iter()
            .filter(|store| store.bytes > 0 && store.clear != Clear::NextStart { asked: true })
            .map(|store| store.id.clone())
            .collect();
        let clear_all = row(t(cx, key::RESOURCES_CLEAR_CACHES), t(cx, key::RESOURCES_CLEAR_CACHES_HINT), cx).child(clearing(
            "clear-all",
            0,
            key::RESOURCES_CLEAR_ALL,
            clearable,
        ));
        let current = LIMITS.iter().position(|&(_, limit)| limit == resources.limit()).unwrap_or(LIMITS.len() - 1);
        let view = cx.weak_entity();
        let limits = segmented("limit", t(cx, key::RESOURCES_LIMIT), LIMITS.map(|(name, _)| t(cx, name)), current, move |at, _, cx| {
            view.update(cx, |view, cx| view.set_limit(LIMITS[at].1, cx)).ok();
        })
        .w_full();
        let limit = v_flex()
            .gap(tk.u(2.5))
            .py(tk.u(3.5))
            .border_b_1()
            .border_color(tk.color.stroke_1)
            .child(label(t(cx, key::RESOURCES_LIMIT), t(cx, key::RESOURCES_LIMIT_HINT), cx))
            .child(limits);
        let action = |id: &'static str, caption: Key| button(id, t(cx, caption), Variant::Outline, Role::Neutral, Size::Sm, cx);
        let folder = |id: &'static str, caption: Key| {
            button_with_icon(id, t(cx, caption), Icon::Folder.path(), Variant::Ghost, Role::Neutral, Size::Sm, cx)
        };
        let nested =
            |name: SharedString, hint: SharedString, bytes: u64| entry(None, name, hint, sized(cx, bytes), cx).min_h(px(38.)).border_b_0();
        let maps = usage.maps.iter().enumerate().map(|(index, data)| {
            let (id, title) = (data.id.clone(), data.title.clone());
            let row = nested(data.title.clone().into(), SharedString::default(), data.bytes);
            if resources.in_use(&data.id, cx) {
                return row.child(drawn(Text::Meta, t(cx, key::RESOURCES_MAP_SHOWN), cx).text_color(tk.color.text_3));
            }
            let delete = button(("map-delete", index), t(cx, key::RESOURCES_MAP_DELETE), Variant::Ghost, Role::Neutral, Size::Sm, cx);
            row.child(delete.on_press(cx.listener(move |view, _, window, cx| view.ask_delete(id.clone(), &title, window, cx))))
        });
        let unused = (usage.unused > 0).then(|| {
            let clean = action("clean-up", key::RESOURCES_CLEAN_UP).on_press(cx.listener(|view, _, _, cx| view.clean_up(cx)));
            nested(t(cx, key::RESOURCES_UNUSED), t(cx, key::RESOURCES_UNUSED_HINT), usage.unused).child(clean)
        });
        let listed = !usage.maps.is_empty() || usage.unused > 0;
        let progress_row = entry(None, t(cx, key::RESOURCES_PROGRESS), t(cx, key::RESOURCES_PROGRESS_HINT), sized(cx, usage.progress), cx)
            .when(listed, |row| row.border_b_0());
        let progress_list = listed
            .then(|| v_flex().ml(tk.u(5.5)).pb(tk.u(0.5)).border_b_1().border_color(tk.color.stroke_1).children(maps).children(unused));
        let hotkeys_row = entry(None, t(cx, key::RESOURCES_HOTKEYS), t(cx, key::RESOURCES_HOTKEYS_HINT), sized(cx, usage.hotkeys), cx)
            .when(self.hotkeys.read(cx).customized(), |row| {
                row.child(
                    action("hotkeys-reset", key::RESOURCES_RESET).on_press(cx.listener(|view, _, window, cx| view.ask_reset(window, cx))),
                )
            });
        let logs_row = entry(None, t(cx, key::RESOURCES_LOGS), t(cx, key::RESOURCES_LOGS_HINT), sized(cx, usage.logs), cx)
            .child(folder("logs-folder", key::LOG_FOLDER).on_press(|_, _, cx| {
                if let Some(dir) = journal::dir() {
                    cx.open_with_system(dir);
                }
            }))
            .when(usage.logs > 0, |row| {
                row.child(action("logs-clear", key::LOG_CLEAR).on_press(cx.listener(|view, _, _, cx| view.clear_logs(cx))))
            });
        let data = resources.data_dir().to_path_buf();
        let data_row = row(t(cx, key::RESOURCES_DATA_FOLDER), data.display().to_string(), cx)
            .border_b_0()
            .child(folder("data-open", key::RESOURCES_OPEN).on_press(move |_, _, cx| cx.open_with_system(&data)));
        body.child(summary)
            .children(caches)
            .child(clear_all)
            .child(limit)
            .child(eyebrow(t(cx, key::RESOURCES_KEPT), cx).pt(tk.u(4.5)).pb(tk.u(1.)))
            .child(progress_row)
            .children(progress_list)
            .child(hotkeys_row)
            .child(logs_row)
            .child(data_row)
            .into_any_element()
    }
}

impl ResourcesView {
    fn clear(&mut self, ids: Vec<Ref>, cx: &mut Context<Self>) {
        self.resources.update(cx, |resources, cx| resources.clear(ids, cx));
    }

    fn set_limit(&mut self, limit: Option<u64>, cx: &mut Context<Self>) {
        self.resources.update(cx, |resources, cx| resources.set_limit(limit, cx));
    }

    fn clear_logs(&mut self, cx: &mut Context<Self>) {
        self.resources.update(cx, |resources, cx| resources.clear_logs(cx));
    }

    fn clean_up(&mut self, cx: &mut Context<Self>) {
        self.resources.update(cx, |resources, cx| resources.clean_up(cx));
    }

    fn ask_delete(&mut self, id: Ref, title: &str, window: &mut Window, cx: &mut Context<Self>) {
        let resources = self.resources.clone();
        let words = (key::RESOURCES_DELETE_TITLE, key::RESOURCES_DELETE_ASK, key::RESOURCES_MAP_DELETE);
        ask(words, title, move |_, cx| resources.update(cx, |resources, cx| resources.delete_map(id.clone(), cx)), window, cx);
    }

    fn ask_reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (hotkeys, resources) = (self.hotkeys.clone(), self.resources.clone());
        let words = (key::RESOURCES_RESET_TITLE, key::RESOURCES_RESET_ASK, key::RESOURCES_RESET);
        ask(
            words,
            "",
            move |window, cx| {
                hotkeys.update(cx, |hotkeys, cx| hotkeys.reset(window, cx));
                resources.update(cx, |resources, cx| resources.measure(cx));
            },
            window,
            cx,
        );
    }
}

/// A store's row: its color, name, what it holds and its size; the caller adds the action.
fn entry(color: Option<Hsla>, name: SharedString, hint: SharedString, size: SharedString, cx: &App) -> gpui_kit::Div {
    let tk = tokens(cx);
    h_flex()
        .min_h(px(52.))
        .gap(tk.u(3.))
        .border_b_1()
        .border_color(tk.color.stroke_1)
        .children(color.map(|color| div().size(px(10.)).flex_none().bg(color)))
        .child(label(name, hint, cx).flex_1().min_w_0())
        .child(drawn(Text::Code, size, cx).text_color(tk.color.text_1))
}

/// A size worded: the number with the language's marks, the unit from the catalog.
pub fn sized(cx: &App, bytes: u64) -> SharedString {
    let (number, unit) = size(bytes);
    tf(cx, UNITS[unit], &[("size", Arg::Str(&digits(cx, &number)))])
}

fn size(bytes: u64) -> (String, usize) {
    let (mut value, mut unit) = (bytes as f64, 0);
    while value >= 1024. && unit < UNITS.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    let number = if unit == 0 || value >= 10. { format!("{value:.0}") } else { format!("{value:.1}") };
    (number, unit)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sizes_read_like_a_file_manager() {
        let sizes = [0, 900, 1536, 5 << 20, 121 << 20, 3 << 30].map(super::size);
        assert_eq!(
            sizes.map(|(number, unit)| (number, unit)),
            [("0", 0), ("900", 0), ("1.5", 1), ("5.0", 2), ("121", 2), ("3.0", 3)].map(|(n, u)| (n.to_owned(), u))
        );
    }
}
