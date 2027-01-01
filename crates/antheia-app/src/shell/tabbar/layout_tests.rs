//! 标题栏与标签拖动的回归测试。

use std::time::{Duration, Instant};

use cpui::{App, Context, FrameOutput, Key, Offscreen, Theme, Ui};

use super::{Workbench, drag_target, index_after_move};

#[test]
fn drag_target_follows_slot_midpoints_and_clamps_to_the_tab_range() {
    let slot = 168.0 + 2.0 * super::FOOT;

    assert_eq!(drag_target(0.49 * slot, slot, 5), 0);
    assert_eq!(drag_target(0.51 * slot, slot, 5), 1);
    assert_eq!(drag_target(3.49 * slot, slot, 5), 3);
    assert_eq!(drag_target(3.51 * slot, slot, 5), 4);
    assert_eq!(drag_target(20.0 * slot, slot, 5), 4);
    assert_eq!(drag_target(-20.0, slot, 5), 0);
}

#[test]
fn active_tab_index_tracks_a_stable_active_id_during_reorder() {
    let forward: Vec<usize> = (0..5).map(|i| index_after_move(i, 1, 4)).collect();
    assert_eq!(forward, [0, 4, 1, 2, 3]);

    let backward: Vec<usize> = (0..5).map(|i| index_after_move(i, 4, 1)).collect();
    assert_eq!(backward, [0, 2, 3, 4, 1]);
    assert_eq!(index_after_move(3, 3, 3), 3);
}

struct Chrome {
    workbench: Workbench,
    card_x: f32,
}

impl App for Chrome {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        super::super::controls::next_frame();
        let edge = if ui.window_maximized() { 0 } else { 1 };
        ui.stack().fill().p(edge).children(|ui| {
            self.workbench.titlebar(ui, self.card_x);
        });
    }
}

struct ChromeHarness {
    ctx: Context,
    target: Offscreen,
    app: Chrome,
    now: Instant,
}

impl ChromeHarness {
    fn new(width: f32, scale: f32, count: usize, reduce_motion: bool) -> Self {
        let mut workbench = Workbench::start(Vec::new(), false);
        workbench.settings.reduce_motion = reduce_motion;
        for _ in 1..count {
            workbench.new_tab();
        }
        for (i, tab) in workbench.tabs.iter_mut().enumerate() {
            tab.editor.path = Some(format!("Tab-{}", i + 1).into());
        }
        workbench.active = 0;
        let mut harness = Self {
            ctx: Context::new(Theme::light()),
            target: Offscreen::new(width, 100.0, scale).expect("标题栏离屏测试"),
            app: Chrome {
                workbench,
                card_x: 8.0,
            },
            now: Instant::now(),
        };
        harness.frame(Duration::ZERO);
        harness.frame(super::FAST);
        harness
    }

    fn frame(&mut self, elapsed: Duration) -> FrameOutput {
        self.now += elapsed;
        self.ctx.input.time = Some(self.now);
        self.ctx.frame(&mut self.target, &mut self.app)
    }

    fn tab_position(&self, title: &str) -> Option<(f32, f32)> {
        self.ctx.accessibility().nodes.iter().find_map(|(_, node)| {
            let bounds = node.bounds()?;
            (node.value() == Some(title)).then(|| {
                let anchor = (bounds.x0 + 12.0) as f32;
                (anchor, ((bounds.y0 + bounds.y1) * 0.5) as f32)
            })
        })
    }

    fn order(&self) -> Vec<u64> {
        self.app.workbench.tabs.iter().map(|tab| tab.id).collect()
    }

    fn point(&mut self, position: (f32, f32)) {
        self.ctx.input.pointer = Some(position);
        self.frame(Duration::from_millis(16));
    }

    fn press(&mut self, position: (f32, f32)) {
        self.point(position);
        self.ctx.input.pressed = true;
        self.ctx.input.down = true;
        self.frame(Duration::from_millis(16));
    }

    fn release(&mut self) -> FrameOutput {
        self.ctx.input.down = false;
        self.ctx.input.released = true;
        self.frame(Duration::from_millis(16))
    }
}

