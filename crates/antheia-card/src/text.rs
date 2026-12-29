//! 卡片文字：一行一段，`**粗**`、`*斜*` 两种行内标记。也负责从 Markdown 选区里取出这样的文字。

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

/// 一个字和它的样式。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub ch: char,
    pub bold: bool,
    pub italic: bool,
}

/// 把卡片文字拆成段落；空行忽略，标记不计入字。
pub fn paragraphs(text: &str) -> Vec<Vec<Glyph>> {
    let mut out = Vec::new();
    for line in text.lines() {
        let (mut bold, mut italic) = (false, false);
        let mut para = Vec::new();
        let mut it = line.chars().peekable();
        while let Some(ch) = it.next() {
            if ch == '*' {
                if it.peek() == Some(&'*') {
                    it.next();
                    bold = !bold;
                } else {
                    italic = !italic;
                }
                continue;
            }
            para.push(Glyph { ch, bold, italic });
        }
        // 段首段尾的空白不占位置。
        while para.first().is_some_and(|g| g.ch.is_whitespace()) {
            para.remove(0);
        }
        while para.last().is_some_and(|g| g.ch.is_whitespace()) {
            para.pop();
        }
        if !para.is_empty() {
            out.push(para);
        }
    }
    out
}

/// 字数：不算标记、换行和空白。
pub fn count(text: &str) -> usize {
    paragraphs(text).iter().flatten().filter(|g| !g.ch.is_whitespace()).count()
}

/// 只留前 `max` 个字（空白不计），标记照留。
pub fn clip(text: &str, max: usize) -> String {
    let mut n = 0;
    let mut out = String::new();
    for ch in text.chars() {
        if ch != '*' && ch != '\n' && !ch.is_whitespace() {
            if n == max {
                break;
            }
            n += 1;
        }
        out.push(ch);
    }
    out
}

/// 从选区原文里取出的卡片文字。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extract {
    /// 卡片文字（一行一段）。
    pub text: String,
    /// 跳过的内容，如「图片」「公式」「表格」「代码块」，各列一次。
    pub skipped: Vec<&'static str>,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// 从 Markdown 原文取文字：保留分段与粗斜体，链接只留文字；图片、公式、表格、代码块跳过。
pub fn from_markdown(src: &str) -> Extract {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_MATH | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut ex = Extract::default();
    let mut para = String::new();
    // 跳过的嵌套深度（图片的替代文字、表格里的字都不要）。
    let mut skip = 0usize;
    let skipped = |ex: &mut Extract, what: &'static str| {
        if !ex.skipped.contains(&what) {
            ex.skipped.push(what);
        }
    };
    let flush = |ex: &mut Extract, para: &mut String| {
        let p = para.trim();
        if !p.is_empty() && p != "**" && p != "*" {
            if !ex.text.is_empty() {
                ex.text.push('\n');
            }
            ex.text.push_str(p);
        }
        para.clear();
    };
    for ev in Parser::new_ext(src, opts) {
        match ev {
            Event::Start(Tag::Image { .. }) => {
                skipped(&mut ex, "图片");
                skip += 1;
            }
            Event::Start(Tag::Table(_)) => {
                skipped(&mut ex, "表格");
                skip += 1;
            }
            Event::Start(Tag::CodeBlock(_)) => {
                skipped(&mut ex, "代码块");
                skip += 1;
            }
            Event::End(TagEnd::Image | TagEnd::Table | TagEnd::CodeBlock) => skip = skip.saturating_sub(1),
            _ if skip > 0 => {}
            Event::InlineMath(_) | Event::DisplayMath(_) => skipped(&mut ex, "公式"),
            Event::Html(_) | Event::InlineHtml(_) => {}
            Event::Start(Tag::Strong) | Event::End(TagEnd::Strong) => para.push_str("**"),
            Event::Start(Tag::Emphasis) | Event::End(TagEnd::Emphasis) => para.push('*'),
            Event::Text(t) | Event::Code(t) => para.push_str(&t.replace('*', "＊")),
            Event::SoftBreak => {
                // 中文之间的源码换行不留空格。
                let joined = para.chars().last().is_some_and(is_cjk);
                if !joined {
                    para.push(' ');
                }
            }
            Event::HardBreak => flush(&mut ex, &mut para),
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) => flush(&mut ex, &mut para),
            Event::Start(Tag::Item) => flush(&mut ex, &mut para),
            _ => {}
        }
    }
    flush(&mut ex, &mut para);
    ex
}
