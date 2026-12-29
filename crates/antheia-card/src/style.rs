//! 模板与字体：卡片是导出的成品图，配色写在模板里，不随编辑器主题变化。

use crate::FontChoice;

/// 模板上的装饰。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decor {
    /// 左上角一枚大引号。
    Quote,
    /// 出处上方一道细线，两端各一点。
    Rule,
    /// 文字左侧一道竖线。
    Bar,
    /// 上下各一枚小菱形。
    Diamond,
    /// 内缩的双线边框。
    Frame,
    /// 右下角一方朱印。
    Seal,
}

/// 一个模板。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Template {
    pub name: &'static str,
    /// 底色与渐变的另一端。
    pub bg: [u8; 3],
    pub bg2: [u8; 3],
    /// 文字色与点缀色。
    pub ink: [u8; 3],
    pub accent: [u8; 3],
    pub decor: Decor,
}

/// 六个模板。
pub const TEMPLATES: [Template; 6] = [
    Template { name: "素笺", bg: [0xF7, 0xF3, 0xEA], bg2: [0xEF, 0xE6, 0xD6], ink: [0x2B, 0x26, 0x22], accent: [0xB0, 0x53, 0x3C], decor: Decor::Quote },
    Template { name: "墨夜", bg: [0x1E, 0x21, 0x26], bg2: [0x2C, 0x2A, 0x33], ink: [0xEC, 0xE6, 0xDA], accent: [0xC9, 0xA8, 0x6A], decor: Decor::Rule },
    Template { name: "书页", bg: [0xFD, 0xFC, 0xF9], bg2: [0xEE, 0xF1, 0xF4], ink: [0x22, 0x24, 0x28], accent: [0x3A, 0x6E, 0xA5], decor: Decor::Bar },
    Template { name: "晨雾", bg: [0xE6, 0xEC, 0xF3], bg2: [0xF5, 0xE6, 0xE1], ink: [0x2F, 0x36, 0x40], accent: [0x7A, 0x8C, 0xA8], decor: Decor::Diamond },
    Template { name: "框格", bg: [0xFB, 0xF8, 0xF1], bg2: [0xF1, 0xEA, 0xDC], ink: [0x3A, 0x2E, 0x24], accent: [0x8C, 0x6A, 0x43], decor: Decor::Frame },
    Template { name: "朱印", bg: [0xF4, 0xEF, 0xE6], bg2: [0xEA, 0xE1, 0xD2], ink: [0x26, 0x21, 0x1C], accent: [0xB2, 0x3A, 0x2E], decor: Decor::Seal },
];

/// 取模板；序号越界时用第一个。
pub(crate) fn template(i: usize) -> &'static Template {
    TEMPLATES.get(i).unwrap_or(&TEMPLATES[0])
}

/// 颜色写成 `#rrggbb`。
pub(crate) fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

const SERIF: &str = "Source Han Serif SC, Noto Serif CJK SC, Noto Serif SC, Songti SC, STSong, SimSun, serif";
const SONG: &str = "SimSun, NSimSun, STSong, Songti SC, Source Han Serif SC, Noto Serif CJK SC, serif";
const SCRIPT: &str = "STXingkai, KaiTi, STKaiti, Kaiti SC, FangSong, cursive";

/// 字体族列表：`user` 是设置里对应的字体（正文字体或花体字体），排在最前。
pub fn family(choice: FontChoice, user: &str) -> String {
    let base = match choice {
        FontChoice::Serif => SERIF,
        FontChoice::Song => SONG,
        FontChoice::Script => SCRIPT,
    };
    let user = user.trim();
    if user.is_empty() || choice == FontChoice::Song {
        base.to_string()
    } else {
        format!("{}, {base}", quote(user))
    }
}

fn quote(name: &str) -> String {
    if name.contains(' ') { format!("'{}'", name.replace('\'', "")) } else { name.to_string() }
}
