//! Which map a folder of `map_data` is: a folder's name is a hash past a bound and cannot be read back, so each
//! one names its map in `ident.json`.

use model::Ref;
use serde::{Deserialize, Serialize};

use crate::storage::{Paths, Stored};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Ident {
    /// A `Ref` as `source:id`.
    map: String,
}

impl Ident {
    /// The identity of `id`'s folder: a folder from before it, or of another map, is marked for the next write.
    pub(super) fn load(file: std::path::PathBuf, id: &Ref) -> Stored<Self> {
        let mut ident = Stored::<Self>::load(file);
        let name = id.to_string();
        if ident.map != name {
            ident.get_mut().map = name;
        }
        ident
    }
}

/// The maps with state of their own on disk, in no order (blocking: a folder scan). A folder with no valid identity
/// is one no build has opened since it was made.
pub fn known(paths: &Paths) -> Vec<Ref> {
    let folders = |dir: std::path::PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    folders(paths.map_data())
        .flat_map(folders)
        .filter_map(|folder| {
            let ident = Stored::<Ident>::load(folder.join("ident.json"));
            Ref::parse(&ident.map)
        })
        .collect()
}
