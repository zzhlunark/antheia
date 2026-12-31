//! 分享卡片测试：断行禁则、取文字、字数上限、字号自适应与出图。

use crate::text::{clip, count, from_markdown, paragraphs};
use crate::wrap::lines;
use crate::{Align, Background, CardSpec, MAX_CHARS, Ratio, layout, render, svg};

fn wrap_str(s: &str, width: f32) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let adv: Vec<f32> = chars.iter().map(|c| if c.is_ascii() { 0.5 } else { 1.0 }).collect();
    lines(&chars, &adv, width).into_iter().map(|(a, b)| chars[a..b].iter().collect()).collect()
}

#[test]
fn 标点不出现在行首() {
    // 宽 5 个字：第 6 个字是句号，悬挂在第一行行尾。
    let l = wrap_str("一二三四五。六七", 5.0);
    assert_eq!(l, ["一二三四五。", "六七"]);
    for line in wrap_str("天地玄黄，宇宙洪荒。日月盈昃，辰宿列张。", 4.0) {
        assert!(!line.starts_with(['，', '。']), "{line}");
    }
}

#[test]
fn 开括号不留在行尾() {
    let l = wrap_str("一二三四（五六）", 4.0);
    assert!(!l[0].ends_with('（'), "{l:?}");
}

#[test]
fn 西文按词断() {
    let l = wrap_str("hello world again", 4.0);
    assert_eq!(l, ["hello", "world", "again"]);
}

#[test]
fn 取文字保留分段与粗斜体() {
    let ex = from_markdown("第一段**重点**和*斜体*，[链接](http://a)。\n\n第二段");
    assert_eq!(ex.text, "第一段**重点**和*斜体*，链接。\n第二段");
    assert!(ex.skipped.is_empty());
}

#[test]
fn 取文字跳过图片公式表格代码块() {
    let ex = from_markdown("文字![图](a.png)，$x^2$\n\n```\ncode\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n");
    assert_eq!(ex.text, "文字，");
    assert_eq!(ex.skipped, ["图片", "公式", "代码块", "表格"]);
}

#[test]
fn 中文软换行不加空格() {
    assert_eq!(from_markdown("上一行\n下一行").text, "上一行下一行");
    assert_eq!(from_markdown("one\ntwo").text, "one two");
}

#[test]
fn 字数不算标记与空白() {
    assert_eq!(count("**粗** *斜*\n下一段"), 5);
    let long: String = "字".repeat(MAX_CHARS + 20);
    assert_eq!(count(&clip(&long, MAX_CHARS)), MAX_CHARS);
    assert_eq!(paragraphs("**a**b")[0].iter().filter(|g| g.bold).count(), 1);
}

fn spec(text: &str, ratio: Ratio) -> CardSpec {
    CardSpec { text: text.into(), source: "山居笔记".into(), ratio, ..Default::default() }
}

#[test]
fn 短句用大字号_长文缩小再拉高() {
    let short = layout(&spec("人间有味是清欢", Ratio::Square));
    assert_eq!(short.size, crate::layout::MAX_SIZE);
    assert_eq!(short.height, 1080.0);
    let long = layout(&spec(&"山高月小，水落石出。\n".repeat(29), Ratio::Square));
    assert_eq!(long.size, crate::layout::MIN_SIZE);
    assert!(long.height > 1080.0, "放不下时拉高：{}", long.height);
    assert!(!long.clipped);
}

#[test]
fn 超过上限只排前三百字() {
    let lay = layout(&spec(&"字".repeat(400), Ratio::Auto));
    assert!(lay.clipped);
    let n: usize = lay.lines.iter().map(|l| l.glyphs.len()).sum();
    assert_eq!(n, MAX_CHARS);
}

#[test]
fn 随内容高度与手动字号() {
    let a = layout(&spec("一句话", Ratio::Auto));
    let b = layout(&CardSpec { size: Some(40.0), ..spec("一句话", Ratio::Auto) });
    assert_eq!(b.size, 40.0);
    assert!(a.height >= 1080.0 * 0.56 - 1.0);
}

#[test]
fn 六个模板都能出图() {
    for t in 0..crate::TEMPLATES.len() {
        for (bg, align) in [(Background::Solid, Align::Left), (Background::Gradient, Align::Center), (Background::Paper, Align::Right)] {
            let s = CardSpec { template: t, background: bg, align, ..spec("**静**水流深，*沧笙*踏歌。", Ratio::Portrait45) };
            let (svg, _) = svg(&s);
            assert!(svg.starts_with("<svg"));
            let r = render(&s, 0.25).expect("出图");
            assert_eq!(r.width, 270);
            assert_eq!(r.rgba.len(), (r.width * r.height * 4) as usize);
            assert!(r.rgba.chunks(4).all(|p| p[3] == 255), "不透明");
        }
    }
}

#[test]
fn 图片背景模糊压暗() {
    let rgba: Vec<u8> = (0..64 * 48).flat_map(|i| [(i % 255) as u8, 200, 255, 255]).collect();
    let b = crate::Backdrop { width: 64, height: 48, rgba: rgba.into() };
    let s = CardSpec { background: Background::Image(b), ..spec("夜色", Ratio::Story916) };
    let r = render(&s, 0.2).expect("出图");
    assert_eq!(r.height, (1920.0f32 * 0.2).round() as u32);
    // 压暗后角上的蓝色通道不再是 255。
    assert!(r.rgba[2] < 200 && r.rgba[r.rgba.len() - 2] < 200);
    assert!(crate::encode_png(&r).is_some_and(|p| p.starts_with(b"\x89PNG")));
}
