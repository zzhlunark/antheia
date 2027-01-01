//! 分页：PDF 与导出图片共用。只在行与行、块与块之间切；标题不落在页底；
//! 代码块、表格、图放得进一页时整块挪到下一页，不拆开。

use antheia_engine::Laid;
use antheia_engine::typeset::Item;
use antheia_md::Block;

/// 一篇排好的文档里能切、不能切的地方（整篇坐标，逻辑像素）。
#[derive(Clone, Debug, Default)]
pub struct Breaks {
    /// 不可切开的范围：文字行、图片。
    lines: Vec<(f32, f32)>,
    /// 尽量不拆的整块：代码块、图、表格。
    keep: Vec<(f32, f32)>,
    /// 标题：上下边缘。
    heads: Vec<(f32, f32)>,
    total: f32,
    /// 最后一个出现在画面中的排版项的下缘。
    content_end: f32,
}

/// 一行字所占的竖直范围（基线上下）。
pub fn line_span(top: f32, it: &Item) -> Option<(f32, f32)> {
    match it {
        Item::Text { baseline, size, text, .. } if !text.trim().is_empty() => {
            Some((top + baseline - size * 1.05, top + baseline + size * 0.35))
        }
        Item::Image { rect, .. } => Some((top + rect.y, top + rect.bottom())),
        _ => None,
    }
}

impl Breaks {
    /// 从整篇坐标的排版项、标题范围和总高建立。
    pub fn from_items(items: &[(f32, &Item)], heads: &[(f32, f32)], total: f32) -> Self {
        let mut lines: Vec<(f32, f32)> = items.iter().filter_map(|&(top, it)| line_span(top, it)).collect();
        let mut keep: Vec<(f32, f32)> = items
            .iter()
            .filter_map(|&(top, it)| match it {
                Item::Code { rect, .. } | Item::Table { rect, .. } => Some((top + rect.y, top + rect.bottom())),
                _ => None,
            })
            .collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        keep.sort_by(|a, b| a.0.total_cmp(&b.0));
        let content_end = items
            .iter()
            .filter_map(|&(top, item)| match item {
                Item::Text { .. } => line_span(top, item).filter(|&(a, b)| a < b).map(|(_, b)| b),
                Item::Link { .. } | Item::Spot { .. } | Item::Code { .. } | Item::Table { .. } => None,
                _ => {
                    let (left, right) = item.span_x();
                    let (above, below) = item.span_y();
                    (left < right && above < below).then_some(top + below)
                }
            })
            .fold(0.0, f32::max);
        Breaks { lines, keep, heads: heads.to_vec(), total, content_end }
    }

    /// 从排版结果与解析出的顶层块（与 `laid.blocks` 一一对应）建立。
    pub fn of(laid: &Laid, blocks: &[Block]) -> Self {
        let mut items = Vec::new();
        for (i, (_, b)) in laid.blocks.iter().enumerate() {
            items.extend(b.items.iter().map(|it| (laid.tops[i], it)));
        }
        let heads: Vec<(f32, f32)> = blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| matches!(b, Block::Heading(..)))
            .filter_map(|(i, _)| Some((*laid.tops.get(i)?, laid.tops.get(i)? + laid.blocks.get(i)?.1.height)))
            .collect();
        Breaks::from_items(&items, &heads, laid.height)
    }

    /// 内容总高。
    pub fn total(&self) -> f32 {
        self.total
    }

    /// 不可切开的范围（文字行、图片）。
    pub fn lines(&self) -> &[(f32, f32)] {
        &self.lines
    }

    /// 按每页至多 `page` 高切成若干页（起止），首页从 0 开始，末页到总高。
    pub fn pages(&self, page: f32) -> Vec<(f32, f32)> {
        self.paginate(page, self.total)
    }

    /// 图片保留同页末尾的空行，删除只被文末空行占据的后续页。
    pub fn image_pages(&self, page: f32) -> Vec<(f32, f32)> {
        self.paginate(page, self.content_end.min(self.total))
    }

    fn paginate(&self, page: f32, content_end: f32) -> Vec<(f32, f32)> {
        let page = page.max(1.0);
        let mut out = Vec::new();
        let mut start = 0.0f32;
        while start < content_end - 0.5 {
            let end = if start + page >= content_end {
                self.total.min(start + page)
            } else {
                self.cut(start, page)
            };
            out.push((start, end));
            start = end;
        }
        if out.is_empty() {
            out.push((0.0, self.total.clamp(0.0, page)));
        }
        out
    }

    /// 一页从 `start` 开始，找最靠下又不切开东西的地方。
    fn cut(&self, start: f32, page: f32) -> f32 {
        // 先连整块与标题一起照顾，挪得太多（页面空出大半）就只顾行。
        let full = self.back_off(start, start + page, page, true);
        if full > start + page * 0.2 {
            return full;
        }
        let lines = self.back_off(start, start + page, page, false);
        if lines > start + 0.5 { lines } else { start + page }
    }

    fn back_off(&self, start: f32, mut end: f32, page: f32, blocks: bool) -> f32 {
        loop {
            let mut moved = false;
            let solid = self.lines.iter();
            let keep = self.keep.iter().filter(|_| blocks);
            for &(a, b) in solid.chain(keep) {
                if b - a < page && a > start && a < end && b > end {
                    end = a;
                    moved = true;
                }
            }
            if blocks {
                for &(a, b) in &self.heads {
                    if a > start && a < end && b + page * 0.06 > end {
                        end = a;
                        moved = true;
                    }
                }
            }
            if !moved {
                return end;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Breaks;

    fn breaks(lines: &[(f32, f32)], keep: &[(f32, f32)], total: f32) -> Breaks {
        Breaks { lines: lines.to_vec(), keep: keep.to_vec(), heads: Vec::new(), total, content_end: total }
    }

    #[test]
    fn cuts_fall_between_lines() {
        let lines: Vec<(f32, f32)> = (0..200).map(|i| (i as f32 * 24.0 + 2.0, i as f32 * 24.0 + 22.0)).collect();
        let b = breaks(&lines, &[], 200.0 * 24.0);
        let pages = b.pages(500.0);
        assert!(pages.len() > 9);
        for &(s, e) in &pages {
            assert!(e - s <= 500.0 + 0.01);
            for &(a, z) in &lines {
                assert!(!(a < e && z > e && e < b.total()), "切在行 {a}–{z} 中间：{e}");
            }
        }
        assert_eq!(pages.last().unwrap().1, b.total());
    }

    #[test]
    fn keeps_a_code_block_whole_when_it_fits() {
        let lines: Vec<(f32, f32)> = (0..60).map(|i| (i as f32 * 20.0 + 2.0, i as f32 * 20.0 + 18.0)).collect();
        let b = breaks(&lines, &[(300.0, 620.0)], 1200.0);
        let pages = b.pages(500.0);
        assert_eq!(pages[0].1, 300.0);
        // 放不下一页的整块照常按行切。
        let b = breaks(&lines, &[(100.0, 1100.0)], 1200.0);
        assert!(b.pages(500.0)[0].1 > 400.0);
    }
}
