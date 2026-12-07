//! What Impulse keeps on disk, by kind: sizes, clearing, and the limit on media.
//! The Settings RESOURCES tab shows it (`ResourcesView`).

mod view;

use crate::{
    map::Maps,
    sources::{Sources, SourcesChanged},
    ui::{key, text::app_text},
};
use std::{path::Path, sync::Arc, time::Duration};

use blocking::unblock;
use gpui_kit::{App, Context, Entity, EventEmitter, Task};
use i18n::Key;
use model::{Clear, Ref, SourceId, Store};

use client::{
    Registry,
    map::{state, unused},
    media::{Media, limit},
    storage::{Paths, Stored},
};

pub use view::{ResourcesView, entry, sized};

const SWEEP_EVERY: Duration = Duration::from_secs(600);

pub enum ResourcesEvent {
    /// These sources' stores were emptied: what came from them is asked for again.
    Cleared(Vec<SourceId>),
}

/// A map the user has data of.
struct MapData {
    id: Ref,
    title: String,
    bytes: u64,
}

/// Sizes as last read.
struct Usage {
    caches: Vec<Store>,
    progress: u64,
    maps: Vec<MapData>,
    // Pictures and clips no pin, icon or pack points at.
    unused: u64,
    hotkeys: u64,
    logs: u64,
}

pub struct Resources {
    registry: Arc<Registry>,
    paths: Paths,
    maps: Entity<Maps>,
    usage: Option<Usage>,
    // A measurement was asked for, so a source change while it is in flight is not lost.
    measuring: bool,
    kept: Stored<limit::Kept>,
    _measure: Task<()>,
    _sweep: Task<()>,
}

impl EventEmitter<ResourcesEvent> for Resources {}

impl Resources {
    pub fn new(registry: Arc<Registry>, paths: &Paths, sources: &Entity<Sources>, maps: Entity<Maps>, cx: &mut Context<Self>) -> Self {
        // A source's stores come and go with it: read again while they show.
        cx.subscribe(sources, |resources, _, _: &SourcesChanged, cx| {
            if resources.measuring {
                resources.measure(cx);
            }
        })
        .detach();
        let kept = Stored::load(paths.resources());
        let mut resources = Self {
            registry,
            paths: paths.clone(),
            maps,
            usage: None,
            measuring: false,
            kept,
            _measure: Task::ready(()),
            _sweep: Task::ready(()),
        };
        resources.keep_limit(cx);
        resources
    }

    pub fn measure(&mut self, cx: &mut Context<Self>) {
        self.measuring = true;
        let (stores, paths) = (self.registry.stores(), self.paths.clone());
        self._measure = cx.spawn(async move |view, cx| {
            let own = unblock(move || {
                let media = Media::ALL.map(|media| {
                    let (_, name, hint) = describe(media);
                    let (name, hint) = (app_text(name), app_text(hint));
                    Store { id: store_ref(media), name, hint, bytes: disk::size(&media.dir(&paths)), clear: Clear::Now }
                });
                let progress = [paths.map_state(), paths.map_data(), paths.map_media()].iter().map(|dir| disk::size(dir)).sum();
                let mut maps: Vec<MapData> = state::known(&paths)
                    .inspect_err(|e| log::warn!("the maps' folders not read: {e}"))
                    .unwrap_or_default()
                    .into_iter()
                    .filter(|known| state::kept(&paths, &known.id))
                    .map(|known| MapData {
                        bytes: disk::size(paths.map_files(&known.id).dir()),
                        title: if known.title.is_empty() { known.id.id().to_owned() } else { known.title },
                        id: known.id,
                    })
                    .collect();
                maps.sort_by(|a, b| a.title.cmp(&b.title));
                let unused = unused::unused(&paths)
                    .inspect_err(|e| log::warn!("unused pictures and clips not counted: {e:#}"))
                    .map_or(0, |files| files.iter().map(|(_, bytes)| bytes).sum());
                let usage = Usage {
                    caches: Vec::new(),
                    progress,
                    maps,
                    unused,
                    hotkeys: disk::size(&paths.hotkeys()),
                    logs: journal::dir().map_or(0, disk::size),
                };
                (media, usage)
            });
            let ((media, mut usage), provided) = (own.await, stores.await);
            usage.caches = media.into_iter().chain(provided).collect();
            view.update(cx, |view, cx| {
                view.usage = Some(usage);
                cx.notify();
            })
            .ok();
        });
    }

