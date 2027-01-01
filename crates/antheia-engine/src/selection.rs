//! 选区的底色矩形：按显示行合并成整块，跨行时除末行外延伸到版心右缘（Typora 式的选区框）；
//! 没有文字的块（图片、分隔线、图表、公式）整块落在选区内时整块染色。
//!
//! 选区按原文计算：被隐藏的标记（`**`、`[]()`、链接地址）也在选区里，复制时一并带上。

use crate::layout::{Laid, line_box};
use antheia_typeset::Item;

/// 一个矩形：x、y、宽、高（内容坐标）。
pub type Rect = (f32, f32, f32, f32);

impl Laid {
    /// 选区内显示文字的独立矩形及其块和排版项，供表格滚动区逐单元格裁剪。
    pub fn selection_items(
        &self,
        from: usize,
        to: usize,
        blocks: std::ops::Range<usize>,
        y0: f32,
        y1: f32,
    ) -> Vec<(usize, usize, Rect)> {
        if from >= to {
            return Vec::new();
        }
        let mut out = Vec::new();
        let blocks = blocks.start.min(self.blocks.len())..blocks.end.min(self.blocks.len());
        let mut visible = Vec::new();
        for block_index in blocks {
            let block_top = self.tops[block_index];
            let block = &self.blocks[block_index].1;
            block.visible(y0 - block_top, y1 - block_top, &mut visible);
            for &item_index in &visible {
                let item_index = item_index as usize;
                let Item::Text {
                    x,
                    baseline,
                    size,
                    text,
                    span: Some(span),
                    ..
                } = &block.items[item_index]
                else {
                    continue;
                };
                let (top, height) = line_box(block_top + baseline, *size);
                if height == 0.0 || top + height < y0 || top > y1 {
                    continue;
                }
                let mut x = *x;
                let mut run: Option<(f32, f32)> = None;
                let mut jump_index = 0;
                let mut text_start = 0;
                let mut source_start = span.source.map(|source| source as usize);
                for (character, (byte, _)) in text.char_indices().enumerate() {
                    while let Some(&(at, offset)) =
                        span.jumps.as_deref().unwrap_or_default().get(jump_index)
                        && at as usize <= character
                    {
                        source_start = span.source.map(|source| source as usize + offset as usize);
                        text_start = byte;
                        jump_index += 1;
                    }
                    let Some(&advance) = span.advances.get(character) else {
                        break;
                    };
                    let source = source_start
                        .map(|start| self.ranges[block_index].start + start + byte - text_start);
                    let selected = source.is_some_and(|at| from <= at && at < to);
                    match (run, selected) {
                        (None, true) => run = Some((x, advance)),
                        (Some((start, width)), true) => run = Some((start, width + advance)),
                        (Some((start, width)), false) => {
                            out.push((
                                block_index,
                                item_index,
                                (start, top, width.max(4.0), height),
                            ));
                            run = None;
                        }
                        _ => {}
                    }
                    x += advance;
                }
                if let Some((start, width)) = run {
                    out.push((
                        block_index,
                        item_index,
                        (start, top, width.max(4.0), height),
                    ));
                }
            }
        }
        out
    }

    /// 原文 `from..to` 的选区底色。
    pub fn selection_rects(&self, from: usize, to: usize) -> Vec<Rect> {
        if from >= to {
            return Vec::new();
        }
        let first = self.block_of(from).unwrap_or(0);
        let last = self.block_of(to).map_or(self.blocks.len(), |b| b + 1);
        // (块, 行框 y, 行高) → [x0, x1]
        let mut lines: Vec<(usize, f32, f32, f32, f32)> = Vec::new();
        let mut has_text_line = vec![false; last.saturating_sub(first)];
        let mut current_block = None;
        let mut block_line_start = 0;
        let mut block_lines_sorted = true;
        for s in self.spans(first..last) {
            if current_block != Some(s.block) {
                current_block = Some(s.block);
                block_line_start = lines.len();
                block_lines_sorted = true;
            }
            let r0 = self.ranges[s.block].start;
            let start = r0 + s.span.source.unwrap_or(0) as usize;
            if to <= start {
                continue;
            }
            let k0 = if from <= start {
                0
            } else {
                s.span.char_at_source(s.text, from - r0).unwrap_or(0)
            };
            let k1 = s
                .span
                .char_at_source(s.text, to - r0)
                .unwrap_or(s.span.advances.len());
            if k1 <= k0 {
                continue;
            }
            let x0 = s.x + s.span.advances[..k0].iter().sum::<f32>();
            let x1 = s.x + s.span.advances[..k1].iter().sum::<f32>();
            let (y, h) = line_box(s.top + s.baseline, s.size);
            let tolerance = h * 0.5;
            let found = if block_lines_sorted {
                let block_lines = &lines[block_line_start..];
                let start = block_lines.partition_point(|line| line.1 <= y - tolerance);
                block_lines
                    .get(start)
                    .filter(|line| (line.1 - y).abs() < tolerance)
                    .map(|_| block_line_start + start)
            } else {
                lines[block_line_start..]
                    .iter()
                    .position(|line| (line.1 - y).abs() < tolerance)
                    .map(|offset| block_line_start + offset)
            };
            match found {
                Some(i) => {
                    {
                        let l = &mut lines[i];
                        l.3 = l.3.min(x0);
                        l.4 = l.4.max(x1);
                        l.1 = l.1.min(y);
                        l.2 = l.2.max(h);
                    }
                    let new_y = lines[i].1;
                    let previous_y = i
                        .checked_sub(1)
                        .and_then(|previous| lines.get(previous))
                        .map(|line| line.1);
                    let next_y = lines.get(i + 1).map(|line| line.1);
                    if previous_y.is_some_and(|previous| previous > new_y)
                        || next_y.is_some_and(|next| new_y > next)
                    {
                        block_lines_sorted = false;
                    }
                }
                None => {
                    if lines.len() > block_line_start && lines.last().is_some_and(|line| line.1 > y)
                    {
                        block_lines_sorted = false;
                    }
                    lines.push((s.block, y, h, x0, x1));
                    has_text_line[s.block - first] = true;
                }
            }
        }
        lines.sort_by(|a, b| a.1.total_cmp(&b.1));
        let right = self.key.width;
        let n = lines.len();
        let mut rects: Vec<Rect> = lines
            .iter()
            .enumerate()
            .map(|(i, &(_, y, h, x0, x1))| {
                // 不是最后一行：行尾多出一小段，表示换行符也在选区里（与 Typora 一致，不铺满整行）。
                let x1 = if i + 1 < n { x1 + 6.0 } else { x1 };
                (x0, y, (x1 - x0).max(4.0), h)
            })
            .collect();
        // 整块被选中、却没有文字的块。
        for i in first..last.min(self.blocks.len()) {
            let r = &self.ranges[i];
            let b = &self.blocks[i].1;
            if from <= r.start && r.end <= to && !has_text_line[i - first] && b.height > 0.0 {
                rects.push((0.0, self.tops[i], right, b.height));
            }
        }
        rects
    }

