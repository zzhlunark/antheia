//! 设置 › 外观 › 分隔线：卡片网格。每张卡片上半是迷你页面（两行字、分隔线、两行字），
//! 分隔线用正文同一套矢量代码画；下半是单选圆点与样式名，选中时圆点与边框取强调色。
//! 默认只露常用四种（华丽在前，当前样式不在其中时顶替第四张），「展开全部」后先华丽、后简洁列出其余。

use antheia_engine::typeset::{self as ts, Item, Stroke, RULE_STYLES};
use cpui::{Color, Painter, Rect, Ui};

use super::look::rgb;

/// 卡片之间的间距。
const GAP: f32 = 12.0;
/// 卡片高度：预览 84 + 名称条 36。
const CARD_H: f32 = 120.0;
/// 收起时的四张：最有代表性的四种，华丽在前（三星、菱点、渐隐、细线）。
pub(super) const COMPACT: [u8; 4] = [5, 2, 1, 0];

/// 展开后的顺序：常用四种在前，其余先华丽后简洁（`RULE_STYLES` 的倒序）。
#[cfg(test)]
pub(super) fn priority() -> Vec<u8> {
    let rest = RULE_STYLES.iter().rev().map(|&(s, _)| s).filter(|s| !COMPACT.contains(s));
    COMPACT.iter().copied().chain(rest).collect()
}

/// 首排四张：收起时当前样式不在常用四种里，就顶替第四张；展开时按优先顺序。
pub(super) fn top_slots(current: u8, open: bool) -> [u8; 4] {
    let mut slots = COMPACT;
    if !open && !slots.contains(&current) && RULE_STYLES.iter().any(|&(s, _)| s == current) {
        slots[3] = current;
    }
    slots
}

/// 展开区里的其余样式：先华丽后简洁，被顶替下来的常用样式也按这个顺序归位。
pub(super) fn rest_slots(top: &[u8]) -> Vec<u8> {
    RULE_STYLES.iter().rev().map(|&(s, _)| s).filter(|s| !top.contains(s)).collect()
}

fn name_of(style: u8) -> &'static str {
    RULE_STYLES.iter().find(|&&(s, _)| s == style).map_or("", |&(_, n)| n)
}

/// 画出卡片网格（可折叠），返回点中的样式。`width` 是可用宽度。
pub(super) fn rule_picker(ui: &mut Ui<'_>, t: &antheia_theme::Theme, current: u8, width: f32) -> Option<u8> {
    // 默认宽度下一行四张，窄了改三张、两张。
    let cols = if width >= 560.0 { 4 } else if width >= 400.0 { 3 } else { 2 };
    let open = ui.local("rule-picker-open", || false);
    let k = super::controls::toggle(ui, "rule-picker-open", open, antheia_theme::motion::BASE);
    let top = top_slots(current, open || k > 0.01);
    let mut pick = None;
    let mut grid = |ui: &mut Ui<'_>, tag: &'static str, styles: &[u8]| {
        ui.grid_cols(cols).w_fill().gap(GAP).children(|ui| {
            for &style in styles {
                ui.key(("rule-card", tag, style), |ui| {
                    if tile_card(ui, t, style, name_of(style), style == current) {
                        pick = Some(style);
                    }
                });
            }
        });
    };
    ui.column().w_fill().pt(4).children(|ui| {
        grid(ui, "top", &top);
        // 其余样式：展开时高度与透明度随动效变化，收起后不再排版。
        if k > 0.01 {
            let rest = rest_slots(&top);
            let rows = rest.len().div_ceil(cols as usize) as f32;
            let full = rows * (CARD_H + GAP);
            ui.column()
                .w_fill()
                .h(full * k)
                .overflow_hidden()
                .opacity(k)
                .children(|ui| {
                    ui.column().w_fill().pt(GAP).children(|ui| grid(ui, "rest", &rest));
                });
        }
    });
    if more_toggle(ui, t, open) {
        ui.local_mut("rule-picker-open", || false, |v| *v = !open);
    }
    pick
}

/// 「展开全部 14 种」/「收起」一行；点中返回 true。
fn more_toggle(ui: &mut Ui<'_>, t: &antheia_theme::Theme, open: bool) -> bool {
    let label = if open {
        "收起".to_string()
    } else {
        format!("展开全部 {} 种", RULE_STYLES.len())
    };
    let (h, color) = (super::look::hover(t), rgb(t.accent));
    let icon = super::look::icon(if open { "chevron-up" } else { "chevron-down" });
    let mut clicked = false;
    // 整行占满宽度，按钮水平居中在卡片下方。
    ui.row().w_fill().pt(6).justify_center().children(|ui| {
        let (_, r) = ui
            .row()
            .gap(4)
            .px(8)
            .py(4)
            .rounded(6)
            .items_center()
            .hover(move |s| s.bg(h))
            .children_with_response(|ui| {
                ui.glyph(icon, 12.0, color);
                ui.text(&label).text_size(12).text_color(color);
            });
        clicked = r.clicked();
    });
    clicked
}

/// 一张卡片；点中返回 true。
fn tile_card(ui: &mut Ui<'_>, t: &antheia_theme::Theme, style: u8, name: &str, on: bool) -> bool {
    // 选中只换边框颜色并加淡底，边框粗细与其他线一致（一个物理像素）。
    let edge = if on { rgb(t.accent) } else { rgb(t.border) };
    let hair = super::look::hair(ui);
    let (bar, ink, acc, paper) = (rgb(t.text_faint).alpha(0.35), rgb(t.text_muted), rgb(t.accent), rgb(t.bg));
    let (_, r) = ui
        .column()
        .w_fill()
        // 裁剪的容器不按内容算高，给定高度：预览 84 + 名称条 36。
        .h(CARD_H)
        .rounded(10)
        .overflow_hidden()
        .border(hair, edge)
        .bg(if on { super::look::selected_bg(t) } else { rgb(t.surface) })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapsed_picker_shows_four_and_keeps_the_current_style_visible() {
        assert_eq!(top_slots(0, false), [5, 2, 1, 0], "华丽在前");
        assert_eq!(top_slots(5, false), [5, 2, 1, 0], "当前就在常用里：不变");
        assert_eq!(top_slots(9, false), [5, 2, 1, 9], "其余样式顶替第四张");
        assert_eq!(top_slots(9, true), [5, 2, 1, 0], "展开时按优先顺序");
        assert_eq!(top_slots(200, false), [5, 2, 1, 0], "未知编号不顶替");
    }

    #[test]
    fn expanded_order_puts_ornate_styles_before_simple_ones() {
        let all = priority();
        assert_eq!(all.len(), RULE_STYLES.len());
        assert_eq!(&all[..4], &COMPACT);
        assert_eq!(&all[4..10], &[13, 12, 11, 10, 9, 8], "华丽样式紧随常用四种");
        assert_eq!(&all[10..], &[7, 6, 4, 3], "其余简洁样式在最后");
        let top = top_slots(9, false);
        let rest = rest_slots(&top);
        assert_eq!(rest.len(), 10);
        assert_eq!(rest[0], 13, "展开区仍先华丽");
        assert_eq!(rest[9], 0, "被顶替的细线排在简洁样式末尾");
        assert_eq!(rest_slots(&COMPACT), &all[4..], "首排不变时与优先顺序一致");
        assert!(!rest.contains(&9) && rest.contains(&0), "展开区不重复首排");
    }
}
