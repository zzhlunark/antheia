//! 窗口记忆：移动、缩放停下约 500ms 后写入位置与大小（注销、关机没走关窗流程时也不丢）；
//! 最大化时保留最大化前的正常大小；启动时上次的位置不在任何屏幕上就拉回主屏。

use std::time::{Duration, Instant};

use cpui::Ui;

use super::Workbench;
use crate::session::WindowGeom;

/// 停下多久才写盘。
const SETTLE: Duration = Duration::from_millis(500);

/// 上一帧看到的窗口状态与待写的时刻。
#[derive(Default)]
pub(crate) struct WindowMemo {
    seen: Option<(f32, f32, f32, f32, bool)>,
    /// 最近一次非最大化时的位置与大小。
    normal: Option<WindowGeom>,
    due: Option<Instant>,
}

impl Workbench {
    /// 每帧调用：跟踪窗口变化，停下后写盘。
    pub(crate) fn track_window(&mut self, ui: &mut Ui<'_>) {
        let Some((x, y)) = ui.window_position() else { return };
        let (w, h) = ui.window_size();
        let max = ui.window_maximized();
        let now = (x, y, w, h, max);
        let memo = &mut self.window_memo;
        if !max {
            memo.normal = Some(WindowGeom { x, y, w, h, maximized: false });
        }
        if memo.seen != Some(now) {
            // 第一帧只记下，不算变化。
            if memo.seen.is_some() {
                memo.due = Some(Instant::now() + SETTLE);
            }
            memo.seen = Some(now);
        }
        if let Some(due) = memo.due {
            let left = due.saturating_duration_since(Instant::now());
            if left.is_zero() {
                memo.due = None;
                self.remember_window(ui);
            } else {
                ui.request_repaint_after(left);
            }
        }
    }

    /// 记住窗口位置与大小（下次启动还原）；最大化时记的是最大化前的正常大小。
    pub(crate) fn remember_window(&mut self, ui: &mut Ui<'_>) {
        if let Some((x, y)) = ui.window_position() {
            let (w, h) = ui.window_size();
            let maximized = ui.window_maximized();
            let base = if maximized { self.window_memo.normal.or(self.settings.window) } else { None };
            self.settings.window = Some(match base {
                Some(g) => WindowGeom { maximized: true, ..g },
                None => WindowGeom { x, y, w, h, maximized },
            });
        }
        self.save_settings();
    }

    /// 启动第一帧：窗口不在任何屏幕的可用区域内（拔掉了副屏等）时拉回主屏左上角附近。
    pub(crate) fn keep_window_on_screen(&mut self, ui: &mut Ui<'_>) {
        let Some((x, y)) = ui.window_position() else { return };
        let monitors = ui.monitors();
        if monitors.is_empty() || monitors.iter().any(|m| on_screen(m.work_area, x, y)) {
            return;
        }
        let area = monitors.iter().find(|m| m.primary).unwrap_or(&monitors[0]).work_area;
        ui.set_window_position(area.x + 64.0, area.y + 64.0);
    }
}

/// 标题栏一带（左上角往里一点）落在屏幕里才算看得见。
fn on_screen(area: cpui::Rect, x: f32, y: f32) -> bool {
    let (px, py) = (x + 40.0, y + 16.0);
    px >= area.x && px < area.x + area.w && py >= area.y && py < area.y + area.h
}

#[cfg(test)]
mod tests {
    use super::on_screen;

    #[test]
    fn off_screen_positions_are_detected() {
        let area = cpui::Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1040.0 };
        assert!(on_screen(area, 100.0, 100.0));
        assert!(!on_screen(area, 2500.0, 100.0));
        assert!(!on_screen(area, -300.0, 100.0));
    }
}
