//! 把排好的卡片写成 SVG：背景、模板装饰、正文、出处。

use std::fmt::Write;

use crate::layout::{Layout, layout};
use crate::measure::{esc, tspans};
use crate::style::{Decor, Template, hex, template};
use crate::{Align, Background, CardSpec};

/// 图片背景上的文字色。
const LIGHT_INK: [u8; 3] = [0xF6, 0xF2, 0xEA];

fn mix(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * k).round() as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}

/// 整张卡片的 SVG 与它的排版。
pub fn svg(spec: &CardSpec) -> (String, Layout) {
    let lay = layout(spec);
    (svg_of(spec, &lay, true), lay)
}

/// 按已有排版写 SVG；`with_bg` 为假时不画底（图片背景由位图先铺好）。
pub(crate) fn svg_of(spec: &CardSpec, lay: &Layout, with_bg: bool) -> String {
    let t = template(spec.template);
    let photo = matches!(spec.background, Background::Image(_));
    let ink = if photo { LIGHT_INK } else { t.ink };
    let accent = if photo { mix(t.accent, LIGHT_INK, 0.55) } else { t.accent };
    let (w, h) = (lay.width, lay.height);
    let mut s = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\">");
    if with_bg && !photo {
        background(&mut s, spec, t, w, h);
    }
    decor(&mut s, t, lay, accent, spec);
    for line in &lay.lines {
        // 每行按量好的字宽自己定位；斜体的一段单独倾斜。
        let width: f32 = line.adv.iter().sum();
        let mut x = match spec.align {
            Align::Left => lay.left,
            Align::Center => (w - width) / 2.0,
            Align::Right => lay.right - width,
        };
        let y = line.baseline;
        let mut i = 0;
        while i < line.glyphs.len() {
            let it = line.glyphs[i].italic;
            let j = (i..line.glyphs.len()).find(|&j| line.glyphs[j].italic != it).unwrap_or(line.glyphs.len());
            let place = if it { format!("transform=\"translate({x:.1} {y:.1}) skewX(-12)\"") } else { format!("x=\"{x:.1}\" y=\"{y:.1}\"") };
            let _ = write!(
                s,
                "<text {place} font-size=\"{}\" font-weight=\"{}\" fill=\"{}\" xml:space=\"preserve\">{}</text>",
                lay.size,
                spec.weight,
                hex(ink),
                spans(&line.glyphs[i..j], spec)
            );
            x += line.adv[i..j].iter().sum::<f32>();
            i = j;
        }
    }
    if let Some((y, size)) = lay.source {
        let seal = t.decor == Decor::Seal;
        let (anchor, x) = match spec.align {
            Align::Center if !seal => ("middle", w / 2.0),
            _ => ("end", if seal { lay.right - 104.0 } else { lay.right }),
        };
        let _ = write!(
            s,
            "<text x=\"{x}\" y=\"{y:.1}\" font-size=\"{size}\" fill=\"{}\" fill-opacity=\"0.62\" text-anchor=\"{anchor}\" letter-spacing=\"1\">{}</text>",
            hex(ink),
            spans(
                &std::iter::once('—')
                    .chain(std::iter::once('—'))
                    .chain(std::iter::once(' '))
                    .chain(spec.source.trim().chars())
                    .map(|ch| crate::text::Glyph { ch, bold: false, italic: false })
                    .collect::<Vec<_>>(),
                spec,
            )
        );
    }
    s.push_str("</svg>");
    s
}

fn spans(glyphs: &[crate::text::Glyph], spec: &CardSpec) -> String {
    let mut output = String::new();
    let mut start = 0;
    while start < glyphs.len() {
        let english = glyphs[start].ch.is_ascii();
        let end = (start..glyphs.len())
            .find(|&index| glyphs[index].ch.is_ascii() != english)
            .unwrap_or(glyphs.len());
        let family = if english { &spec.english_family } else { &spec.family };
        let weight = if english { spec.english_weight } else { spec.weight };
        let _ = write!(
            output,
            "<tspan font-family=\"{}\" font-weight=\"{}\">{}</tspan>",
            esc(family),
            weight,
            tspans(&glyphs[start..end]),
        );
        start = end;
    }
    output
}

fn background(s: &mut String, spec: &CardSpec, t: &Template, w: f32, h: f32) {
    match spec.background {
        Background::Gradient => {
            let _ = write!(
                s,
                "<defs><linearGradient id=\"g\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs><rect width=\"{w}\" height=\"{h}\" fill=\"url(#g)\"/>",
                hex(t.bg),
                hex(t.bg2)
            );
        }
        Background::Paper => {
            // 细密的纤维噪点，加四周微微压暗，像一张旧纸。
            let dark = t.ink;
            let _ = write!(
                s,
                "<defs><filter id=\"grain\" x=\"0\" y=\"0\" width=\"100%\" height=\"100%\" filterUnits=\"userSpaceOnUse\"><feTurbulence type=\"fractalNoise\" baseFrequency=\"0.55 0.75\" numOctaves=\"3\" seed=\"11\"/><feColorMatrix type=\"matrix\" values=\"0 0 0 0 {r}  0 0 0 0 {g}  0 0 0 0 {b}  0.32 0 0 0 -0.1\"/></filter><radialGradient id=\"v\" cx=\"0.5\" cy=\"0.45\" r=\"0.75\"><stop offset=\"0.6\" stop-color=\"{d}\" stop-opacity=\"0\"/><stop offset=\"1\" stop-color=\"{d}\" stop-opacity=\"0.10\"/></radialGradient></defs><rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/><rect width=\"{w}\" height=\"{h}\" filter=\"url(#grain)\"/><rect width=\"{w}\" height=\"{h}\" fill=\"url(#v)\"/>",
                r = dark[0] as f32 / 255.0,
                g = dark[1] as f32 / 255.0,
                b = dark[2] as f32 / 255.0,
                d = hex(dark),
                bg = hex(t.bg)
            );
        }
        _ => {
            let _ = write!(s, "<rect width=\"{w}\" height=\"{h}\" fill=\"{}\"/>", hex(t.bg));
        }
    }
}

