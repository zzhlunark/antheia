//! 分享卡片：把一段选中的文字排成分享用的图片卡片。
//!
//! 流程是 [`CardSpec`] → 断行与字号自适应（[`layout`]）→ SVG（[`svg`]）→ resvg 出位图（[`render`]）。
//! 字宽由 usvg 按同一套字体量出，排版与成图一致。同步调用，由调用方放到后台线程。

mod layout;
mod measure;
mod paint;
mod raster;
mod style;
mod text;
mod wrap;

#[cfg(test)]
mod tests;

use std::sync::Arc;

pub use layout::{Layout, layout};
pub use paint::svg;
pub use raster::{Rendered, encode_png, render};
pub use style::{TEMPLATES, Template, family};
pub use text::{Extract, count, from_markdown};

/// 卡片文字的字数上限。
pub const MAX_CHARS: usize = 300;
/// 卡片的逻辑宽度；导出按 2 倍出图。
pub const WIDTH: f32 = 1080.0;

/// 字体。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FontChoice {
    /// 本机衬线字体（优先用正文字体）。
    #[default]
    Serif,
    /// 宋体。
    Song,
    /// 花体（设置里的花体字体，没有时用楷体、行楷）。
    Script,
}

/// 对齐。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// 画幅比例。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ratio {
    Square,
    #[default]
    Portrait45,
    Portrait34,
    Story916,
    /// 高度随内容。
    Auto,
}

impl Ratio {
    /// 高 / 宽；随内容时为 `None`。
    pub fn factor(self) -> Option<f32> {
        match self {
            Ratio::Square => Some(1.0),
            Ratio::Portrait45 => Some(1.25),
            Ratio::Portrait34 => Some(4.0 / 3.0),
            Ratio::Story916 => Some(16.0 / 9.0),
            Ratio::Auto => None,
        }
    }
}

/// 背景用的本地图片（已解码的未预乘 RGBA）。
#[derive(Clone, Debug, PartialEq)]
pub struct Backdrop {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<[u8]>,
}

/// 背景。
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Background {
    /// 模板的底色。
    #[default]
    Solid,
    /// 模板的渐变。
    Gradient,
    /// 底色上加一层纸纹。
    Paper,
    /// 本地图片，模糊并压暗，文字改用浅色。
    Image(Backdrop),
}

/// 一张卡片的全部设定。
#[derive(Clone, Debug, PartialEq)]
pub struct CardSpec {
    /// 卡片文字：一行一段，`**粗**`、`*斜*`。超过 [`MAX_CHARS`] 的部分不排。
    pub text: String,
    /// 出处行（默认是文档标题）；空则不画。
    pub source: String,
    /// 模板序号（见 [`TEMPLATES`]）。
    pub template: usize,
    /// 字体族列表（CSS 写法，逗号分隔），由 [`family`] 生成。
    pub family: String,
    /// 拉丁文字使用的字体族。
    pub english_family: String,
    /// 中英文字重。
    pub weight: u16,
    pub english_weight: u16,
    /// 手动字号；`None` 为自动。
    pub size: Option<f32>,
    pub align: Align,
    pub ratio: Ratio,
    pub background: Background,
}

impl Default for CardSpec {
    fn default() -> Self {
        CardSpec {
            text: String::new(),
            source: String::new(),
            template: 0,
            family: family(FontChoice::Serif, ""),
            english_family: family(FontChoice::Serif, ""),
            weight: 400,
            english_weight: 400,
            size: None,
            align: Align::Left,
            ratio: Ratio::Portrait45,
            background: Background::Solid,
        }
    }
}
