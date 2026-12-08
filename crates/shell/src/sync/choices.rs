use serde::{Deserialize, Serialize};

/// What the user chose about keeping the maps the same on their PCs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choices {
    /// Rounds run by themselves; off, only SYNC NOW runs one.
    pub auto: bool,
    /// The pins' pictures and clips go too.
    pub media: bool,
}

impl Default for Choices {
    fn default() -> Self {
        Self { auto: true, media: true }
    }
}
