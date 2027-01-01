//! 导出图片：长图或分页，用阅读视图的排版与绘制出 PNG（不经过 HTML）。
//!
//! 这里是纯计算：选项、版面尺寸、切页与文件名；离屏绘制在 `render.rs`。

mod render;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use antheia_export::pages::Breaks;
use serde::{Deserialize, Serialize};

#[cfg(test)]
pub(crate) use render::breaks;
pub use render::{Job, PreviewRenderer, encode_png, render};

/// 长图单张最高多少像素，再高就切成几张。
pub const LIMIT_PX: f32 = 16000.0;
/// 手机宽度（逻辑像素）：2 倍图正好 1080 像素宽。
pub const PHONE_W: f32 = 540.0;

/// 导出图片的选择（下次打开沿用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetPrefs {
    /// 0 手机，1 跟随正文宽度。
    pub width: u8,
    /// 0 跟随，1 浅色，2 深色。
    pub theme: u8,
    /// 倍率：1 或 2。
    pub scale: u8,
    /// 0 长图，1 分页。
    pub mode: u8,
    /// 分页的纸张：0 手机 3:4，1 A4。
    pub paper: u8,
}

impl Default for SheetPrefs {
    fn default() -> Self {
        SheetPrefs {
            width: 0,
            theme: 0,
            scale: 2,
            mode: 0,
            paper: 0,
        }
    }
}

/// 一张图的版面（逻辑像素）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    /// 图宽。
    pub width: f32,
    /// 正文栏宽。
    pub column: f32,
    pub pad_x: f32,
    pub pad_top: f32,
    pub pad_bottom: f32,
    /// 分页时每页的高度与页码栏高度；长图为 `None`。
    pub page: Option<(f32, f32)>,
    /// 出图倍率。
    pub scale: f32,
}

impl SheetPrefs {
    /// 按选择定版面；`body` 是编辑器当前的正文栏宽。
    pub fn geometry(&self, body: f32) -> Geometry {
        let pad_x = if self.width == 0 { 28.0 } else { 40.0 };
        let width = if self.width == 0 {
            PHONE_W
        } else {
            (body.max(200.0) + pad_x * 2.0).round()
        };
        let page = (self.mode == 1).then(|| {
            let ratio = if self.paper == 1 {
                297.0 / 210.0
            } else {
                4.0 / 3.0
            };
            ((width * ratio).round(), 32.0)
        });
        Geometry {
            width,
            column: width - pad_x * 2.0,
            pad_x,
            pad_top: 36.0,
            pad_bottom: if page.is_some() { 8.0 } else { 40.0 },
            page,
            scale: if self.scale == 1 { 1.0 } else { 2.0 },
        }
    }
}

impl Geometry {
    /// 每张图放多少高的内容。
    pub fn room(&self) -> f32 {
        match self.page {
            Some((h, footer)) => h - self.pad_top - self.pad_bottom - footer,
            None => (LIMIT_PX / self.scale).floor() - self.pad_top - self.pad_bottom - 1.0,
        }
    }

    /// 放内容 `[s, e)` 的那张图有多高（逻辑像素，整数）。
    pub fn height_of(&self, slice: (f32, f32)) -> f32 {
        match self.page {
            Some((h, _)) => h,
            None => (self.pad_top + (slice.1 - slice.0) + self.pad_bottom).ceil(),
        }
    }

    /// 出图后的像素尺寸。
    pub fn pixels(&self, slice: (f32, f32)) -> (u32, u32) {
        let k = |v: f32| (v * self.scale).round() as u32;
        (k(self.width), k(self.height_of(slice)))
    }
}

/// 每张图放哪一段内容（整篇坐标）。
pub fn plan(breaks: &Breaks, g: &Geometry) -> Vec<(f32, f32)> {
    breaks.image_pages(g.room())
}

/// 存多张时的文件名：`名字-01.png`、`名字-02.png`…；只有一张时就用选的名字。
pub fn file_names(chosen: &Path, n: usize) -> Vec<PathBuf> {
    if n <= 1 {
        return vec![chosen.to_path_buf()];
    }
    let stem = chosen
        .file_stem()
        .map_or("image".into(), |s| s.to_string_lossy().into_owned());
    let dir = chosen.parent().unwrap_or(Path::new(""));
    let digits = n.to_string().len().max(2);
    (1..=n)
        .map(|i| dir.join(format!("{stem}-{i:0digits$}.png")))
        .collect()
}

/// 导出的范围：全文，或选中的那段原文。
pub fn source_of(text: &str, selection: std::ops::Range<usize>, only_selection: bool) -> &str {
    match text.get(selection) {
        Some(s) if only_selection && !s.trim().is_empty() => s,
        _ => text,
    }
}
