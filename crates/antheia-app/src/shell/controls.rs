//! 自研的小控件：图标按钮、开关、分段选择、分隔线。外观全部取设计令牌。

use antheia_theme::Theme;
use cpui::{Response, Ui};

use super::look::{hover, icon, rgb};

/// 图标按钮：方形、扁平、悬停淡底（大按钮圆角 8，小按钮 6）；`on` 时正文色加中性底。
/// 返回响应（`clicked()` 判断点击）。
pub(crate) fn icon_button(
    ui: &mut Ui<'_>,
    t: &Theme,
    name: &str,
    tip: &str,
    size: f32,
    on: bool,
) -> Response {
    let color = if on { rgb(t.text) } else { rgb(t.text_muted) };
    let (h, sel) = (hover(t), rgb(t.segment_bg));
    let glyph = (size * 0.56).round().clamp(12.0, 18.0);
    let radius = if size >= 28.0 {
        super::frame::ROW_R
    } else {
        super::frame::SMALL_R
    };
    let (_, r) = ui
        .row()
        .size(size, size)
        .center()
        .rounded(radius)
        .when(on, |c| c.bg(sel))
        .hover(move |s| s.bg(h))
        // 按下时底色更深一点，松开回到悬停色（过渡由 cpui 的悬停动效带）。
        .active(move |s| s.bg(sel))
        .children_with_response(|ui| {
            ui.glyph(icon(name), glyph, color);
        });
    super::tip::tip(&r, tip);
    r
}

/// 指针在 `r` 的范围里（含它的子控件上）。`hovered()` 只认最上层那个控件，悬停在子项上时
/// 容器自己并不算悬停，用来判断「点在浮层外」会把点在里面的也当成外面。
pub(crate) fn over(ui: &Ui<'_>, r: &Response) -> bool {
    ui.input()
        .pointer
        .is_some_and(|(x, y)| r.rect().contains(x, y))
}

/// 竖分隔线。
pub(crate) fn vsep(ui: &mut Ui<'_>, t: &Theme) {
    ui.row().px(5).children(|ui| {
        ui.row().size(1, 16).bg(rgb(t.border)).children(|_| {});
    });
}

/// 开关：轨道 34×20，旋钮 16，滑动有缓动。返回是否被点了。
pub(crate) fn switch(ui: &mut Ui<'_>, t: &Theme, key: &str, on: bool) -> bool {
    let k = toggle(ui, ("switch", key), on, antheia_theme::motion::FAST);
    let track = rgb(t.border_strong).mix(rgb(t.accent), k);
    let knob = rgb(t.bg);
    let (_, r) = ui
        .stack()
        .size(34, 20)
        .rounded_full()
        .bg(track)
        .children_with_response(|ui| {
            ui.row()
                .size(16, 16)
                .rounded_full()
                .bg(knob)
                .shadow_sm()
                .offset(2.0 + 14.0 * k, 2.0)
                .children(|_| {});
        });
    r.clicked()
}

/// 分段控件的尺寸：每段定宽（`None` 时按字数）、整体高度、只显示图标（窄窗口）。
#[derive(Clone, Copy)]
pub(crate) struct Seg<'a> {
    pub seg_w: Option<f32>,
    pub h: f32,
    pub icons: Option<&'a [&'a str]>,
}

impl Default for Seg<'_> {
    fn default() -> Self {
        Self {
            seg_w: None,
            h: 28.0,
            icons: None,
        }
    }
}

/// 分段选择：灰槽里一块与卡片同色的选中块滑到当前项（槽圆角 8，选中块按同心圆角 6）。
/// 返回被点中的值。
pub(crate) fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui<'_>,
    t: &Theme,
    options: &[(T, &str)],
    current: T,
) -> Option<T> {
    segmented_with(ui, t, options, current, Seg::default())
}

