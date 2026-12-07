//! Keeping the user's maps the same on their PCs through a store (their Google Drive): the account, when a round runs
//! and how it went. A round merges into the maps through `Maps::merge`; this slice knows no board.

mod chip;
mod choices;
mod view;

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use blocking::unblock;
use client::{
    map::state,
    storage::{Paths, Stored},
    sync::{self, Cursor, Held, Report, Step},
};
use gpui_kit::{Context, Entity, EventEmitter, Task};
use i18n::Key;
use model::{Cloud, CloudAccount, Consent, Failure, FailureKind, Ref};

pub use self::{
    chip::{OpenSync, SyncChip},
    choices::Choices,
    view::SyncView,
};
use crate::{
    map::{Maps, MapsEvent},
    settings::Settings,
    ui::key,
};

/// After the app starts, and after a change of the maps: long enough to gather a burst of them into one round.
const START: Duration = Duration::from_secs(20);
const EDITED: Duration = Duration::from_secs(20);
/// Between rounds that found nothing wrong.
const EVERY: Duration = Duration::from_secs(5 * 60);

/// What the tab says of the sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// No account.
    Off,
    /// The browser has the sign-in.
    Waiting,
    Syncing,
    Synced,
    /// No round has ended well yet in this run: what the maps hold may not be sent.
    Unchecked,
    /// Rounds go on when the network is back.
    Offline,
    /// Google no longer accepts the sign-in.
    SignedOut,
    /// The store has no room: nothing goes on until it has.
    Full,
    Failed,
}

impl Status {
    /// Its name on the tab and the chip; none where neither shows one.
    fn caption(self) -> Option<Key> {
        Some(match self {
            Self::Off | Self::Waiting => return None,
            Self::Syncing => key::SYNC_STATE_SYNCING,
            Self::Synced => key::SYNC_STATE_SYNCED,
            Self::Unchecked => key::SYNC_STATE_UNCHECKED,
            Self::Offline => key::SYNC_STATE_OFFLINE,
            Self::SignedOut => key::SYNC_STATE_SIGNED_OUT,
            Self::Full => key::SYNC_STATE_FULL,
            Self::Failed => key::SYNC_STATE_FAILED,
        })
    }
}

/// How the last round went: what is known of the store, apart from whether one runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Health {
    Fine,
    Offline,
    SignedOut,
    Full,
    Failed,
}

/// A round may have brought pictures, clips or icons: what was drawn without them loads again.
pub struct FilesCame;

/// The store the user's maps are kept in and the account that reaches it, given by the app.
pub struct CloudSync {
    pub store: Arc<dyn Cloud>,
    pub account: Arc<dyn CloudAccount>,
}

pub struct Syncer {
    store: Arc<dyn Cloud>,
    account: Arc<dyn CloudAccount>,
    maps: Entity<Maps>,
    settings: Entity<Settings>,
    paths: Paths,
    /// The account's address: what `account` said when it could change, kept through a sign-in Google ended so the tab
    /// can ask for it again.
    email: Option<String>,
    /// The consent page's address while the browser has the sign-in.
    consent: Option<String>,
    /// The last sign-in that came to nothing.
    refused: Option<FailureKind>,
    health: Health,
    running: bool,
    /// Where the round that runs is, once it has listed the store.
    progress: Option<Step>,
    /// When a round last ended well, and what the store held then.
    last: Option<(Instant, Held)>,
    /// That round found no room for a file: the files wait, the maps go on.
    no_room: bool,
    /// What the account may hold, once the store told (none inside: no limit).
    quota: Option<Option<u64>>,
    /// A timer fired while a round ran: the round that ends is followed by another soon.
    again: bool,
    /// The user asked for a round while one ran: it follows at once.
    asked: bool,
    /// The cursor, out of here while a round has it.
    cursor: Option<Stored<Cursor>>,
    /// Counts connects and disconnects: a round of an earlier one is dropped.
    era: u64,
    /// When the next round is due, and the earliest one may be after a failure.
    due: Option<Instant>,
    blocked: Option<Instant>,
    failures: u32,
    _round: Task<()>,
    _quota: Task<()>,
    _consent: Task<()>,
    _timer: Task<()>,
}

