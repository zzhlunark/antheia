//! 超过 500 行：本模块集中定义编辑命令及其键盘行为与光标移动语义。
//! 超过 500 行：本模块集中定义编辑命令及其键盘行为与光标移动语义。
//! 来自 `antheia_md::enter`，与排版无关、只读光标附近几行，输入再快结果也正确。

use antheia_md::enter;
use antheia_text::{Edit, EditKind, Selection, Transaction};

use crate::Engine;

/// 光标横向移动的单位。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// 一个字符。
    Char,
    /// 一个词（Ctrl + ←/→）。
    Word,
    /// 到行首 / 行尾（Home / End）。
    Line,
}

impl Engine {
    pub(crate) fn insert_pending_paragraph(
        &mut self,
        text: &str,
        caret_offset: usize,
    ) -> Option<std::ops::Range<usize>> {
        let sel = self.buffer().selection();
        let pending = self
            .pending_paragraph
            .filter(|p| !self.source && sel.is_empty() && sel.head == p.caret)?;
        if text.is_empty() {
            return None;
        }
        let line = self.buffer().line_of(pending.start);
        let prefix =
            if pending.start > 0 && line > 0 && !self.line_text_at(line - 1).trim().is_empty() {
                "\n"
            } else {
                ""
            };
        let body = format!("{prefix}{text}{}", pending.trailing);
        let tx = Transaction::single(Edit::replace(
            pending.start..pending.start + pending.inserted_len,
            body,
        ))
        .with_selection(Selection::caret(
            pending.start + prefix.len() + caret_offset.min(text.len()),
        ));
        self.apply(tx, EditKind::Type)?;
        Some(pending.start + prefix.len()..pending.start + prefix.len() + text.len())
    }

    pub(crate) fn line_text_at(&self, line: usize) -> String {
        self.buffer()
            .slice(self.buffer().line_range(line))
            .into_owned()
    }

    /// 光标所在行：行首、行尾（不含换行）。
    fn line_bounds(&self, at: usize) -> (usize, usize) {
        let r = self.buffer().line_range(self.buffer().line_of(at));
        (r.start, r.end)
    }

    /// 输入文字（替换选区）。在行首标记后输入空格时套用全角简写（`》 ` → `> `）。
    pub fn insert_text(&mut self, text: &str) {
        let sel = self.buffer().selection();
        if !text.is_empty() && self.insert_pending_paragraph(text, text.len()).is_some() {
            return;
        }
        if text == " " && sel.is_empty() {
            let (ls, le) = self.line_bounds(sel.head);
            let before = self.buffer().slice(ls..sel.head).into_owned();
            let after = self.buffer().slice(sel.head..le).into_owned();
            if let Some(e) = enter::shorthand(&before, &after) {
                self.apply_rule(sel.head, e);
                return;
            }
        }
        if self.type_into_phantom(text).is_some() {
            return;
        }
        let range = sel.range();
        if text.is_empty() && self.cut_table_selection(range.clone()) {
            return;
        }
        let caret = range.start + text.len();
        let tx =
            Transaction::single(Edit::replace(range, text)).with_selection(Selection::caret(caret));
        self.apply(tx, EditKind::Type);
    }

