//! 排版：量字宽、断行、挑字号，算出每行的位置和卡片高度。
//!
//! 自动字号从大往小试，取画幅里放得下的最大一号；最小一号仍放不下时卡片拉高。手动字号放不下也拉高。

use crate::style::{Decor, template};
use crate::text::{self, Glyph};
use crate::{CardSpec, MAX_CHARS, Ratio, WIDTH, measure, wrap};

/// 行高（字号的倍数）与段间距。
pub(crate) const LINE: f32 = 1.72;
const PARA_GAP: f32 = 0.7;
/// 自动字号的范围。
pub const MAX_SIZE: f32 = 76.0;
pub const MIN_SIZE: f32 = 34.0;
/// 随内容的高度在放大字号时参照的画幅（4:5），以及最矮高度。
const AUTO_REF: f32 = 1.25;
const AUTO_MIN: f32 = 0.56;

/// 一行。
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub glyphs: Vec<Glyph>,
    /// 每个字的宽度（像素）。
    pub adv: Vec<f32>,
    /// 基线的纵坐标。
    pub baseline: f32,
}

/// 排好的卡片。
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// 正文字号。
    pub size: f32,
    /// 文字区的左右边界。
    pub left: f32,
    pub right: f32,
    /// 文字区的上下边界（装饰据此定位）。
    pub top: f32,
    pub bottom: f32,
    pub lines: Vec<Line>,
    /// 出处行的基线与字号；没有出处时为 `None`。
    pub source: Option<(f32, f32)>,
    /// 字数超过上限，后面的没排。
    pub clipped: bool,
}

struct Para {
    chars: Vec<char>,
    glyphs: Vec<Glyph>,
    adv: Vec<f32>,
}

/// 各边留白：左右、上、下。
fn margins(decor: Decor) -> (f32, f32, f32) {
    match decor {
        Decor::Frame => (136.0, 150.0, 140.0),
        Decor::Quote => (112.0, 190.0, 124.0),
        Decor::Bar => (140.0, 132.0, 124.0),
        Decor::Diamond => (112.0, 150.0, 150.0),
        Decor::Rule => (112.0, 168.0, 124.0),
        _ => (112.0, 132.0, 124.0),
    }
}

/// 在宽 `w`（像素）里按字号 `size` 断行，返回 (段落, 行区间) 与总高度。
fn wrap_all(paras: &[Para], w: f32, size: f32) -> (Vec<(usize, (usize, usize))>, f32) {
    let mut out = Vec::new();
    let mut h = 0.0;
    for (i, p) in paras.iter().enumerate() {
        if i > 0 {
            h += size * PARA_GAP;
        }
        for r in wrap::lines(&p.chars, &p.adv, w / size) {
            out.push((i, r));
            h += size * LINE;
        }
    }
    (out, h)
}

/// 排版。
pub fn layout(spec: &CardSpec) -> Layout {
    let t = template(spec.template);
    let clipped = text::count(&spec.text) > MAX_CHARS;
    let body = if clipped { text::clip(&spec.text, MAX_CHARS) } else { spec.text.clone() };
    let paras: Vec<Para> = text::paragraphs(&body)
        .into_iter()
        .map(|glyphs| Para {
            chars: glyphs.iter().map(|g| g.ch).collect(),
            adv: measure::advances(
                &glyphs,
                &spec.family,
                &spec.english_family,
                spec.weight,
                spec.english_weight,
            ),
            glyphs,
        })
        .collect();
    let (mx, top_pad, bottom_pad) = margins(t.decor);
    let (left, right) = (mx, WIDTH - mx);
    let w = right - left;
    let source = spec.source.trim();
    let src_size = |size: f32| (size * 0.48).clamp(26.0, 36.0);
    let src_block = |size: f32| if source.is_empty() { 0.0 } else { src_size(size) * 3.2 };
    let frame_h = WIDTH * spec.ratio.factor().unwrap_or(AUTO_REF);
    let room = |size: f32| frame_h - top_pad - bottom_pad - src_block(size);
    let (size, wrapped, text_h) = match spec.size {
        Some(s) => {
            let s = s.clamp(16.0, 320.0);
            let (l, h) = wrap_all(&paras, w, s);
            (s, l, h)
        }
        None => {
            let mut size = MAX_SIZE;
            loop {
                let (l, h) = wrap_all(&paras, w, size);
                if h <= room(size) || size <= MIN_SIZE {
                    break (size, l, h);
                }
                size -= 2.0;
            }
        }
    };
    let need = top_pad + text_h + src_block(size) + bottom_pad;
    let height = match spec.ratio {
        Ratio::Auto => need.max(WIDTH * AUTO_MIN),
        _ => need.max(frame_h),
    }
    .ceil();
    // 画幅比内容高：文字区在留白之间居中（略偏上）。
    let spare = height - need;
    let top = top_pad + spare * 0.44;
    let mut lines = Vec::new();
    let mut y = top;
    let mut last_para = None;
    for (pi, (a, b)) in wrapped {
        if last_para.is_some_and(|p| p != pi) {
            y += size * PARA_GAP;
        }
        last_para = Some(pi);
        // 基线落在行框的下部：行框高 LINE 倍字号，字身约 1 个字号。
        let baseline = y + size * (LINE - 1.0) / 2.0 + size * 0.86;
        lines.push(Line { glyphs: paras[pi].glyphs[a..b].to_vec(), adv: paras[pi].adv[a..b].iter().map(|w| w * size).collect(), baseline });
        y += size * LINE;
    }
    let bottom = y;
    let source = (!source.is_empty()).then(|| {
        let s = src_size(size);
        (bottom + s * 2.0, s)
    });
    Layout { width: WIDTH, height, size, left, right, top, bottom, lines, source, clipped }
}
