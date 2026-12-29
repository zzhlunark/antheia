//! 超过 500 行：覆盖编辑命令、光标移动和键盘操作的行为组合测试。
use super::*;

fn at_end(text: &str) -> Engine {
    open(text, text.len())
}

#[test]
fn enter_continues_list_and_exits_on_empty_item() {
    let mut e = at_end("- one");
    e.enter(false);
    assert_eq!(e.buffer().text(), "- one\n- ");
    e.enter(false);
    assert_eq!(e.buffer().text().trim_end(), "- one");
}

#[test]
fn ordered_list_numbers_increment() {
    let mut e = at_end("1. a");
    e.enter(false);
    assert_eq!(e.buffer().text(), "1. a\n2. ");
}

#[test]
fn backspace_after_marker_removes_it() {
    let mut e = at_end("# ");
    e.backspace();
    assert_eq!(e.buffer().text(), "");
}

#[test]
fn fullwidth_quote_shorthand() {
    let mut e = at_end("》");
    e.insert_text(" ");
    assert_eq!(e.buffer().text(), "> ");
}

#[test]
fn typing_replaces_selection_and_undo_groups_word() {
    let mut e = open("hello world", 0);
    e.set_selection(text::Selection::new(6, 11));
    for c in "there".chars() {
        e.insert_text(&c.to_string());
    }
    assert_eq!(e.buffer().text(), "hello there");
    e.undo();
    assert_eq!(e.buffer().text(), "hello world");
}

#[test]
fn word_moves_skip_runs() {
    let mut e = open("foo  bar中文", 0);
    e.move_horizontal(true, Step::Word, false);
    assert_eq!(e.buffer().selection().head, 3);
    e.move_horizontal(true, Step::Word, false);
    assert_eq!(e.buffer().selection().head, 8);
    e.move_horizontal(true, Step::Word, false);
    assert_eq!(e.buffer().selection().head, 11);
}

#[test]
fn vertical_move_keeps_goal_column() {
    let text = "first line here\n\nsecond line here too\n";
    let mut e = open(text, 6);
    let goal = e.move_vertical(true, false, None);
    relayout(&mut e);
    let head = e.buffer().selection().head;
    assert!(head > 15, "应落到下面的段落里：{head}");
    e.move_vertical(false, false, goal);
    relayout(&mut e);
    assert_eq!(e.buffer().selection().head, 6);
}

/// 光标用 `|` 标出；`keys` 里 E 回车、B 退格、D 删除、S 星号（带自动配对），其余照打。
fn run(text: &str, keys: &str) -> String {
    let at = text.find('|').unwrap();
    let mut e = open(&text.replace('|', ""), at);
    let typing = crate::Typing {
        auto_pair: true,
        smart_punct: false,
    };
    for k in keys.split(' ') {
        match k {
            "E" => e.enter(false),
            "B" => e.backspace(),
            "D" => e.delete_forward(),
            "S" => e.type_text("*", typing),
            s => e.insert_text(s),
        }
        relayout(&mut e);
    }
    let (t, at) = (e.buffer().text(), e.buffer().selection().head);
    format!("{}|{}", &t[..at], &t[at..])
}

#[test]
fn one_key_joins_back() {
    assert_eq!(run("# 你好|世界", "E"), "# 你好\n|世界");
    assert_eq!(run("# 你好|世界", "E B"), "# 你好|世界");
    assert_eq!(run("# 你好|\n\n世界", "D"), "# 你好|世界");
    assert_eq!(run("段一|", "E B"), "段一|");
    assert_eq!(run("- 项|", "E B"), "- 项|");
    assert_eq!(run("1. 项|", "E B"), "1. 项|");
    assert_eq!(run("- [ ] 项|", "E B"), "- [ ] 项|");
    assert_eq!(run("> - 项|", "E B"), "> - 项|");
    assert_eq!(run("> 一\n> |二", "B"), "> 一|二");
    assert_eq!(run("> 一|\n> 二", "D"), "> 一|二");
    // 代码块里照常逐字删。
    assert_eq!(run("```\na\n\n|b\n```", "B"), "```\na\n|b\n```");
}

