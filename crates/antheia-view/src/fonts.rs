//! 字体：排版的字体种类到 cpui 字体的映射，以及整套字体的加载清单。

use antheia_engine::typeset::{Faux, FontKind};
use cpui::{Font, FontKind as UiKind, FontSet, FontSpec, FontStack, FontWeight, FontWeights};

/// 正文字体栈在 `FontSet::stacks` 里的序号。
const PROSE: u8 = 0;
/// 英文字体栈在 FontSet::stacks 里的序号。
const ENGLISH: u8 = 1;
/// 数学字体栈在 FontSet::stacks 里的序号。
const MATH: u8 = 2;

/// 各字体种类所用的字体族（按顺序回退）。
#[derive(Clone, Debug, PartialEq)]
pub struct Fonts {
    /// 正文。
    pub prose: Vec<String>,
    /// 正文中的拉丁文字。
    pub english: Vec<String>,
    /// 代码。
    pub mono: Vec<String>,
    /// 公式。
    pub math: Vec<String>,
    /// 界面。
    pub ui: Vec<String>,
    /// 各类文字的基础字重。CPUI 按每 100 一档应用。
    pub prose_weight: u16,
    pub english_weight: u16,
    pub mono_weight: u16,
    pub math_weight: u16,
    pub ui_weight: u16,
}

impl Default for Fonts {
    fn default() -> Self {
        Self {
            prose: Vec::new(),
            english: Vec::new(),
            mono: Vec::new(),
            math: Vec::new(),
            ui: Vec::new(),
            prose_weight: 400,
            english_weight: 400,
            mono_weight: 400,
            math_weight: 400,
            ui_weight: 400,
        }
    }
}

impl Fonts {
    /// cpui 要加载的整套字体。
    pub fn font_set(&self) -> FontSet {
        let names = |v: &[String]| {
            v.iter()
                .map(|n| FontSpec::Name(n.clone()))
                .collect::<Vec<_>>()
        };
        let mut set = FontSet::default();
        // 都是本机字体：用户选的在最前，其后是各平台常见的候选，缺字时依次往后找。
        set.ui = names(&self.ui);
        set.mono = names(&self.mono);
        set.weights = FontWeights::uniform(FontWeight(self.ui_weight));
        set.weights.mono = FontWeight(self.mono_weight);
        set.add(FontStack::proportional(names(&self.prose)).weight(FontWeight(self.prose_weight)));
        set.add(
            FontStack::proportional(names(&self.english)).weight(FontWeight(self.english_weight)),
        );
        set.add(FontStack::proportional(names(&self.math)).weight(FontWeight(self.math_weight)));
        set.cjk_language = Some("zh-cn".into());
        set
    }

    /// `kind` 按 `faux` 加粗、倾斜后的 cpui 字体。
    pub fn font(kind: FontKind, faux: Faux, size: f32) -> Font {
        let (k, italic) = match kind {
            FontKind::Mono | FontKind::Terminal => (UiKind::Mono, false),
            FontKind::MonoItalic | FontKind::TerminalItalic => (UiKind::Mono, true),
            FontKind::Math => (UiKind::Custom(MATH), false),
            FontKind::Ui => (UiKind::Ui, false),
            FontKind::Prose => (UiKind::Custom(PROSE), false),
        };
        let mut f = Font::new(k, size);
        if faux.bold {
            f = f.bold();
        }
        if faux.italic || italic {
            f = f.italic();
        }
        f
    }

    /// kind 的字面 c，将拉丁正文交给英文专用字体栈。
    pub fn font_for_char(kind: FontKind, faux: Faux, size: f32, c: char) -> Font {
        if kind == FontKind::Prose && latin_letter_or_digit(c) {
            let mut font = Font::new(UiKind::Custom(ENGLISH), size);
            if faux.bold {
                font = font.bold();
            }
            if faux.italic {
                font = font.italic();
            }
            return font;
        }
        Self::font(kind, faux, size)
    }

    /// 正文有两种字体时，按较高者留行高，避免混排字体的上下笔画被裁切。
    pub fn metrics(
        fonts: &cpui::FontSystem,
        kind: FontKind,
        size: f32,
    ) -> antheia_engine::typeset::Metrics {
        let base = fonts.metrics(Self::font(kind, Faux::default(), size));
        if kind != FontKind::Prose {
            return antheia_engine::typeset::Metrics {
                ascent: base.ascent,
                descent: base.descent,
                cell: base.cell,
                x_height: base.x_height,
                cap_height: base.cap_height,
            };
        }
        let english = fonts.metrics(Font::new(UiKind::Custom(ENGLISH), size));
        antheia_engine::typeset::Metrics {
            ascent: base.ascent.max(english.ascent),
            descent: base.descent.max(english.descent),
            cell: base.cell,
            x_height: base.x_height.max(english.x_height),
            cap_height: base.cap_height.max(english.cap_height),
        }
    }
}

/// 拉丁文字、组合附加符号及 ASCII 字符使用英文字体。
fn latin_letter_or_digit(c: char) -> bool {
    matches!(c as u32,
        0x0020..=0x007E
        | 0x00C0..=0x024F | 0x1E00..=0x1EFF | 0x2C60..=0x2C7F
        | 0xA720..=0xA7FF | 0xAB30..=0xAB6F | 0xFF10..=0xFF19
        | 0xFF21..=0xFF3A | 0xFF41..=0xFF5A
        | 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF
        | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_letters_and_digits_use_the_english_stack() {
        let latin = Fonts::font_for_char(FontKind::Prose, Faux::default(), 16.0, 'é');
        let digit = Fonts::font_for_char(FontKind::Prose, Faux::default(), 16.0, '7');
        let punctuation = Fonts::font_for_char(FontKind::Prose, Faux::default(), 16.0, ',');
        let mark = Fonts::font_for_char(FontKind::Prose, Faux::default(), 16.0, '\u{0301}');
        let cjk = Fonts::font_for_char(FontKind::Prose, Faux::default(), 16.0, '中');
        assert_eq!(latin.kind, UiKind::Custom(ENGLISH));
        assert_eq!(digit.kind, UiKind::Custom(ENGLISH));
        assert_eq!(punctuation.kind, UiKind::Custom(ENGLISH));
        assert_eq!(mark.kind, UiKind::Custom(ENGLISH));
        assert_eq!(cjk.kind, UiKind::Custom(PROSE));
    }

    #[test]
    fn font_set_keeps_role_stack_indices_and_weights() {
        let fonts = Fonts {
            prose: vec!["Body".into()],
            english: vec!["English".into()],
            math: vec!["Math".into()],
            prose_weight: 500,
            english_weight: 600,
            math_weight: 700,
            ui_weight: 300,
            mono_weight: 400,
            ..Fonts::default()
        };
        let set = fonts.font_set();
        assert_eq!(set.stacks[PROSE as usize].weight, Some(FontWeight(500)));
        assert_eq!(set.stacks[ENGLISH as usize].weight, Some(FontWeight(600)));
        assert_eq!(set.stacks[MATH as usize].weight, Some(FontWeight(700)));
        assert_eq!(set.weights.ui, FontWeight(300));
        assert_eq!(set.weights.mono, FontWeight(400));
    }
}
