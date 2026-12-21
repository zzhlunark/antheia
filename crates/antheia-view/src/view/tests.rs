//! 通过 cpui 的正常帧入口验证自绘编辑区的指针与窗口焦点行为。

use cpui::{App, Context, Frame, FrameOutput, Offscreen, Rect, Sizing, Theme, Ui};

use crate::DocEditor;

struct EditorApp {
    editor: DocEditor,
}

impl App for EditorApp {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.editor.show(ui, 1, Sizing::FILL, Sizing::FILL);
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        self.editor.paint(frame, rect);
    }
}

struct Harness {
    ctx: Context,
    target: Offscreen,
    app: EditorApp,
}

impl Harness {
    fn new(text: &str) -> Self {
        let mut harness = Self {
            ctx: Context::new(Theme::light()),
            target: Offscreen::new(500.0, 300.0, 1.0).expect("离屏编辑区"),
            app: EditorApp { editor: DocEditor::new(text, None) },
        };
        harness.app.editor.focus();
        harness.frame();
        harness.frame();
        assert!(harness.app.editor.is_focused());
        harness
    }

    fn frame(&mut self) -> FrameOutput {
        self.ctx.frame(&mut self.target, &mut self.app)
    }
}

#[test]
fn editor_tracks_pointer_motion_within_its_custom_area() {
    let mut harness = Harness::new("text");
    harness.ctx.input.pointer = Some((80.0, 80.0));
    harness.frame();

    harness.ctx.input.pointer = Some((100.0, 90.0));

    assert!(!harness.ctx.hover_changed());
    assert!(harness.ctx.pointer_moved());
}

#[test]
fn window_focus_controls_caret_paint_and_animation() {
    let mut harness = Harness::new("abcdefghij");
    assert!(harness.app.editor.caret_drawn.is_some());
    harness.app.editor.select_range(4..4);
    harness.frame();

    harness.ctx.set_window_focused(false);
    harness.frame();

    assert!(harness.app.editor.is_focused());
    assert!(harness.app.editor.caret_drawn.is_none());
    assert!(!harness.app.editor.animating);
    std::thread::sleep(antheia_theme::motion::CARET_HOLD + std::time::Duration::from_millis(20));
    harness.frame();
    let output = harness.frame();
    assert!(!output.repaint);
    assert!(output.wake.is_none());

    harness.ctx.set_window_focused(true);
    harness.frame();

    assert!(harness.app.editor.is_focused());
    assert!(harness.app.editor.caret_drawn.is_some());
}

#[test]
fn window_focus_loss_ends_selection_drag_without_changing_selection() {
    let mut harness = Harness::new("abcdefghijklmnopqrstuv");
    let (x, y) = harness.app.editor.origin;
    harness.ctx.input.pointer = Some((x + 2.0, y + 8.0));
    harness.ctx.input.pressed = true;
    harness.ctx.input.down = true;
    harness.frame();
    harness.ctx.input.pointer = Some((x + 70.0, y + 8.0));
    harness.frame();
    assert!(harness.app.editor.engine.dragging);
    let selection = harness.app.editor.engine.buffer().selection();
    assert!(!selection.is_empty());

    harness.ctx.set_window_focused(false);
    harness.frame();

    assert!(harness.app.editor.drag_anchor.is_none());
    assert!(!harness.app.editor.engine.dragging);
    assert_eq!(harness.app.editor.engine.buffer().selection(), selection);
    harness.ctx.set_window_focused(true);
    harness.frame();
    harness.ctx.input.pointer = Some((x + 130.0, y + 8.0));
    harness.frame();
    assert_eq!(harness.app.editor.engine.buffer().selection(), selection);
}

#[test]
fn window_focus_loss_stops_middle_button_and_scrollbar_modes() {
    let mut harness = Harness::new(&"text\n\n".repeat(40));
    let (x, y) = harness.app.editor.origin;
    harness.ctx.input.pointer = Some((x + 20.0, y + 10.0));
    harness.ctx.input.middle_pressed = true;
    harness.ctx.input.middle_down = true;
    harness.frame();
    harness.ctx.input.pointer = Some((x + 20.0, y + 60.0));
    harness.frame();
    assert!(harness.app.editor.auto_scroll.is_some_and(|scroll| scroll.held));
    harness.app.editor.bar.drag = Some((y, harness.app.editor.scroll_y));
    harness.app.editor.glide = Some((100.0, std::time::Instant::now(), harness.app.editor.scroll_y));
    harness.app.editor.link_hover = Some(("https://example.com".into(), x, y));
    harness.app.editor.table_hover = Some((0, 0));
    harness.app.editor.bar.hover(true);
    let scroll_y = harness.app.editor.scroll_y;

    harness.ctx.set_window_focused(false);
    harness.frame();

    assert!(harness.app.editor.auto_scroll.is_none());
    assert!(harness.app.editor.bar.drag.is_none());
    assert!(harness.app.editor.glide.is_none());
    assert!(harness.app.editor.link_hover.is_none());
    assert!(harness.app.editor.table_hover.is_none());
    assert!(!harness.app.editor.bar.hover(false));
    assert_eq!(harness.app.editor.scroll_y, scroll_y);
    harness.ctx.set_window_focused(true);
    harness.frame();
    assert_eq!(harness.app.editor.scroll_y, scroll_y);
}

#[test]
fn window_focus_loss_preserves_ime_until_a_following_commit() {
    let mut harness = Harness::new("");
    harness.ctx.input.preedit = "ni".into();
    harness.ctx.input.preedit_cursor = Some((2, 2));
    harness.frame();
    assert_eq!(harness.app.editor.text(), "ni");
    assert!(harness.app.editor.ime.marked().is_some());

    harness.ctx.set_window_focused(false);
    harness.frame();

    assert_eq!(harness.app.editor.text(), "ni");
    assert!(harness.app.editor.ime.marked().is_some());
    assert!(harness.app.editor.is_focused());
    harness.ctx.input.preedit.clear();
    harness.ctx.input.text = "你".into();
    harness.frame();
    assert_eq!(harness.app.editor.text(), "你");
    assert!(harness.app.editor.ime.marked().is_none());
    harness.ctx.set_window_focused(true);
    harness.frame();
    assert_eq!(harness.app.editor.text(), "你");
}

#[test]
fn jump_to_heading_starts_scroll_in_readonly_mode() {
    let text = (0..8)
        .map(|i| format!("# 标题 {i}\n\n这是一段正文，用来让后面的标题离开视口。\n\n"))
        .collect::<String>();
    let mut harness = Harness::new(&text);
    harness.app.editor.set_readonly(true);
    harness.frame();

    let heading = harness.app.editor.outline()[4].at;
    harness.app.editor.jump_to(heading);

    assert!(
        harness.app.editor.glide.is_some(),
        "阅读模式下点击标题也应设置滚动目标"
    );
    for _ in 0..24 {
        harness.frame();
    }
    assert!(harness.app.editor.scroll_y > 0.0);
}