#[test]
fn narrow_high_dpi_titlebar_keeps_tabs_and_window_actions_aligned() {
    const WIDTH: f32 = 520.0;
    let mut h = ChromeHarness::new(WIDTH, 1.5, 5, true);
    let (x, y) = h.tab_position("Tab-1").expect("首个标签可见");
    assert!((x - 79.0).abs() < 2.0, "首个标签横坐标 {x}");
    assert!((y - 21.0).abs() < 2.0, "标题栏文字中线 {y}");
    h.app.card_x = super::super::frame::card_x(super::super::frame::SIDE_W, 1.0);
    h.frame(Duration::from_millis(16));
    let shifted = h.tab_position("Tab-1").expect("展开侧栏后首个标签可见");
    assert!(
        (shifted.0 - (x + 240.0)).abs() < 2.0,
        "标签随页面移动 {}",
        shifted.0
    );
    assert!((shifted.1 - y).abs() < 2.0);
    h.ctx.set_window_maximized(true);
    h.frame(Duration::from_millis(16));
    let (max_x, max_y) = h.tab_position("Tab-1").expect("最大化后首个标签可见");
    assert!((max_x - shifted.0).abs() <= 1.5);
    assert!((max_y - shifted.1).abs() <= 1.5);
    h.press((WIDTH - 115.0, 20.0));
    assert!(h.release().minimize_window);
    h.press((WIDTH - 69.0, 20.0));
    assert_eq!(h.release().window_maximized, Some(false));
    h.press((WIDTH - 152.0, 20.0));
    h.release();
    assert!(h.app.workbench.show_settings);
}

#[test]
fn dragging_moves_neighbor_and_commits_once_on_release() {
    let mut h = ChromeHarness::new(1000.0, 1.0, 3, false);
    let initial = h.order();
    let origin = h.tab_position("Tab-1").expect("首个标签可见");
    let next = h.tab_position("Tab-2").expect("第二个标签可见");
    h.press(origin);
    let output = h.frame(Duration::from_millis(16));
    assert!(!output.drag_window);
    h.point((origin.0 + 2.0, origin.1));
    assert_eq!(h.tab_position("Tab-1"), Some(origin), "阈值内标签原位");
    h.point(next);
    h.frame(Duration::from_millis(16));
    assert_eq!(h.order(), initial);
    h.frame(super::FAST / 2);
    let neighbor = h.tab_position("Tab-2").expect("相邻标签可见");
    assert!((origin.0..next.0).contains(&neighbor.0), "相邻标签平滑让位");
    h.release();
    assert_eq!(h.order(), [initial[1], initial[0], initial[2]]);
    assert_eq!(h.app.workbench.tabs[h.app.workbench.active].id, initial[0]);
    assert!(h.app.workbench.menu.is_none());
    h.point((0.0, 80.0));
    h.frame(super::FAST);
    assert!(!h.frame(super::FAST).repaint, "落位后停止重绘");
}

#[test]
fn dragging_diagonally_out_of_bounds_still_commits_at_the_edge_slots() {
    let mut h = ChromeHarness::new(1000.0, 1.0, 3, true);
    let initial = h.order();
    let origin = h.tab_position("Tab-2").expect("第二个标签可见");
    h.press(origin);
    h.point((-40.0, 140.0));
    h.frame(Duration::from_millis(16));
    h.release();
    assert_eq!(h.order(), [initial[1], initial[0], initial[2]]);

    let origin = h.tab_position("Tab-2").expect("活动标签可见");
    h.press(origin);
    h.point((1040.0, 140.0));
    h.frame(Duration::from_millis(16));
    h.release();
    assert_eq!(h.order(), [initial[0], initial[2], initial[1]]);
}

#[test]
fn reduced_motion_snaps_neighbors_and_escape_cancels() {
    let mut h = ChromeHarness::new(1000.0, 1.0, 3, true);
    let initial = h.order();
    let origin = h.tab_position("Tab-1").expect("首个标签可见");
    let next = h.tab_position("Tab-2").expect("第二个标签可见");
    h.press(origin);
    h.point(next);
    h.frame(Duration::from_millis(16));
    assert_eq!(h.tab_position("Tab-2"), Some(origin));
    assert_eq!(h.order(), initial);
    h.ctx.input.push_key(Key::Escape);
    h.frame(Duration::from_millis(16));
    h.release();
    assert_eq!(h.order(), initial);
    assert_eq!(h.tab_position("Tab-1"), Some(origin));
}
