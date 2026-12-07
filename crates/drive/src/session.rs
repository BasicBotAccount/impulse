use std::path::Path;

use serde::{Deserialize, Serialize};

/// What stays between runs: enough to ask Google for a new access token. Only on disk sealed for this Windows user
/// (`disk::write_sealed`).
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub refresh_token: String,
    pub email: String,
}

pub(crate) fn forget(file: &Path) {
    if let Err(e) = std::fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("the sign-in file not removed: {e}");
    }
}
