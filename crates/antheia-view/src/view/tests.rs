//! 超过 500 行：这些视图指针和窗口焦点测试通过 cpui 完整帧入口交互。

use cpui::{
    App, Context, Frame, FrameOutput, Key, KeyCode, Mods, Offscreen, Rect, Shortcut, Sizing, Theme,
    Ui,
};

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
        Self::with_buffers(text, 1)
    }

    fn with_buffers(text: &str, buffers: usize) -> Self {
        let mut harness = Self {
            ctx: Context::new(Theme::light()),
            target: Offscreen::new(500.0, 300.0, 1.0)
                .expect("离屏编辑区")
                .with_buffers(buffers),
            app: EditorApp {
                editor: DocEditor::new(text, None),
            },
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

    fn press_enter(&mut self) {
        self.press(Shortcut {
            mods: Mods::default(),
            key: KeyCode::Named(Key::Enter),
        });
    }

    fn press(&mut self, shortcut: Shortcut) {
        self.ctx.input.push_shortcut(shortcut);
        self.frame();
    }

    fn paint_matches_full_repaint(&mut self) {
        let cached = self.target.snapshot().pixels.clone();
        let cached_caret = self.app.editor.caret_drawn;
        self.target.invalidate();
        let output = self.frame();
        assert!(output.drawn, "invalidating the target must repaint it");
        let full_caret = self.app.editor.caret_drawn;
        let width = self.target.snapshot().width as usize;
        let differing = self
            .target
            .snapshot()
            .pixels
            .iter()
            .zip(&cached)
            .enumerate()
            .filter(|(index, (full, cached))| {
                let (x, y) = ((index % width) as f32, (index / width) as f32);
                let in_caret = [cached_caret, full_caret]
                    .into_iter()
                    .flatten()
                    .any(|rect| {
                        Rect::new(rect.x - 2.0, rect.y - 2.0, rect.w + 4.0, rect.h + 4.0)
                            .contains(x, y)
                    });
                full != cached && !in_caret
            })
            .count();
        assert_eq!(differing, 0, "incremental paint diverged from full repaint");
    }

    fn layout_matches_fresh_editor(&self, context: &str) {
        let source = self.app.editor.text().to_owned();
        let caret = self.app.editor.engine.buffer().selection().head;
        let incremental = self.app.editor.engine.laid().expect("incremental layout");
        let mut fresh = Harness::new(&source);
        fresh.app.editor.select_range(caret..caret);
        fresh.frame();
        let rebuilt = fresh.app.editor.engine.laid().expect("full-parse layout");
        assert_eq!(
            incremental.ranges, rebuilt.ranges,
            "{context}: block ranges diverged from a fresh parse for {source:?}"
        );
        assert_eq!(
            incremental.tops, rebuilt.tops,
            "{context}: block positions diverged from a fresh parse for {source:?}"
        );
        assert_eq!(
            incremental.height, rebuilt.height,
            "{context}: height diverged from a fresh parse for {source:?}"
        );
        assert_eq!(
            self.app.editor.engine.caret_point(),
            fresh.app.editor.engine.caret_point(),
            "{context}: caret position diverged from a fresh parse for {source:?}"
        );
    }
}

#[test]
fn enter_with_content_below_keeps_view_layout_stable() {
    let cases = [
        ("horizontal rule", "---\n下文", "---\n".len(), true),
        ("paragraph", "上文\n下文", "上文\n".len(), true),
        (
            "fenced code",
            "```\n代码\n```\n下文",
            "```\n代码\n```\n".len(),
            false,
        ),
        (
            "table after fenced code",
            "```\n代码\n```\n|甲|乙|\n|---|---|\n|丙|丁|\n\n下文",
            "```\n代码\n```\n|甲|乙|\n|---|---|\n|丙|丁|\n\n".len(),
            false,
        ),
        ("heading", "---\n## 下文", "---\n## ".len(), true),
        ("list", "---\n- 下文", "---\n- ".len(), true),
    ];

    for (name, text, caret, should_advance) in cases {
        let mut harness = Harness::with_buffers(text, 3);
        harness.app.editor.select_range(caret..caret);
        harness.frame();
        harness.ctx.set_window_focused(false);
        harness.app.editor.covered = true;
        harness.frame();

        let mut before = harness
            .app
            .editor
            .engine
            .caret_point()
            .expect("initial caret layout");
        for press in 0..6 {
            harness.press_enter();
            let editor = &harness.app.editor;
            let point = editor.engine.caret_point().expect("caret after Enter");
            let layout = editor.engine.laid().expect("layout after Enter");
            let height = layout.height;
            let tops = layout.tops.clone();
            let ranges = layout.ranges.clone();
            if should_advance {
                assert!(
                    point.1 > before.1,
                    "{name}: Enter {} should add a visible row",
                    press + 1
                );
            }
            harness.layout_matches_fresh_editor(name);

            harness.paint_matches_full_repaint();
            harness.frame();
            let settled = harness.app.editor.engine.laid().expect("settled layout");
            assert_eq!(
                harness.app.editor.engine.caret_point(),
                Some(point),
                "{name}: caret moved between unchanged frames"
            );
            assert_eq!(
                settled.height, height,
                "{name}: layout height changed between unchanged frames"
            );
            assert_eq!(
                settled.tops, tops,
                "{name}: block positions changed between unchanged frames"
            );
            assert_eq!(
                settled.ranges, ranges,
                "{name}: block ranges changed between unchanged frames"
            );
            before = point;
        }
    }
}

#[test]
fn one_enter_in_the_middle_of_a_paragraph_adds_one_row_in_each_editable_mode() {
    let cases = [
        ("standalone", "", ""),
        (
            "with preceding instruction",
            "把光标放在甲乙和丙丁之间。\n",
            "",
        ),
        ("with following source line", "", "\n下一行原文。"),
        ("with following blank row", "", "\n\n后续段落。"),
        (
            "manual fixture",
            "## 第二轮 回车、退格与撤销\n把光标放在甲乙和丙丁之间，按一次 Enter。\n",
            "\n\n下一段保留在这里。",
        ),
    ];

    for source in [false, true] {
        for (name, prefix, suffix) in cases {
            let text = format!("{prefix}甲乙丙丁{suffix}");
            let expected = format!("{prefix}甲乙\n丙丁{suffix}");
            let before_caret = prefix.len() + "甲乙".len();
            let expected_caret = before_caret + 1;
            let mut harness = Harness::with_buffers(&text, 3);
            harness.app.editor.set_source_mode(source);
            harness.app.editor.select_range(before_caret..before_caret);
            harness.frame();

            harness.press_enter();

            let editor = &harness.app.editor;
            assert_eq!(
                editor.text(),
                expected,
                "{name}, source={source}: one key inserts one LF"
            );
            assert_eq!(
                editor.engine.buffer().selection().head,
                expected_caret,
                "{name}, source={source}: caret follows the inserted LF"
            );
            let laid = editor.engine.laid().expect("layout after one Enter");
            assert_eq!(laid.key.source, source, "the view uses the selected mode");
            let first = laid.point_of(prefix.len()).expect("first line position");
            let second = laid.point_of(expected_caret).expect("second line position");
            let row_advance = second.1 - first.1;
            let expected_advance = if source {
                ((editor.base * 0.92).round() * 1.65).round()
            } else {
                editor.base * 1.5
            };
            assert!(
                (row_advance - expected_advance).abs() < 0.1,
                "{name}, source={source}: adjacent rows advance {expected_advance}px, got {row_advance}px"
            );
            assert!(
                (first.0 - second.0).abs() < 0.01,
                "{name}, source={source}: the new line starts at the same left edge"
            );
            let point = editor.engine.caret_point().expect("caret after Enter");
            let height = laid.height;
            let tops = laid.tops.clone();
            let ranges = laid.ranges.clone();

            harness.paint_matches_full_repaint();
            for _ in 0..3 {
                harness.frame();
                let editor = &harness.app.editor;
                let settled = editor.engine.laid().expect("settled layout");
                assert_eq!(
                    editor.text(),
                    expected,
                    "{name}, source={source}: stable frames preserve the source"
                );
                assert_eq!(editor.engine.buffer().selection().head, expected_caret);
                assert_eq!(editor.engine.caret_point(), Some(point));
                assert_eq!(settled.height, height);
                assert_eq!(settled.tops, tops);
                assert_eq!(settled.ranges, ranges);
            }
        }
    }
}

#[test]
fn focused_enter_delete_and_history_frames_match_full_repaint() {
    let text = format!(
        "{}---\n\n\n下文\n\n{}",
        "前文\n\n".repeat(12),
        "后文\n\n".repeat(18)
    );
    let caret = text.find("下文").unwrap() - 1;
    let mut harness = Harness::with_buffers(&text, 3);
    harness.app.editor.select_range(caret..caret);
    harness.frame();
    assert!(harness.app.editor.scroll_y > 0.0);
    assert!(harness.app.editor.caret_drawn.is_some());
    let enter = Shortcut {
        mods: Mods::default(),
        key: KeyCode::Named(Key::Enter),
    };
    let backspace = Shortcut {
        mods: Mods::default(),
        key: KeyCode::Named(Key::Backspace),
    };
    let undo = Shortcut {
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
        key: KeyCode::Char('z'),
    };
    let redo = Shortcut {
        mods: Mods {
            ctrl: true,
            shift: true,
            ..Mods::default()
        },
        key: KeyCode::Char('z'),
    };
    let initial_scroll = harness.app.editor.scroll_y;

    for shortcut in [enter; 10].into_iter().chain(
        [backspace, undo, redo, undo, redo]
            .into_iter()
            .cycle()
            .take(15),
    ) {
        let previous = harness.app.editor.caret_drawn.unwrap();
        let old_origin = harness.app.editor.origin;
        harness.press(shortcut);
        let editor = &harness.app.editor;
        let selection = editor.engine.buffer().selection();
        let point = editor
            .engine
            .caret_point()
            .expect("caret after editing key");
        let layout = editor.engine.laid().expect("layout after editing key");
        let height = layout.height;
        let tops = layout.tops.clone();
        let ranges = layout.ranges.clone();
        let scroll = editor.scroll_y;
        let origin = editor.origin;
        let caret = editor.caret_drawn.expect("focused caret stays visible");
        let previous_y = previous.y + origin.1 - old_origin.1;
        let target_y = point.1 + origin.1;
        assert!(
            caret.y >= previous_y.min(target_y) - 1.0 && caret.y <= previous_y.max(target_y) + 1.0,
            "caret animation escaped its movement range"
        );
        harness.layout_matches_fresh_editor("focused edit/history sequence");

        harness.paint_matches_full_repaint();
        for _ in 0..3 {
            harness.frame();
            harness.paint_matches_full_repaint();
        }
        let settled = harness.app.editor.engine.laid().unwrap();
        assert_eq!(harness.app.editor.engine.buffer().selection(), selection);
        assert_eq!(harness.app.editor.engine.caret_point(), Some(point));
        assert_eq!(settled.height, height);
        assert_eq!(settled.tops, tops);
        assert_eq!(settled.ranges, ranges);
        assert_eq!(harness.app.editor.scroll_y, scroll);
        assert_eq!(harness.app.editor.origin, origin);
    }
    assert!(
        harness.app.editor.scroll_y > initial_scroll,
        "repeated Enter follows the caret past the viewport"
    );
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
fn clicking_before_the_first_heading_character_places_the_caret_before_the_hashes() {
    let text = "前文\n# 标题";
    let mut harness = Harness::new(text);
    harness.app.editor.select_range(0..0);
    harness.frame();
    let heading_start = "前文\n".len();
    let first_character = heading_start + "# ".len();
    let laid = harness.app.editor.engine.laid().expect("标题已排版");
    assert!(
        laid.blocks.iter().all(|(_, block)| {
            block.items.iter().all(|item| {
                !matches!(item, antheia_engine::typeset::Item::Text { text, .. } if text.contains('#'))
            })
        }),
        "未触碰的标题标记应保持隐藏"
    );

    let (x, y, height) = harness
        .app
        .editor
        .engine
        .laid()
        .and_then(|laid| laid.point_of(first_character))
        .expect("标题第一个字可定位");
    let (origin_x, origin_y) = harness.app.editor.origin;
    harness.ctx.input.pointer = Some((origin_x + x + 1.0, origin_y + y + height * 0.5));
    harness.ctx.input.pressed = true;
    harness.ctx.input.down = true;
    harness.frame();

    assert_eq!(
        harness.app.editor.engine.buffer().selection().head,
        heading_start
    );
}

#[test]
fn read_mode_hides_the_caret_and_keys_scroll_instead() {
    let text = (1..=60)
        .map(|i| format!("第 {i} 段\n\n"))
        .collect::<String>();
    let mut harness = Harness::new(&format!("# 一\n\n{text}# 二\n\n{text}"));
    assert!(harness.app.editor.caret_drawn.is_some());
    harness.app.editor.set_readonly(true);
    harness.frame();
    assert!(harness.app.editor.is_focused());
    assert!(harness.app.editor.caret_drawn.is_none(), "阅读不画光标");
    let before = harness.app.editor.engine.buffer().selection();
    harness.press(Shortcut {
        mods: Mods::default(),
        key: KeyCode::Named(Key::PageDown),
    });
    for _ in 0..40 {
        harness.frame();
    }
    assert!(harness.app.editor.scroll_y > 0.0, "翻页键滚动视口");
    assert_eq!(
        harness.app.editor.engine.buffer().selection(),
        before,
        "光标不随翻页移动"
    );
    // Ctrl+↓ 跳到下一个标题。
    let ctrl = Mods {
        ctrl: true,
        ..Mods::default()
    };
    harness.press(Shortcut {
        mods: ctrl,
        key: KeyCode::Named(Key::Down),
    });
    let second = harness.app.editor.outline()[1].at;
    assert_eq!(harness.app.editor.engine.buffer().selection().head, second);
    assert!(harness.app.editor.caret_drawn.is_none());
    // 选区与复制照常可用。
    harness.app.editor.select_range(0..5);
    harness.frame();
    assert_eq!(harness.app.editor.engine.buffer().selection().head, 5);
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
    assert!(
        harness
            .app
            .editor
            .auto_scroll
            .is_some_and(|scroll| scroll.held)
    );
    harness.app.editor.bar.drag = Some((y, harness.app.editor.scroll_y));
    harness.app.editor.glide = Some((
        100.0,
        std::time::Instant::now(),
        harness.app.editor.scroll_y,
    ));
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
fn changing_the_theme_repaints_existing_markdown_highlights() {
    let text = "Intro\n\n==Highlighted text==";
    let mut harness = Harness::new(text);
    let has_color = |h: &Harness, rgb: u32| {
        h.target
            .snapshot()
            .pixels
            .iter()
            .any(|pixel| pixel & 0x00ff_ffff == rgb)
    };
    assert!(has_color(&harness, 0xe5e5e5));

    let mut theme = antheia_theme::LIGHT.clone();
    theme.highlight = antheia_theme::Rgb::hex(0xd7e8fc);
    let find_before = harness.app.editor.palette.find;
    harness.app.editor.set_theme(&theme);
    assert!(harness.frame().drawn);
    assert!(has_color(&harness, 0xd7e8fc));
    assert_eq!(harness.app.editor.palette.find, find_before);
    assert_eq!(harness.app.editor.text(), text);
    assert_eq!(harness.app.editor.engine.buffer().generation(), 0);
}

#[test]
fn selected_text_stays_visible_over_an_opaque_markdown_highlight() {
    let text = "before ==selected words== after";
    let mut harness = Harness::new(text);
    let unselected = harness.target.snapshot().pixels.clone();
    let from = text.find("selected").unwrap();
    let to = from + "selected".len();
    harness.app.editor.select_range(from..to);
    harness.frame();
    let rects = harness
        .app
        .editor
        .engine
        .laid()
        .unwrap()
        .selection_rects(from, to);
    let pixels = &harness.target.snapshot().pixels;
    let width = harness.target.snapshot().width as usize;
    let (ox, oy) = harness.app.editor.origin;
    let changed_under_selection = rects.iter().any(|&(x, y, w, h)| {
        let (x0, y0) = (
            (ox + x).floor().max(0.0) as usize,
            (oy + y).floor().max(0.0) as usize,
        );
        let (x1, y1) = ((ox + x + w).ceil() as usize, (oy + y + h).ceil() as usize);
        (y0..y1.min(harness.target.snapshot().height as usize)).any(|row| {
            (x0..x1.min(width)).any(|col| {
                let at = row * width + col;
                pixels[at] != unselected[at]
            })
        })
    });
    assert!(
        changed_under_selection,
        "排版产生的不透明高亮底色上应能看见所选范围"
    );
}

#[test]
fn find_stays_visible_over_a_markdown_highlight_in_both_themes() {
    let text = "before ==matched words== after";
    let start = text.find("matched").unwrap();
    let end = start + "matched".len();
    for theme in [&antheia_theme::LIGHT, &antheia_theme::DARK] {
        let mut harness = Harness::new(text);
        harness.app.editor.set_theme(theme);
        harness.app.editor.set_readonly(true);
        harness.frame();
        let before = harness.target.snapshot().pixels.clone();
        harness.app.editor.set_highlights(vec![start..end]);
        harness.frame();
        let after_find = harness.target.snapshot().pixels.clone();
        assert_ne!(after_find, before, "查找底色应画在高亮上方");
        harness.app.editor.select_range(start..end);
        harness.frame();
        assert_ne!(
            harness.target.snapshot().pixels.as_slice(),
            after_find.as_slice(),
            "选区底色应画在查找结果上方"
        );
    }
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

#[test]
fn idle_caret_breathes_on_timer_not_every_frame() {
    let mut harness = Harness::new("abcdefghij");
    harness.app.editor.select_range(4..4);
    // 等光标缓动走完（约 90 ms）。常亮保持期：不连续重画，但定好闹钟在保持期结束时开始呼吸。
    let mut output = harness.frame();
    for _ in 0..60 {
        if !output.repaint {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        output = harness.frame();
    }
    assert!(!output.repaint);
    assert!(output.wake.is_some());
    std::thread::sleep(antheia_theme::motion::CARET_HOLD + std::time::Duration::from_millis(20));
    // 呼吸中：每帧都画出新的明暗，但只靠定时唤醒，不要求立刻下一帧。
    let before = harness.app.editor.visual;
    let output = harness.frame();
    assert!(harness.app.editor.visual > before);
    assert!(!output.repaint);
    assert!(output.wake.is_some());
}
