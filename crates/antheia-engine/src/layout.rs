//! 整篇排版：按顶层块排，内容哈希相同的块直接复用；光标所在的块按原文显示。
//!
//! 移植自 Winc `laid.rs` 的 `lay_out` 与 `laid/block.rs`；去掉了后台解析带来的位置换算。

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use antheia_md::{Block, Markdown};
use antheia_text::Buffer;
use antheia_typeset::{Cx, Drift, Env, ImageSlot, LaidBlock, Measure, Memo, Out, Raw, memo_key};

use crate::live::LiveLeaf;
use crate::style::{Key, Theme};

/// 排版好的整篇文档。所有坐标是「内容坐标」：x 相对正文一栏左缘，y 相对内容顶部。
pub struct Laid {
    /// 排版条件。
    pub key: Key,
    /// 各顶层块：缓存键与排版结果。
    pub blocks: Vec<(u64, Arc<LaidBlock>)>,
    /// 各顶层块的上边缘。
    pub tops: Vec<f32>,
    /// 各顶层块的文字在整份文字中的起始字符序号。
    pub starts: Vec<usize>,
    /// 整份文字的字符数。
    pub chars: usize,
    /// 各顶层块在原文中的字节范围。
    pub ranges: Vec<Range<usize>>,
    /// 内容总高。
    pub height: f32,
    /// 排版时光标所在的叶子块（及组字），变了就要重排那一块。
    pub live: Option<(LiveLeaf, Option<Arc<str>>)>,
    /// 应画在上一显示行末尾的光标位置（按 End 后留在本行）。
    pub upstream: Option<usize>,
    /// 幽灵段落的光标框（见 `phantom`）。
    pub phantom: Option<crate::phantom::PhantomSlot>,
    /// 排幽灵段落时的组字。
    pub phantom_preedit: Option<Arc<str>>,
    /// 顶层块之间真实空行的源文起点、内容坐标、行高和归属块。
    pub(crate) blank_rows: Vec<BlankRow>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct BlankRow {
    pub at: usize,
    pub y: f32,
    pub height: f32,
    pub block: usize,
}

/// 选区底色与光标的行框：基线之上 1.05 倍字号，高 1.4 倍字号。
pub fn line_box(baseline: f32, size: f32) -> (f32, f32) {
    (baseline - size * 1.05, size * 1.4)
}

/// 一次排版的输入。
pub(crate) struct LayoutInput<'a> {
    pub parsed: &'a Markdown,
    pub buffer: &'a Buffer,
    pub key: Key,
    pub theme: &'a Theme,
    pub live: Option<&'a LiveLeaf>,
    pub preedit: Option<Arc<str>>,
    pub doc_path: Option<&'a Path>,
    pub images: &'a HashMap<PathBuf, ImageSlot>,
    /// 上次排版后尺寸变了的图片：用到它们的块要重排，其余照旧复用。
    pub changed: &'a [PathBuf],
    /// 幽灵段落的位置。
    pub phantom: Option<usize>,
}

