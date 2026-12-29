//! 字宽：让 usvg 把整段排成一行，读出每个字的横向位置。和最终出图用同一套字体选择与回退，
//! 量出来的宽度与画出来的一致。

use std::sync::OnceLock;

use resvg::usvg::{self, Node};

use crate::text::Glyph;

/// 测量用的字号；字宽与字号成正比，用时再缩放。
const PROBE: f32 = 100.0;

/// 系统字体（第一次用时加载，之后共用）。
pub(crate) fn fonts() -> &'static usvg::FontdbResolver {
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(usvg::FontdbResolver::system)
}

/// 解析一段 SVG。
pub(crate) fn tree(svg: &str) -> Option<usvg::Tree> {
    let options = usvg::Options::default();
    let resolvers = usvg::Resolvers { image_href: Default::default(), font: fonts() };
    usvg::Tree::from_str(svg, &options, &resolvers).ok()
}

/// XML 转义。
pub(crate) fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// 一串同样式的字写成 `<tspan>`。
pub(crate) fn tspans(glyphs: &[Glyph]) -> String {
    let mut out = String::new();
    let mut i = 0;
    while i < glyphs.len() {
        let (b, it) = (glyphs[i].bold, glyphs[i].italic);
        let mut j = i;
        let mut run = String::new();
        while j < glyphs.len() && glyphs[j].bold == b && glyphs[j].italic == it {
            run.push(glyphs[j].ch);
            j += 1;
        }
        // 斜体不选字体的斜体字面（中文字体大多没有），出图时统一倾斜。
        let w = if b { " font-weight=\"bold\"" } else { "" };
        out.push_str(&format!("<tspan{w}>{}</tspan>", esc(&run)));
        i = j;
    }
    out
}

/// 每个字的宽度，单位是字号（1.0 = 一个字号宽）。
pub fn advances(
    glyphs: &[Glyph],
    family: &str,
    english_family: &str,
    weight: u16,
    english_weight: u16,
) -> Vec<f32> {
    let n = glyphs.len();
    // 末尾补一个哨兵字，最后一个字的宽度才量得出。
    let mut probe = glyphs.to_vec();
    probe.push(Glyph { ch: '|', bold: false, italic: false });
    let mut runs = String::new();
    let mut start = 0;
    while start < probe.len() {
        let english = probe[start].ch.is_ascii();
        let end = (start..probe.len())
            .find(|&index| probe[index].ch.is_ascii() != english)
            .unwrap_or(probe.len());
        let run_family = if english { english_family } else { family };
        let run_weight = if english { english_weight } else { weight };
        runs.push_str(&format!(
            "<tspan font-family=\"{}\" font-weight=\"{}\">{}</tspan>",
            esc(run_family),
            run_weight,
            tspans(&probe[start..end]),
        ));
        start = end;
    }
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><text x=\"0\" y=\"{PROBE}\" font-size=\"{PROBE}\" xml:space=\"preserve\">{runs}</text></svg>"
    );
    let fallback = || glyphs.iter().map(|g| if g.ch.is_ascii() { 0.5 } else { 1.0 }).collect();
    let Some(tree) = tree(&svg) else { return fallback() };
    let Some(text) = tree.root().children().iter().find_map(|n| if let Node::Text(t) = n { Some(t) } else { None }) else {
        return fallback();
    };
    let chars: Vec<char> = probe.iter().map(|g| g.ch).collect();
    let mut x: Vec<Option<f32>> = vec![None; n + 1];
    let mut pos = 0;
    let mut prev: Option<(String, f32)> = None;
    for span in text.layouted() {
        for g in &span.positioned_glyphs {
            let tx = g.transform().tx;
            // 同一字簇的多个字形只认第一个。
            if prev.as_ref().is_some_and(|(t, px)| *t == g.text && (tx - px).abs() < PROBE * 0.05) {
                continue;
            }
            prev = Some((g.text.clone(), tx));
            let want: Vec<char> = g.text.chars().collect();
            let Some(first) = want.first() else { continue };
            let Some(j) = (pos..chars.len()).find(|&j| chars[j] == *first) else { continue };
            if x[j].is_none() {
                x[j] = Some(tx);
            }
            pos = j + want.len();
        }
    }
    // 没量到的字（被合进字簇的、空白）按前后插值。
    let mut out = vec![0.0; n];
    let known: Vec<(usize, f32)> = x.iter().enumerate().filter_map(|(i, v)| v.map(|v| (i, v))).collect();
    if known.len() < 2 {
        return fallback();
    }
    let at = |i: usize| -> f32 {
        let k = known.partition_point(|&(j, _)| j < i);
        if k < known.len() && known[k].0 == i {
            return known[k].1;
        }
        let (a, b) = if k == 0 { (known[0], known[1]) } else if k >= known.len() { (known[k - 2], known[k - 1]) } else { (known[k - 1], known[k]) };
        a.1 + (b.1 - a.1) * (i as f32 - a.0 as f32) / (b.0 as f32 - a.0 as f32)
    };
    for (i, w) in out.iter_mut().enumerate() {
        *w = ((at(i + 1) - at(i)) / PROBE).max(0.0);
    }
    out
}