/// [`segmented`] 的可调尺寸版本。
pub(crate) fn segmented_with<T: Copy + PartialEq>(
    ui: &mut Ui<'_>,
    t: &Theme,
    options: &[(T, &str)],
    current: T,
    seg: Seg<'_>,
) -> Option<T> {
    use super::frame::{ROW_R, inner_radius};
    const PAD: f32 = 2.0;
    let mut picked = None;
    let (h, on_bg, text, muted) = (hover(t), rgb(t.segment_on), rgb(t.text), rgb(t.text_muted));
    // 每段定宽，滑块才知道往哪滑。
    let widths: Vec<f32> = options
        .iter()
        .map(|(_, l)| {
            seg.seg_w.unwrap_or_else(|| {
                l.chars()
                    .map(|c| if c.is_ascii() { 7.0 } else { 12.5 })
                    .sum::<f32>()
                    + 20.0
            })
        })
        .collect();
    let at = options.iter().position(|(v, _)| *v == current).unwrap_or(0);
    let key: String = options.iter().map(|(_, l)| *l).collect();
    let target: f32 = widths[..at].iter().sum();
    // 分段之间走固定时长。按距离缩短时长会让相邻两档在一两帧内跳过。
    use antheia_theme::motion::{BASE, Tween, ease_out_cubic};
    let now = ui.input().time.unwrap_or_else(std::time::Instant::now);
    let animate = ui.theme().motion_enabled(cpui::MotionEffect::Feedback);
    let width = widths[at];
    let (x, pill_w, running) = ui.local_mut(
        ("seg", key.as_str()),
        || (Tween::new(target), Tween::new(width)),
        |(x, w)| {
            if animate {
                x.set(target, BASE, ease_out_cubic, now);
                w.set(width, BASE, ease_out_cubic, now);
            } else {
                x.snap(target);
                w.snap(width);
            }
            (x.value(now), w.value(now), x.running(now) || w.running(now))
        },
    );
    if running {
        ui.request_repaint();
    }
    let total: f32 = widths.iter().sum::<f32>();
    let inner_h = seg.h - 2.0 * PAD;
    let r_in = inner_radius(ROW_R, PAD);
    ui.stack()
        .w(total + 2.0 * PAD)
        .h(seg.h)
        .p(PAD)
        .rounded(ROW_R)
        .bg(rgb(t.segment_bg))
        .overflow_hidden()
        .children(|ui| {
            ui.row()
                .w(pill_w)
                .h(inner_h)
                .rounded(r_in)
                .bg(on_bg)
                .offset(x, 0)
                .children(|_| {});
            ui.row().children(|ui| {
                for (i, &(value, label)) in options.iter().enumerate() {
                    let on = value == current;
                    let (_, r) = ui
                        .row()
                        .w(widths[i])
                        .h(inner_h)
                        .center()
                        .rounded(r_in)
                        .hover(move |s| if on { s } else { s.bg(h) })
                        .children_with_response(|ui| match seg.icons.and_then(|ic| ic.get(i)) {
                            Some(ic) => ui.glyph(icon(ic), 14.0, if on { text } else { muted }),
                            None => {
                                let l = ui.text(label).text_size(12.5).text_color(if on {
                                    text
                                } else {
                                    muted
                                });
                                if on {
                                    l.font_semibold();
                                }
                            }
                        });
                    if seg.icons.is_some() {
                        super::tip::tip(&r, label);
                    }
                    if r.clicked() {
                        picked = Some(value);
                    }
                }
            });
        });
    picked
}