    pub fn limit(&self) -> Option<u64> {
        self.kept.limit
    }

    pub fn data_dir(&self) -> &Path {
        self.paths.root()
    }

    /// Whether the map's data is on screen, so not to be deleted now.
    fn in_use(&self, id: &Ref, cx: &App) -> bool {
        self.maps.read(cx).in_use(id, cx)
    }

    /// DELETE of a map's data through its owner, then the sizes again.
    pub fn delete_map(&mut self, id: Ref, cx: &mut Context<Self>) {
        let erased = self.maps.update(cx, |maps, cx| maps.erase(id, cx));
        self.then_measure(erased, cx);
    }

    /// CLEAN UP of the pictures and clips nothing points at, then the sizes again.
    pub fn clean_up(&mut self, cx: &mut Context<Self>) {
        let cleaned = self.maps.update(cx, |maps, cx| maps.clean_up(cx));
        self.then_measure(cleaned, cx);
    }

    fn then_measure(&self, done: Task<()>, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            done.await;
            view.update(cx, |view, cx| view.measure(cx)).ok();
        })
        .detach();
    }

    /// Empties the log files, then reads the sizes again.
    pub fn clear_logs(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |view, cx| {
            if let Err(e) = unblock(journal::clear).await {
                log::warn!("the log files were not cleared: {e}");
            }
            view.update(cx, |view, cx| view.measure(cx)).ok();
        })
        .detach();
    }

    /// Empties the stores `ids` name, then reads the sizes again: the app's media here, the rest through their source.
    pub fn clear(&mut self, ids: Vec<Ref>, cx: &mut Context<Self>) {
        let (registry, paths) = (self.registry.clone(), self.paths.clone());
        cx.spawn(async move |view, cx| {
            let mut provided = Vec::new();
            for id in ids {
                match media_of(&id) {
                    Some(media) => {
                        let dir = media.dir(&paths);
                        unblock(move || std::fs::remove_dir_all(dir)).await.ok();
                    }
                    None => {
                        registry.clear(&id).await;
                        if !provided.contains(id.source()) {
                            provided.push(id.source().clone());
                        }
                    }
                }
            }
            view.update(cx, |view, cx| {
                if !provided.is_empty() {
                    cx.emit(ResourcesEvent::Cleared(provided));
                }
                view.measure(cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn set_limit(&mut self, limit: Option<u64>, cx: &mut Context<Self>) {
        self.kept.edit(|kept| kept.limit = limit);
        self.keep_limit(cx);
        cx.notify();
    }

    /// Holds the media under the limit: now, then every few minutes, and measures again after.
    fn keep_limit(&mut self, cx: &mut Context<Self>) {
        let Some(limit) = self.kept.limit else {
            self._sweep = Task::ready(());
            return;
        };
        let dirs = Media::ALL.map(|media| media.dir(&self.paths));
        self._sweep = cx.spawn(async move |view, cx| {
            loop {
                let dirs = dirs.clone();
                unblock(move || limit::sweep(&dirs, limit)).await;
                if view.update(cx, |view, cx| view.usage.is_some().then(|| view.measure(cx))).is_err() {
                    return;
                }
                cx.background_executor().timer(SWEEP_EVERY).await;
            }
        });
    }
}

fn store_ref(media: Media) -> Ref {
    Ref::new(&SourceId::app(), describe(media).0)
}

fn media_of(id: &Ref) -> Option<Media> {
    let app = *id.source() == SourceId::app();
    Media::ALL.into_iter().find(|media| app && describe(*media).0 == id.id())
}

fn describe(media: Media) -> (&'static str, Key, Key) {
    match media {
        Media::Pictures => ("pictures", key::MEDIA_PICTURES, key::MEDIA_PICTURES_HINT),
        Media::Tiles => ("tiles", key::MEDIA_TILES, key::MEDIA_TILES_HINT),
        Media::Videos => ("videos", key::MEDIA_VIDEOS, key::MEDIA_VIDEOS_HINT),
    }
}