#[test]
fn quote_enter_is_one_press() {
    assert_eq!(run("> 你好世界|", "E"), "> 你好世界\n>\n> |");
    assert_eq!(run("> 你好世界|", "E E"), "> 你好世界\n\n|");
    assert_eq!(run("> 你好世界|", "E B"), "> 你好世界|");
    assert_eq!(run("> 你好|世界", "E B"), "> 你好|世界");
}

#[test]
fn second_star_makes_bold() {
    assert_eq!(run("|", "S"), "*|*");
    assert_eq!(run("|", "S S"), "**|**");
    assert_eq!(run("|", "S x S"), "*x*|");
}

#[test]
fn enter_twice_in_middle_of_list_splits_it() {
    let t = "1. 你好\n2. 你好|\n3. 你好\n4. 你好";
    eprintln!("一次回车：{:?}", run(t, "E"));
    let at = t.find('|').unwrap();
    let mut e = open(&t.replace('|', ""), at);
    e.enter(false);
    e.enter(false);
    relayout(&mut e);
    let split_at = e.buffer().selection().head;
    assert_eq!(e.phantom(), Some(split_at), "光标停在幽灵段落上");
    let text = e.buffer().text();
    assert!(!text.contains("<!--"), "原文里不留占位：{text:?}");
    assert_eq!(
        &text[split_at..split_at + 2],
        "3.",
        "断口是下半段第一项的行首：{text:?}"
    );
    // 幽灵段落在上半段末项和下半段首项之间。
    let laid = e.laid().unwrap();
    let ghost = laid.point_of(split_at).unwrap().1;
    let first = laid.point_of(text.find("2. ").unwrap() + 3).unwrap().1;
    let lower = laid.phantom.unwrap();
    assert!(ghost > first, "幽灵段落在上半段下面");
    assert!(lower.y < laid.height);

    // 打字：变成真的段落，前后两个列表，下半段编号不动。
    e.insert_text("中");
    relayout(&mut e);
    assert_eq!(e.phantom(), None);
    let text = e.buffer().text();
    assert!(text.contains("\n\n中\n\n3. 你好"), "{text:?}");
    assert_eq!(e.parsed().blocks.len(), 3, "前后两个列表中间一个段落");
    match &e.parsed().blocks[2] {
        antheia_md::Block::List(start, _) => assert_eq!(*start, Some(3)),
        b => panic!("{b:?}"),
    }
}

#[test]
fn leaving_phantom_without_typing_leaves_text_clean() {
    let t = "1. 你好\n2. 你好\n3. \n4. 你好";
    let at = t.find("3. ").unwrap() + 3;
    let mut e = open(t, at);
    e.enter(false);
    assert!(e.phantom().is_some());
    assert_eq!(e.buffer().text(), "1. 你好\n2. 你好\n4. 你好");
    e.move_horizontal(false, Step::Char, false);
    relayout(&mut e);
    assert_eq!(e.phantom(), None, "离开就消失");
    assert!(e.laid().unwrap().phantom.is_none());
    e.undo();
    assert_eq!(e.buffer().text(), t, "撤销回到空项");
}

#[test]
fn bold_next_to_cjk_punctuation_stays_markdown() {
    let mut e = open("他说：你好。", 0);
    e.set_selection(text::Selection::new("他说：".len(), "他说：你好".len()));
    e.toggle_mark(crate::Mark::Strong);
    assert_eq!(e.buffer().text(), "他说：**你好**。");
}

