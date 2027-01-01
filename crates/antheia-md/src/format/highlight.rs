//! 按可见文字和解析器识别到的定界符切换高亮。

use std::ops::Range;

use crate::{Block, Inline, Markdown, Style, builder::parse_with_highlights, mark::Pair};

use super::{Toggle, styled::inlines};

const MARK: &str = "==";

#[derive(Clone)]
struct Glyph {
    source: Range<usize>,
    ch: char,
    style: Style,
}

impl Glyph {
    fn marked(&self) -> bool {
        self.style.has(Style::MARK)
    }

    fn selectable(&self) -> bool {
        !self.ch.is_whitespace() && !self.style.has(Style::CODE | Style::MATH)
    }
}

struct Part<'a> {
    inline: &'a Inline,
    base: usize,
}

impl Part<'_> {
    fn glyphs(&self, text: &str) -> Vec<Glyph> {
        let mut runs = self.inline.runs().peekable();
        self.inline
            .text
            .char_indices()
            .filter_map(|(at, ch)| {
                while runs.peek().is_some_and(|(range, _)| range.end <= at) {
                    runs.next();
                }
                let start = self.base + self.inline.char_source_of(at)?;
                let source = start..start + ch.len_utf8();
                // 生成的脚注、图片占位符等没有可供插入 Markdown 的原文字符。
                if text.get(source.clone()) != Some(ch.encode_utf8(&mut [0; 4])) {
                    return None;
                }
                let style = runs.peek().map_or(Style::default(), |(_, style)| *style);
                Some(Glyph { source, ch, style })
            })
            .collect()
    }
}

fn parts(doc: &Markdown) -> Vec<Part<'_>> {
    let mut result = Vec::new();
    let mut found = Vec::new();
    for (block, range) in doc.blocks.iter().zip(&doc.ranges) {
        inlines(std::slice::from_ref(block), &mut found);
        result.extend(found.drain(..).map(|inline| Part {
            inline,
            base: range.start,
        }));
    }
    result
}

fn covered(glyphs: &[Glyph], range: &Range<usize>) -> Range<usize> {
    let start = glyphs.partition_point(|g| g.source.end <= range.start);
    let end = glyphs.partition_point(|g| g.source.start < range.end);
    start..end.max(start)
}

/// 切换已选中的可见正文。光标在已有高亮里时移除这一对标记。
/// 若调用方给出词范围，则无选区时可以给光标所在的词加亮。
pub fn highlight(
    text: &str,
    selection: Range<usize>,
    word: Option<Range<usize>>,
) -> Option<Toggle> {
    if selection.start > selection.end
        || !text.is_char_boundary(selection.start)
        || !text.is_char_boundary(selection.end)
    {
        return None;
    }

    let mut pairs = Vec::new();
    let before = parse_with_highlights(text, Some(&mut pairs));
    pairs.sort_unstable_by_key(|[open, _]| open.start);
    pairs.dedup();
    let caret = selection.is_empty().then_some(selection.start);
    if let Some(at) = caret
        && let Some([open, close]) = pairs
            .iter()
            .find(|[open, close]| open.start <= at && at <= close.end)
    {
        let changes = [Change::remove(open.clone()), Change::remove(close.clone())];
        let after = rewrite(text, &changes)?;
        let at = mapped(at, &changes, true);
        return same_blocks(&before.blocks, &crate::parse(&after).blocks)
            .then(|| replacement(text, &after, at..at));
    }
    let target = match (caret, word) {
        (None, _) => selection,
        (Some(_), Some(word)) => word,
        (Some(at), None) => return empty_pair(text, at, &before),
    };

    let source_parts = parts(&before);
    let chosen: Vec<_> = source_parts
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            let glyphs = part.glyphs(text);
            let range = covered(&glyphs, &target);
            let mut visible = range.filter(|&i| glyphs[i].selectable());
            let first = visible.next()?;
            let last = visible.next_back().unwrap_or(first);
            Some((index, glyphs, first..last + 1))
        })
        .collect();
    if chosen.is_empty() {
        return None;
    }
    let add = chosen.iter().any(|(_, glyphs, range)| {
        glyphs[range.clone()]
            .iter()
            .any(|g| g.selectable() && !g.marked())
    });

    let mut changes = Vec::new();
    let mut runs = Vec::new();
    let mut expected = Vec::with_capacity(chosen.len());
    for (index, glyphs, range) in chosen {
        let mut want: Vec<bool> = glyphs.iter().map(Glyph::marked).collect();
        if glyphs[range.clone()]
            .iter()
            .any(|g| g.selectable() && g.marked() != add)
        {
            plan(
                &glyphs,
                range,
                &pairs,
                add,
                &mut want,
                &mut changes,
                &mut runs,
            );
        }
        expected.push((index, want));
    }

    // 首先贴着字插入。若等号改变了相邻的星号等 Markdown 标记，改在整个标记之外插入。
    for outside in [false, true] {
        let mut edits = changes.clone();
        for [open, close] in &runs {
            let (mut start, mut end) = (open.end, close.start);
            if outside {
                start -= text[open.clone()]
                    .bytes()
                    .rev()
                    .take_while(|b| matches!(b, b'*' | b'_' | b'~'))
                    .count();
                end += text[close.clone()]
                    .bytes()
                    .take_while(|b| matches!(b, b'*' | b'_' | b'~'))
                    .count();
            }
            edits.extend([Change::insert(start), Change::insert(end)]);
        }
        edits.sort_unstable_by_key(|edit| (edit.range.start, edit.range.end));
        edits.dedup();
        let Some(after) = rewrite(text, &edits) else {
            continue;
        };
        let parsed = crate::parse(&after);
        if !same_blocks(&before.blocks, &parsed.blocks) {
            continue;
        }
        let result_parts = parts(&parsed);
        let valid = expected.iter().all(|(index, want)| {
            let glyphs = result_parts[*index].glyphs(&after);
            glyphs.len() == want.len()
                && glyphs
                    .iter()
                    .zip(want)
                    .all(|(g, want)| !g.selectable() || g.marked() == *want)
        });
        if valid && after != text {
            let range = if let Some(at) = caret {
                let at = mapped(at, &edits, true);
                at..at
            } else {
                mapped(target.start, &edits, true)..mapped(target.end, &edits, false)
            };
            return Some(replacement(text, &after, range));
        }
    }
    None
}

