//! 华丽的六种分隔线：卷草、花心、月桂、缎带、藤铃、巴洛克。曲线展平成折线，
//! 叶片、花心用凸多边形填色；设计坐标以行中心为原点，向下为正。

use crate::rule::{cubic, Fade, Pen};

/// 设计尺寸：(半高, 半宽)；半宽为 0 时横向铺满。
pub(crate) fn extent(style: u8) -> (f32, f32) {
    match style {
        8 => (14.6, 230.0),
        9 => (17.5, 46.0),
        10 => (10.0, 142.0),
        11 => (9.0, 232.0),
        12 => (10.0, 112.0),
        _ => (18.6, 232.0),
    }
}

pub(crate) fn ornate(p: &mut Pen<'_>, style: u8) {
    let (x0, x1, cx, ink, acc) = (p.x0, p.x1, p.cx, p.ink, p.acc);
    match style {
        8 => {
            scroll(p, -1.0, 1.0);
            scroll(p, 1.0, 1.0);
            p.dot(0.0, 0.0, 3.2, acc);
        }
        9 => {
            let gap = 34.0 * p.s;
            p.hline(x0, cx - gap, 0.0, 1.0, ink, Fade::In);
            p.hline(cx + gap, x1, 0.0, 1.0, ink, Fade::Out);
            for a in [0.0, 72.0, 144.0, 216.0, 288.0] {
                p.leaf(0.0, 0.0, a, 1.15, ink);
            }
            p.leaf(-30.0, 0.0, 180.0, 0.8, ink);
            p.leaf(30.0, 0.0, 0.0, 0.8, ink);
            p.dot(0.0, 0.0, 3.2, acc);
        }
        10 => {
            p.polyline(&[(-140.0, 0.0), (140.0, 0.0)], 0.8, ink);
            for d in [-1.0f32, 1.0] {
                for i in 0..7 {
                    let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let tilt = sign * if d > 0.0 { 30.0 } else { -30.0 };
                    let ang = if d < 0.0 { 180.0 } else { 0.0 } + tilt;
                    p.leaf(d * (16.0 + i as f32 * 17.0), sign * 3.0, ang, 0.85, ink);
                }
            }
            p.star(0.0, 0.0, 5.0, acc);
        }
        11 => {
            for v in [-9.0f32, 9.0] {
                let mut pts = Vec::new();
                cubic(&mut pts, (-230.0, 0.0), (-170.0, 0.0), (-70.0, v), (-24.0, v), 16);
                cubic(&mut pts, (24.0, v), (70.0, v), (170.0, 0.0), (230.0, 0.0), 16);
                p.polyline(&pts, 1.0, ink);
            }
            p.diamond(0.0, 0.0, 7.07, 1.2, acc);
        }
        12 => {
            p.hline(x0, x1, 0.0, 0.8, ink, Fade::Both);
            for d in [-1.0f32, 1.0] {
                for k in [12.0, 52.0, 92.0] {
                    // 小卷须：向上弯出，再回勾。
                    let mut pts = Vec::new();
                    let a = (d * k, 0.0);
                    let b = (a.0 + d * 18.0, 0.0);
                    cubic(&mut pts, a, (a.0 + d * 6.0, -10.0), (a.0 + d * 16.0, -10.0), b, 8);
                    cubic(&mut pts, b, (b.0 - d * 2.0, 8.0), (b.0 - d * 10.0, 8.0), (b.0 - d * 8.0, 2.0), 8);
                    p.polyline(&pts, 1.1, ink);
                }
            }
            p.dot(0.0, 0.0, 2.6, acc);
        }
        _ => {
            scroll(p, -1.0, 1.0);
            scroll(p, 1.0, 1.0);
            // 下方倒影：上下翻转，淡一些。
            let (s, k, cy) = (p.s, p.k, p.cy);
            let mut faint = Pen { cx, cy, s, k, x0, x1, ink: ink.alpha(ink.a * 0.55), acc, out: &mut *p.out };
            scroll(&mut faint, -1.0, -1.0);
            scroll(&mut faint, 1.0, -1.0);
            let mut drop = Vec::new();
            cubic(&mut drop, (0.0, -11.0), (8.0, -4.0), (8.0, 4.0), (0.0, 11.0), 8);
            cubic(&mut drop, (0.0, 11.0), (-8.0, 4.0), (-8.0, -4.0), (0.0, -11.0), 8);
            drop.pop();
            p.fill(&drop, acc);
            let reach = 200.0 * p.s;
            p.hline(cx - reach, cx + reach, 18.0, 0.6, ink, Fade::Both);
        }
    }
}

/// 卷草的一侧：S 形主茎加末端卷曲，茎上三片叶；`d` 为方向（左 -1、右 1），`flip` 为上下翻转。
fn scroll(p: &mut Pen<'_>, d: f32, flip: f32) {
    let q = |u: f32, v: f32| (d * u, flip * v);
    let mut pts = Vec::new();
    cubic(&mut pts, q(22.0, 0.0), q(60.0, -14.0), q(90.0, 14.0), q(130.0, 0.0), 12);
    // SVG 的 S：第一个控制点是上一段末控制点关于端点的对称点。
    cubic(&mut pts, q(130.0, 0.0), q(170.0, -14.0), q(190.0, -10.0), q(215.0, 0.0), 12);
    cubic(&mut pts, q(215.0, 0.0), q(228.0, 6.0), q(226.0, 14.0), q(217.0, 13.0), 8);
    cubic(&mut pts, q(217.0, 13.0), q(209.0, 12.0), q(210.0, 4.0), q(216.0, 4.0), 8);
    let ink = p.ink;
    p.polyline(&pts, 1.3, ink);
    let ang = |right: f32, left: f32| flip * if d < 0.0 { left } else { right };
    for (u, v, a, sc) in [(58.0, -4.0, ang(-30.0, -150.0), 0.9), (100.0, 5.0, ang(20.0, 160.0), 0.9), (160.0, -5.0, ang(-25.0, -155.0), 0.8)] {
        let (lu, lv) = q(u, v);
        p.leaf(lu, lv, a, sc, ink);
    }
}