    /// 回车：正文里续列表、空项退一层；Shift+Enter 为段内换行。
    pub fn enter(&mut self, shift: bool) {
        if self
            .phantom
            .is_some_and(|p| self.buffer().selection().head == p)
        {
            return;
        }
        let selection = self.buffer().selection();
        if !selection.is_empty() {
            self.insert_text("");
        }

        let at = self.buffer().selection().head;
        let (line_start, line_end) = self.line_bounds(at);
        let before = self.buffer().slice(line_start..at).into_owned();
        let after = self.buffer().slice(at..line_end).into_owned();
        let leaf = self.live_leaf();
        let paragraph = !self.source
            && leaf.as_ref().is_some_and(|leaf| {
                matches!(
                    self.parsed().blocks[leaf.block],
                    antheia_md::Block::Paragraph(..) | antheia_md::Block::Heading(..)
                )
            });

        if shift {
            if self.source {
                return self.insert_plain("\n");
            }
            if self.table_line_break() {
                return;
            }
            let framed = crate::stops::frame_len(&before);
            if framed > 0
                && framed == before.len()
                && crate::joins::list_item(before.trim_start_matches(['>', ' ', '\t']))
            {
                return;
            }
            return self.insert_plain(&enter::line_break(&before));
        }
        if self.table_step(antheia_md::cells::Step::Down) {
            return;
        }

        let line = self.buffer().line_of(at);
        let next = (line + 1 < self.buffer().line_count()).then(|| {
            self.buffer()
                .slice(self.buffer().line_range(line + 1))
                .into_owned()
        });
        let above: Vec<String> = (0..line)
            .rev()
            .take(200)
            .map(|row| self.line_text_at(row))
            .collect();
        let rule = leaf.as_ref().is_some_and(|leaf| {
            !leaf.prose && matches!(self.parsed().blocks[leaf.block], antheia_md::Block::Rule(_))
        });
        if !self.source && rule && after.is_empty() {
            let next_is_blank = next.as_deref().is_some_and(|text| text.trim().is_empty());
            let text = if at < self.buffer().len() && next_is_blank {
                "\n"
            } else {
                "\n\n"
            };
            let caret = at + 2;
            let tx =
                Transaction::single(Edit::insert(at, text)).with_selection(Selection::caret(caret));
            self.apply(tx, EditKind::Other);
            return;
        }
        if !self.source && before.is_empty() && at == line_start && line > 0 {
            let previous_start = self.buffer().line_range(line - 1).start;
            let previous_block = self
                .parsed()
                .ranges
                .iter()
                .rposition(|range| range.start <= previous_start && previous_start < range.end);
            if previous_block.is_some_and(|index| {
                self.parsed().ranges[index].end <= at
                    && matches!(
                    self.parsed().blocks[index],
                        antheia_md::Block::Rule(_)
                            | antheia_md::Block::Code { .. }
                            | antheia_md::Block::Math(..)
                            | antheia_md::Block::Table(..)
                )
            }) {
                self.start_paragraph(at, at, "\n\n");
                return;
            }
        }
        if leaf.as_ref().is_some_and(|leaf| !leaf.prose) {
            return self.insert_plain("\n");
        }

        let split = !before.starts_with([' ', '\t', '>'])
            && crate::joins::bare_item(&format!("{before}{after}"))
            && next.as_deref().is_some_and(crate::joins::list_item);
        if split {
            return self.split_list_at(line_start..line_end);
        }

        if paragraph {
            let first_content = leaf.as_ref().is_some_and(|leaf| at == leaf.leaf.start);
            let heading_prefix = leaf.as_ref().is_some_and(|leaf| {
                matches!(
                    self.parsed().blocks[leaf.block],
                    antheia_md::Block::Heading(..)
                )
            }) && before.trim_start_matches('#').trim().is_empty()
                && before.starts_with('#');
            if first_content || heading_prefix || before.is_empty() && !after.is_empty() {
                let trailing = if first_content || heading_prefix {
                    "\n\n"
                } else {
                    "\n"
                };
                self.start_paragraph(line_start, at, trailing);
                return;
            }
            if at < self.buffer().len() && self.buffer().slice(at..at + 1) == "\n" {
                let tx = Transaction::single(Edit::replace(at..at + 1, "\n\n"))
                    .with_selection(Selection::caret(at + 1));
                self.apply(tx, EditKind::Other);
                return;
            }
            return self.insert_plain("\n");
        }

        if !self.source
            && self
                .buffer()
                .slice(self.buffer().line_range(line))
                .trim()
                .is_empty()
        {
            return self.insert_plain("\n");
        }

        let edit = enter::enter(
            &before,
            &after,
            next.as_deref(),
            above.iter().map(String::as_str),
        );
        if self.source && edit.text == "\n\n" {
            self.insert_plain("\n");
        } else {
            self.apply_rule(at, edit);
        }
    }
    /// 退格：光标紧跟块标记时去掉标记，否则删前一个字符（或选区）。
    pub fn backspace(&mut self) {
        let sel = self.buffer().selection();
        if !sel.is_empty() {
            return self.delete_range(sel.range());
        }
        if let Some(pending) = self.pending_paragraph.filter(|p| p.caret == sel.head) {
            let end = (pending.start + pending.inserted_len).min(self.buffer().len());
            let tx = Transaction::single(Edit::delete(pending.start..end)).with_selection(
                Selection::caret(pending.original_caret.min(self.buffer().len())),
            );
            self.apply(tx, EditKind::Delete);
            return;
        }
        if self.backspace_phantom() || self.delete_blank_line_break(false) {
            return;
        }
        if self.wall_backspace() || self.table_guard(false) {
            return;
        }
        let at = sel.head;
        if self.live && !self.source {
            let buffer = self.buffer();
            let line_no = buffer.line_of(at);
            let line = buffer.line_range(line_no);
            let previous_is_blank = line_no > 0 && self.line_text_at(line_no - 1).trim().is_empty();
            let paragraph = self.live_leaf().is_none_or(|leaf| leaf.prose);
            if at == line.start && previous_is_blank && paragraph {
                let newline = line.start - 1..line.start;
                self.apply(
                    Transaction::single(Edit::delete(newline.clone()))
                        .with_selection(Selection::caret(newline.start)),
                    EditKind::Delete,
                );
                return;
            }
        }
        if at > 0 && self.empty_to_phantom(self.buffer().prev_char(at)..at) {
            return;
        }
        if self.join_backward(at) {
            return;
        }
        let (ls, _) = self.line_bounds(at);
        let before = self.buffer().slice(ls..at).into_owned();
        if let Some(mut e) = enter::backspace(&before) {
            // 去掉引用标记后，这一行会被上一行的引用「懒续行」吞回引用里（看起来标记又回来了）：
            // 改为另起一段。
            let line = self.buffer().line_of(at);
            let prev_quoted = line > 0 && {
                let prev = self
                    .buffer()
                    .slice(self.buffer().line_range(line - 1))
                    .into_owned();
                prev.trim_start().starts_with('>')
                    && !prev.trim_start().trim_start_matches(['>', ' ']).is_empty()
            };
            let quote_only = before.trim_start().starts_with('>')
                && !before.trim_start().starts_with("> -")
                && e.text.trim().is_empty();
            if prev_quoted
                && quote_only
                && !before
                    .trim_start()
                    .trim_start_matches('>')
                    .trim_start()
                    .starts_with('>')
            {
                e.text = "\n".into();
            }
            // 列表第一项去掉记号：成为列表前面的一个段落。不留缩进；下面紧跟的各项和它隔一个空行，
            // 免得被当成段落的续行吃进去、露出序号原文。
            let first = line == 0 || self.line_text_at(line - 1).trim().is_empty();
            if first
                && !e.text.is_empty()
                && e.text.trim().is_empty()
                && !before.starts_with([' ', '\t', '>'])
            {
                let next =
                    (line + 1 < self.buffer().line_count()).then(|| self.line_text_at(line + 1));
                let start = at - e.before;
                let mut edits = vec![Edit::delete(start..at)];
                if next.as_deref().is_some_and(crate::joins::list_item) {
                    edits.push(Edit::insert(self.buffer().line_range(line).end, "\n"));
                }
                let tx = Transaction::new(edits).with_selection(Selection::caret(start));
                self.apply(tx, EditKind::Other);
                return;
            }
            return self.apply_rule(at, e);
        }
        if self.delete_across_atoms(false) {
            return;
        }
        if at > 0 {
            let mut prev = self.buffer().prev_char(at);
            // 紧跟在外框（序号、`>`、缩进）后面：外框不是字，连同换行一起去掉，和上一行接起来。
            let (ls, _) = self.line_bounds(at);
            if self.live
                && !self.source
                && ls > 0
                && at > ls
                && at == ls + crate::stops::frame_len(&before)
                && self.live_leaf().is_none_or(|l| l.prose)
            {
                prev = ls - 1;
            }
            self.delete_keeping_lists(prev..at, prev);
        }
    }