fn decor(s: &mut String, t: &Template, lay: &Layout, accent: [u8; 3], spec: &CardSpec) {
    let a = hex(accent);
    let (w, h) = (lay.width, lay.height);
    match t.decor {
        Decor::Quote => {
            // 一对开引号「“」：圆头在下，尾巴从左侧向右上挑起。
            let (r, cy) = (16.0, lay.top - 40.0);
            let base = match spec.align {
                Align::Left => lay.left + r,
                Align::Center => w / 2.0 - 22.0,
                Align::Right => lay.right - 60.0,
            };
            for cx in [base, base + 44.0] {
                let p = |dx: f32, dy: f32| format!("{:.1} {:.1}", cx + dx * r, cy + dy * r);
                let _ = write!(
                    s,
                    "<path fill=\"{a}\" fill-opacity=\"0.9\" d=\"M{} A{r} {r} 0 0 1 {} C{} {} {} C{} {} {} A{r} {r} 0 0 1 {} Z\"/>",
                    p(1.0, 0.0),
                    p(-1.0, 0.0),
                    p(-1.0, -1.7),
                    p(-0.1, -2.7),
                    p(1.05, -3.05),
                    p(0.3, -2.45),
                    p(-0.05, -1.7),
                    p(0.0, -1.0),
                    p(1.0, 0.0),
                );
            }
        }
        Decor::Rule => {
            let inset = 44.0;
            let _ = write!(s, "<rect x=\"{inset}\" y=\"{inset}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{a}\" stroke-opacity=\"0.35\" stroke-width=\"1.5\"/>", w - inset * 2.0, h - inset * 2.0);
            let y = lay.top - 52.0;
            let (x0, x1) = match spec.align {
                Align::Left => (lay.left, lay.left + 96.0),
                Align::Center => (w / 2.0 - 48.0, w / 2.0 + 48.0),
                Align::Right => (lay.right - 96.0, lay.right),
            };
            let _ = write!(s, "<line x1=\"{x0}\" y1=\"{y}\" x2=\"{x1}\" y2=\"{y}\" stroke=\"{a}\" stroke-width=\"2\"/><circle cx=\"{}\" cy=\"{y}\" r=\"3.5\" fill=\"{a}\"/><circle cx=\"{}\" cy=\"{y}\" r=\"3.5\" fill=\"{a}\"/>", x0 - 12.0, x1 + 12.0);
        }
        Decor::Bar => {
            let x = lay.left - 44.0;
            let (y0, y1) = (lay.top + lay.size * 0.35, lay.bottom - lay.size * 0.35);
            let _ = write!(s, "<line x1=\"{x}\" y1=\"{y0}\" x2=\"{x}\" y2=\"{y1}\" stroke=\"{a}\" stroke-width=\"6\" stroke-linecap=\"round\"/>");
        }
        Decor::Diamond => {
            for y in [lay.top - 64.0, lay.source.map_or(lay.bottom, |(sy, _)| sy) + 70.0] {
                let c = w / 2.0;
                let _ = write!(
                    s,
                    "<path d=\"M{c} {} L{} {y} L{c} {} L{} {y} Z\" fill=\"{a}\"/><line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{a}\" stroke-width=\"1.5\"/><line x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" stroke=\"{a}\" stroke-width=\"1.5\"/>",
                    y - 9.0, c + 9.0, y + 9.0, c - 9.0, c - 72.0, c - 20.0, c + 20.0, c + 72.0
                );
            }
        }
        Decor::Frame => {
            for (inset, sw) in [(52.0, 2.5), (66.0, 1.0)] {
                let _ = write!(s, "<rect x=\"{inset}\" y=\"{inset}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"{a}\" stroke-opacity=\"0.75\" stroke-width=\"{sw}\"/>", w - inset * 2.0, h - inset * 2.0);
            }
        }
        Decor::Seal => {
            let side = 76.0;
            let cy = lay.source.map_or(h - 150.0, |(y, size)| y - size * 0.36);
            let (x, y) = (lay.right - side, cy - side / 2.0);
            let ch = spec.source.trim().chars().next().filter(|c| !c.is_ascii()).unwrap_or('摘');
            let paper = hex(t.bg);
            let _ = write!(
                s,
                "<rect x=\"{x}\" y=\"{y}\" width=\"{side}\" height=\"{side}\" rx=\"6\" fill=\"{a}\"/><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" rx=\"3\" fill=\"none\" stroke=\"{paper}\" stroke-width=\"2\"/><text x=\"{}\" y=\"{}\" font-size=\"44\" font-family=\"{}\" fill=\"{paper}\" text-anchor=\"middle\">{}</text>",
                x + 7.0, y + 7.0, side - 14.0, side - 14.0, x + side / 2.0, y + side / 2.0 + 15.0, esc(&spec.family), esc(&ch.to_string())
            );
        }
    }
}
