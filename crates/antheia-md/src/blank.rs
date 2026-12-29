//! 源文中的空行：连续空行多出来的每一行都是一个可停留、占一行高度的空段落。

use std::hash::{DefaultHasher, Hash, Hasher};

use super::{Block, Inline, LeafRange, Markdown};

impl Markdown {
    /// 在连续空行中分隔所需空行之后的各行处插入空段落，`source` 是解析所用的原文。
    /// 独立空行由布局计算高度，额外空行用空段落保留落点。
    pub fn with_blank_lines(self, source: &str) -> Self {
        self.with_blank_lines_inner(source, true, false)
    }

    /// [`Self::with_blank_lines`] 的内部实现：`leading_blank_is_empty` 为真时切片首行的空白是
    /// 独立空段落，否则它属于切片之前的块。`has_following_block` 为真时，忽略末尾的虚空行。
    pub(super) fn with_blank_lines_inner(
        mut self,
        source: &str,
        leading_blank_is_empty: bool,
        has_following_block: bool,
    ) -> Self {
        self.blank_lines = true;
        let starts: Vec<usize> = std::iter::once(0)
            .chain(memchr::memchr_iter(b'\n', source.as_bytes()).map(|i| i + 1))
            .collect();
        let line_of = |at: usize| starts.partition_point(|&s| s <= at) - 1;
        let text = |l: usize| {
            let end = starts.get(l + 1).map_or(source.len(), |&e| e - 1);
            &source[starts[l]..end]
        };
        let blank = |l: usize| text(l).trim().is_empty();
        let mut covered = vec![false; starts.len()];
        for range in self.ranges.iter().filter(|r| r.end > r.start) {
            let first = line_of(range.start);
            let mut last = line_of(range.end - 1).max(first);
            while last > first && blank(last) {
                last -= 1;
            }
            covered[first..=last].fill(true);
        }
        let limit = if has_following_block {
            starts.len().saturating_sub(1)
        } else {
            starts.len()
        };
        let slots: Vec<usize> = (0..limit)
            .filter(|&l| {
                !covered[l]
                    && blank(l)
                    && if l == 0 {
                        leading_blank_is_empty
                    } else {
                        blank(l - 1)
                    }
            })
            .collect();
        if slots.is_empty() {
            return self;
        }
        let hash = {
            let mut hasher = DefaultHasher::new();
            Block::Paragraph(Inline::default()).hash(&mut hasher);
            hasher.finish()
        };
        let count = self.blocks.len() + slots.len();
        let (mut blocks, mut hashes) = (Vec::with_capacity(count), Vec::with_capacity(count));
        let (mut lines, mut ranges) = (Vec::with_capacity(count), Vec::with_capacity(count));
        let old =
            (self.blocks.into_iter().zip(self.hashes)).zip(self.lines.into_iter().zip(self.ranges));
        let mut pending = slots.iter().peekable();
        for ((block, h), (line, range)) in old {
            while let Some(&&slot) = pending.peek().filter(|&&&s| s <= line) {
                blocks.push(Block::Paragraph(Inline::default()));
                hashes.push(hash);
                lines.push(slot);
                ranges.push(starts[slot]..starts[slot]);
                pending.next();
            }
            blocks.push(block);
            hashes.push(h);
            lines.push(line);
            ranges.push(range);
        }
        for &slot in pending {
            blocks.push(Block::Paragraph(Inline::default()));
            hashes.push(hash);
            lines.push(slot);
            ranges.push(starts[slot]..starts[slot]);
        }
        let empty = slots.iter().map(|&l| LeafRange {
            range: starts[l]..starts[l],
            prose: true,
            table: false,
        });
        self.leaves.extend(empty);
        self.leaves.sort_by_key(|l| l.range.start);
        self.blocks = blocks;
        self.hashes = hashes;
        self.lines = lines;
        self.ranges = ranges;
        self
    }
}
