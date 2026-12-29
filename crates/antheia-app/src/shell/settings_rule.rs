//! 设置 › 外观 › 分隔线：卡片网格。每张卡片上半是迷你页面（两行字、分隔线、两行字），
//! 分隔线用正文同一套矢量代码画；下半是单选圆点与样式名，选中时圆点与边框取强调色。

use antheia_engine::typeset::{self as ts, Item, Stroke, RULE_STYLES};
use cpui::{Color, Painter, Rect, Ui};

use super::look::rgb;

/// 卡片之间的间距。
const GAP: f32 = 12.0;

/// 画出卡片网格，返回点中的样式。`width` 是可用宽度。
pub(super) fn rule_picker(ui: &mut Ui<'_>, t: &antheia_theme::Theme, current: u8, width: f32) -> Option<u8> {
    // 默认宽度下一行四张，窄了改三张、两张。
    let cols = if width >= 560.0 { 4 } else if width >= 400.0 { 3 } else { 2 };
    let mut pick = None;
    ui.column().w_fill().gap(8).py(10).children(|ui| {
        ui.text("分隔线").text_size(13).text_color(rgb(t.text));
        ui.grid_cols(cols).w_fill().gap(GAP).children(|ui| {
            for &(style, name) in RULE_STYLES.iter() {
                if tile_card(ui, t, style, name, style == current) {
                    pick = Some(style);
                }
            }
        });
    });
    ui.row().w_fill().h(1).bg(rgb(t.border)).children(|_| {});
    pick
}

/// 一张卡片；点中返回 true。
fn tile_card(ui: &mut Ui<'_>, t: &antheia_theme::Theme, style: u8, name: &str, on: bool) -> bool {
    let edge = if on { rgb(t.accent) } else { rgb(t.border) };
    let (bar, ink, acc, paper) = (rgb(t.text_faint).alpha(0.35), rgb(t.text_muted), rgb(t.accent), rgb(t.bg));
    let (_, r) = ui
        .column()
        .w_fill()
        // 裁剪的容器不按内容算高，给定高度：预览 84 + 名称条 36。
        .h(120)
        .rounded(10)
        .overflow_hidden()
        .border(if on { 2 } else { 1 }, edge)
        .bg(rgb(t.surface))
        .children_with_response(|ui| {
            // 上半：预览区，底色略深于卡片。
            ui.column().w_fill().h(84).p(10).bg(rgb(t.border).alpha(0.35)).children(|ui| {
                let _ = ui.canvas(cpui::Sizing::FILL, 64.0).paint(move |p| mini_page(p, style, bar, ink, acc, paper));
            });
            ui.row().w_fill().gap(8).px(10).py(8).items_center().children(|ui| {
                let _ = ui.canvas(14.0, 14.0).paint(move |p| radio(p, on, ink, acc));
                ui.text(name).text_size(12.5).text_color(if on { rgb(t.text) } else { rgb(t.text_muted) });
            });
        });
    r.clicked()
}

/// 迷你页面：圆角纸面上两行字、分隔线、两行字。
fn mini_page(p: &mut Painter<'_>, style: u8, bar: Color, ink: Color, acc: Color, paper: Color) {
    let (w, h) = p.size();
    if w <= 0.0 {
        return;
    }
    p.rounded(Rect::new(0.0, 0.0, w, h), 6.0, paper);
    let (x, inner) = (10.0, w - 20.0);
    let lines = |p: &mut Painter<'_>, y: f32| {
        p.rounded(Rect::new(x, y, inner * 0.9, 3.0), 1.5, bar);
        p.rounded(Rect::new(x, y + 7.0, inner * 0.55, 3.0), 1.5, bar);
    };
    lines(p, 8.0);
    let base = 12.0;
    let line = base * 1.5;
    let mut out = Vec::new();
    ts::rule_items(style, base, x, (h - line) / 2.0, inner, tc(ink), tc(acc), &mut out);
    paint_items(p, &out);
    lines(p, h - 18.0);
}

/// 单选圆点：选中时外圈与实心点都取强调色。
fn radio(p: &mut Painter<'_>, on: bool, ink: Color, acc: Color) {
    let c = if on { acc } else { ink };
    p.circle((7.0, 7.0), 6.0, 1.2, c);
    if on {
        p.rounded(Rect::new(3.5, 3.5, 7.0, 7.0), 3.5, acc);
    }
}

fn tc(c: Color) -> ts::Color {
    ts::Color { r: c.r, g: c.g, b: c.b, a: c.a }
}

fn uc(c: ts::Color) -> Color {
    Color { r: c.r, g: c.g, b: c.b, a: c.a }
}

/// 把分隔线的排版项画到画布上（只会出现线段、凸多边形、圆点）。
fn paint_items(p: &mut Painter<'_>, items: &[Item]) {
    for item in items {
        match item {
            Item::Path { strokes, width, color, .. } => {
                for s in strokes.iter() {
                    if let Stroke::Line(a, b, c, d) = *s {
                        p.line((a, b), (c, d), width.max(0.5), uc(*color));
                    }
                }
            }
            Item::Polygon { points, color, .. } => {
                let mut path = cpui::Path::default();
                for (i, &(x, y)) in points.iter().enumerate() {
                    if i == 0 {
                        path.move_to(x, y);
                    } else {
                        path.line_to(x, y);
                    }
                }
                p.fill_path(&path, cpui::FillRule::NonZero, uc(*color));
            }
            Item::Fill { rect, color, radius } => p.rounded(Rect::new(rect.x, rect.y, rect.w, rect.h), *radius, uc(*color)),
            _ => {}
        }
    }
}
