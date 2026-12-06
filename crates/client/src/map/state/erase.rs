//! DELETE of a map's data: marks off and records tombstoned, so a later sync carries the delete; this device's views go.

use std::io;

use anyhow::{Context, Result};
use model::Ref;

use super::{
    MINE, Saved, packs,
    records::{all_off, live},
    restore::retire,
};
use crate::storage::{Paths, Stored};

impl Saved {
    /// Map `id`'s marks and records as they are on disk: no map at hand, nothing taken over, no packs.
    pub(super) fn read_marks(paths: &Paths, id: &Ref) -> Self {
        let files = paths.map_files(id);
        Self { progress: Stored::load(files.progress()), mine: Stored::load(files.preset(MINE)), ..Self::default() }
    }

    /// `read_marks` with the packs taken in.
    pub(super) fn read(paths: &Paths, id: &Ref) -> Self {
        Self { packs: packs::load(&paths.map_files(id), id), ..Self::read_marks(paths, id) }
    }
}

/// Whether map `id` has anything of the user's on disk: a view, a mark, a record or a pack. Blocking.
pub fn kept(paths: &Paths, id: &Ref) -> bool {
    let files = paths.map_files(id);
    if files.view().is_file() || files.views().is_file() {
        return true;
    }
    let Saved { progress, mine, packs, .. } = Saved::read(paths, id);
    let marked =
        [&progress.found, &progress.hidden, &progress.mine, &progress.shown].iter().any(|flags| flags.values().any(|flag| flag.on));
    marked
        || !packs.is_empty()
        || live(&mine.categories).next().is_some()
        || live(&mine.groups).next().is_some()
        || live(&mine.icons).next().is_some()
        || live(&mine.pins).next().is_some()
}

/// Map `id`'s data deleted: its found and hidden marks off, its records and packs tombstoned, its views removed.
/// The folder stays with the tombstones. Blocking.
pub fn erase(paths: &Paths, id: &Ref) -> Result<()> {
    let files = paths.map_files(id);
    let mut saved = Saved::read(paths, id);
    let packs: Vec<String> = saved.packs.iter().map(|pack| pack.about.id.clone()).collect();
    for pack in packs {
        saved.remove_pack(&files, &pack)?;
    }
    // The views go only once what merges is written.
    saved.progress.try_edit(|progress| {
        for flags in [&mut progress.found, &mut progress.hidden, &mut progress.mine, &mut progress.shown] {
            all_off(flags);
        }
    })?;
    saved.mine.try_edit(|mine| {
        retire(&mut mine.categories, &[]);
        retire(&mut mine.groups, &[]);
        retire(&mut mine.icons, &[]);
        retire(&mut mine.pins, &[]);
        mine.pack = None;
    })?;
    for file in [files.view(), files.views()] {
        match std::fs::remove_file(&file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e).with_context(|| format!("remove {}", file.display())),
            _ => {}
        }
    }
    Ok(())
}
