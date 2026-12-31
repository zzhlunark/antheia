//! 渲染块间距与源文空行的行高同步测试。

use super::*;

fn laid_height(text: &str, source: bool, base: f32) -> f32 {
    let mut engine = open(text, text.len());
    let key = Key {
        source,
        base,
        ..Key::default()
    };
    engine.layout(key, &Theme::light(), &mut Fake);
    engine.laid().unwrap().height
}

fn laid_height_in_render_mode(text: &str, live: bool, base: f32) -> f32 {
    let mut engine = open(text, text.len());
    engine.live = live;
    engine.readonly = !live;
    let key = Key {
        base,
        ..Key::default()
    };
    engine.layout(key, &Theme::light(), &mut Fake);
    engine.laid().unwrap().height
}

fn top_gap(text: &str, base: f32) -> f32 {
    let mut engine = open(text, text.len());
    let key = Key {
        base,
        ..Key::default()
    };
    engine.layout(key, &Theme::light(), &mut Fake);
    let laid = engine.laid().unwrap();
    let previous = (0..laid.blocks.len())
        .find(|&index| !laid.ranges[index].is_empty())
        .expect("至少有一个内容块");
    let next = (previous + 1..laid.blocks.len())
        .find(|&index| !laid.ranges[index].is_empty())
        .expect("至少有两个内容块");
    laid.tops[next] - laid.tops[previous] - laid.blocks[previous].1.height
}

#[test]
fn source_blank_rows_match_source_view_between_block_kinds() {
    let cases = [
        ("# 标题\n正文", "# 标题\n\n正文", 1),
        ("正文\n***\n下文", "正文\n\n***\n下文", 1),
        ("正文\n***\n下文", "正文\n***\n\n下文", 1),
        ("正文\n***\n下文", "正文\n\n***\n\n下文", 2),
        ("- 列表项\n***\n下文", "- 列表项\n\n***\n下文", 1),
        ("> 引用\n***\n下文", "> 引用\n\n***\n下文", 1),
        ("- 上文\n- 下文", "- 上文\n\n- 下文", 1),
        ("> 上文\n> 下文", "> 上文\n>\n> 下文", 1),
        ("~~~\n代码\n~~~\n正文", "~~~\n代码\n~~~\n\n正文", 1),
        ("上文\n下文", "上文\n\n\n下文", 2),
    ];

    for base in [14.0_f32, 16.0, 23.0] {
        let line_height = ((base * 0.92).round() * 1.65).round();
        for (compact, separated, rows) in cases {
            let rendered_added =
                laid_height(separated, false, base) - laid_height(compact, false, base);
            let source_added =
                laid_height(separated, true, base) - laid_height(compact, true, base);
            assert!(
                (rendered_added - source_added).abs() < 0.01,
                "字号 {base}: {compact:?} -> {separated:?}"
            );
            assert!(
                (rendered_added - line_height * rows as f32).abs() < 0.01,
                "字号 {base}，{rows} 个空行应增加 {expected}px，实际 {rendered_added}px",
                expected = line_height * rows as f32
            );
        }
    }
}

#[test]
fn rendered_blocks_have_no_default_gap() {
    for (text, expected_gap) in [
        ("# 标题\n正文", 0.0),
        ("正文\n***\n下文", 0.0),
        ("正文\n\n***\n下文", 25.0),
        ("~~~\n代码\n~~~\n正文", 0.0),
        ("~~~\n代码\n~~~\n\n正文", 25.0),
    ] {
        let actual_gap = top_gap(text, 16.0);
        assert!(
            (actual_gap - expected_gap).abs() < 0.01,
            "{text:?} 块间距应为 {expected_gap}px，实际 {actual_gap}px"
        );
    }
}

#[test]
fn trailing_blank_rows_match_source_view_height() {
    for base in [14.0_f32, 16.0, 23.0] {
        let line_height = ((base * 0.92).round() * 1.65).round();
        for (compact, separated, rows) in [("正文", "正文\n\n", 2), ("正文", "正文\n\n\n", 3)]
        {
            let rendered_added =
                laid_height(separated, false, base) - laid_height(compact, false, base);
            let source_added =
                laid_height(separated, true, base) - laid_height(compact, true, base);
            assert!(
                (rendered_added - source_added).abs() < 0.01,
                "字号 {base}: {separated:?}"
            );
            assert!(
                (rendered_added - line_height * rows as f32).abs() < 0.01,
                "字号 {base}，末尾 {rows} 个空行高度不符"
            );
        }
    }
}

