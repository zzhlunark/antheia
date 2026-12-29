//! 真实空白行逐行删除及其历史恢复。

use super::*;

const TABLE: &str = "| a | b |\n|---|---|\n| c | d |";

const STRUCTURAL_BLOCKS: [(&str, &str); 5] = [
    ("fenced code", "```text\ncode\n```"),
    ("display math", "$$\nx^2\n$$"),
    ("table", TABLE),
    ("HTML", "<div>\n内容\n</div>"),
    ("rule", "***"),
];

fn assert_one_newline_and_history(text: &str, caret: usize, forward: bool, source: bool) {
    let mut engine = open(text, caret);
    engine.source = source;
    assert!(engine.live, "源码模式仍使用活动编辑器");
    let original_selection = engine.buffer().selection();
    assert_eq!(original_selection.head, caret, "测试光标应能停留：{text:?}");
    let range = if forward {
        caret..caret + 1
    } else {
        caret - 1..caret
    };
    assert_eq!(&text[range.clone()], "\n", "本次操作只针对 LF");
    let mut expected = text.to_owned();
    expected.replace_range(range.clone(), "");
    let mut expected_engine = Engine::new(&expected, None);
    expected_engine.source = source;
    let expected_caret = expected_engine.to_stop(range.start, None);

    if forward {
        engine.delete_forward();
    } else {
        engine.backspace();
    }

    assert_eq!(
        engine.buffer().text(),
        expected,
        "只删除相邻 LF，source={source}, forward={forward}, caret={caret}：{text:?}"
    );
    let deleted_selection = engine.buffer().selection();
    assert_eq!(
        deleted_selection,
        text::Selection::caret(expected_caret),
        "光标停在被删 LF 的位置"
    );
    assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));

    assert!(engine.undo().is_some(), "删除应形成可撤销编辑");
    assert_eq!(engine.buffer().text(), text, "撤销恢复原文");
    assert_eq!(
        engine.buffer().selection(),
        original_selection,
        "撤销恢复原光标"
    );
    assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));

    assert!(engine.redo().is_some(), "删除应可以重做");
    assert_eq!(engine.buffer().text(), expected, "重做恢复删除结果");
    assert_eq!(
        engine.buffer().selection(),
        deleted_selection,
        "重做恢复删除后的光标"
    );
    assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));
}

#[test]
fn blank_rows_at_document_start_middle_and_end_delete_one_lf() {
    for text in ["上文\n\n\n\n下文", "\n\n\n正文", "正文\n\n\n", "\n\n\n"] {
        let engine = open(text, 0);
        for line in 0..engine.buffer().line_count() {
            let range = engine.buffer().line_range(line);
            if !engine.buffer().slice(range.clone()).is_empty() {
                continue;
            }
            if range.start > 0 {
                assert_one_newline_and_history(text, range.start, false, false);
            }
            if range.end < text.len() {
                assert_one_newline_and_history(text, range.end, true, false);
            }
        }
    }
}

#[test]
fn repeated_blank_row_deletes_reduce_the_source_one_row_at_a_time() {
    let text = "上文\n\n\n\n下文";
    let mut backspace = open(text, "上文\n\n\n".len());
    let mut delete_forward = open(text, "上文\n".len());
    for expected in ["上文\n\n\n下文", "上文\n\n下文", "上文\n下文"] {
        backspace.backspace();
        delete_forward.delete_forward();
        assert_eq!(backspace.buffer().text(), expected);
        assert_eq!(delete_forward.buffer().text(), expected);
        assert_eq!(**backspace.parsed(), crate::parse::full(backspace.buffer()));
        assert_eq!(
            **delete_forward.parsed(),
            crate::parse::full(delete_forward.buffer())
        );
    }
}

#[test]
fn backspace_removes_the_row_added_before_a_block() {
    for prefix in ["---", "# 标题", "```\n代码\n```"] {
        let text = format!("{prefix}\n下文");
        let at = prefix.len() + 1;
        let mut e = open(&text, at);

        e.enter(false);
        assert_eq!(e.buffer().text(), format!("{prefix}\n\n下文"));
        assert_eq!(e.buffer().selection().head, at + 1);

        e.backspace();
        assert_eq!(e.buffer().text(), text);
        assert_eq!(e.buffer().selection().head, at);
        assert_eq!(
            e.history().undo_len(),
            2,
            "Enter 与 Backspace 各是一笔编辑：{prefix:?}"
        );

        e.undo();
        assert_eq!(
            e.buffer().text(),
            format!("{prefix}\n\n下文"),
            "undo Backspace：{prefix:?}"
        );
        e.redo();
        assert_eq!(e.buffer().text(), text, "redo Backspace：{prefix:?}");
        e.undo();
        assert_eq!(
            e.buffer().text(),
            format!("{prefix}\n\n下文"),
            "undo Backspace：{prefix:?}"
        );
        e.undo();
        assert_eq!(e.buffer().text(), text, "undo Enter：{prefix:?}");
        e.redo();
        e.redo();
        assert_eq!(
            e.buffer().text(),
            text,
            "redo Enter 与 Backspace：{prefix:?}"
        );
    }
}