    /// 向后删除。
    pub fn delete_forward(&mut self) {
        let sel = self.buffer().selection();
        if !sel.is_empty() {
            return self.delete_range(sel.range());
        }
        let next = self.buffer().next_char(sel.head);
        if self.delete_phantom()
            || self.delete_blank_line_break(true)
            || next > sel.head && self.empty_to_phantom(sel.head..next)
        {
            return;
        }
        if self.wall_delete()
            || self.table_guard(true)
            || self.join_forward(sel.head)
            || self.delete_across_atoms(true)
        {
            return;
        }
        let mut next = self.buffer().next_char(sel.head);
        // 删的是换行、下一行有外框（序号、`>`）：外框跟着换行一起去掉，不留成正文里的字。
        let newline = self.live && !self.source && self.buffer().slice(sel.head..next) == "\n";
        if newline {
            // 分隔线、围栏这类行不和别的行接在一起。
            let no = self.buffer().line_of(sel.head);
            if crate::joins::hard(&self.line_text_at(no))
                || crate::joins::hard(&self.line_text_at(no + 1))
            {
                return;
            }
        }
        if newline && self.live_leaf().is_none_or(|l| l.prose) {
            let line = self.line_text_at(self.buffer().line_of(next));
            next += crate::stops::frame_len(&line);
        }
        if next > sel.head {
            self.delete_keeping_lists(sel.head..next, sel.head);
        }
    }