/// 移除受影响的旧标记，保留选区两侧的样式。与选区直接相邻的高亮也一起处理，避免写出四个连续等号。
fn plan(
    glyphs: &[Glyph],
    target: Range<usize>,
    pairs: &[Pair],
    add: bool,
    want: &mut [bool],
    changes: &mut Vec<Change>,
    runs: &mut Vec<[Range<usize>; 2]>,
) {
    let mut affected = target.clone();
    while affected.start > 0 && glyphs[affected.start - 1].marked() {
        affected.start -= 1;
    }
    while affected.end < glyphs.len() && glyphs[affected.end].marked() {
        affected.end += 1;
    }
    for index in target {
        want[index] = add;
    }
    let start = glyphs[affected.start].source.start;
    let end = glyphs[affected.end - 1].source.end;
    for [open, close] in pairs
        .iter()
        .skip_while(|[_, close]| close.start <= start)
        .take_while(|[open, _]| open.end < end)
    {
        changes.extend([Change::remove(open.clone()), Change::remove(close.clone())]);
    }

    let mut index = affected.start;
    while index < affected.end {
        if !want[index] || glyphs[index].ch.is_whitespace() {
            index += 1;
            continue;
        }
        let first = index;
        while index < affected.end && want[index] {
            index += 1;
        }
        let mut last = index - 1;
        while glyphs[last].ch.is_whitespace() {
            last -= 1;
        }
        let start = glyphs[first].source.start;
        let end = glyphs[last].source.end;
        let before = first.checked_sub(1).map_or(0, |i| glyphs[i].source.end);
        let after = glyphs.get(last + 1).map_or(end, |g| g.source.start);
        // 限制候选插入点，防止越过前后可见文字。
        let (before, after) = (
            before.max(start.saturating_sub(3)).min(start),
            after.min(end + 3).max(end),
        );
        runs.push([before..start, end..after]);
    }
}

pub(super) fn active(text: &str, range: Range<usize>) -> bool {
    let parsed = crate::parse(text);
    let mut found = false;
    for part in parts(&parsed) {
        let glyphs = part.glyphs(text);
        for glyph in glyphs[covered(&glyphs, &range)]
            .iter()
            .filter(|g| g.selectable())
        {
            if !glyph.marked() {
                return false;
            }
            found = true;
        }
    }
    found
}