#[test]
fn whitespace_only_row_boundary_deletes_preserve_other_whitespace() {
    for whitespace in [" ", "  ", "\t", " \t "] {
        let prefix = "上文\n\n";
        let text = format!("{prefix}{whitespace}\n\n下文");
        assert_one_newline_and_history(&text, prefix.len(), false, false);
        assert_one_newline_and_history(&text, prefix.len() + whitespace.len(), true, false);
    }
}

#[test]
fn blank_rows_before_late_ordered_lists_delete_exactly_one_lf() {
    for text in ["上文\n\n3. 下文", "上文\n\n23) 下文", "上文\n\n\n3. 下文"] {
        let caret = text.find("\n\n").unwrap() + 1;
        assert_one_newline_and_history(text, caret, false, false);
        assert_one_newline_and_history(text, caret, true, false);
    }
}

#[test]
fn blank_rows_before_structural_blocks_delete_without_arming_or_removing_the_block() {
    for (name, block) in STRUCTURAL_BLOCKS {
        let prefix = "上文\n";
        let text = format!("{prefix}\n\n{block}\n\n下文");
        for row in 0..2 {
            let caret = prefix.len() + row;
            assert_one_newline_and_history(&text, caret, false, false);
            assert_one_newline_and_history(&text, caret, true, false);
        }
        let mut engine = open(&text, prefix.len());
        for expected in [
            format!("{prefix}\n{block}\n\n下文"),
            format!("{prefix}{block}\n\n下文"),
        ] {
            engine.delete_forward();
            assert_eq!(
                engine.buffer().text(),
                expected,
                "结构块之前只逐行删除：{name}"
            );
        }
    }
}

#[test]
fn blank_row_deletion_preserves_table_and_following_paragraph() {
    let text = format!("{TABLE}\n\n\n下文");
    let first_blank = TABLE.len() + 1;
    let mut backspace = open(&text, first_blank);
    backspace.backspace();
    assert_eq!(backspace.buffer().text(), format!("{TABLE}\n\n下文"));
    assert_eq!(backspace.parsed().blocks.len(), 2);
    assert!(matches!(
        backspace.parsed().blocks[0],
        antheia_md::Block::Table(..)
    ));
    assert!(matches!(
        backspace.parsed().blocks[1],
        antheia_md::Block::Paragraph(..)
    ));

    let mut delete_forward = open(&text, first_blank);
    delete_forward.delete_forward();
    assert_eq!(delete_forward.buffer().text(), format!("{TABLE}\n\n下文"));
    assert_eq!(delete_forward.parsed().blocks.len(), 2);
    assert!(matches!(
        delete_forward.parsed().blocks[0],
        antheia_md::Block::Table(..)
    ));
    assert!(matches!(
        delete_forward.parsed().blocks[1],
        antheia_md::Block::Paragraph(..)
    ));
    assert_eq!(
        **delete_forward.parsed(),
        crate::parse::full(delete_forward.buffer())
    );
}

#[test]
fn deleting_the_last_blank_row_reparses_table_from_remaining_source() {
    let text = format!("{TABLE}\n\n下文");
    let blank = TABLE.len() + 1;
    assert_one_newline_and_history(&text, blank, false, false);
    assert_one_newline_and_history(&text, blank, true, false);
}

#[test]
fn blank_rows_after_structural_blocks_delete_without_arming_or_removing_the_block() {
    for (name, block) in STRUCTURAL_BLOCKS {
        let prefix = format!("上文\n\n{block}\n");
        let text = format!("{prefix}\n\n下文");
        for row in 0..2 {
            let caret = prefix.len() + row;
            assert_one_newline_and_history(&text, caret, false, false);
            assert_one_newline_and_history(&text, caret, true, false);
        }
        let mut engine = open(&text, prefix.len() + 1);
        for expected in [format!("{prefix}\n下文"), format!("{prefix}下文")] {
            engine.backspace();
            assert_eq!(
                engine.buffer().text(),
                expected,
                "结构块之后只逐行删除：{name}"
            );
        }
    }
}

