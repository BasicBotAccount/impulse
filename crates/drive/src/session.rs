use std::{fs, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// What stays between runs: enough to ask Google for a new access token. Only on disk sealed for this Windows user.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Saved {
    pub refresh_token: String,
    pub email: String,
}

/// None when nothing is kept or it does not open (damaged, another Windows user's).
pub(crate) fn load(file: &Path) -> Option<Saved> {
    let plain = disk::unseal(&fs::read(file).ok()?)?;
    serde_json::from_slice(&plain).ok()
}

pub(crate) fn save(file: &Path, saved: &Saved) -> Result<()> {
    let sealed = disk::seal(&serde_json::to_vec(saved)?).context("encrypt the sign-in")?;
    disk::replace(file, &sealed)
}

pub(crate) fn forget(file: &Path) {
    if let Err(e) = fs::remove_file(file)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("the sign-in file not removed: {e}");
    }
}