impl EventEmitter<FilesCame> for Syncer {}

impl Syncer {
    pub fn new(
        store: Arc<dyn Cloud>,
        account: Arc<dyn CloudAccount>,
        maps: Entity<Maps>,
        settings: Entity<Settings>,
        paths: &Paths,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&maps, |sync, _, event: &MapsEvent, cx| {
            if matches!(event, MapsEvent::Edited) {
                sync.arm(EDITED, cx);
            }
        })
        .detach();
        // A change of the choice: on starts the rounds, off ends the waiting for the next.
        cx.observe(&settings, |sync, _, cx| {
            if sync.auto(cx) {
                sync.arm(EVERY, cx);
            } else {
                (sync.due, sync._timer) = (None, Task::ready(()));
            }
        })
        .detach();
        let email = account.account();
        let mut sync = Self {
            store,
            account,
            maps,
            settings,
            paths: paths.clone(),
            email,
            consent: None,
            refused: None,
            health: Health::Fine,
            running: false,
            progress: None,
            last: None,
            no_room: false,
            quota: None,
            again: false,
            asked: false,
            cursor: None,
            era: 0,
            due: None,
            blocked: None,
            failures: 0,
            _round: Task::ready(()),
            _quota: Task::ready(()),
            _consent: Task::ready(()),
            _timer: Task::ready(()),
        };
        sync.arm(START, cx);
        sync
    }

    pub(super) fn settings(&self) -> &Entity<Settings> {
        &self.settings
    }

    pub fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }

    pub fn auto(&self, cx: &gpui_kit::App) -> bool {
        self.settings.read(cx).prefs().sync.auto
    }

    /// Pictures and clips go too.
    pub fn media(&self, cx: &gpui_kit::App) -> bool {
        self.settings.read(cx).prefs().sync.media
    }

    pub fn refused(&self) -> Option<FailureKind> {
        self.refused
    }

    /// Where the round that runs is: none while it still asks the store what it holds.
    pub fn progress(&self) -> Option<Step> {
        self.progress
    }

    /// How long ago a round last ended well, in this run.
    pub fn age(&self) -> Option<Duration> {
        self.last.map(|(at, _)| at.elapsed())
    }

    /// What the store holds as the last good round left it; none before one.
    pub fn stored(&self) -> Option<Held> {
        self.last.map(|(_, bytes)| bytes)
    }

    /// The last good round found no room for a file.
    pub fn no_room(&self) -> bool {
        self.no_room
    }

    /// What the account may hold; none when unknown or unlimited.
    pub fn quota(&self) -> Option<u64> {
        self.quota.flatten()
    }

    /// The sign-in stands and Google accepts it: what shows beside the maps and in Resources is about the store.
    pub fn connected(&self) -> bool {
        self.email.is_some() && self.health != Health::SignedOut
    }

    pub fn status(&self) -> Status {
        match (&self.email, self.consent.is_some(), self.running, self.health) {
            (_, true, ..) => Status::Waiting,
            (None, ..) => Status::Off,
            (_, _, true, _) => Status::Syncing,
            (_, _, _, Health::Fine) if self.last.is_none() => Status::Unchecked,
            (_, _, _, Health::Fine) => Status::Synced,
            (_, _, _, Health::Offline) => Status::Offline,
            (_, _, _, Health::SignedOut) => Status::SignedOut,
            (_, _, _, Health::Full) => Status::Full,
            (_, _, _, Health::Failed) => Status::Failed,
        }
    }

    /// SIGN IN WITH GOOGLE: the browser opens on the consent page, and the wait is the tab's.
    pub fn connect(&mut self, cx: &mut Context<Self>) {
        let Consent { url, done } = match self.account.sign_in() {
            Ok(consent) => consent,
            Err(failure) => return self.refuse(failure, cx),
        };
        cx.open_url(&url);
        (self.consent, self.refused) = (Some(url), None);
        self._consent = cx.spawn(async move |sync, cx| {
            let result = done.await;
            sync.update(cx, |sync, cx| sync.consented(result, cx)).ok();
        });
        cx.notify();
    }

    /// Opens the consent page again, for a browser the user closed.
    pub fn reopen(&self, cx: &mut Context<Self>) {
        if let Some(url) = &self.consent {
            cx.open_url(url);
        }
    }

    /// The wait for the browser ends. The sign-out follows whatever the account says now: a sign-in that is being
    /// kept as this runs is undone through the account's own lock, so cancel leaves nothing.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        (self._consent, self.consent) = (Task::ready(()), None);
        let account = self.account.clone();
        cx.spawn(async move |_, _| account.sign_out().await).detach();
        cx.notify();
    }

    fn consented(&mut self, result: Result<String, Failure>, cx: &mut Context<Self>) {
        self.consent = None;
        match result {
            Ok(email) => {
                // Another account's cursor is another cursor, and a round of the old sign-in is over.
                self.retire();
                (self.cursor, self.email) = (None, Some(email));
                self.run(cx);
            }
            Err(failure) => self.refuse(failure, cx),
        }
        cx.notify();
    }

    fn refuse(&mut self, failure: Failure, cx: &mut Context<Self>) {
        log::warn!("sign-in to the store failed: {failure}");
        self.refused = Some(failure.kind);
        cx.notify();
    }

    /// Everything of the sign-in that was: its round, its schedule, its pauses.
    fn retire(&mut self) {
        (self.era, self.running, self.again, self.asked) = (self.era + 1, false, false, false);
        (self.progress, self.last, self.no_room) = (None, None, false);
        (self.quota, self._quota) = (None, Task::ready(()));
        (self.due, self.blocked, self.failures, self.health, self.refused) = (None, None, 0, Health::Fine, None);
        (self._round, self._timer) = (Task::ready(()), Task::ready(()));
    }

    /// The sign-in ends here and at Google; what was synced stays on this PC and in the store.
    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.retire();
        (self.cursor, self.email) = (None, None);
        let account = self.account.clone();
        cx.spawn(async move |_, _| account.sign_out().await).detach();
        cx.notify();
    }

    /// SYNC NOW, whatever the choice and the pause after a failure; asked while a round runs, one follows it.
    pub fn sync_now(&mut self, cx: &mut Context<Self>) {
        if self.running {
            self.asked = true;
        } else {
            self.run(cx);
        }
    }

    /// Rounds run by themselves: connected, the sign-in good, none being made, the choice on.
    fn eligible(&self, cx: &gpui_kit::App) -> bool {
        self.email.is_some() && self.health != Health::SignedOut && self.consent.is_none() && self.auto(cx)
    }

    /// A round is due `after` from now, unless an earlier one already is; never before the pause a failure asked for.
    fn arm(&mut self, after: Duration, cx: &mut Context<Self>) {
        if !self.eligible(cx) {
            return;
        }
        let mut at = Instant::now() + after;
        if let Some(blocked) = self.blocked {
            at = at.max(blocked);
        }
        // An earlier deadline stands, unless a pause that came since lies past it.
        if self.due.is_some_and(|due| due <= at && self.blocked.is_none_or(|blocked| due >= blocked)) {
            return;
        }
        self.due = Some(at);
        self._timer = cx.spawn(async move |sync, cx| {
            cx.background_executor().timer(at.saturating_duration_since(Instant::now())).await;
            sync.update(cx, |sync, cx| sync.tick(cx)).ok();
        });
    }

    /// The timer's time came: a round runs unless one does (it is followed by another), or the pause is not over.
    fn tick(&mut self, cx: &mut Context<Self>) {
        self.due = None;
        if !self.eligible(cx) {
            return;
        }
        // A timer may fire a little early: the round waits for the pause's end, not for the next edit.
        if self.blocked.is_some_and(|blocked| Instant::now() < blocked) {
            return self.arm(Duration::ZERO, cx);
        }
        if self.running {
            self.again = true;
        } else {
            self.run(cx);
        }
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        let Some(email) = self.email.clone().filter(|_| !self.running) else { return };
        (self.running, self.progress, self.due, self._timer) = (true, None, None, Task::ready(()));
        let mut cursor = self.cursor.take().unwrap_or_else(|| Cursor::open(&self.paths, &email));
        let media = self.media(cx).then(|| self.paths.map_media());
        let (store, maps, paths, era) = (self.store.clone(), self.maps.downgrade(), self.paths.clone(), self.era);
        self._round = cx.spawn(async move |sync, cx| {
            let (mut ui, shown) = (cx.clone(), sync.clone());
            let step = |step| {
                shown
                    .update(&mut ui, |sync, cx| {
                        sync.progress = Some(step);
                        cx.notify();
                    })
                    .ok();
            };
            let outcome = match unblock(move || state::known(&paths)).await {
                Ok(known) => {
                    let local: Vec<Ref> = known.into_iter().map(|known| known.id).collect();
                    sync::cycle(&*store, &mut cursor, &local, media, step, async |id, documents| {
                        maps.update(cx, |maps, cx| maps.merge(id, documents, cx))?.await
                    })
                    .await
                }
                // A map left out would leave this PC's bundle too.
                Err(e) => {
                    log::warn!("the maps' folders not read: {e}");
                    Err(Failure::new(FailureKind::Internal))
                }
            };
            sync.update(cx, |sync, cx| sync.finished(era, cursor, outcome, cx)).ok();
        });
        cx.notify();
    }

    fn finished(&mut self, era: u64, mut cursor: Stored<Cursor>, outcome: Result<Report, Failure>, cx: &mut Context<Self>) {
        // Another sign-in came since: this round's word is about a store that is no longer the one.
        if era != self.era {
            return;
        }
        // A tiny file, saved here so that no sign-in can come between the check and the write.
        cursor.flush();
        (self.cursor, self.running, self.progress) = (Some(cursor), false, None);
        let again = std::mem::take(&mut self.again);
        // A round cut short may have brought files before it ended.
        if !matches!(&outcome, Ok(report) if report.fetched == 0) {
            cx.emit(FilesCame);
        }
        // A map that failed to merge or save is not synced, whatever the rest did: it is tried again soon.
        let outcome = outcome.map(|report| {
            log::debug!("sync round: {report:?}");
            (report.failed, report.stored, report.full)
        });
        match outcome {
            Ok((0, stored, full)) => {
                (self.health, self.failures, self.blocked) = (Health::Fine, 0, None);
                (self.last, self.no_room) = (Some((Instant::now(), stored)), full);
                self.ask_quota(cx);
                self.arm(if again { Duration::from_secs(2) } else { EVERY }, cx);
            }
            Ok(_) => self.paused(Health::Failed, Duration::from_secs(120), cx),
            Err(failure) => {
                log::warn!("a sync round failed: {failure}");
                match failure.kind {
                    FailureKind::Offline => {
                        let pause = [60, 120, 300][self.failures.min(2) as usize];
                        self.paused(Health::Offline, Duration::from_secs(pause), cx);
                    }
                    FailureKind::SignedOut => {
                        // Nothing runs until the user signs in again.
                        (self.health, self.due, self._timer) = (Health::SignedOut, None, Task::ready(()));
                    }
                    FailureKind::Full => self.paused(Health::Full, Duration::from_secs(30 * 60), cx),
                    _ => self.paused(Health::Failed, Duration::from_secs(300), cx),
                }
            }
        }
        // Asked for while this one ran: it follows now, whatever the choice of rounds by themselves.
        if std::mem::take(&mut self.asked) && self.health != Health::SignedOut {
            self.run(cx);
        }
        cx.notify();
    }

    /// A word of the tab's only, asked apart from the round so a slow answer holds nothing back. Unanswered, it is
    /// asked again after the next good round.
    fn ask_quota(&mut self, cx: &mut Context<Self>) {
        if self.quota.is_some() {
            return;
        }
        let store = self.store.clone();
        self._quota = cx.spawn(async move |sync, cx| {
            let Ok(quota) = store.quota().await else { return };
            sync.update(cx, |sync, cx| {
                sync.quota = Some(quota);
                cx.notify();
            })
            .ok();
        });
    }

    /// The round did not end well: the next waits at least `pause`, whatever else asks for one sooner.
    fn paused(&mut self, health: Health, pause: Duration, cx: &mut Context<Self>) {
        self.failures += 1;
        (self.health, self.blocked) = (health, Some(Instant::now() + pause));
        self.arm(pause, cx);
    }
}
