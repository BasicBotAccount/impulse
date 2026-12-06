//! `player.json`: how the player shows on every map and the minimap.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    /// `None`: the theme's accent.
    pub color: Option<u32>,
    pub size: Size,
    pub shape: Shape,
    pub cone: Cone,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
}

impl Size {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn scale(self) -> f32 {
        match self {
            Self::Small => 0.75,
            Self::Medium => 1.,
            Self::Large => 1.35,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Crosshair,
    /// Turned the way the player heads.
    Arrow,
    Dot,
}

impl Shape {
    pub const ALL: [Self; 3] = [Self::Crosshair, Self::Arrow, Self::Dot];
}

/// The cone the way the player heads, as a part of its full length.
#[derive(Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cone {
    Off,
    Short,
    #[default]
    Long,
}

impl Cone {
    pub const ALL: [Self; 3] = [Self::Off, Self::Short, Self::Long];

    pub fn length(self) -> Option<f32> {
        match self {
            Self::Off => None,
            Self::Short => Some(0.6),
            Self::Long => Some(1.),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_partial_file_keeps_the_rest_at_its_defaults() {
        let marker: Marker = serde_json::from_str(r#"{"shape":"arrow"}"#).unwrap();
        assert!(marker == Marker { shape: Shape::Arrow, ..Marker::default() });
        assert!(Marker::default().color.is_none() && Marker::default().cone.length() == Some(1.));
    }
}