#[test]
fn enter_after_rule_starts_a_paragraph_at_once() {
    for (doc, at, want, caret) in [
        ("---", 3, "---\n\n", 5),
        ("---\n\n后文", 3, "---\n\n\n后文", 5),
        ("```\n---\n```", 7, "```\n---\n\n```", 8),
    ] {
        let mut e = open(doc, at);
        e.enter(false);
        relayout(&mut e);
        assert_eq!(e.buffer().text(), want, "{doc:?}");
        assert_eq!(e.buffer().selection().head, caret, "{doc:?}");
        let rule_y = open(doc, at).laid().unwrap().point_of(at).unwrap().1;
        if !doc.starts_with('`') {
            assert!(
                e.laid().unwrap().point_of(caret).unwrap().1 > rule_y,
                "光标应在分隔线下方：{doc:?}"
            );
        }
    }
}

#[test]
fn enter_at_block_start_creates_a_visible_row() {
    for text in [
        "---\n‸下文",
        "***\n‸下文",
        "___\n‸下文",
        "- - -\n‸下文",
        "# 标题\n‸下文",
        "> 引用\n# ‸下文",
        "![图](picture.png)\n# ‸下文",
    ] {
        let mut e = at(text);
        for _ in 0..4 {
            let original_y = e.caret_point().unwrap().1;
            e.enter(false);
            relayout(&mut e);
            assert!(
                e.caret_point().unwrap().1 > original_y,
                "Enter 应产生可见新行：{text:?}"
            );
            assert_eq!(
                **e.parsed(),
                crate::parse::full(e.buffer()),
                "局部解析与全文一致：{text:?}"
            );
        }
    }
}

#[test]
fn paragraph_enter_inserts_one_newline_without_a_blank_source_row() {
    for (text, expected) in [
        ("上文|下文", "上文\n|下文"),
        ("上文|", "上文\n|"),
        ("上文|\n下文", "上文\n|\n下文"),
        ("上文\n|下文", "上文\n\n|下文"),
        ("甲乙|丙丁", "甲乙\n|丙丁"),
    ] {
        assert_eq!(run(text, "E"), expected, "{text:?}");
    }
}

#[test]
fn enter_between_words_adds_one_source_newline_and_one_visual_row() {
    let text = "甲乙丙丁";
    let mut engine = open(text, "甲乙".len());

    engine.enter(false);
    relayout(&mut engine);

    assert_eq!(engine.buffer().text(), "甲乙\n丙丁");
    assert_eq!(engine.buffer().selection().head, "甲乙\n".len());
    let first = engine.laid().unwrap().point_of("甲".len()).unwrap().1;
    let second = engine.laid().unwrap().point_of("甲乙\n".len()).unwrap().1;
    assert!(second > first, "回车后的文字换到下一行");
    assert!(second - first < 16.0 * 1.75, "相邻软换行保持正常行距");
}

#[test]
fn paragraph_start_enter_keeps_the_existing_block_boundary() {
    for (text, at, entered, entered_caret, typed) in [
        (
            "上文\n\n下文",
            "上文\n\n".len(),
            "上文\n\n\n下文",
            "上文\n\n\n".len(),
            "上文\n\n新段\n\n下文",
        ),
        (
            "上文\n# 标题",
            "上文\n# ".len(),
            "上文\n\n# 标题",
            "上文\n\n".len(),
            "上文\n\n新段\n\n# 标题",
        ),
    ] {
        let mut engine = open(text, at);
        engine.enter(false);
        assert_eq!(engine.buffer().text(), entered, "{text:?}");
        assert_eq!(engine.buffer().selection().head, entered_caret, "{text:?}");
        engine.insert_text("新段");
        assert_eq!(engine.buffer().text(), typed, "打字后仍是不同段：{text:?}");
        assert_eq!(
            engine.parsed().blocks.len(),
            3,
            "前段、新段、原块：{text:?}"
        );
    }
}

#[test]
fn continuation_line_start_enter_splits_inline_paragraph_with_one_lf() {
    let text = "上文\n下文";
    let mut engine = open(text, "上文\n".len());

    engine.enter(false);

    assert_eq!(engine.buffer().text(), "上文\n\n下文");
    assert_eq!(engine.buffer().selection().head, "上文\n".len() + 1);
    assert_eq!(engine.parsed().blocks.len(), 2);
}

