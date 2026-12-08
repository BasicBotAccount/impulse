//! The sign-in to the store: the consent in the browser and its wait, a give-up, the sign-out.

use gpui_kit::{Context, Task};
use model::{Consent, Failure};

use super::{Rounds, Syncer};

impl Syncer {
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
                self.email = Some(email);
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

    /// Everything of the sign-in that was: its rounds, their schedule and pauses, its cursor.
    fn retire(&mut self) {
        (self.era, self.rounds, self.refused) = (self.era + 1, Rounds::default(), None);
    }

    /// The sign-in ends here and at Google; what was synced stays on this PC and in the store.
    pub fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.retire();
        self.email = None;
        let account = self.account.clone();
        cx.spawn(async move |_, _| account.sign_out().await).detach();
        cx.notify();
    }
}