    /// 横向移动光标；`extend` 为扩展选区。
    pub fn move_horizontal(&mut self, forward: bool, step: Step, extend: bool) {
        let sel = self.buffer().selection();
        let b = self.buffer();
        let head = if !extend && !sel.is_empty() && step == Step::Char {
            if forward { sel.end() } else { sel.start() }
        } else if let Some(at) = self.table_move(sel.head, forward, step) {
            at
        } else {
            match step {
                Step::Char => self.step_over_atoms(sel.head, forward),
                Step::Word => word_edge(&b.slice(0..b.len()), sel.head, forward),
                Step::Line => self.line_edge(sel.head, forward),
            }
        };
        let anchor = if extend { sel.anchor } else { head };
        self.set_selection(Selection::new(anchor, head));
    }

    /// 上下移动一行（按显示行，跨块时进入上 / 下一块的末行 / 首行）。`goal_x` 是纵向移动的目标列，
    /// 返回新的目标列。文末是表格、代码块、标题等时继续向下，在其后新建空段落。
    pub fn move_vertical(&mut self, down: bool, extend: bool, goal_x: Option<f32>) -> Option<f32> {
        let sel = self.buffer().selection();
        let laid = self.laid()?;
        let (x, y, h) = laid.point_of(sel.head)?;
        let goal = goal_x.unwrap_or(x);
        let lines = laid.lines_with_sources();
        let here = lines
            .iter()
            .position(|&(top, bottom, _, _)| y + h * 0.5 >= top && y + h * 0.5 <= bottom)
            .or_else(|| {
                lines
                    .iter()
                    .enumerate()
                    .min_by(|a, b| (a.1.0 - y).abs().total_cmp(&(b.1.0 - y).abs()))
                    .map(|(i, _)| i)
        })?;
        // 逐行找下一处能放光标的行（图表里的标签行点不进去，跳过）。
        let mut found = None;
        let mut k = here;
        loop {
            k = if down {
                k + 1
            } else {
                match k.checked_sub(1) {
                    Some(k) => k,
                    None => break,
                }
            };
            let Some(&(top, bottom, _, spot_source)) = lines.get(k) else {
                break;
            };
            if let Some(at) =
                spot_source.or_else(|| laid.hit(goal, (top + bottom) / 2.0).and_then(|h| h.source))
                && at != sel.head
            {
                found = Some(at);
                break;
            }
        }
        let head = match found {
            Some(at) => at,
            None if down => {
                let len = self.buffer().len();
                let tail = self
                    .buffer()
                    .slice(self.buffer().line_range(self.buffer().line_of(len)))
                    .into_owned();
                let block_end = laid
                    .block_of(sel.head)
                    .is_some_and(|b| b + 1 == laid.blocks.len());
                // 停在文末的非正文块里出不去：在后面补一个空段落。
                if block_end && !extend && !self.live_leaf().is_none_or(|l| l.prose)
                    || block_end && !extend && tail.starts_with('#')
                {
                    let tx = antheia_text::Transaction::single(Edit::insert(len, "\n\n"))
                        .with_selection(Selection::caret(len + 2));
                    self.apply(tx, antheia_text::EditKind::Other);
                    return Some(goal);
                }
                len
            }
            None => 0,
        };
        let anchor = if extend { sel.anchor } else { head };
        self.set_selection(Selection::new(anchor, head));
        Some(goal)
    }

    /// 全选。
    pub fn select_all(&mut self) {
        let len = self.buffer().len();
        self.set_selection(Selection::new(0, len));
    }

    /// 块首回车先插入可见新行，首字输入时再补齐段落分隔。
    fn start_paragraph(&mut self, start: usize, original_caret: usize, trailing: &'static str) {
        let caret = start + 1;
        let tx =
            Transaction::single(Edit::insert(start, "\n")).with_selection(Selection::caret(caret));
        if self.apply(tx, EditKind::Other).is_some() {
            self.pending_paragraph = Some(crate::engine::PendingParagraph {
                start,
                caret,
                inserted_len: 1,
                original_caret,
                trailing,
            });
        }
    }