#[test]
fn whitespace_only_rows_next_to_structural_blocks_delete_only_the_target_lf() {
    for (_, block) in STRUCTURAL_BLOCKS {
        for whitespace in ["  ", "\t"] {
            let before_prefix = "上文\n\n";
            let before = format!("{before_prefix}{whitespace}\n{block}\n\n下文");
            assert_one_newline_and_history(
                &before,
                before_prefix.len() + whitespace.len(),
                true,
                false,
            );
            let after_prefix = format!("上文\n\n{block}\n");
            let after = format!("{after_prefix}{whitespace}\n\n下文");
            assert_one_newline_and_history(&after, after_prefix.len(), false, false);
        }
    }
}

#[test]
fn source_mode_deletes_one_lf_at_paragraph_boundaries() {
    let text = "上文\n\n下文";
    assert_one_newline_and_history(text, "上文\n\n".len(), false, true);
    assert_one_newline_and_history(text, "上文\n\n".len(), false, false);
    assert_one_newline_and_history(text, "上文".len(), true, true);
    for whitespace in [" ", "\t"] {
        let text = format!("上文\n{whitespace}\n下文");
        assert_one_newline_and_history(&text, "上文\n".len() + whitespace.len() + 1, false, true);
        assert_one_newline_and_history(&text, "上文".len(), true, true);
    }
}

#[test]
fn backspace_at_the_start_of_a_paragraph_removes_one_blank_separator_at_a_time() {
    let text = "甲乙\n\n丙丁";
    let first_caret = "甲乙\n\n".len();
    for source in [false, true] {
        let mut engine = open(text, first_caret);
        engine.source = source;

        engine.backspace();

        assert_eq!(engine.buffer().text(), "甲乙\n丙丁", "source={source}");
        assert_eq!(
            engine.buffer().selection().head,
            "甲乙\n".len(),
            "source={source}"
        );
        assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));
        engine.backspace();
        assert_eq!(engine.buffer().text(), "甲乙丙丁", "source={source}");
        assert_eq!(
            engine.buffer().selection().head,
            "甲乙".len(),
            "source={source}"
        );

        engine.undo();
        assert_eq!(
            engine.buffer().text(),
            text,
            "adjacent Backspaces share the existing undo group, source={source}"
        );
        assert_eq!(
            engine.buffer().selection().head,
            first_caret,
            "source={source}"
        );
        engine.redo();
        assert_eq!(engine.buffer().text(), "甲乙丙丁", "source={source}");
    }
}

#[test]
fn backspace_at_a_paragraph_start_removes_only_the_preceding_newline() {
    let text = "上文\n\n下文\n3. 后续";
    let caret = "上文\n\n".len();
    for source in [false, true] {
        let mut engine = open(text, caret);
        engine.source = source;

        engine.backspace();

        assert_eq!(
            engine.buffer().text(),
            "上文\n下文\n3. 后续",
            "source={source}"
        );
        assert_eq!(
            engine.buffer().selection().head,
            "上文\n".len(),
            "source={source}"
        );
        assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));
    }
}

#[test]
fn each_separate_blank_line_deletion_keeps_its_own_undo_step() {
    let text = "上文\n\n\n下文";
    let mut engine = open(text, "上文\n\n\n".len());
    engine.backspace();
    engine.history().seal();
    engine.backspace();

    assert_eq!(engine.buffer().text(), "上文\n下文");
    engine.undo();
    assert_eq!(engine.buffer().text(), "上文\n\n下文");
    engine.undo();
    assert_eq!(engine.buffer().text(), text);
    engine.redo();
    engine.redo();
    assert_eq!(engine.buffer().text(), "上文\n下文");
}

#[test]
fn blank_row_deletion_preserves_structural_block_internal_boundaries() {
    for (marked, forward) in [
        ("```\n‸code\n```", false),
        ("```\ncode‸\n```", true),
        ("$$\n‸x^2\n$$", false),
        ("$$\nx^2‸\n$$", true),
        ("| a | b |\n|---|---|\n| ‸c | d |", false),
        ("‸<div>\n内容\n</div>", false),
        ("<div>\n内容\n</div>‸", true),
        ("‸***", false),
        ("***‸", true),
    ] {
        let mut engine = at(marked);
        let original = engine.buffer().text();
        if forward {
            engine.delete_forward();
        } else {
            engine.backspace();
        }
        assert_eq!(engine.buffer().text(), original, "保留块内边界：{marked:?}");
        assert_eq!(**engine.parsed(), crate::parse::full(engine.buffer()));
    }
}
