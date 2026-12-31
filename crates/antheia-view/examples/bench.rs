//! 可复现的性能基准：约 1 MB 的混合 Markdown（中英文、表格、代码、公式），离屏绘制，不开窗口。
//! 量打开、正中逐字输入、连续滚动、整帧重画（两种窗口尺寸）、空闲帧与内存。
//!
//! `CARGO_PROFILE_RELEASE_LTO=off cargo run --release -p antheia-view --example bench [-- 轮数 [输入字数]]`

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use antheia_view::{DocEditor, Fonts};
use cpui::{App, Context, Frame, FrameOutput, Offscreen, Rect, Sizing, Theme, Ui};

/// 数分配器里还占着的字节与分配次数。
struct Count;
static LIVE: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        let n = LIVE.fetch_add(l.size() as isize, Ordering::Relaxed) + l.size() as isize;
        PEAK.fetch_max(n as usize, Ordering::Relaxed);
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        LIVE.fetch_sub(l.size() as isize, Ordering::Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        ALLOCS.fetch_add(1, Ordering::Relaxed);
        let d = new as isize - l.size() as isize;
        let n = LIVE.fetch_add(d, Ordering::Relaxed) + d;
        PEAK.fetch_max(n.max(0) as usize, Ordering::Relaxed);
        unsafe { System.realloc(p, l, new) }
    }
}

#[global_allocator]
static A: Count = Count;

struct Bench {
    editor: DocEditor,
}

impl App for Bench {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.editor.show(ui, 1, Sizing::FILL, Sizing::FILL);
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.editor.paint(frame, rect);
    }
}

/// 拼出约 1 MiB 的文档：各种块都有（表格、代码、公式、列表、引用、图片占位、中文）。
fn fixture() -> String {
    let parts = [
        include_str!("../../../tests/fixtures/render-coverage.md"),
        include_str!("../../../tests/fixtures/readme/山居笔记.md"),
        include_str!("../../../tests/fixtures/readme/读书清单.md"),
        include_str!("../../../tests/fixtures/stability-mix.md"),
    ];
    let mut text = String::new();
    let mut i = 0;
    while text.len() < 1 << 20 {
        text.push_str(parts[i % parts.len()]);
        text.push_str("\n\n");
        i += 1;
    }
    text
}

/// 正中之后第一个普通段落的行尾，在那里输入。`quiet` 为真时跳过挨着公式块、代码块、表格、脚注、HTML 的
/// 段落（那里的改动退回全文解析），为假时反过来找紧挨它们的段落。
fn middle(text: &str, quiet: bool) -> usize {
    let mut at = text.len() / 2;
    while !text.is_char_boundary(at) {
        at += 1;
    }
    let lines: Vec<&str> = text[at..].split_inclusive('\n').collect();
    let mut pos = at + lines.first().map_or(0, |l| l.len());
    for (i, line) in lines.iter().enumerate().skip(1) {
        let t = line.trim_end();
        let plain = t.chars().next().is_some_and(|c| c.is_alphabetic() && !c.is_ascii_digit());
        let near = lines[i.saturating_sub(3)..(i + 4).min(lines.len())]
            .iter()
            .any(|l| ["$$", "```", "|", "[^", "<", "---"].iter().any(|k| l.contains(k)));
        if plain && !t.contains('|') && !t.contains('$') && near != quiet {
            return pos + t.len();
        }
        pos += line.len();
    }
    at
}

/// 一组帧的耗时：整帧、其中排版（含应用的 `ui`）与绘制。
#[derive(Default)]
struct Step {
    total: Vec<Duration>,
    layout: Vec<Duration>,
    paint: Vec<Duration>,
    allocs: usize,
}

impl Step {
    /// 跑一帧并记下耗时与分配。
    fn frame(&mut self, ctx: &mut Context, target: &mut Offscreen, app: &mut Bench, before: impl FnOnce(&mut Bench)) -> FrameOutput {
        let a = ALLOCS.load(Ordering::Relaxed);
        let t = Instant::now();
        before(app);
        let out = ctx.frame(target, app);
        self.total.push(t.elapsed());
        self.allocs += ALLOCS.load(Ordering::Relaxed) - a;
        if let Some(f) = ctx.frame_times().last() {
            self.layout.push(f.layout);
            self.paint.push(f.paint);
        }
        out
    }

    fn report(&self, name: &str) {
        let n = self.total.len().max(1);
        println!(
            "{name}: p50 {:.3} ms，p99 {:.3} ms，最慢 {:.3} ms（排版 p50 {:.3}，绘制 p50 {:.3}），每帧分配 {} 次",
            pct(&self.total, 50),
            pct(&self.total, 99),
            pct(&self.total, 100),
            pct(&self.layout, 50),
            pct(&self.paint, 50),
            self.allocs / n
        );
    }
}

/// 按 `FrameOutput` 驱动 1 秒：要求重画就立刻出下一帧，定了闹钟就睡到那时，都没有就不再出帧。
fn idle(ctx: &mut Context, target: &mut Offscreen, app: &mut Bench, name: &str) {
    let (start, mut step, mut busy) = (Instant::now(), Step::default(), Duration::ZERO);
    let mut out = step.frame(ctx, target, app, |_| {});
    while start.elapsed() < Duration::from_secs(1) {
        if !out.repaint {
            match out.wake {
                Some(at) => std::thread::sleep(at.saturating_duration_since(Instant::now())),
                None => break,
            }
        }
        out = step.frame(ctx, target, app, |_| {});
    }
    busy += step.total.iter().sum::<Duration>();
    let n = step.total.len();
    println!("{name}: 1 秒内 {n} 帧，忙 {:.1} ms（{:.1}% CPU）", ms(busy), ms(busy) / 10.0);
}

