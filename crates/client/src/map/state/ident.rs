//! Which map a folder of `map_data` is: a folder's name is a hash past a bound and cannot be read back, so each
//! one names its map in `ident.json`.

use model::Ref;
use serde::{Deserialize, Serialize};

use crate::storage::{Paths, Stored, text_of};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Ident {
    /// A `Ref` as `source:id`.
    map: String,
    /// What the map was called when last opened, for lists that cannot ask its source.
    title: String,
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

    pub(super) fn set_title(ident: &mut Stored<Self>, title: &str) {
        if !title.is_empty() && ident.title != title {
            ident.get_mut().title = title.to_owned();
        }
    }
}

/// A map with a folder of its own.
pub struct Known {
    pub id: Ref,
    /// Empty before the map was opened by a build that names it.
    pub title: String,
}

/// The maps with a folder of their own on disk, in no order (blocking: a folder scan). A folder with no identity file is
/// named by its own and its source's folder names, unless a long id hashed them: that one waits for its map to be opened.
pub fn known(paths: &Paths) -> Vec<Known> {
    let folders = |dir: std::path::PathBuf| std::fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path());
    folders(paths.map_data())
        .flat_map(folders)
        .filter_map(|folder| {
            let ident = Stored::<Ident>::load(folder.join("ident.json"));
            let named = || {
                let (source, map) = (folder.parent()?.file_name()?.to_str()?, folder.file_name()?.to_str()?);
                Ref::parse(&format!("{}:{}", text_of(source)?, text_of(map)?))
            };
            Some(Known { id: Ref::parse(&ident.map).or_else(named)?, title: ident.title.clone() })
        })
        .collect()
}