thread_local! {
    /// 描述过的帧数：进场动画按「上一帧还在不在」判断是不是刚出现。
    static FRAME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// 每次描述界面前调用一次。
pub(crate) fn next_frame() {
    FRAME.with(|f| f.set(f.get() + 1));
}

/// 进场进度 0→1：浮层刚出现时从 0 起缓动到 1。
///
/// cpui 的 `animate` 对新键直接给出目标值，没有进场；这里记下上一次描述它的帧，上一帧还在就
/// 接着走，中间断过（关掉又打开）才从 0 重来。不看时间：局部重绘时空闲期间本来就不出帧，
/// 按时间判断会让动画在下一次重绘时重放一遍，看起来就是闪。
pub(crate) fn appear<K: std::hash::Hash + Clone>(ui: &mut Ui<'_>, key: K) -> f32 {
    let frame = FRAME.with(|f| f.get());
    let last = ui.local(("appear-seen", key.clone()), || 0u64);
    ui.local_mut(("appear-seen", key.clone()), || 0, |v| *v = frame);
    let fresh = last + 1 < frame;
    let enter = super::look::motion(antheia_theme::motion::FAST);
    if fresh {
        ui.animate_with(("appear", key.clone()), 0.0, enter);
        // 先落到 0，再朝 1 走。
        ui.request_repaint();
        return ui.animate_with(("appear", key), 0.0, enter);
    }
    ui.animate_with(("appear", key), 1.0, enter)
}

/// [`appear`] 的退场：用进场的 2/3 时长落回 0。
pub(crate) fn disappear<K: std::hash::Hash>(ui: &mut Ui<'_>, key: K) -> f32 {
    use antheia_theme::motion::{FAST, exit};
    ui.animate_with(("appear", key), 0.0, super::look::motion(exit(FAST)))
}

/// 淡出中的 [`disappear`]：同时记下这一帧还在描述它，淡出途中重新打开时从当前进度接着进场。
pub(crate) fn vanish<K: std::hash::Hash + Clone>(ui: &mut Ui<'_>, key: K) -> f32 {
    let frame = FRAME.with(|f| f.get());
    ui.local_mut(("appear-seen", key.clone()), || 0, |v| *v = frame);
    disappear(ui, key)
}

/// 开合进度 0..=1：打开按 `enter` 缓出，关上用它的 2/3；减少动效时直接到位。
pub(crate) fn toggle(
    ui: &mut Ui<'_>,
    key: impl std::hash::Hash,
    on: bool,
    enter: std::time::Duration,
) -> f32 {
    let d = if on {
        enter
    } else {
        antheia_theme::motion::exit(enter)
    };
    ui.animate_with(key, if on { 1.0 } else { 0.0 }, super::look::motion(d))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use cpui::{App, Context, FrameOutput, Offscreen, Ui};

    use super::{Seg, segmented_with};
    use antheia_theme::motion::BASE;

    struct Segments(usize);

    impl App for Segments {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let mut theme = antheia_theme::LIGHT.clone();
            theme.segment_on = antheia_theme::Rgb::hex(0x5544ff);
            segmented_with(
                ui,
                &theme,
                &[(0, "A"), (1, "B"), (2, "C")],
                self.0,
                Seg {
                    seg_w: Some(40.0),
                    ..Seg::default()
                },
            );
        }
    }

    fn next(
        ctx: &mut Context,
        target: &mut Offscreen,
        app: &mut Segments,
        now: Instant,
    ) -> (usize, FrameOutput) {
        ctx.input.time = Some(now);
        let output = ctx.frame(target, app);
        let snapshot = target.snapshot();
        let x = snapshot
            .pixels
            .iter()
            .position(|&pixel| pixel & 0xffffff == 0x5544ff)
            .expect("找到选中块")
            % snapshot.width as usize;
        (x, output)
    }

    #[test]
    fn segmented_pill_retargets_from_its_current_position_and_stops() {
        let mut ctx = Context::new(cpui::Theme::light());
        let mut target = Offscreen::new(160.0, 40.0, 1.0).expect("离屏分段控件");
        let mut app = Segments(0);
        let start = Instant::now();
        let (left, _) = next(&mut ctx, &mut target, &mut app, start);
        app.0 = 1;
        let t = start + Duration::from_millis(16);
        let (x, output) = next(&mut ctx, &mut target, &mut app, t);
        assert_eq!(x, left);
        assert!(output.repaint);
        let t = t + BASE / 4;
        let (moving, _) = next(&mut ctx, &mut target, &mut app, t);
        assert!((left + 1..left + 40).contains(&moving));
        app.0 = 2;
        let (retargeted, _) = next(&mut ctx, &mut target, &mut app, t);
        assert_eq!(moving, retargeted);
        let (right, output) = next(&mut ctx, &mut target, &mut app, t + BASE);
        assert_eq!(right, left + 80);
        assert!(!output.repaint);
    }

    #[test]
    fn segmented_pill_snaps_when_motion_is_disabled() {
        let mut ctx = Context::new(cpui::Theme {
            motion: 0.0,
            ..cpui::Theme::light()
        });
        let mut target = Offscreen::new(160.0, 40.0, 1.0).expect("离屏分段控件");
        let mut app = Segments(0);
        let t = Instant::now();
        let (left, _) = next(&mut ctx, &mut target, &mut app, t);
        app.0 = 2;
        let (right, output) = next(
            &mut ctx,
            &mut target,
            &mut app,
            t + Duration::from_millis(16),
        );
        assert_eq!(right, left + 80);
        assert!(!output.repaint);
    }
}