/// 第 `p` 百分位（毫秒）。
fn pct(v: &[Duration], p: usize) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut t = v.to_vec();
    t.sort();
    let i = ((t.len() - 1) * p).div_ceil(100);
    ms(t[i])
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// 进程峰值常驻内存（KB），只在 Linux 上有。
fn peak_rss() -> Option<usize> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = s.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn fonts() -> Fonts {
    Fonts {
        prose: vec!["Noto Sans CJK SC".into(), "DejaVu Sans".into()],
        english: vec!["DejaVu Sans".into()],
        mono: vec!["DejaVu Sans Mono".into()],
        math: vec![],
        ui: vec![],
        ..Fonts::default()
    }
}

fn main() {
    let arg = |i: usize, or: usize| std::env::args().nth(i).and_then(|n| n.parse().ok()).unwrap_or(or);
    let (rounds, keys) = (arg(1, 1), arg(2, 200));
    let text = fixture();
    let fonts = fonts();
    let mut target = Offscreen::with_fonts(1200.0, 800.0, 1.0, &fonts.font_set()).expect("离屏目标");
    let mut ctx = Context::new(Theme { motion: 0.0, ..Theme::light() });
    ctx.profile_frames(true);
    println!("文档 {} KB，{} 行", text.len() / 1024, text.lines().count());

    for round in 0..rounds {
        let base = LIVE.load(Ordering::Relaxed);
        let a0 = ALLOCS.load(Ordering::Relaxed);
        let t = Instant::now();
        let mut app = Bench { editor: DocEditor::new(&text, None) };
        let parsed = t.elapsed();
        app.editor.focus();
        ctx.frame(&mut target, &mut app);
        let open = t.elapsed();
        println!(
            "[{round}] 打开 {:.1} ms（解析 {:.1}，首帧排版+绘制 {:.1}），分配 {} 次，常驻 {} KB",
            ms(open),
            ms(parsed),
            ms(open - parsed),
            ALLOCS.load(Ordering::Relaxed) - a0,
            (LIVE.load(Ordering::Relaxed) - base) / 1024
        );

        // 正中逐字输入：每个字后画一帧（排版 + 绘制）。先在普通段落，再在紧挨公式块的段落。
        for (quiet, name) in [(true, "普通段落"), (false, "紧挨公式块等（全文重解析）")] {
            let at = middle(&app.editor.text(), quiet);
            app.editor.select_range(at..at);
            ctx.frame(&mut target, &mut app);
            let mut typing = Step::default();
            for i in 0..keys {
                let c = if i % 10 == 9 { " " } else { "字" };
                typing.frame(&mut ctx, &mut target, &mut app, |app| app.editor.insert(c));
            }
            typing.report(&format!("[{round}] 正中{name}输入 {keys} 字"));
        }

        // 方向键：在大文档中部上下移动光标（按显示行找下一行）。
        let mut arrows = Step::default();
        for i in 0..40 {
            arrows.frame(&mut ctx, &mut target, &mut app, |app| {
                app.editor.engine.move_vertical(i % 4 < 2, false, None);
            });
        }
        arrows.report(&format!("[{round}] 方向键上下 40 次"));

        // 连续滚动：每帧下移 37 px。
        let mut scroll = Step::default();
        let start = app.editor.scroll_y;
        for i in 0..240 {
            let y = start + 37.0 * (i + 1) as f32;
            scroll.frame(&mut ctx, &mut target, &mut app, |app| app.editor.scroll_y = y);
        }
        scroll.report(&format!("[{round}] 滚动 240 帧"));

        // 空闲：像窗口的事件循环那样只在要求重画或定时唤醒时出帧，数 1 秒里画了几帧。
        // 先停 0.6 秒让光标进入呼吸，再看停止呼吸之后（静止，需要第三个参数为 1，多等 30 秒）。
        std::thread::sleep(Duration::from_millis(600));
        idle(&mut ctx, &mut target, &mut app, &format!("[{round}] 光标呼吸中"));
        if arg(3, 0) == 1 {
            std::thread::sleep(Duration::from_secs(30));
            idle(&mut ctx, &mut target, &mut app, &format!("[{round}] 静止"));
        }
        println!("[{round}] 结束时常驻 {} KB", (LIVE.load(Ordering::Relaxed) - base) / 1024);
        drop(app);
    }

    // 整帧重画：同一篇在两种窗口尺寸下，每帧翻一整页（像 PageDown），画面全部换新。
    for (w, h) in [(1200.0, 800.0), (2560.0, 1440.0)] {
        let mut target = Offscreen::with_fonts(w, h, 1.0, &fonts.font_set()).expect("离屏目标");
        let mut app = Bench { editor: DocEditor::new(&text, None) };
        app.editor.scroll_y = 20000.0;
        ctx.frame(&mut target, &mut app);
        let mut full = Step::default();
        let mut area = 0.0;
        for i in 0..30 {
            let y = 20000.0 + h * (i + 1) as f32;
            area += full.frame(&mut ctx, &mut target, &mut app, |app| app.editor.scroll_y = y).damaged;
        }
        full.report(&format!("整帧重画 {w}x{h}"));
        println!("  平均重画面积 {:.0}%", area / 30.0 / (w * h) * 100.0);
    }
    println!(
        "分配器峰值 {} KB，进程峰值常驻 {} KB",
        PEAK.load(Ordering::Relaxed) / 1024,
        peak_rss().map_or("?".into(), |k| k.to_string())
    );
}
