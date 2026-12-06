//! One writer at a time per map's files across threads: a merge or a delete run off the UI thread holds its map's claim,
//! and a board loading the map waits for it, so it never reads half of what the worker writes.

use std::{
    collections::HashSet,
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
};

use anyhow::Result;
use model::Ref;

use crate::storage::Paths;

static HELD: Mutex<Option<HashSet<String>>> = Mutex::new(None);
static FREED: Condvar = Condvar::new();

fn held() -> MutexGuard<'static, Option<HashSet<String>>> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A map's files are the holder's until it drops; the writes on them go through it.
#[must_use]
pub struct Claim {
    id: Ref,
    key: String,
}

impl Drop for Claim {
    fn drop(&mut self) {
        held().get_or_insert_default().remove(&self.key);
        FREED.notify_all();
    }
}

impl Claim {
    /// DELETE: the map's data tombstoned, its views removed. Blocking.
    pub fn erase(&self, paths: &Paths) -> Result<()> {
        super::erase::erase(paths, &self.id)
    }

    /// Merges documents (as bytes: a `Replica` does not cross threads) into the map's files; the bytes of what is then
    /// held. Blocking.
    pub fn merge(&self, paths: &Paths, documents: &[Vec<u8>]) -> Result<Vec<u8>> {
        super::replica::merge_documents(paths, &self.id, documents)
    }
}

/// Takes map `id`'s files; none while another holds them. Never waits, so the UI thread may call it. The worker that
/// writes must be started before the thread returns to its loop, or a load waiting for the claim would wait for nothing.
pub fn claim(id: &Ref) -> Option<Claim> {
    let key = id.to_string();
    held().get_or_insert_default().insert(key.clone()).then(|| Claim { id: id.clone(), key })
}

/// Returns once nobody holds map `id`'s files. The holder is a worker that needs no thread of ours.
pub fn wait(id: &Ref) {
    let key = id.to_string();
    let mut held = held();
    while held.get_or_insert_default().contains(&key) {
        held = FREED.wait(held).unwrap_or_else(PoisonError::into_inner);
    }
}

#[cfg(test)]
mod tests {
    use std::{thread, time::Duration};

    use super::*;

    #[test]
    fn a_claimed_map_cannot_be_claimed_again_and_a_reader_waits_for_it() {
        let id = Ref::parse("s:gate-test").unwrap();
        let claim = claim(&id).expect("free at first");
        assert!(super::claim(&id).is_none(), "one holder at a time");
        let waiter = {
            let id = id.clone();
            thread::spawn(move || wait(&id))
        };
        thread::sleep(Duration::from_millis(30));
        assert!(!waiter.is_finished(), "the reader waits while it is held");
        drop(claim);
        waiter.join().unwrap();
        assert!(super::claim(&id).is_some(), "free again");
    }
}
