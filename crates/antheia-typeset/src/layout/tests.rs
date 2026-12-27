//! 空行高度、源文位置与活动段落排版的回归测试。

use super::*;

struct Fake;

impl Measure for Fake {
    fn metrics(&self, _: FontKind, size: f32) -> Metrics {
        Metrics { ascent: size * 0.8, descent: size * 0.2, cell: size * 0.5, ..Metrics::default() }
    }

    fn measure_faux(&mut self, _: FontKind, _: Faux, size: f32, text: &str) -> f32 {
        text.chars().count() as f32 * size
    }

    fn advance_faux(&mut self, _: FontKind, _: Faux, size: f32, _: char) -> f32 {
        size
    }

    fn ink(&mut self, _: FontKind, _: Faux, _: f32, _: char) -> Option<(f32, f32)> {
        None
    }
}

fn with_cx(base: f32, test: impl FnOnce(&mut Cx<'_, '_>)) {
    let mut frame = Fake;
    let mut memo = Memo::default();
    let images = HashMap::new();
    let toggled = HashSet::new();
    let mut cx = Cx {
        frame: &mut frame,
        base,
        token: &|_| Color::hex(0),
        surface: Color::hex(0xffffff),
        accent: Color::hex(0),
        colors: Colors::new(Color::hex(0), Color::hex(0), Color::hex(0), false),
        dark: false,
        images: &images,
        image_path: &|_| None,
        wanted: Vec::new(),
        memo: &mut memo,
        toggled: &toggled,
        text: String::new(),
        chars: 0,
        raw: None,
        cell: None,
        preedit: false,
        line_numbers: false,
        tall: f32::INFINITY,
        source_line_of: None,
        source_blank_at: None,
        source_start: 0,
        repeat: 0,
        toggles: HashMap::new(),
        bleed: (0.0, 0.0),
    };
    test(&mut cx);
}

#[test]
fn each_blank_row_has_source_line_height_and_its_own_mapping() {
    for base in [14.0, 16.0, 23.0] {
        with_cx(base, |cx| {
            for count in [0, 1, 4] {
                let sources: Vec<usize> = (0..count).map(|row| 37 + row * 3).collect();
                let mut out = Out::default();
                let height = cx.blank_lines(&sources, 8.0, 13.0, 300.0, &mut out);
                let row_height = cx.source_blank_height();
                assert_eq!(height, row_height * count as f32);
                assert_eq!(out.items.len(), count);
                for (index, item) in out.items.iter().enumerate() {
                    let Item::Text { x, baseline, span: Some(span), .. } = item else {
                        panic!("空行必须生成可定位的文字行");
                    };
                    assert_eq!(*x, 8.0);
                    assert_eq!(span.source, Some(sources[index] as u32));
                    assert_eq!(span.source_of("", 0), Some(sources[index]));
                    assert_eq!(span.char_at_source("", sources[index]), Some(0));
                    if index > 0 {
                        let Item::Text { baseline: previous, .. } = out.items[index - 1] else { unreachable!() };
                        assert!((baseline - previous - row_height).abs() < 0.001);
                    }
                }
            }
        });
    }
}

#[test]
fn active_trailing_blank_rows_match_source_layout() {
    for base in [14.0, 16.0, 23.0] {
        with_cx(base, |cx| {
            let text = "正文\n\n\n";
            let block = antheia_md::parse("正文").blocks.remove(0);
            let env = Env { color: Color::hex(0), depth: 0 };
            let content_height = cx.block(&block, 0.0, 0.0, 300.0, env, &mut Out::default()).height;
            cx.raw = Some(Raw::new(Arc::from(text), 0..text.len(), "正文".len(), Drift::NONE, text.len(), true, None));
            let mut out = Out::default();
            let height = cx.block(&block, 0.0, 0.0, 300.0, env, &mut out).height;
            assert!((height - content_height - cx.source_blank_height() * 3.0).abs() < 0.001);
            let blank_sources: Vec<_> = out.items.iter().filter_map(|item| match item {
                Item::Text { text, span: Some(span), .. } if text.is_empty() => span.source,
                _ => None,
            }).collect();
            assert_eq!(blank_sources, [7, 8, 9]);
        });
    }
}

#[test]
fn active_rule_covers_the_available_width_and_keeps_its_source_mapping() {
    with_cx(16.0, |cx| {
        cx.raw = Some(Raw::new(
            Arc::from("---"),
            0..3,
            3,
            Drift::NONE,
            1,
            false,
            None,
        ));
        let mut out = Out::default();

        let flow = cx.raw_rule(12.0, 20.0, 280.0, &mut out);

        assert!((flow.height - 4.0).abs() < 0.001);
        assert!(out.items.iter().any(|item| match item {
            Item::Fill { rect, color, .. } => {
                rect.x == 12.0 && rect.w == 280.0 && color == &cx.colors.border
            }
            _ => false,
        }));
        let line_index = out.items.iter().position(|item| matches!(item, Item::Fill { rect, .. }
            if rect.x == 12.0 && rect.w == 280.0));
        let source = out.items.iter().find_map(|item| match item {
            Item::Text { text, color, span: Some(span), .. } => {
                Some((text.clone(), *color, span.clone()))
            }
            _ => None,
        }).expect("分隔线标记仍作为可定位源码绘制");
        assert_eq!(&*source.0, "---");
        assert_eq!(source.1, cx.colors.muted);
        assert_eq!(source.2.source, Some(0));
        assert_eq!(source.2.source_of("---", 2), Some(2));
        assert_eq!(source.2.char_at_source("---", 2), Some(2));
        let text_index = out.items.iter().position(|item| matches!(item, Item::Text { text, .. } if &**text == "---"));
        assert!(line_index.is_some_and(|line| text_index.is_some_and(|text| line < text)), "贯通线先绘制，后绘制的源码标记保持清晰可读");
    });
}

#[test]
fn source_line_gaps_count_only_empty_rows_at_the_current_block_offset() {
    with_cx(16.0, |cx| {
        cx.source_line_of = Some(&|at| at / 10);
        cx.source_blank_at = Some(&|line| matches!(line, 12 | 14).then_some(line * 10));
        cx.source_start = 100;
        assert_eq!(cx.blank_sources_between(Some(10), Some(50)), [20, 40]);
        assert!(cx.blank_sources_between(Some(50), Some(10)).is_empty());
        assert!(cx.blank_sources_between(None, Some(50)).is_empty());
    });
}
