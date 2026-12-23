//! 编辑命令：键盘上的每个动作落成一个事务。规则（回车续列表、退格去标记、全角简写）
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
    pub(crate) fn insert_pending_paragraph(&mut self, text: &str, caret_offset: usize) -> Option<std::ops::Range<usize>> {
        let sel = self.buffer().selection();
        let pending = self.pending_paragraph.filter(|p| !self.source && sel.is_empty() && sel.head == p.caret)?;
        if text.is_empty() {
            return None;
        }
        let line = self.buffer().line_of(pending.start);
        let prefix = if pending.start > 0 && line > 0 && !self.line_text_at(line - 1).trim().is_empty() { "\n" } else { "" };
        let body = format!("{prefix}{text}\n\n");
        let tx = Transaction::single(Edit::replace(pending.start..pending.start + pending.inserted_len, body))
            .with_selection(Selection::caret(pending.start + prefix.len() + caret_offset.min(text.len())));
        self.apply(tx, EditKind::Type)?;
        Some(pending.start + prefix.len()..pending.start + prefix.len() + text.len())
    }

    pub(crate) fn line_text_at(&self, line: usize) -> String {
        self.buffer().slice(self.buffer().line_range(line)).into_owned()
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
        self.pending_paragraph = None;
        let caret = range.start + text.len();
        let tx = Transaction::single(Edit::replace(range, text)).with_selection(Selection::caret(caret));
        self.apply(tx, EditKind::Type);
    }

    /// 回车：正文里续列表、空项退一层；`shift` 为段内换行。
    pub fn enter(&mut self, shift: bool) {
        // 幽灵段落上再按回车：它本来就是空段落，不再多出什么。
        if self.phantom.is_some_and(|p| self.buffer().selection().head == p) {
            return;
        }
        self.pending_paragraph = None;
        let sel = self.buffer().selection();
        if !sel.is_empty() {
            self.insert_text("");
        }
        let at = self.buffer().selection().head;
        let (ls, le) = self.line_bounds(at);
        let before = self.buffer().slice(ls..at).into_owned();
        let after = self.buffer().slice(at..le).into_owned();
        if shift {
            if self.source {
                return self.insert_plain("\n");
            }
            if self.table_line_break() {
                return;
            }
            // 列表项的第一段不能是空的：记号后面还没有字时，段内换行会把这一项提前结束。
            let framed = crate::stops::frame_len(&before);
            if framed > 0 && framed == before.len() && crate::joins::list_item(before.trim_start_matches(['>', ' ', '\t'])) && !self.source {
                return;
            }
            let text = enter::line_break(&before);
            return self.insert_plain(&text);
        }
        if self.table_step(antheia_md::cells::Step::Down) {
            return;
        }
        // 分隔线行尾回车：和段落一样直接另起一段，不用再按一次。
        let rule_leaf = || self.live_leaf().is_some_and(|l| self.buffer().slice(l.leaf).trim() == before.trim());
        if after.is_empty() && !self.source && is_rule(&before) && rule_leaf() {
            // 下面已有空行就借用它，和段落末尾回车一样只多出一行。
            let line = self.buffer().line_of(at);
            let blank_next = line + 1 < self.buffer().line_count()
                && self.buffer().slice(self.buffer().line_range(line + 1)).trim().is_empty();
            let text = if blank_next { "\n" } else { "\n\n" };
            let tx = Transaction::single(Edit::insert(at, text)).with_selection(Selection::caret(at + 2));
            self.apply(tx, EditKind::Other);
            return;
        }
        let leaf = self.live_leaf();
        let prose = leaf.as_ref().is_none_or(|l| l.prose);
        if !prose {
            return self.insert_plain("\n");
        }
        let line = self.buffer().line_of(at);
        let next = (line + 1 < self.buffer().line_count())
            .then(|| self.buffer().slice(self.buffer().line_range(line + 1)).into_owned());
        let above: Vec<String> =
            (0..line).rev().take(200).map(|l| self.buffer().slice(self.buffer().line_range(l)).into_owned()).collect();
        // 在列表中间的空项上回车：这一项删掉，列表在这里断开，光标落到断口的幽灵段落上
        // （见 `phantom`），原文里不留占位。
        let split = !before.starts_with([' ', '\t', '>'])
            && crate::joins::bare_item(&format!("{before}{after}"))
            && next.as_deref().is_some_and(crate::joins::list_item);
        if split {
            return self.split_list_at(ls..le);
        }
        let mut edit = enter::enter(&before, &after, next.as_deref(), above.iter().map(String::as_str));
        let paragraph_at_line_start = !self.source && before.is_empty() && !after.trim().is_empty()
            && leaf.as_ref().is_some_and(|leaf| matches!(self.parsed().blocks[leaf.block], antheia_md::Block::Paragraph(..) | antheia_md::Block::Heading(..)));
        if paragraph_at_line_start && edit.before == 0 && edit.after == 0 && edit.text == "\n" {
            let start = at;
            let inserted_len = 2;
            let caret = start + inserted_len;
            let tx = Transaction::single(Edit::insert(start, "\n\n")).with_selection(Selection::caret(caret));
            if self.apply(tx, EditKind::Other).is_some() {
                self.pending_paragraph = Some(crate::engine::PendingParagraph { start, caret, inserted_len, original_caret: at });
            }
            return;
        }
        self.pending_paragraph = None;
        // 紧邻上一块的行首没有分隔空行；直接加一个换行只补了 Markdown 分隔，画面不会多一行。
        // 保留行首回车跟随下文的行为，同时为新空段落补上分隔。段内续行不属于块起点，照常拆段。
        let new_line_above = edit.before == before.len() && edit.after == 0 && edit.text == format!("\n{before}");
        let adjacent_block = !self.source && ls > 0
            && leaf.as_ref().is_some_and(|leaf| self.parsed().ranges[leaf.block].start == ls)
            && !self.line_text_at(line - 1).trim().is_empty();
        if new_line_above && adjacent_block {
            edit.text.insert(0, '\n');
        }
        self.apply_rule(at, edit);
    }

    /// 退格：光标紧跟块标记时去掉标记，否则删前一个字符（或选区）。
    pub fn backspace(&mut self) {
        let sel = self.buffer().selection();
        if !sel.is_empty() {
            return self.delete_range(sel.range());
        }
        if let Some(pending) = self.pending_paragraph.filter(|p| p.caret == sel.head) {
            let tx = Transaction::single(Edit::delete(pending.start..pending.start + pending.inserted_len))
                .with_selection(Selection::caret(pending.original_caret));
            self.apply(tx, EditKind::Delete);
            return;
        }
        // 紧邻独立块时，一个可见空行对应两个额外换行；退格一次删除它们，保留块边界。
        let at = sel.head;
        let line = self.buffer().line_of(at);
        let remove_blank_row = self.live && !self.source && line >= 3
            && at == self.buffer().line_range(line).start
            && self.line_text_at(line - 1).is_empty()
            && self.line_text_at(line - 2).is_empty()
            && !self.line_text_at(line - 3).trim().is_empty()
            && self.live_leaf().is_some_and(|leaf| {
                let parsed = self.parsed();
                let previous_line = line - 3;
                let previous_start = self.buffer().line_range(previous_line).start;
                let previous = parsed.ranges[..leaf.block]
                    .partition_point(|range| range.start <= previous_start)
                    .checked_sub(1);
                leaf.prose && leaf.range.start == at && previous.is_some_and(|index| {
                    let range = &parsed.ranges[index];
                    !range.is_empty()
                        && self.buffer().line_of(range.end - 1) == previous_line
                        && matches!(parsed.blocks[index], antheia_md::Block::Rule(_) | antheia_md::Block::Heading(..) | antheia_md::Block::Code { .. })
                })
            });
        if remove_blank_row {
            return self.delete_keeping_lists(at - 2..at, at - 2);
        }
        if self.backspace_phantom() || self.wall_backspace() || self.table_guard(false) {
            return;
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
                let prev = self.buffer().slice(self.buffer().line_range(line - 1)).into_owned();
                prev.trim_start().starts_with('>') && !prev.trim_start().trim_start_matches(['>', ' ']).is_empty()
            };
            let quote_only = before.trim_start().starts_with('>') && !before.trim_start().starts_with("> -") && e.text.trim().is_empty();
            if prev_quoted && quote_only && !before.trim_start().trim_start_matches('>').trim_start().starts_with('>') {
                e.text = "\n".into();
            }
            // 列表第一项去掉记号：成为列表前面的一个段落。不留缩进；下面紧跟的各项和它隔一个空行，
            // 免得被当成段落的续行吃进去、露出序号原文。
            let first = line == 0 || self.line_text_at(line - 1).trim().is_empty();
            if first && !e.text.is_empty() && e.text.trim().is_empty() && !before.starts_with([' ', '\t', '>']) {
                let next = (line + 1 < self.buffer().line_count()).then(|| self.line_text_at(line + 1));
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
            if self.live && !self.source && ls > 0 && at > ls && at == ls + crate::stops::frame_len(&before) && self.live_leaf().is_none_or(|l| l.prose) {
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
        if self.delete_phantom() || next > sel.head && self.empty_to_phantom(sel.head..next) {
            return;
        }
        if self.wall_delete() || self.table_guard(true) || self.join_forward(sel.head) || self.delete_across_atoms(true) {
            return;
        }
        let mut next = self.buffer().next_char(sel.head);
        // 删的是换行、下一行有外框（序号、`>`）：外框跟着换行一起去掉，不留成正文里的字。
        let newline = self.live && !self.source && self.buffer().slice(sel.head..next) == "\n";
        if newline {
            // 分隔线、围栏这类行不和别的行接在一起。
            let no = self.buffer().line_of(sel.head);
            if crate::joins::hard(&self.line_text_at(no)) || crate::joins::hard(&self.line_text_at(no + 1)) {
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
        let here = lines.iter().position(|&(top, bottom, _, _)| y + h * 0.5 >= top && y + h * 0.5 <= bottom).or_else(|| {
            lines.iter().enumerate().min_by(|a, b| (a.1.0 - y).abs().total_cmp(&(b.1.0 - y).abs())).map(|(i, _)| i)
        })?;
        // 逐行找下一处能放光标的行（图表里的标签行点不进去，跳过）。
        let mut found = None;
        let mut k = here;
        loop {
            k = if down { k + 1 } else { match k.checked_sub(1) { Some(k) => k, None => break } };
            let Some(&(top, bottom, _, spot_source)) = lines.get(k) else { break };
            if let Some(at) = spot_source.or_else(|| laid.hit(goal, (top + bottom) / 2.0).and_then(|h| h.source))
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
                let tail = self.buffer().slice(self.buffer().line_range(self.buffer().line_of(len))).into_owned();
                let block_end = laid.block_of(sel.head).is_some_and(|b| b + 1 == laid.blocks.len());
                // 停在文末的非正文块里出不去：在后面补一个空段落。
                if block_end && !extend && !self.live_leaf().is_none_or(|l| l.prose) || block_end && !extend && tail.starts_with('#') {
                    let tx = antheia_text::Transaction::single(Edit::insert(len, "\n\n")).with_selection(Selection::caret(len + 2));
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

    fn insert_plain(&mut self, text: &str) {
        let at = self.buffer().selection().head;
        let tx = Transaction::single(Edit::insert(at, text)).with_selection(Selection::caret(at + text.len()));
        self.apply(tx, EditKind::Other);
    }

    fn delete_range(&mut self, range: std::ops::Range<usize>) {
        if self.cut_table_selection(range.clone()) || self.empty_to_phantom(range.clone()) {
            return;
        }
        self.delete_keeping_lists(range.clone(), range.start);
    }

    /// 删掉 `range`，光标落到 `caret`；合行后下面的列表不被段落吞掉（见 `keep_list_apart`）。
    fn delete_keeping_lists(&mut self, range: std::ops::Range<usize>, caret: usize) {
        let mut edits = vec![Edit::delete(range.clone())];
        if !self.source && self.live {
            edits.extend(self.keep_list_apart(range));
        }
        self.apply(Transaction::new(edits).with_selection(Selection::caret(caret)), EditKind::Delete);
    }

    /// 套用一条规则：光标前 `before` 字节到后 `after` 字节换成 `text`，光标落在 `text` 之后。
    fn apply_rule(&mut self, at: usize, e: enter::Edit) {
        let start = at.saturating_sub(e.before);
        let end = (at + e.after).min(self.buffer().len());
        let caret = start + e.text.len();
        let tx = Transaction::single(Edit::replace(start..end, e.text)).with_selection(Selection::caret(caret));
        self.apply(tx, EditKind::Other);
    }
}

/// 按词边界移动：跳过空白再跳过同类字符（字母数字 / 中日韩逐字 / 标点）。
pub(crate) fn word_edge(text: &str, at: usize, forward: bool) -> usize {
    fn class(c: char) -> u8 {
        if c.is_whitespace() { 0 } else if c.is_alphanumeric() && c.is_ascii() { 1 } else if c.is_alphanumeric() { 2 } else { 3 }
    }
    if forward {
        let mut it = text[at..].char_indices().peekable();
        while let Some(&(_, c)) = it.peek() {
            if class(c) != 0 { break; }
            it.next();
        }
        let Some(&(_, first)) = it.peek() else { return text.len() };
        let k = class(first);
        if k == 2 { return at + it.next().map_or(0, |(i, c)| i + c.len_utf8()); }
        for (i, c) in it {
            if class(c) != k { return at + i; }
        }
        text.len()
    } else {
        let head = &text[..at];
        let mut it = head.char_indices().rev().peekable();
        while let Some(&(_, c)) = it.peek() {
            if class(c) != 0 { break; }
            it.next();
        }
        let Some(&(i0, first)) = it.peek() else { return 0 };
        let k = class(first);
        if k == 2 { return i0; }
        let mut last = i0;
        for (i, c) in it {
            if class(c) != k { return last; }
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
