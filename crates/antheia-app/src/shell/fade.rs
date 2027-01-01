//! 浮层淡出：菜单、命令面板、对话框关上后不立刻消失，而是用进场的 2/3 时长淡出。
//!
//! 淡出期间由 `Ui::reveal` 保持内容在画、但不接指针、不进 Tab 序、焦点清掉；状态已经清空的
//! 浮层画的是关闭前留下的残影（`Ghosts`）。

use cpui::Ui;

/// 各浮层关闭前最后一帧的内容，淡出时照着画。
#[derive(Default)]
pub(crate) struct Ghosts {
    pub menu: Option<super::menu::MenuGhost>,
    pub palette: Option<super::overlay::PaletteGhost>,
    pub confirm: Option<super::confirm::ConfirmGhost>,
    pub link: Option<(String, String)>,
    pub history: Option<super::history_view::HistoryView>,
    pub table: Option<super::table_grid::TablePicker>,
}

/// 开合一个浮层：打开时按 `FAST` 进场，关上后按 `exit(FAST)` 淡出，减少动效时直接到位。
///
/// `f` 收到此刻的进度 0..=1。返回 `None` 表示已完全隐藏（调用方丢掉残影）；淡出期间返回
/// `Some`，但里面的点击都不算数。
pub(crate) fn fade<R>(ui: &mut Ui<'_>, key: &'static str, open: bool, f: impl FnOnce(&mut Ui<'_>, f32) -> R) -> Option<R> {
    let k = if open { super::controls::appear(ui, key) } else { super::controls::vanish(ui, key) };
    let mut out = None;
    ui.reveal(("fade", key), open).children(|ui, _| out = Some(f(ui, k)));
    if !open && k <= 0.0 {
        return None;
    }
    out
}

#[cfg(test)]
mod tests {
    use cpui::{App, Context, Offscreen, Theme, Ui};

    /// 开着或关着的一个浮层，记下每帧的结果。
    struct Pop {
        open: bool,
        seen: Option<Option<f32>>,
        clicked: bool,
    }

    impl App for Pop {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            super::super::controls::next_frame();
            let mut clicked = false;
            let k = super::fade(ui, "test-pop", self.open, |ui, k| {
                clicked = ui.button("ok").clicked();
                k
            });
            self.seen = Some(k);
            self.clicked |= clicked;
        }
    }

    #[test]
    fn closing_fades_out_then_hides() {
        use std::time::{Duration, Instant};

        let mut target = Offscreen::new(200.0, 120.0, 1.0).unwrap();
        let mut ctx = Context::new(Theme::light());
        let mut pop = Pop { open: true, seen: None, clicked: false };
        let start = Instant::now();
        for frame in 0..3 {
            ctx.input.time = Some(start + Duration::from_millis(frame * 16));
            ctx.frame(&mut target, &mut pop);
        }
        let mut now = start + Duration::from_millis(200);
        ctx.input.time = Some(now);
        ctx.frame(&mut target, &mut pop);
        assert_eq!(pop.seen, Some(Some(1.0)), "进场走完");

        pop.open = false;
        now += Duration::from_millis(16);
        ctx.input.time = Some(now);
        ctx.frame(&mut target, &mut pop);
        let k = pop.seen.flatten().expect("关上的那一帧仍在画");
        assert!(k > 0.0, "残影从当前进度开始淡出：{k}");
        // 按约 60 帧/秒继续画：进度一路降到 0 后不再画。
        let (mut last, mut frames) = (k, 0);
        while let Some(Some(k)) = pop.seen {
            assert!(k <= last, "淡出只减不增");
            last = k;
            frames += 1;
            assert!(frames < 30, "淡出迟迟不结束");
            now += Duration::from_millis(16);
            ctx.input.time = Some(now);
            ctx.frame(&mut target, &mut pop);
        }
        assert_eq!(pop.seen, Some(None));
        assert!(!pop.clicked);
    }
}