#[test]
fn enter_at_block_start_in_source_mode_adds_only_the_literal_newline() {
    let mut e = open("---\n下文", "---\n".len());
    e.source = true;

    e.enter(false);

    assert_eq!(e.buffer().text(), "---\n\n下文");
    assert_eq!(e.buffer().selection().head, "---\n\n".len());
}

#[test]
fn source_enter_inserts_one_newline_and_moves_to_the_next_row() {
    for (text, caret, expected, expected_caret) in [
        (
            "中文abcdef",
            "中文abc".len(),
            "中文abc\ndef",
            "中文abc\n".len(),
        ),
        (
            "中文abc\ndef",
            "中文abc".len(),
            "中文abc\n\ndef",
            "中文abc\n".len(),
        ),
        ("中文abc", "中文abc".len(), "中文abc\n", "中文abc\n".len()),
        ("甲乙丙丁", "甲乙".len(), "甲乙\n丙丁", "甲乙\n".len()),
    ] {
        let mut e = open(text, caret);
        e.source = true;
        e.enter(false);
        assert_eq!(e.buffer().text(), expected);
        assert_eq!(e.buffer().selection().head, expected_caret);
    }
}

#[test]
fn source_enter_replacing_selection_inserts_one_newline() {
    let text = "甲乙丙丁";
    let mut e = open(text, "甲".len());
    e.source = true;
    e.set_selection(text::Selection::new("甲".len(), "甲乙丙".len()));
    e.enter(false);
    assert_eq!(e.buffer().text(), "甲\n丁");
    assert_eq!(e.buffer().selection().head, "甲\n".len());
}

#[test]
fn typing_after_enter_at_paragraph_start_stays_separate() {
    let mut e = open("上文\n下文", "上文\n".len());
    e.enter(false);
    e.insert_text("新段");
    assert_eq!(e.buffer().text(), "上文\n\n新段\n下文");
    assert_eq!(e.parsed().blocks.len(), 2);
    assert_eq!(e.buffer().selection().head, "上文\n\n新段".len());
    e.undo();
    e.undo();
    assert_eq!(e.buffer().text(), "上文\n下文");
}

#[test]
fn undoing_the_first_word_after_enter_keeps_the_pending_row() {
    let mut e = open("上文\n下文", "上文\n".len());
    e.enter(false);
    e.insert_text("新段");
    e.undo();
    e.insert_text("再");
    assert_eq!(e.buffer().text(), "上文\n\n再\n下文");
}

#[test]
fn typing_on_a_new_row_reuses_an_existing_blank_line_above() {
    let mut e = open("上文\n\n下文", "上文\n\n".len());
    e.enter(false);
    e.insert_text("新段");

    assert_eq!(e.buffer().text(), "上文\n\n新段\n\n下文");
    assert_eq!(e.parsed().blocks.len(), 3);
}

#[test]
fn typing_after_enter_at_heading_start_stays_separate() {
    let mut e = open("上文\n# 标题", "上文\n".len());
    e.enter(false);
    e.insert_text("新标题");
    assert_eq!(e.buffer().text(), "上文\n\n新标题\n\n# 标题");
}

#[test]
fn typing_after_enter_below_structural_blocks_stays_separate() {
    for (doc, at, want) in [
        ("---\n下文", "---\n".len(), "---\n\n新段\n\n下文"),
        (
            "```\n代码\n```\n下文",
            "```\n代码\n```\n".len(),
            "```\n代码\n```\n\n新段\n\n下文",
        ),
    ] {
        let mut e = open(doc, at);
        e.enter(false);
        e.insert_text("新段");
        assert_eq!(e.buffer().text(), want, "{doc:?}");
    }
}

#[test]
fn shift_enter_inserts_one_newline_and_source_mode_is_literal() {
    let mut e = open("上文下文", "上文".len());
    e.enter(true);
    assert_eq!(e.buffer().text(), "上文\n下文");

    let mut source = open("上文下文", "上文".len());
    source.source = true;
    source.enter(true);
    assert_eq!(source.buffer().text(), "上文\n下文");
}

