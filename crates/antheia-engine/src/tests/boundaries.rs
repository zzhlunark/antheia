//! 结构块的边界：代码块、表格、分隔线。块内删不出边界，块外两步删整块，空块一步删。

use super::*;

const TABLE: &str = "| a | b |\n|---|---|\n| c | d |";

fn bs(e: &mut Engine) {
    e.backspace();
    relayout(e);
}

fn del(e: &mut Engine) {
    e.delete_forward();
    relayout(e);
}

#[test]
fn table_backspace_cannot_cross_boundary() {
    let mut e = at(&format!("上文\n\n{}", TABLE.replace("| c", "| ‸c")));
    bs(&mut e);
    assert_eq!(e.buffer().text(), format!("上文\n\n{TABLE}"));
}

#[test]
fn table_backspace_two_step() {
    let mut e = at(&format!("上文\n\n{TABLE}\n\n‸下文"));
    bs(&mut e);
    assert_eq!(
        shown(&e),
        format!("上文\n\n{}\n\n下文", TABLE.replace("d |", "d‸ |")),
        "第一下只停到表格末格"
    );
    assert!(
        e.doomed_rows().is_some_and(|(_, rows)| rows == (0..2)),
        "整张表画上要删的外框"
    );
    bs(&mut e);
    assert_eq!(
        shown(&e),
        "上文\n\n‸下文",
        "第二下删掉整张表，下文不并进别的块"
    );
}

