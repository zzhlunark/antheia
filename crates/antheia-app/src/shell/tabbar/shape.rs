use cpui::{Color, FillRule, Painter, Path, StrokeStyle};

use super::super::frame::CARD_R;
use super::{FOOT, TAB_STRIP_H, TAB_TOP, TITLE_H};

fn tab_path(w: f32, base: f32, inset: f32) -> Path {
    let (l, r) = (FOOT + inset, FOOT + w - inset);
    let top = TAB_TOP + inset;
    let mut p = Path::new();
    p.move_to(0.0, base)
        .quad_to(l, base, l, base - FOOT)
        .line_to(l, top + CARD_R)
        .quad_to(l, top, l + CARD_R, top)
        .line_to(r - CARD_R, top)
        .quad_to(r, top, r, top + CARD_R)
        .line_to(r, base - FOOT)
        .quad_to(r, base, w + 2.0 * FOOT, base);
    p
}

fn floating_path(w: f32, inset: f32) -> Path {
    let (l, r) = (FOOT + inset, FOOT + w - inset);
    let top = TAB_TOP + inset;
    let bottom = TAB_STRIP_H - inset - 2.0;
    let radius = (CARD_R - inset).max(0.0);
    let mut p = Path::new();
    p.move_to(l + radius, top)
        .line_to(r - radius, top)
        .quad_to(r, top, r, top + radius)
        .line_to(r, bottom - radius)
        .quad_to(r, bottom, r - radius, bottom)
        .line_to(l + radius, bottom)
        .quad_to(l, bottom, l, bottom - radius)
        .line_to(l, top + radius)
        .quad_to(l, top, l + radius, top)
        .close();
    p
}

pub(super) fn paint_tab(
    paint: &mut Painter<'_>,
    w: f32,
    joined: bool,
    lifted: bool,
    hair: f32,
    fill_color: Color,
    line_color: Color,
) {
    if lifted {
        let fill = floating_path(w, 0.0);
        paint.fill_path(&fill, FillRule::NonZero, fill_color);
        let edge = floating_path(w, hair / 2.0);
        paint.stroke_path(&edge, StrokeStyle::new(hair), line_color);
        return;
    }
    let base = if joined { TITLE_H } else { TITLE_H - 1.0 };
    let mut fill = tab_path(w, base, 0.0);
    if joined {
        fill.line_to(w + 2.0 * FOOT, TAB_STRIP_H)
            .line_to(0.0, TAB_STRIP_H);
    }
    fill.close();
    paint.fill_path(&fill, FillRule::NonZero, fill_color);
    let mut edge = tab_path(w, base + hair / 2.0, hair / 2.0);
    if !joined {
        edge.close();
    }
    paint.stroke_path(&edge, StrokeStyle::new(hair), line_color);
}