fn empty_pair(text: &str, at: usize, parsed: &Markdown) -> Option<Toggle> {
    if parsed
        .leaves
        .iter()
        .any(|leaf| !leaf.prose && !leaf.table && leaf.range.contains(&at))
    {
        return None;
    }
    let bytes = text.as_bytes();
    if at >= 2
        && bytes.get(at - 2..at + 2) == Some(b"====")
        && (at == 2 || bytes[at - 3] != b'=')
        && bytes.get(at + 2) != Some(&b'=')
        && !crate::mark::escaped(text, at - 2)
    {
        return Some(Toggle {
            range: at - 2..at + 2,
            text: String::new(),
            select: at - 2..at - 2,
        });
    }
    if bytes.get(at) == Some(&b'=') || at > 0 && bytes[at - 1] == b'=' {
        return None;
    }
    Some(Toggle {
        range: at..at,
        text: MARK.repeat(2),
        select: at + 2..at + 2,
    })
}

#[derive(Clone, PartialEq, Eq)]
struct Change {
    range: Range<usize>,
    text: &'static str,
}

impl Change {
    fn insert(at: usize) -> Self {
        Self {
            range: at..at,
            text: MARK,
        }
    }

    fn remove(range: Range<usize>) -> Self {
        Self { range, text: "" }
    }
}

fn rewrite(text: &str, edits: &[Change]) -> Option<String> {
    let mut result = String::with_capacity(text.len());
    let mut start = 0;
    for edit in edits {
        result.push_str(text.get(start..edit.range.start)?);
        result.push_str(edit.text);
        start = edit.range.end;
    }
    result.push_str(&text[start..]);
    Some(result)
}

fn mapped(at: usize, edits: &[Change], after_insert: bool) -> usize {
    let mut result = at;
    for edit in edits.iter().take_while(|edit| edit.range.start <= at) {
        if !edit.range.is_empty() {
            result -= edit.range.end.min(at) - edit.range.start;
        } else if after_insert || edit.range.start < at {
            result += edit.text.len();
        }
    }
    result
}

fn replacement(before: &str, after: &str, select: Range<usize>) -> Toggle {
    let mut start = before
        .bytes()
        .zip(after.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !before.is_char_boundary(start) || !after.is_char_boundary(start) {
        start -= 1;
    }
    let mut suffix = before
        .bytes()
        .rev()
        .zip(after.bytes().rev())
        .take(before.len().min(after.len()) - start)
        .take_while(|(a, b)| a == b)
        .count();
    while !before.is_char_boundary(before.len() - suffix)
        || !after.is_char_boundary(after.len() - suffix)
    {
        suffix -= 1;
    }
    Toggle {
        range: start..before.len() - suffix,
        text: after[start..after.len() - suffix].into(),
        select,
    }
}

fn same_blocks(before: &[Block], after: &[Block]) -> bool {
    before.len() == after.len()
        && before.iter().zip(after).all(|(old, new)| match (old, new) {
            (Block::Paragraph(a), Block::Paragraph(b)) => same_inline(a, b),
            (Block::Heading(x, a), Block::Heading(y, b)) => x == y && same_inline(a, b),
            (Block::Quote(x, a), Block::Quote(y, b)) => x == y && same_blocks(a, b),
            (Block::Footnote(x, a), Block::Footnote(y, b)) => x == y && same_blocks(a, b),
            (Block::List(x, a), Block::List(y, b)) => {
                x == y
                    && a.len() == b.len()
                    && a.iter().zip(b).all(|(a, b)| {
                        a.task == b.task && a.bare == b.bare && same_blocks(&a.blocks, &b.blocks)
                    })
            }
            (Block::Table(x, a, ax), Block::Table(y, b, bx)) => {
                x == y
                    && ax == bx
                    && a.len() == b.len()
                    && a.iter().zip(b).all(|(a, b)| {
                        a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_inline(a, b))
                    })
            }
            (
                Block::Details {
                    summary: a,
                    blocks: ab,
                    open: ao,
                },
                Block::Details {
                    summary: b,
                    blocks: bb,
                    open: bo,
                },
            ) => ao == bo && same_inline(a, b) && same_blocks(ab, bb),
            (
                Block::Code {
                    lang: x, text: a, ..
                },
                Block::Code {
                    lang: y, text: b, ..
                },
            ) => x == y && a == b,
            (Block::Math(a, _), Block::Math(b, _)) => a == b,
            (Block::Rule(a), Block::Rule(b)) => a.is_some() == b.is_some(),
            _ => false,
        })
}

fn same_inline(a: &Inline, b: &Inline) -> bool {
    fn styles(inline: &Inline) -> impl Iterator<Item = Style> + '_ {
        inline.runs().flat_map(|(range, mut style)| {
            style.flags &= !Style::MARK;
            std::iter::repeat_n(style, range.len())
        })
    }
    a.text == b.text
        && a.links == b.links
        && a.images == b.images
        && a.align == b.align
        && a.ids == b.ids
        && styles(a).eq(styles(b))
}
