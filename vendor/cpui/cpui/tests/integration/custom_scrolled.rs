//! Antheia custom-area scroll hints keep partial frames identical to full repainting.

use cpui::{App, Color, Context, Frame, FrameOutput, Offscreen, Place, Rect, Theme, Ui};

const WIDTH: f32 = 160.0;
const HEIGHT: f32 = 128.0;
const AREA_WIDTH: f32 = 96.0;
const AREA_HEIGHT: f32 = 80.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SceneKind {
    Plain,
    Scaled,
    Translated,
    RoundedClip,
    Translucent,
    Overlay,
}

struct Scene {
    kind: SceneKind,
    scroll: f32,
    painted_scroll: Option<f32>,
    fixed: bool,
    fixed_top: f32,
    painted_fixed: Option<Rect>,
}

impl Scene {
    fn new(kind: SceneKind, fixed: bool) -> Self {
        Scene {
            kind,
            scroll: 0.0,
            painted_scroll: None,
            fixed,
            fixed_top: 29.0,
            painted_fixed: None,
        }
    }

    fn fixed_rect(&self, rect: Rect) -> Rect {
        Rect::new(rect.x + 40.0, rect.y + self.fixed_top, 9.0, 7.0)
    }
}

impl App for Scene {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        ui.stack().fill().bg(Color::hex(0x46315d)).children(|ui| {
            ui.row()
                .absolute()
                .left(0)
                .top(36)
                .size(WIDTH, 17)
                .bg(Color::hex(0x9b6943));
            let mut container = ui
                .stack()
                .absolute()
                .left(16)
                .top(12)
                .size(AREA_WIDTH, AREA_HEIGHT);
            container = match self.kind {
                SceneKind::Scaled => container.scale(1.25),
                SceneKind::Translated => container.translate(3, 5),
                SceneKind::RoundedClip => container.rounded(13).overflow_hidden(),
                SceneKind::Translucent => container.opacity(0.5),
                _ => container,
            };
            container.children(|ui| {
                let response = ui
                    .custom_area(0, AREA_WIDTH, AREA_HEIGHT)
                    .opaque()
                    .revision(u64::from(self.scroll.to_bits()))
                    .response();
                if let Some(before) = self.painted_scroll {
                    let dy = self.scroll - before;
                    let fixed = if self.fixed {
                        self.painted_fixed
                            .into_iter()
                            .chain(std::iter::once(self.fixed_rect(response.rect())))
                            .collect()
                    } else {
                        Vec::new()
                    };
                    ui.custom_scrolled(&response, dy, fixed);
                }
            });
            if self.kind == SceneKind::Overlay {
                ui.overlay(Place::At(47.0, 34.0))
                    .size(31, 19)
                    .bg(Color::hex(0xf2c84b));
            }
        });
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        frame.rect(rect, Color::hex(0x142c46));
        for row in -24_i32..40 {
            let inset = 4.0 + row.rem_euclid(3) as f32 * 5.0;
            let band = Rect::new(
                rect.x + inset,
                rect.y + row as f32 * 9.0 - self.scroll,
                rect.w - inset - 3.0,
                6.0,
            );
            let color = Color::hex(if row % 2 == 0 { 0x4dc4ab } else { 0x9ab0ef });
            frame.rect_clipped(band, 0.0, color, rect);
        }
        if self.fixed {
            // A caret away from the exposed strip must leave no copied ghost behind.
            let fixed = self.fixed_rect(rect);
            frame.rect(fixed, Color::hex(0xf34f4f));
            self.painted_fixed = Some(fixed);
        }
        self.painted_scroll = Some(self.scroll);
    }
}

struct Pair {
    partial: (Offscreen, Context, Scene),
    full: (Offscreen, Context, Scene),
}

impl Pair {
    fn new(kind: SceneKind, scale: f32, buffers: usize, fixed: bool) -> Self {
        let target = || Offscreen::with_fonts(WIDTH, HEIGHT, scale, &cpui_test::fonts()).unwrap();
        let context = || {
            Context::new(Theme {
                motion: 0.0,
                ..Theme::light()
            })
        };
        Pair {
            partial: (
                target().with_buffers(buffers),
                context(),
                Scene::new(kind, fixed),
            ),
            full: (target(), context(), Scene::new(kind, fixed)),
        }
    }

    fn step(&mut self, scroll: f32) -> FrameOutput {
        let (target, context, app) = &mut self.partial;
        app.scroll = scroll;
        let output = context.frame(target, app);
        let (target, context, app) = &mut self.full;
        app.scroll = scroll;
        target.invalidate();
        context.frame(target, app);
        let kind = app.kind;
        let a = self.partial.0.snapshot();
        let b = self.full.0.snapshot();
        let width = a.width;
        let differences: Vec<_> = a
            .pixels
            .iter()
            .zip(&b.pixels)
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .take(8)
            .map(|(index, (a, b))| (index as u32 % width, index as u32 / width, *a, *b))
            .collect();
        let different = a
            .pixels
            .iter()
            .zip(&b.pixels)
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            different, 0,
            "{kind:?}, scroll {scroll} left {different} stale pixels {differences:?}"
        );
        output
    }

    fn warm_up(&mut self) {
        for _ in 0..4 {
            self.step(0.0);
        }
    }
}

#[test]
fn custom_scrolled_plain_opaque_pixels_match_full_repaint() {
    for scale in [1.0, 2.0] {
        for buffers in [1, 3] {
            let mut pair = Pair::new(SceneKind::Plain, scale, buffers, false);
            pair.warm_up();
            let output = pair.step(7.0);
            assert!(
                output.damaged > 0.0 && output.damaged < AREA_WIDTH * AREA_HEIGHT / 2.0,
                "plain opaque area uses pixel copying"
            );
            for scroll in [11.0, 4.0, -3.0, 19.0, 19.0, 1.0] {
                pair.step(scroll);
            }
        }
    }
}

#[test]
fn custom_scrolled_fixed_content_pixels_match_full_repaint() {
    for buffers in [1, 3] {
        let mut pair = Pair::new(SceneKind::Plain, 1.0, buffers, true);
        pair.warm_up();
        for (scroll, top) in [
            (7.0, 29.0),
            (14.0, 36.0),
            (3.0, 24.0),
            (-5.0, 24.0),
            (0.0, 29.0),
        ] {
            // The caller supplies both the previous and next caret areas when its position changes.
            pair.partial.2.fixed_top = top;
            pair.full.2.fixed_top = top;
            pair.step(scroll);
        }
    }
}

#[test]
fn custom_scrolled_unsafe_pixels_match_full_repaint() {
    for kind in [
        SceneKind::Scaled,
        SceneKind::Translated,
        SceneKind::RoundedClip,
        SceneKind::Translucent,
        SceneKind::Overlay,
    ] {
        let mut pair = Pair::new(kind, 1.0, 3, false);
        pair.warm_up();
        for scroll in [7.0, 15.0, 3.0, -4.0] {
            let output = pair.step(scroll);
            assert!(
                output.damaged >= AREA_WIDTH * AREA_HEIGHT / 2.0,
                "{kind:?} redraws the area"
            );
        }
    }
}

#[test]
fn custom_scrolled_fractional_dpi_pixels_match_full_repaint() {
    let mut pair = Pair::new(SceneKind::Plain, 1.25, 3, false);
    pair.warm_up();
    for scroll in [7.0, 15.0, 3.0, -4.0] {
        let output = pair.step(scroll);
        assert!(
            output.damaged >= AREA_WIDTH * AREA_HEIGHT / 2.0,
            "fractional DPI redraws the area"
        );
    }
}