    /// 所有显示行（按位置从上到下）：行框上缘、下缘、所在块。
    pub fn lines(&self) -> Vec<(f32, f32, usize)> {
        self.lines_with_sources()
            .into_iter()
            .map(|(top, bottom, block, _)| (top, bottom, block))
            .collect()
    }

    /// 显示行及其可选的 spot 源文位置，供垂直导航使用。
    pub(crate) fn lines_with_sources(&self) -> Vec<(f32, f32, usize, Option<usize>)> {
        let mut out: Vec<(f32, f32, usize, Option<usize>)> = Vec::new();
        for s in self.spans(0..self.blocks.len()) {
            let (y, h) = line_box(s.top + s.baseline, s.size);
            let blank_source = (s.text.is_empty() && s.span.advances.is_empty())
                .then(|| {
                    s.span
                        .source
                        .map(|source| self.ranges[s.block].start + source as usize)
                })
                .flatten();
            match out
                .iter_mut()
                .rev()
                .take(8)
                .find(|l| l.2 == s.block && (l.0 - y).abs() < h * 0.5)
            {
                Some(l) => {
                    l.0 = l.0.min(y);
                    l.1 = l.1.max(y + h);
                    l.3 = blank_source.or(l.3);
                }
                None => out.push((y, y + h, s.block, blank_source)),
            }
        }
        // 空行替掉与它同块、同一高度的显示行。空行按 y 排好，每行只二分找附近的空行，不逐个空行扫全篇。
        let rows = &self.blank_rows;
        let reach = rows.iter().fold(0.0f32, |m, r| m.max(r.height * 0.5));
        out.retain(|line| {
            let from = rows.partition_point(|r| r.y <= line.0 - reach);
            !rows[from..]
                .iter()
                .take_while(|r| r.y < line.0 + reach)
                .any(|r| line.2 == r.block && (line.0 - r.y).abs() < r.height * 0.5)
        });
        out.extend(
            rows.iter()
                .map(|r| (r.y, r.y + r.height, r.block, Some(r.at))),
        );
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut unique: Vec<(f32, f32, usize, Option<usize>)> = Vec::with_capacity(out.len());
        for line in out {
            if let Some(previous) = unique.last_mut()
                && (previous.0 - line.0).abs()
                    < (previous.1 - previous.0).min(line.1 - line.0) * 0.5
            {
                if line.3.is_some() {
                    *previous = line;
                }
            } else {
                unique.push(line);
            }
        }
        out = unique;
        // Blocks such as rules and display math have a source spot but no text span.
        for (block, (_, laid)) in self.blocks.iter().enumerate() {
            if self.spans(block..block + 1).next().is_some() {
                continue;
            }
            for item in &laid.items {
                let antheia_typeset::Item::Spot {
                    rect,
                    at: (_, source),
                } = item
                else {
                    continue;
                };
                let Some(range) = self.ranges.get(block) else {
                    continue;
                };
                let Some(source) = range.start.checked_add(*source as usize) else {
                    continue;
                };
                if !range.contains(&source) && !(range.is_empty() && source == range.start) {
                    continue;
                }
                let y = self.tops[block] + rect.y + rect.h * 0.5;
                let h = rect.h.max(1.0);
                out.push((y - h * 0.5, y + h * 0.5, block, Some(source)));
            }
        }
        if let Some(p) = self.phantom {
            out.push((p.y, p.y + p.h, self.block_of(p.at).unwrap_or(0), Some(p.at)));
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out
    }
}
