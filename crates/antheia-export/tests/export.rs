use antheia_engine::Theme;
use antheia_engine::typeset::Color;
use std::io::Read as _;
use std::sync::Arc;

fn theme() -> Theme {
    Theme {
        text: Color::hex(0x1f2328),
        muted: Color::hex(0x59636e),
        accent: Color::hex(0x0969da),
        surface: Color::hex(0xffffff),
        highlight: Color::hex(0xe5e5e5),
        dark: false,
        token: Arc::new(|_| Color::hex(0x1f2328)),
    }
}

const DOC: &str = "# 标题\n\n正文 **粗体** 和 [链接](https://example.com)，公式 $x^2$。\n\n> [!NOTE]\n> 提示\n\n| a | b |\n|:-|-:|\n| 1 | 2 |\n\n- [x] 完成\n- 普通\n\n```rust\nfn main() {}\n```\n\n$$\n\\frac{1}{2}\n$$\n";

#[test]
fn html_keeps_structure() {
    let h = antheia_export::html(DOC, "测试", &theme(), None);
    for want in [
        "<h1 id=",
        "<strong>粗体</strong>",
        "<a href=\"https://example.com\">",
        "class=\"alert note\"",
        "text-align:right",
        "type=\"checkbox\" disabled checked",
        "data-lang=\"rust\"",
        "<svg",
    ] {
        assert!(h.contains(want), "缺少 {want}\n{h}");
    }
}

#[test]
fn html_uses_the_theme_highlight_color() {
    let mut theme = theme();
    theme.highlight = Color::hex(0xd7e8fc);
    let html = antheia_export::html("Before ==mark== after", "t", &theme, None);
    assert!(html.contains("<mark>mark</mark>"));
    assert!(html.contains("mark{background:#d7e8fc;"));
}

#[test]
fn pdf_uses_the_theme_highlight_color() {
    let font = include_bytes!("../../../vendor/assets/fonts/Inter-Regular.ttf");
    let mut theme = theme();
    theme.highlight = Color::hex(0xd7e8fc);
    let pdf = antheia_export::pdf(
        "Before ==mark== after",
        "t",
        &theme,
        None,
        &Default::default(),
        Some(font),
    );

    // The first stream after the page object contains its drawing commands.
    let page_marker = b"/Type /Page ";
    let page = pdf
        .windows(page_marker.len())
        .position(|w| w == page_marker)
        .unwrap();
    let page = &pdf[page..];
    let stream_marker = b"\nstream\n";
    let stream = page
        .windows(stream_marker.len())
        .position(|w| w == stream_marker)
        .unwrap();
    let mut commands = String::new();
    flate2::read::ZlibDecoder::new(&page[stream + stream_marker.len()..])
        .read_to_string(&mut commands)
        .unwrap();
    assert!(
        commands
            .lines()
            .any(|line| line.starts_with("0.843 0.910 0.988 rg "))
    );
}

#[test]
fn pdf_is_well_formed() {
    let long: String = (0..80)
        .map(|i| format!("## 第 {i} 节\n\n{}\n\n", "很长的一段正文。".repeat(30)))
        .collect();
    let p = antheia_export::pdf(
        &format!("{DOC}\n{long}"),
        "测试",
        &theme(),
        None,
        &Default::default(),
        None,
    );
    assert!(p.starts_with(b"%PDF-1."));
    assert!(p.ends_with(b"%%EOF\n"));
    std::fs::write(std::env::temp_dir().join("antheia-export-test.pdf"), &p).unwrap();
}

#[test]
fn pdf_embeds_a_linux_font_that_covers_chinese_text() {
    #[cfg(target_os = "linux")]
    {
        let pdf = antheia_export::pdf(
            "中文标题\n\n正文。",
            "中文导出",
            &theme(),
            None,
            &Default::default(),
            None,
        );
        let has = |required: &[u8]| pdf.windows(required.len()).any(|chunk| chunk == required);
        assert!(
            has(b"/FontFile2") && has(b"/CIDFontType2")
                || has(b"/FontFile3") && has(b"/CIDFontType0")
        );
        for required in [
            b"/ToUnicode".as_slice(),
            b"/W [".as_slice(),
            b"beginbfchar".as_slice(),
        ] {
            assert!(pdf.windows(required.len()).any(|chunk| chunk == required));
        }
    }
}

#[test]
fn pdf_with_cff_collection_preserves_chinese_and_all_pages() {
    let Some(path) = std::env::var_os("ANTHEIA_TEST_CFF_FONT") else {
        return;
    };
    let font = std::fs::read(path).unwrap();
    // The public API accepts font bytes and selects face 0 from a collection.
    let face = ttf_parser::Face::parse(&font, 0).unwrap();
    let cff = face.tables().cff.unwrap();
    let source: String = (0..80)
        .map(|i| format!("## 中文第 {i} 节\n\n段落测试。\n\n"))
        .collect();
    let pdf = antheia_export::pdf(
        &source,
        "中文导出",
        &theme(),
        None,
        &Default::default(),
        Some(&font),
    );
    let has = |required: &[u8]| pdf.windows(required.len()).any(|chunk| chunk == required);
    for required in [
        b"/FontFile3".as_slice(),
        b"/CIDFontType0".as_slice(),
        b"/Subtype /CIDFontType0C".as_slice(),
    ] {
        assert!(has(required));
    }
    assert!(!has(b"/CIDToGIDMap"));
    for character in "中文段落测试。".chars() {
        let gid = face.glyph_index(character).unwrap();
        let cid = cff.glyph_cid(gid).unwrap();
        let mapping = format!("<{cid:04x}> <{:04x}>", character as u32);
        assert!(has(mapping.as_bytes()));
    }
    let count = pdf
        .windows(b"/Type /Page ".len())
        .filter(|chunk| *chunk == b"/Type /Page ")
        .count();
    assert!(count >= 3, "long document was truncated to {count} page(s)");
    if let Some(path) = std::env::var_os("ANTHEIA_TEST_CFF_OUTPUT") {
        std::fs::write(path, &pdf).unwrap();
    }
}

#[test]
fn html_rule_uses_the_chosen_vector_style() {
    // 卷草：内联 SVG，含曲线路径与叶片多边形，墨色取次要色、点缀取强调色。
    antheia_export::set_rule_style(8);
    let html = antheia_export::html("甲\n\n---\n\n乙\n", "t", &theme(), None);
    antheia_export::set_rule_style(0);
    assert!(html.contains("<svg class=\"hr\""), "分隔线导出为内联 SVG");
    assert!(html.contains("<polygon") && html.contains("#59636e") && html.contains("#0969da"));
    assert!(!html.contains("<hr>"));
}