#[test]
fn final_source_row_stays_visible_when_the_caret_moves_or_reading_mode_is_used() {
    for base in [14.0_f32, 16.0, 23.0] {
        let line_height = ((base * 0.92).round() * 1.65).round();
        for content in ["正文", "# 标题", "***"] {
            for count in 1..=3 {
                let text = format!("{content}{}", "\n".repeat(count));
                let mut stable_height = None::<f32>;
                for (live, caret) in [
                    (true, 0),
                    (true, text.len()),
                    (false, 0),
                    (false, text.len()),
                ] {
                    let mut engine = open(&text, caret);
                    engine.live = live;
                    engine.readonly = !live;
                    engine.layout(
                        Key {
                            base,
                            ..Key::default()
                        },
                        &Theme::light(),
                        &mut Fake,
                    );
                    let laid = engine.laid().unwrap();
                    let rendered_added =
                        laid.height - laid_height_in_render_mode(content, live, base);
                    assert!(
                        (rendered_added - line_height * count as f32).abs() < 0.01,
                        "文末空行高度应保留，live={live}, caret={caret}, base={base}: {text:?}"
                    );
                    if let Some(height) = stable_height {
                        assert!(
                            (laid.height - height).abs() < 0.01,
                            "移动光标不应改变文末空行高度: {text:?}"
                        );
                    }
                    stable_height = Some(laid.height);
                    for line in
                        engine.buffer().line_of(content.len()) + 1..engine.buffer().line_count()
                    {
                        let at = engine.buffer().line_range(line).start;
                        let (x, y, height) = laid.point_of(at).expect("文末每个空源文行都可定位");
                        assert_eq!(
                            laid.hit(x + 0.01, y + height * 0.5)
                                .and_then(|hit| hit.source),
                            Some(at),
                            "文末空行坐标应点回自身，live={live}, caret={caret}: {text:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn phantom_caret_and_pointer_hit_stay_between_the_two_list_halves() {
    for upper in ["- 上文", "- 第一项\n- 上文", "- 第一项\n- 第二项\n- 上文"] {
        let text = format!("{upper}\n- \n- 下文");
        let at = upper.len() + 3;
        let mut engine = open(&text, at);
        engine.enter(false);
        relayout(&mut engine);
        let laid = engine.laid().unwrap();
        let phantom = laid.phantom.expect("空列表项回车产生幽灵段落");
        let (_, upper_y, upper_height) = laid.point_of(upper.len()).expect("上半列表末尾可定位");
        let (_, lower_y, _) = laid.point_of(phantom.at + 2).expect("下半列表首项可定位");
        assert!(
            phantom.y > upper_y + upper_height,
            "幽灵段落应排在上半列表之后"
        );
        assert!(
            phantom.y + phantom.h < lower_y + 0.01,
            "幽灵光标不能与下半列表重叠"
        );
        assert_eq!(
            laid.point_of(phantom.at),
            Some((phantom.x, phantom.y, phantom.h))
        );
        assert_eq!(
            laid.hit(phantom.x + 0.01, phantom.y + phantom.h * 0.5)
                .and_then(|hit| hit.source),
            Some(phantom.at),
            "点击幽灵段落应回到列表断口"
        );
    }
}

#[test]
fn live_and_readonly_rendering_share_source_blank_row_heights() {
    for text in [
        "正文\n\n下文",
        "# 标题\n\n正文\n\n",
        "~~~\n代码\n~~~\n\n正文",
    ] {
        let live_height = laid_height_in_render_mode(text, true, 16.0);
        let reading_height = laid_height_in_render_mode(text, false, 16.0);
        assert_eq!(live_height, reading_height, "阅读模式：{text:?}");
    }
}

#[test]
fn quote_new_line_has_a_caret_spot() {
    let text = "> 你好世界\n>\n> ";
    let engine = open(text, text.len());
    let laid = engine.laid().unwrap();
    let (_, text_y, _) = laid.point_of(2).unwrap();
    let (x, blank_y, height) = laid.point_of(text.len()).unwrap();
    assert!(blank_y > text_y, "引用里回车后的新行要有自己的位置");
    let hit = laid.hit(x + 0.01, blank_y + height * 0.5).unwrap();
    assert_eq!(hit.source, Some(text.len()), "引用中的空行点回同一源文位置");
}

#[test]
fn container_blank_rows_keep_geometry_and_existing_caret_stops() {
    for (text, blank_text, marker, quote_blank) in [
        ("> 上文\n>\n> 下文", ">", "> 上文\n", true),
        ("> 上文\n> \n> 下文", "> ", "> 上文\n", true),
        ("> > 上文\n> > \n> > 下文", "> > ", "> > 上文\n", true),
        ("- 上文\n\n- 下文", "", "- 上文\n", false),
        ("- 上文\n  \n- 下文", "  ", "- 上文\n", false),
    ] {
        let line_start = marker.len();
        let blank_at = line_start
            + if blank_text.trim().is_empty() {
                0
            } else {
                blank_text.len()
            };
        let next_line_start = line_start + blank_text.len() + 1;
        for live in [true, false] {
            for caret in [0, text.len()] {
                let mut engine = open(text, caret);
                engine.live = live;
                engine.readonly = !live;
                relayout(&mut engine);
                let laid = engine.laid().unwrap();
                let (x, y, height) = laid.point_of(blank_at).expect("容器内空行有独立坐标");
                let (_, previous_y, _) = laid.point_of(marker.len() - 1).expect("上文可定位");
                let (_, next_y, _) = laid.point_of(text.len()).expect("下文可定位");
                assert!(
                    previous_y < y && y < next_y,
                    "空行应处于引用或列表内容之间: {text:?}"
                );
                let hit = laid
                    .hit(x + 0.01, y + height * 0.5)
                    .expect("容器内空行可命中");
                assert_eq!(
                    hit.source,
                    Some(blank_at),
                    "容器内空行点回自身，live={live}: {text:?}"
                );
                engine.set_selection(text::Selection::caret(blank_at));
                if live && !quote_blank {
                    assert_ne!(
                        engine.buffer().selection().head,
                        blank_at,
                        "容器内空行仍不能作为编辑落点"
                    );
                    assert!(
                        engine.buffer().selection().head <= blank_at
                            || engine.buffer().selection().head >= next_line_start,
                        "容器内空行只能规范到相邻合法落点"
                    );
                } else if live {
                    assert_eq!(
                        engine.buffer().selection().head,
                        blank_at,
                        "引用标记之后的空行仍是合法落点"
                    );
                } else {
                    assert_eq!(
                        engine.buffer().selection().head,
                        blank_at,
                        "只读模式允许保留容器空行源文位置"
                    );
                }
            }
        }
    }
}

#[test]
fn source_blank_rows_roundtrip_pointer_hits_in_live_and_readonly_modes() {
    for text in [
        "\n\n正文",
        "上文\n\n下文",
        "上文\n\n\n下文",
        "# 标题\n\n下文",
        "~~~\n代码\n~~~\n\n下文",
        "正文\n\n\n",
    ] {
        for live in [true, false] {
            let mut engine = open(text, text.len());
            engine.live = live;
            engine.readonly = !live;
            relayout(&mut engine);
            let blank_starts = (0..engine.buffer().line_count())
                .filter(|&line| {
                    engine
                        .buffer()
                        .slice(engine.buffer().line_range(line))
                        .trim()
                        .is_empty()
                })
                .map(|line| engine.buffer().line_range(line).start)
                .collect::<Vec<_>>();

            for at in blank_starts {
                engine.set_selection(text::Selection::caret(at));
                relayout(&mut engine);
                let laid = engine.laid().unwrap();
                let (x, y, height) = laid
                    .point_of(at)
                    .unwrap_or_else(|| panic!("空行 {at} 没有光标位置：{text:?}"));
                let hit = laid.hit(x + 0.01, y + height * 0.5).expect("空行可点击");
                assert_eq!(
                    hit.source,
                    Some(at),
                    "空行坐标应点回自身，live={live}：{text:?}"
                );
                engine.set_selection(text::Selection::caret(hit.source.unwrap()));
                relayout(&mut engine);
                assert_eq!(engine.buffer().selection().head, at);
                assert_eq!(engine.caret_point(), Some((x, y, height)));
            }
        }
    }
}

#[test]
fn vertical_moves_visit_each_consecutive_source_blank_row() {
    let text = "上文\n\n\n下文";
    let stops = [0, "上文\n".len(), "上文\n\n".len(), "上文\n\n\n".len()];
    for live in [true, false] {
        let mut engine = open(text, stops[0]);
        engine.live = live;
        engine.readonly = !live;
        relayout(&mut engine);
        let mut goal = None;
        for expected in &stops[1..] {
            goal = engine.move_vertical(true, false, goal);
            relayout(&mut engine);
            assert_eq!(
                engine.buffer().selection().head,
                *expected,
                "向下每行一站，live={live}"
            );
        }
        for expected in stops[..3].iter().rev() {
            goal = engine.move_vertical(false, false, goal);
            relayout(&mut engine);
            assert_eq!(
                engine.buffer().selection().head,
                *expected,
                "向上每行一站，live={live}"
            );
        }
    }
}

#[test]
fn footnotes_moved_to_the_end_do_not_repeat_blank_rows() {
    // 脚注定义移到文末，行号回退；定义之后的空行只记一次，文末不多出重复的空行高度。
    let e = open("a[^1]\n\nb\n\n[^1]: note\n\nc\n\nd\n\ne\n", 0);
    let l = e.laid().unwrap();
    let mut at: Vec<usize> = l.blank_rows.iter().map(|r| r.at).collect();
    let n = at.len();
    at.sort_unstable();
    at.dedup();
    assert_eq!(at.len(), n, "空行不重复");
    assert_eq!(at, [6, 9, 21, 24, 27, 30]);
}