#[test]
fn shift_enter_keeps_rendered_lines_together() {
    let mut e = open("上文下文", "上文".len());
    e.enter(true);
    e.insert_text("新行");
    relayout(&mut e);

    let first = e.laid().unwrap().point_of(0).unwrap().1;
    let second = e.laid().unwrap().point_of("上文\n".len()).unwrap().1;
    assert!(second - first < 16.0 * 1.75);
}

#[test]
fn removing_an_existing_blank_row_preserves_paragraph_and_heading_behavior() {
    assert_eq!(run("---\n\n\n|下文", "B"), "---\n\n|下文");
    assert_eq!(run("上文\n\n\n|下文", "B"), "上文\n\n|下文");
    assert_eq!(run("上文\n\n|下文", "B"), "上文\n|下文");
    assert_eq!(run("---\n\n\n# |标题", "B"), "---\n\n\n|标题");
}

#[test]
fn enter_after_fenced_block_matches_full_parse() {
    let mut e = at("```\n代码\n```\n‸下文");
    let mut positions = vec![e.caret_point().unwrap()];
    for _ in 0..4 {
        e.enter(false);
        relayout(&mut e);
        let point = e.caret_point().unwrap();
        assert!(
            point.1 > positions.last().unwrap().1,
            "每次回车都在源码行高处产生新位置"
        );
        assert_eq!(**e.parsed(), crate::parse::full(e.buffer()));
        positions.push(point);
    }
    for expected in positions[..4].iter().rev() {
        e.undo();
        relayout(&mut e);
        assert_eq!(e.caret_point(), Some(*expected));
        assert_eq!(**e.parsed(), crate::parse::full(e.buffer()));
    }
    for expected in &positions[1..] {
        e.redo();
        relayout(&mut e);
        assert_eq!(e.caret_point(), Some(*expected));
        assert_eq!(**e.parsed(), crate::parse::full(e.buffer()));
    }
}

#[test]
fn arrows_cross_markers_in_one_step() {
    let doc = "前 **粗体** 后";
    let mut e = open(doc, "前 ".len());
    e.move_horizontal(true, Step::Char, false);
    assert_eq!(e.buffer().selection().head, "前 **".len(), "一下跨过 **");
    while e.buffer().selection().head < "前 **粗体".len() {
        e.move_horizontal(true, Step::Char, false);
    }
    e.move_horizontal(true, Step::Char, false);
    assert_eq!(e.buffer().selection().head, "前 **粗体**".len());
    e.move_horizontal(false, Step::Char, false);
    assert_eq!(e.buffer().selection().head, "前 **粗体".len(), "往回也一下");
    assert_eq!(
        e.snap_caret("前 *".len()),
        "前 ".len(),
        "点在两个 * 之间靠到近的一边"
    );
}

#[test]
fn backspace_skips_markers_and_drops_empty_pairs() {
    let doc = "前 **粗** 后";
    let mut e = open(doc, "前 **粗**".len());
    e.backspace();
    assert_eq!(
        e.buffer().text(),
        "前  后",
        "删光粗体里的字，两边的标记一起去掉"
    );
    let mut e = open("a**bc**", "a**".len());
    e.backspace();
    assert_eq!(e.buffer().text(), "**bc**", "跨过标记删前面的字");
    assert_eq!(e.buffer().selection().head, 0, "光标落在删掉的字原来的位置");
    let mut e = open("**bc**d", "**bc".len());
    e.delete_forward();
    assert_eq!(e.buffer().text(), "**bc**", "向后删也跨过标记");
}

#[test]
fn source_mode_steps_through_markers() {
    let mut e = open("前 **粗**", "前 ".len());
    e.source = true;
    e.move_horizontal(true, Step::Char, false);
    assert_eq!(e.buffer().selection().head, "前 *".len());
}
