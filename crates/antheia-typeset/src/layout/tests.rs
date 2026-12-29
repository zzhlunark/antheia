//! 空行高度、源文位置与活动段落排版的回归测试。

use super::*;

struct Fake;

impl Measure for Fake {
    fn metrics(&self, _: FontKind, size: f32) -> Metrics {
        Metrics {
            ascent: size * 0.8,
            descent: size * 0.2,
            cell: size * 0.5,
            ..Metrics::default()
        }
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
        rule: 0,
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
                    let Item::Text {
                        x,
                        baseline,
                        span: Some(span),
                        ..
                    } = item
                    else {
                        panic!("空行必须生成可定位的文字行");
                    };
                    assert_eq!(*x, 8.0);
                    assert_eq!(span.source, Some(sources[index] as u32));
                    assert_eq!(span.source_of("", 0), Some(sources[index]));
                    assert_eq!(span.char_at_source("", sources[index]), Some(0));
                    if index > 0 {
                        let Item::Text {
                            baseline: previous, ..
                        } = out.items[index - 1]
                        else {
                            unreachable!()
                        };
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
            let env = Env {
                color: Color::hex(0),
                depth: 0,
            };
            let content_height = cx
                .block(&block, 0.0, 0.0, 300.0, env, &mut Out::default())
                .height;
            cx.raw = Some(Raw::new(
                Arc::from(text),
                0..text.len(),
                "正文".len(),
                Drift::NONE,
                text.len(),
                true,
                None,
            ));
            let mut out = Out::default();
            let height = cx.block(&block, 0.0, 0.0, 300.0, env, &mut out).height;
            assert!((height - content_height - cx.source_blank_height() * 3.0).abs() < 0.001);
            let blank_sources: Vec<_> = out
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Text {
                        text,
                        span: Some(span),
                        ..
                    } if text.is_empty() => span.source,
                _ => None,
                })
                .collect();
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

        assert!((flow.height - 24.0).abs() < 0.001);
        assert!(out.items.iter().any(|item| match item {
            Item::Fill { rect, color, .. } => {
                rect.x == 12.0 && rect.w == 280.0 && color == &cx.colors.border
            }
            _ => false,
        }));
        let line_index = out.items.iter().position(|item| {
            matches!(item, Item::Fill { rect, .. }
            if rect.x == 12.0 && rect.w == 280.0)
        });
        let source = out
            .items
            .iter()
            .find_map(|item| match item {
                Item::Text {
                    text,
                    color,
                    span: Some(span),
                    ..
                } => Some((text.clone(), *color, span.clone())),
            _ => None,
            })
            .expect("分隔线标记仍作为可定位源码绘制");
        assert_eq!(&*source.0, "---");
        assert_eq!(source.1, cx.colors.muted);
        assert_eq!(source.2.source, Some(0));
        assert_eq!(source.2.source_of("---", 2), Some(2));
        assert_eq!(source.2.char_at_source("---", 2), Some(2));
        let text_index = out
            .items
            .iter()
            .position(|item| matches!(item, Item::Text { text, .. } if &**text == "---"));
        assert!(
            line_index.is_some_and(|line| text_index.is_some_and(|text| line < text)),
            "贯通线先绘制，后绘制的源码标记保持清晰可读"
        );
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

fn fill_rects(out: &Out) -> Vec<Rect> {
    out.items
        .iter()
        .filter_map(|item| match item {
            Item::Fill { rect, .. } => Some(*rect),
            _ => None,
        })
        .collect()
}

#[test]
fn rule_is_one_body_line_tall_in_both_states_with_a_centered_whole_pixel_line() {
    for base in [14.0, 15.0, 16.0, 23.0] {
        with_cx(base, |cx| {
            let env = Env {
                color: Color::hex(0),
                depth: 0,
            };
            let para = antheia_md::parse("正文").blocks.remove(0);
            let mut para_out = Out::default();
            let line = cx.block(&para, 0.0, 0.0, 300.0, env, &mut para_out).height;
            let para_baseline = para_out
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Text { baseline, .. } => Some(*baseline),
                    _ => None,
                })
                .unwrap();
            let rule = antheia_md::parse("---").blocks.remove(0);
            assert!(matches!(rule, Block::Rule(_)));
            let mut out = Out::default();
            let laid = cx.block(&rule, 0.0, 0.0, 300.0, env, &mut out).height;
            assert!((laid - line).abs() < 0.001, "排版后的分隔线高一行正文");
            // 默认样式是一条细线（矢量路径），居中在一行里。
            let rect = out
                .items
                .iter()
                .find_map(|i| match i {
                    Item::Path { rect, .. } => Some(*rect),
                    _ => None,
                })
                .expect("画出分隔线");
            assert!(
                (rect.y + rect.h / 2.0 - line / 2.0).abs() <= 1.0,
                "线在一行中居中"
            );

            cx.raw = Some(Raw::new(
                Arc::from("---"),
                0..3,
                3,
                Drift::NONE,
                1,
                false,
                None,
            ));
            let mut raw_out = Out::default();
            let raw = cx.block(&rule, 0.0, 0.0, 300.0, env, &mut raw_out).height;
            assert!((raw - laid).abs() < 0.001, "显示原文时高度不跳");
            assert!(!fill_rects(&raw_out).is_empty(), "显示原文时仍有线");
            let baseline = raw_out
                .items
                .iter()
                .find_map(|item| match item {
                    Item::Text { text, baseline, .. } if &**text == "---" => Some(*baseline),
                    _ => None,
                })
                .expect("原文 --- 要画出来");
            assert!(
                (baseline - para_baseline).abs() < 0.001,
                "原文与正文一行的基线对齐"
            );
            cx.raw = None;
        });
    }
}

#[test]
fn heading_underline_sits_on_a_whole_pixel_with_the_same_gap() {
    for base in [14.0, 15.0, 16.0, 23.0] {
        with_cx(base, |cx| {
            let env = Env {
                color: Color::hex(0),
                depth: 0,
            };
            for (src, scale) in [("# 标题", 2.0), ("## 标题", 1.5)] {
                let block = antheia_md::parse(src).blocks.remove(0);
                let mut out = Out::default();
                let height = cx.block(&block, 0.0, 0.0, 300.0, env, &mut out).height;
                let rect = *fill_rects(&out).last().expect("一、二级标题有下划线");
                let text = base * scale * 1.25;
                assert_eq!(rect.y, rect.y.round(), "下划线在整像素上");
                assert!(
                    (rect.y - text - base * scale * 0.3).abs() <= 0.5,
                    "与文字的间距不变"
                );
                assert!(
                    (height - rect.y - 1.0).abs() < 0.001,
                    "块高到下划线底边为止"
                );

                let len = src.len();
                cx.raw = Some(Raw::new(
                    Arc::from(src),
                    0..len,
                    len,
                    Drift::NONE,
                    len,
                    true,
                    None,
                ));
                let mut raw_out = Out::default();
                let raw = cx.block(&block, 0.0, 0.0, 300.0, env, &mut raw_out).height;
                assert!((raw - height).abs() < 0.001, "光标在标题上时高度不变");
                assert_eq!(
                    *fill_rects(&raw_out).last().unwrap(),
                    rect,
                    "光标在标题上时下划线不移动"
                );
                cx.raw = None;
            }
        });
    }
}
