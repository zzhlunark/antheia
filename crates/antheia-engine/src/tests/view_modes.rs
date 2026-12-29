//! 四种视图的段落与空行一致性：编辑视图（光标块之外）、阅读视图、分栏预览（增量同步）、
//! 源码视图对同一篇源文给出一致的块位置与空行。

use super::*;
use text::{Edit, EditKind, Transaction};

const DOC: &str = "# 标题\n\n第一段第一行\n第一段软换行\n\n\n第二段\n\n- 列表一\n- 列表二\n\n> 引用\n\n---\n\n~~~\n代码\n~~~\n\n末段\n\n";

/// 块的位置与高度、空行的位置与高度、总高。
fn geometry(e: &Engine) -> (Vec<(f32, f32)>, Vec<(usize, f32, f32)>, f32) {
    let laid = e.laid().unwrap();
    let blocks = laid.tops.iter().zip(&laid.blocks).map(|(t, (_, b))| (*t, b.height)).collect();
    let blanks = laid.blank_rows.iter().map(|r| (r.at, r.y, r.height)).collect();
    (blocks, blanks, laid.height)
}

fn reading(text: &str) -> Engine {
    let mut e = Engine::new(text, None);
    e.live = false;
    e.readonly = true;
    relayout(&mut e);
    e
}

#[test]
fn split_preview_after_edits_matches_a_fresh_reading_layout() {
    // 分栏预览随编辑增量重解析、按块复用排版；结果必须与重新打开的阅读视图一致。
    let mut preview = reading(DOC);
    let mut text = DOC.to_string();
    // 位置每步在当前文本里重新找：前面的编辑会挪动后面的偏移。
    let edits: Vec<(&str, usize, usize, &str)> = vec![
        ("第一段软换行", 0, 0, "\n"),
        ("第二段", 0, 0, "\n"),
        ("\n\n\n第二段", 0, 1, ""),
        ("末段", "末段".len(), 0, "\n\n追加"),
        ("- 列表二", 0, 0, "\n"),
        ("\n---", 0, 1, ""),
    ];
    for (needle, shift, del, ins) in edits {
        let found = text.find(needle).expect("编辑位置存在");
        let at = found + shift;
        text.replace_range(at..at + del, ins);
        preview.readonly = false;
        preview.apply(Transaction::single(Edit::replace(at..at + del, ins.to_string())), EditKind::Other);
        preview.readonly = true;
        relayout(&mut preview);
        assert_eq!(preview.buffer().text(), text);
        assert_eq!(geometry(&preview), geometry(&reading(&text)), "编辑后：{text:?}");
    }
}

#[test]
fn edit_view_matches_reading_view_outside_the_caret_block() {
    // 光标所在块显示原文，其余块与阅读视图逐块同高，空行同位置、同高。
    let caret = DOC.find("第二段").unwrap();
    let edit = open(DOC, caret);
    let read = reading(DOC);
    let (eb, eblank, _) = geometry(&edit);
    let (rb, rblank, _) = geometry(&read);
    assert_eq!(eb.len(), rb.len());
    let live = edit.laid().unwrap().live.as_ref().map(|(l, _)| l.block).expect("光标块按原文排");
    let shift = eb[live].1 - rb[live].1;
    for i in 0..eb.len() {
        if i == live {
            continue;
        }
        assert_eq!(eb[i].1, rb[i].1, "第 {i} 块高度");
        let expected = if i > live { rb[i].0 + shift } else { rb[i].0 };
        assert!((eb[i].0 - expected).abs() < 0.01, "第 {i} 块位置");
    }
    assert_eq!(eblank.len(), rblank.len(), "空行数");
    for (e, r) in eblank.iter().zip(&rblank) {
        assert_eq!((e.0, e.2), (r.0, r.2), "空行源文位置与行高");
    }
}

#[test]
fn soft_line_break_keeps_two_rows_in_every_view() {
    // 段内软换行：编辑、阅读、源码视图都显示为相邻两行，中间没有空白段落。
    let doc = "上一行\n下一行\n\n后文";
    let one = "上一行下一行\n\n后文";
    let line = |text: &str, live: bool| {
        let mut e = Engine::new(text, None);
        e.live = live;
        e.readonly = !live;
        e.set_selection(text::Selection::caret(text.len()));
        relayout(&mut e);
        e.laid().unwrap().blocks[0].1.height
    };
    for live in [true, false] {
        let (two, single) = (line(doc, live), line(one, live));
        assert!((two - single * 2.0).abs() < 0.01, "live={live}: 两行 {two}，一行 {single}");
    }
}
