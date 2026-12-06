//! What this PC knows of the store between rounds. Lost or damaged, the next round reads everything again and writes
//! this PC's documents anew: what merges only adds, so that is safe.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::storage::{self, Paths, Stored};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cursor {
    /// This PC among the user's, made once: its documents are named by it, and only it writes them.
    pub(super) device: String,
    /// Whose store the rest is about: another account starts over.
    account: String,
    /// The other PCs' objects as last merged here: handle to checksum.
    pub(super) seen: HashMap<String, String>,
    /// What this PC last wrote for each map: its key to a digest of the bytes.
    pub(super) pushed: HashMap<String, String>,
    /// Objects that were not taken as documents, by handle: they are not fetched again until their bytes or this build change.
    pub(super) skipped: HashMap<String, Skipped>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Skipped {
    pub checksum: String,
    pub build: String,
    /// Of a newer format, not damaged.
    pub newer: bool,
}

impl Cursor {
    /// The cursor kept for `account`'s store (blocking, tiny).
    pub fn open(paths: &Paths, account: &str) -> Stored<Self> {
        let mut cursor = Stored::<Self>::load(paths.sync());
        if cursor.device.is_empty() || cursor.account != account {
            cursor.edit(|cursor| {
                if cursor.device.is_empty() {
                    cursor.device = storage::random_hex::<4>();
                }
                cursor.account = account.to_owned();
                cursor.seen.clear();
                cursor.pushed.clear();
                cursor.skipped.clear();
            });
        }
        cursor
    }

    pub fn device(&self) -> &str {
        &self.device
    }
}
