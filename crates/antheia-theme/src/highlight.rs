//! 正文记号笔预设，深浅主题分别取色。

use super::{Appearance, Rgb};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HighlightPreset {
    #[default]
    Gray,
    Yellow,
    Green,
    Blue,
}

impl HighlightPreset {
    pub const ALL: [(Self, &'static str); 4] = [
        (Self::Gray, "灰色"),
        (Self::Yellow, "黄色"),
        (Self::Green, "绿色"),
        (Self::Blue, "蓝色"),
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Blue => "blue",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "yellow" => Self::Yellow,
            "green" => Self::Green,
            "blue" => Self::Blue,
            _ => Self::Gray,
        }
    }

    pub const fn color(self, appearance: Appearance) -> Rgb {
        let (light, dark) = match self {
            Self::Gray => (0xE5E5E5, 0x3A3A3A),
            Self::Yellow => (0xFFF3A3, 0x6B5B1E),
            Self::Green => (0xD5EDDA, 0x294A36),
            Self::Blue => (0xD7E8FC, 0x2C435B),
        };
        Rgb::hex(match appearance {
            Appearance::Light => light,
            Appearance::Dark => dark,
        })
    }
}