    fn insert_plain(&mut self, text: &str) {
        let at = self.buffer().selection().head;
        let tx = Transaction::single(Edit::insert(at, text))
            .with_selection(Selection::caret(at + text.len()));
        self.apply(tx, EditKind::Other);
    }

    fn delete_range(&mut self, range: std::ops::Range<usize>) {
        if self.cut_table_selection(range.clone()) || self.empty_to_phantom(range.clone()) {
            return;
        }
        self.delete_keeping_lists(range.clone(), range.start);
    }

    /// 真实空白行优先逐行删除，不触发相邻结构块的两步删除。
    fn delete_blank_line_break(&mut self, forward: bool) -> bool {
        if !self.live || self.source {
            return false;
        }
        let b = self.buffer();
        let at = b.selection().head;
        let line = b.line_range(b.line_of(at));
        if !b.slice(line.clone()).trim().is_empty() || !self.is_stop(at) {
            return false;
        }
        if self.parsed().leaves.iter().any(|leaf| {
            !leaf.prose && leaf.range.start <= line.start && line.start < leaf.range.end
        }) {
            return false;
        }
        let range = if forward && at == line.end && at < b.len() {
            at..at + 1
        } else if !forward && at == line.start && at > 0 {
            at - 1..at
        } else {
            return false;
        };
        let caret = range.start;
        self.apply(
            Transaction::single(Edit::delete(range)).with_selection(Selection::caret(caret)),
            EditKind::Delete,
        );
        true
    }

    /// 删掉 `range`，光标落到 `caret`；合行后下面的列表不被段落吞掉（见 `keep_list_apart`）。
    fn delete_keeping_lists(&mut self, range: std::ops::Range<usize>, caret: usize) {
        let mut edits = vec![Edit::delete(range.clone())];
        if !self.source && self.live {
            edits.extend(self.keep_list_apart(range));
        }
        self.apply(
            Transaction::new(edits).with_selection(Selection::caret(caret)),
            EditKind::Delete,
        );
    }

    /// 套用一条规则：光标前 `before` 字节到后 `after` 字节换成 `text`，光标落在 `text` 之后。
    fn apply_rule(&mut self, at: usize, e: enter::Edit) {
        let start = at.saturating_sub(e.before);
        let end = (at + e.after).min(self.buffer().len());
        let caret = start + e.text.len();
        let tx = Transaction::single(Edit::replace(start..end, e.text))
            .with_selection(Selection::caret(caret));
        self.apply(tx, EditKind::Other);
    }
}

/// 按词边界移动：跳过空白再跳过同类字符（字母数字 / 中日韩逐字 / 标点）。
pub(crate) fn word_edge(text: &str, at: usize, forward: bool) -> usize {
    fn class(c: char) -> u8 {
        if c.is_whitespace() {
            0
        } else if c.is_alphanumeric() && c.is_ascii() {
            1
        } else if c.is_alphanumeric() {
            2
        } else {
            3
        }
    }
    if forward {
        let mut it = text[at..].char_indices().peekable();
        while let Some(&(_, c)) = it.peek() {
            if class(c) != 0 {
                break;
            }
            it.next();
        }
        let Some(&(_, first)) = it.peek() else {
            return text.len();
        };
        let k = class(first);
        if k == 2 {
            return at + it.next().map_or(0, |(i, c)| i + c.len_utf8());
        }
        for (i, c) in it {
            if class(c) != k {
                return at + i;
            }
        }
        text.len()
    } else {
        let head = &text[..at];
        let mut it = head.char_indices().rev().peekable();
        while let Some(&(_, c)) = it.peek() {
            if class(c) != 0 {
                break;
            }
            it.next();
        }
        let Some(&(i0, first)) = it.peek() else {
            return 0;
        };
        let k = class(first);
        if k == 2 {
            return i0;
        }
        let mut last = i0;
        for (i, c) in it {
            if class(c) != k {
                return last;
            }
            last = i;
        }
        0
    }
}

/// 一行是不是分隔线：三个以上同样的 `-` `*` `_`（中间可夹空格），缩进不到四格。
pub(crate) fn is_rule(line: &str) -> bool {
    let body = line.trim_end();
    if body.len() - body.trim_start_matches(' ').len() > 3 {
        return false;
    }
    let marks: Vec<char> = body.chars().filter(|c| *c != ' ' && *c != '\t').collect();
    marks.len() >= 3 && ['-', '*', '_'].iter().any(|m| marks.iter().all(|c| c == m))
}