#[test]
fn table_delete_two_step() {
    let mut e = at(&format!("上文‸\n\n{TABLE}\n\n下文"));
    del(&mut e);
    assert_eq!(
        shown(&e),
        format!("上文\n\n{}\n\n下文", TABLE.replacen("| a", "| ‸a", 1))
    );
    del(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
}

#[test]
fn armed_block_disarms_on_other_keys() {
    let mut e = at(&format!("上文\n\n{TABLE}\n\n‸下文"));
    bs(&mut e);
    e.insert_text("x");
    relayout(&mut e);
    assert!(
        e.buffer().text().contains("| c | dx |"),
        "上膛后打字就是在末格里打字"
    );
    bs(&mut e);
    assert!(
        e.buffer().text().contains("| c | d |"),
        "再退格只删刚打的字"
    );
}

#[test]
fn paragraph_never_merges_into_table() {
    let text = format!("{TABLE}\n\n下文");
    let mut e = at(&format!("{TABLE}\n\n‸下文"));
    bs(&mut e);
    assert_eq!(e.buffer().text(), text);
    assert_eq!(e.parsed().blocks.len(), 2, "{:?}", e.parsed().blocks);
    assert!(matches!(e.parsed().blocks[0], antheia_md::Block::Table(..)));
    assert!(matches!(
        e.parsed().blocks[1],
        antheia_md::Block::Paragraph(..)
    ));
    assert!(e.doomed_rows().is_some_and(|(_, rows)| rows == (0..2)));

    bs(&mut e);
    assert_eq!(shown(&e), "‸下文");
    assert_eq!(e.parsed().blocks.len(), 1);
    assert!(matches!(
        e.parsed().blocks[0],
        antheia_md::Block::Paragraph(..)
    ));
    assert_eq!(**e.parsed(), crate::parse::full(e.buffer()));
}

#[test]
fn empty_table_delete_once() {
    let mut e = at("上文\n\n|  |  |\n|---|---|\n|  |  |\n\n‸下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
}

#[test]
fn caret_enters_table_in_a_cell() {
    let mut e = at(&format!("上文‸\n{TABLE}"));
    e.move_horizontal(true, Step::Char, false);
    e.insert_text("z");
    assert!(
        e.buffer().text().contains("| za | b |"),
        "{:?}",
        e.buffer().text()
    );
}

#[test]
fn typed_pipe_in_cell_is_escaped() {
    let mut e = at(&TABLE.replace("d |", "d‸ |"));
    e.type_text("|", Typing::default());
    assert!(e.buffer().text().ends_with("| c | d\\| |"));
}

#[test]
fn code_block_backspace_cannot_cross_fence() {
    let mut e = at("```\n‸code\n```");
    bs(&mut e);
    assert_eq!(shown(&e), "```\n‸code\n```");
    let mut e = at("```\ncode‸\n```");
    del(&mut e);
    assert_eq!(shown(&e), "```\ncode‸\n```");
}

#[test]
fn code_block_two_step_from_outside() {
    let mut e = at("上文\n\n```\ncode\n```\n\n‸下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n```\ncode‸\n```\n\n下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
    let mut e = at("上文‸\n```\ncode\n```");
    del(&mut e);
    assert_eq!(shown(&e), "上文\n```\n‸code\n```");
    del(&mut e);
    assert_eq!(shown(&e), "上文‸");
}

#[test]
fn empty_code_block_delete_once() {
    let mut e = at("上文\n\n```\n‸\n```\n\n下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
}

#[test]
fn horizontal_rule_two_step_delete() {
    let mut e = at("上文\n\n---\n\n‸下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n---‸\n\n下文");
    bs(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
    let mut e = at("上文‸\n\n---\n\n下文");
    del(&mut e);
    del(&mut e);
    assert_eq!(shown(&e), "上文\n\n‸下文");
}

#[test]
fn horizontal_rule_is_an_independent_keyboard_line() {
    let text = "上文\n\n---\n\n下文";
    let start = "上文\n\n".len();
    let mut e = open(text, "上文".len());
    e.move_horizontal(true, Step::Char, false);
    e.move_horizontal(true, Step::Char, false);
    assert_eq!(e.buffer().selection().head, start);
    e.move_horizontal(true, Step::Char, false);
    assert_eq!(e.buffer().selection().head, start + 1);

    let mut upward = at("上文\n\n---\n\n下文‸");
    upward.move_vertical(false, false, None);
    assert_eq!(
        upward.buffer().line_of(upward.buffer().selection().head),
        upward.buffer().line_of(start) + 1,
        "从下文先到分隔线后的真实空行"
    );
    upward.move_vertical(false, false, None);
    assert_eq!(
        upward.buffer().line_of(upward.buffer().selection().head),
        upward.buffer().line_of(start),
        "再向上到达分隔线"
    );

    let mut e = at("上文‸\n\n---\n\n下文");
    let rule_line = e.buffer().line_of(start);
    let mut goal = None;
    for _ in 0..8 {
        goal = e.move_vertical(true, false, goal);
        if e.buffer().line_of(e.buffer().selection().head) == rule_line {
            break;
        }
    }
    assert_eq!(e.buffer().line_of(e.buffer().selection().head), rule_line);
    e.backspace();
    relayout(&mut e);
    assert!(
        e.buffer().text().contains("---"),
        "第一下从规则行首不会误删相邻段落"
    );
    assert!(e.buffer().selection().head >= start && e.buffer().selection().head <= start + 3);
    e.backspace();
    relayout(&mut e);
    assert!(
        !e.buffer().text().contains("---"),
        "第二下从规则行删除分隔线：{:?}",
        shown(&e)
    );
}

#[test]
fn vertical_navigation_to_inline_math_row_keeps_text_column() {
    let text = "$x$ abcdefghijklmnopqrstuvwxyz  \n1234567890";
    let mut e = open(text, text.len() - 1);
    e.move_vertical(false, false, None);
    let head = e.buffer().selection().head;
    assert!(
        head > text.find("$x$").unwrap() + 3,
        "行内公式的 spot 不应覆盖文字行导航：{head}"
    );
}

#[test]
fn source_mode_has_no_walls() {
    let mut e = at("```\n‸code\n```");
    e.source = true;
    bs(&mut e);
    assert_eq!(e.buffer().text(), "```code\n```");
}

#[test]
fn typing_on_rule_shows_its_source() {
    let mut e = at("上文\n\n---‸\n\n下文");
    e.type_text("x", Typing::default());
    assert_eq!(
        shown(&e),
        "上文\n\n---x‸\n\n下文",
        "照常输入，分隔线变回普通文字"
    );
}

#[test]
fn indented_code_is_a_wall() {
    let mut e = at("> 引用\n>\n>     代码‸\n> - 项");
    del(&mut e);
    assert_eq!(
        e.buffer().text(),
        "> 引用\n>\n>     代码\n> - 项",
        "下一行不会并进代码块"
    );
}