/// 排整篇；`old` 是上一次的结果，内容哈希相同的块直接复用。返回排版结果与新遇到的图片。
pub(crate) fn lay_out(
    input: LayoutInput<'_>,
    measure: &mut dyn Measure,
    memo: &mut Memo,
    old: Option<&Laid>,
) -> (Laid, Vec<(PathBuf, String)>) {
    if input.key.source {
        return (
            crate::source::lay_out_source(&input, measure, memo, old),
            Vec::new(),
        );
    }
    let LayoutInput {
        parsed,
        buffer,
        key,
        theme,
        live,
        preedit,
        doc_path,
        images,
        changed,
        phantom,
    } = input;
    let mut slot = None;
    // 只有图片版本不同时仍可复用：没用到变化图片的块照旧。
    let same = |a: &Key| {
        Key {
            images: key.images,
            ..*a
        } == key
    };
    let reuse: HashMap<u64, Arc<LaidBlock>> = old
        .filter(|o| same(&o.key))
        .map(|o| {
            o.blocks
                .iter()
                .filter(|(_, b)| !b.uses_any(changed))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let raw = live.map(|l| live_raw(buffer, l, preedit.clone()));
    memo.prepare(memo_key(|h| {
        for v in [key.width, key.base, key.tall, key.bleed.0, key.bleed.1] {
            v.to_bits().hash(h);
        }
        theme.signature().hash(h);
        key.images.hash(h);
        key.numbers.hash(h);
        key.rule.hash(h);
    }));
    let token = |kind| (theme.token)(kind);
    let image_path = |url: &str| crate::images::image_path(doc_path, url);
    let source_line_of = |at: usize| buffer.line_of(at);
    // 非正文叶子（代码块、公式等）按起点排好并带前缀最大终点：判断某行是否在其中只需二分。
    let raw_leaves = raw_intervals(
        parsed
            .leaves
            .iter()
            .filter(|l| !l.prose)
            .map(|l| l.range.clone()),
    );
    let source_blank_at = |line: usize| {
        // 绝大多数行要么全空、要么不以 `>` 开头：先不切片地判断，只有引用行才切出原文细看。
        if buffer.line_is_blank(line) {
            let at = buffer.line_start(line);
            return (!inside_raw(&raw_leaves, at)).then_some(at);
        }
        let range = buffer.line_range(line);
        let text = buffer.slice(range.clone());
        let text = text.trim();
        let at = if text.is_empty() {
            range.start
        } else {
            let mut text = text;
            while let Some(rest) = text.strip_prefix('>') {
                text = rest.trim_start_matches([' ', '\t']);
            }
            if !text.is_empty() {
                return None;
            }
            range.end
        };
        (!inside_raw(&raw_leaves, range.start)).then_some(at)
    };
    let toggled = HashSet::new();
    let colors = theme.colors();
    let mut cx = Cx {
        frame: measure,
        base: key.base,
        token: &token,
        surface: theme.surface,
        accent: theme.accent,
        colors,
        dark: theme.dark,
        images,
        image_path: &image_path,
        wanted: Vec::new(),
        memo,
        toggled: &toggled,
        text: String::new(),
        chars: 0,
        raw: None,
        cell: None,
        preedit: false,
        line_numbers: key.numbers,
        tall: key.tall,
        source_line_of: Some(&source_line_of),
        source_blank_at: Some(&source_blank_at),
        source_start: 0,
        repeat: 0,
        toggles: HashMap::new(),
        bleed: key.bleed,
        rule: key.rule,
    };
    let env = Env {
        color: colors.text,
        depth: 0,
    };
    let n = parsed.blocks.len();
    let mut blocks: Vec<(u64, Arc<LaidBlock>)> = Vec::with_capacity(n);
    let (mut tops, mut starts) = (Vec::with_capacity(n), Vec::with_capacity(n));
    let (mut y, mut chars) = (0.0f32, 0usize);
    let mut blank_rows = Vec::new();
    let mut previous_line = None::<usize>;
    let mut previous_block: Option<usize> = None;
    let mut scanned = 0usize;
    let blank_height = cx.source_blank_height();
    let append_blank_rows = |lines: Range<usize>,
                             block: usize,
                             laid: &LaidBlock,
                             y: &mut f32,
                             rows: &mut Vec<BlankRow>,
                             scanned: &mut usize| {
        // 移到文末的脚注让行号回退：已经查过的行不再查，免得空行重复且整篇反复扫描。
        let lines = lines.start.max(*scanned)..lines.end;
        *scanned = (*scanned).max(lines.end);
        for at in lines.filter_map(source_blank_at) {
            let already_laid = laid.items.iter().any(|item| {
                matches!(item, antheia_typeset::Item::Text { text, span: Some(span), .. }
                    if text.is_empty() && span.source.is_some_and(|source| parsed.ranges[block].start + source as usize == at))
            });
            if !already_laid {
                rows.push(BlankRow {
                    at,
                    y: *y,
                    height: blank_height,
                    block,
                });
                *y += blank_height;
            }
        }
    };
    for (i, (block, &hash)) in parsed.blocks.iter().zip(&parsed.hashes).enumerate() {
        let raw = raw.as_ref().filter(|r| r.block == i);
        // 按原文显示的块换一个键：光标离开后同样的内容要重新按排版显示。
        let hash = match raw {
            Some(raw) => memo_key(|h| (hash, raw).hash(h)),
            None => hash,
        };
        let range = &parsed.ranges[i];
        cx.source_start = range.start;
        let cut = phantom
            .filter(|&p| range.start < p && p < range.end)
            .and_then(|p| {
            let text = buffer.slice(range.clone()).into_owned();
            crate::phantom::split(block, &text, p - range.start).map(|halves| (p, halves))
        });
        let laid = match (&cut, reuse.get(&hash)) {
            (Some((p, (upper, lower))), _) => {
                let (laid, (x, sy, h)) = crate::phantom::lay_split(
                    &mut cx,
                    (upper, lower),
                    p - range.start,
                    preedit.as_ref(),
                    key.width,
                    env,
                );
                slot = Some((i, *p, x, sy, h));
                Arc::new(laid)
            }
            (None, Some(laid)) => Arc::clone(laid),
            (None, None) => Arc::new(lay_block(&mut cx, block, key.width, env, raw)),
        };
        let hash = if cut.is_some() {
            memo_key(|h| (hash, "phantom").hash(h))
        } else {
            hash
        };
        starts.push(chars);
        chars += laid.chars;
        if let (Some(previous_line), Some(previous_block)) = (previous_line, previous_block) {
            append_blank_rows(
                previous_line + 1..parsed.lines[i],
                previous_block,
                &blocks[previous_block].1,
                &mut y,
                &mut blank_rows,
                &mut scanned,
            );
        }
        tops.push(y);
        y += laid.height;
        let last_line = if range.is_empty() {
            parsed.lines[i]
        } else {
            buffer.line_of(range.end - 1)
        };
        previous_line = Some(
            (parsed.lines[i]..=last_line)
                .rev()
                .find(|&line| !buffer.line_is_blank(line))
                .unwrap_or(last_line),
        );
        blocks.push((hash, laid));
        previous_block = Some(i);
    }
    if let (Some(previous_line), Some(previous_block)) = (previous_line, previous_block) {
        append_blank_rows(
            previous_line + 1..buffer.line_count(),
            previous_block,
            &blocks[previous_block].1,
            &mut y,
            &mut blank_rows,
            &mut scanned,
        );
    }
    debug_assert!(
        blank_rows.windows(2).all(|w| w[0].at < w[1].at && w[0].y < w[1].y),
        "块间空行按原文位置与 y 排好（查询靠二分）"
    );
    cx.memo.sweep(blocks.iter().map(|(_, b)| &*b.memo));
    let wanted = std::mem::take(&mut cx.wanted);
    let mut ranges = parsed.ranges.clone();
    if let Some(l) = live
        && let Some(r) = ranges.get_mut(l.block)
    {
        *r = l.range.clone();
    }
    let phantom = slot.map(|(i, at, x, y, h)| crate::phantom::PhantomSlot {
        at,
        x,
        y: tops[i] + y,
        h,
    });
    let laid = Laid {
        key,
        blocks,
        tops,
        starts,
        chars,
        ranges,
        height: y,
        live: live.map(|l| (l.clone(), preedit.clone())),
        upstream: None,
        phantom,
        phantom_preedit: slot.and(preedit),
        blank_rows,
    };
    (laid, wanted)
}

/// 光标所在顶层块的原文与叶子块位置（相对顶层块）。
#[derive(Hash)]
pub(crate) struct LiveRaw {
    block: usize,
    text: Arc<str>,
    leaf: Range<usize>,
    parsed_end: usize,
    caret: usize,
    prose: bool,
    preedit: Option<Arc<str>>,
}

fn live_raw(buffer: &Buffer, live: &LiveLeaf, preedit: Option<Arc<str>>) -> LiveRaw {
    let start = live.range.start;
    LiveRaw {
        block: live.block,
        text: buffer.slice(live.range.clone()).into_owned().into(),
        leaf: live.leaf.start.saturating_sub(start)..live.leaf.end.saturating_sub(start),
        parsed_end: live.parsed_end.saturating_sub(start),
        caret: live.at.saturating_sub(start),
        prose: live.prose,
        preedit: preedit.filter(|p| !p.is_empty() && (live.prose || live.table)),
    }
}

/// 排一个顶层块；`raw` 是光标所在时的原文。
pub(crate) fn lay_block(
    cx: &mut Cx<'_, '_>,
    block: &Block,
    width: f32,
    env: Env,
    raw: Option<&LiveRaw>,
) -> LaidBlock {
    let mut out = Out::default();
    cx.text.clear();
    cx.chars = 0;
    cx.toggles.clear();
    cx.memo.take_touched();
    cx.raw = raw.map(|r| {
        Raw::new(
            Arc::clone(&r.text),
            r.leaf.clone(),
            r.parsed_end,
            Drift::NONE,
            r.caret,
            r.prose,
            r.preedit.clone(),
        )
    });
    cx.preedit = false;
    cx.cell = None;
    let mut flow = cx.block(block, 0.0, 0.0, width, env, &mut out);
    // 光标所在的叶子块在块里没找到（列表里的公式这类没有原文对照的块）：整块显示原文。
    if let Some(raw) = cx.raw.as_mut().filter(|r| !r.done) {
        raw.leaf = 0..raw.block.len();
        raw.parsed_end = raw.block.len();
        raw.kind = raw.guess();
        out = Out::default();
        cx.text.clear();
        cx.chars = 0;
        flow = cx.raw_with_preview(block, 0.0, 0.0, width, env, &mut out);
    }
    cx.raw = None;
    let mut laid = LaidBlock::new(
        flow.height,
        out.items,
        out.anchors,
        cx.text.as_str().into(),
        cx.chars,
        cx.memo.take_touched(),
    );
    laid.preedit = cx.preedit;
    laid.scrolls = out.scrolls;
    laid.preview = out.preview;
    laid
}

/// 按起点排序的区间与「到此为止最大终点」。
fn raw_intervals(ranges: impl Iterator<Item = Range<usize>>) -> Vec<(usize, usize)> {
    let mut v: Vec<(usize, usize)> = ranges.map(|r| (r.start, r.end)).collect();
    v.sort_unstable();
    let mut max = 0;
    for item in &mut v {
        max = max.max(item.1);
        item.1 = max;
    }
    v
}

/// 是否有区间满足 start < at < end。
fn inside_raw(intervals: &[(usize, usize)], at: usize) -> bool {
    let n = intervals.partition_point(|&(start, _)| start < at);
    n > 0 && intervals[n - 1].1 > at
}
