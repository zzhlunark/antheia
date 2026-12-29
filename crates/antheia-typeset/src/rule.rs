//! 分隔线的十四种样式，全用矢量画（线段、凸多边形、圆点）。
//! 简洁八种在本文件，华丽六种在 `rule_ornate`。整体居中在一行高度里（见 `rule_line`），
//! 墨色取次要文字色，点缀取强调色；纹样按字号缩放，放不下时按行高、行宽再缩。

use crate::geom::{Color, Rect, Stroke};
use crate::item::Item;

/// 分隔线样式的编号与名称，与设置里存的一致：0–7 简洁，8–13 华丽。
pub const RULE_STYLES: [(u8, &str); 14] = [
    (0, "细线"),
    (1, "渐隐"),
    (2, "菱点"),
    (3, "双线"),
    (4, "珠串"),
    (5, "三星"),
    (6, "缝线"),
    (7, "波纹"),
    (8, "卷草"),
    (9, "花心"),
    (10, "月桂"),
    (11, "缎带"),
    (12, "藤铃"),
    (13, "巴洛克"),
];

/// 线段两端的淡入淡出。
#[derive(Clone, Copy)]
pub(crate) enum Fade {
    /// 不淡出。
    None,
    /// 两端淡、中间实。
    Both,
    /// 左淡右实。
    In,
    /// 左实右淡。
    Out,
}

/// 画分隔线的笔：设计坐标以行中心为原点，`s` 是纹样缩放，`k` 是字号缩放（线宽用）。
pub(crate) struct Pen<'a> {
    pub cx: f32,
    pub cy: f32,
    pub s: f32,
    pub k: f32,
    pub x0: f32,
    pub x1: f32,
    pub ink: Color,
    pub acc: Color,
    pub out: &'a mut Vec<Item>,
}

impl Pen<'_> {
    /// 设计坐标换到块坐标。
    pub fn p(&self, u: f32, v: f32) -> (f32, f32) {
        (self.cx + u * self.s, self.cy + v * self.s)
    }

    /// 线宽：随字号，至少半像素。
    fn width(&self, w: f32) -> f32 {
        (w * self.k).max(0.5)
    }

    /// 一条设计坐标里的折线。
    pub fn polyline(&mut self, pts: &[(f32, f32)], w: f32, color: Color) {
        let strokes = pts.windows(2).map(|q| {
            let (a, b) = (self.p(q[0].0, q[0].1), self.p(q[1].0, q[1].1));
            Stroke::Line(a.0, a.1, b.0, b.1)
        });
        let strokes: Vec<Stroke> = strokes.collect();
        if !strokes.is_empty() {
            let w = self.width(w);
            self.out.push(Item::path(strokes, w, color));
        }
    }

    /// 设计坐标里的凸多边形。
    pub fn fill(&mut self, pts: &[(f32, f32)], color: Color) {
        let pts = pts.iter().map(|&(u, v)| self.p(u, v)).collect();
        self.out.push(Item::polygon(pts, color));
    }

    /// 圆点，半径为设计单位。
    pub fn dot(&mut self, u: f32, v: f32, r: f32, color: Color) {
        let (x, y) = self.p(u, v);
        let r = r * self.s;
        self.out.push(Item::Fill { rect: Rect::new(x - r, y - r, r * 2.0, r * 2.0), color, radius: r });
    }

    /// 横线：`xa`–`xb` 是块坐标，`v` 是设计坐标的纵向位置，可两端淡出。
    pub fn hline(&mut self, xa: f32, xb: f32, v: f32, w: f32, color: Color, fade: Fade) {
        if xb <= xa {
            return;
        }
        let y = self.cy + v * self.s;
        let w = self.width(w);
        let n = match fade {
            Fade::None => 1,
            _ => 32,
        };
        for i in 0..n {
            let (t0, t1) = (i as f32 / n as f32, (i + 1) as f32 / n as f32);
            let t = (t0 + t1) / 2.0;
            let a = match fade {
                Fade::None => 1.0,
                Fade::Both => 1.0 - (2.0 * t - 1.0).abs(),
                Fade::In => t,
                Fade::Out => 1.0 - t,
            };
            let (a0, a1) = (xa + (xb - xa) * t0, xa + (xb - xa) * t1);
            self.out.push(Item::path(vec![Stroke::Line(a0, y, a1, y)], w, color.alpha(color.a * a)));
        }
    }

    /// 叶片：两段三次曲线围成的凸透镜形，平移、旋转（度）、缩放后填色。
    pub fn leaf(&mut self, u: f32, v: f32, ang: f32, sc: f32, color: Color) {
        let mut pts = Vec::new();
        cubic(&mut pts, (0.0, 0.0), (4.0, -5.0), (11.0, -5.0), (15.0, 0.0), 8);
        cubic(&mut pts, (15.0, 0.0), (11.0, 5.0), (4.0, 5.0), (0.0, 0.0), 8);
        pts.pop();
        let (sn, cs) = ang.to_radians().sin_cos();
        let pts: Vec<(f32, f32)> = pts.iter().map(|&(x, y)| (u + (x * cs - y * sn) * sc, v + (x * sn + y * cs) * sc)).collect();
        self.fill(&pts, color);
    }

    /// 八角星：拆成八个凸的风筝形，各自填色。
    pub fn star(&mut self, u: f32, v: f32, r: f32, color: Color) {
        let at = |i: usize| {
            let rr = if i % 2 == 0 { r } else { r * 0.32 };
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::FRAC_PI_4;
            (u + rr * a.cos(), v + rr * a.sin())
        };
        for i in (0..8).step_by(2) {
            self.fill(&[(u, v), at((i + 7) % 8), at(i), at(i + 1)], color);
        }
    }

    /// 旋转 45° 的方块（菱形），`r` 是中心到角的距离；`w` 为 0 时填色，否则描边。
    pub fn diamond(&mut self, u: f32, v: f32, r: f32, w: f32, color: Color) {
        let pts = [(u, v - r), (u + r, v), (u, v + r), (u - r, v)];
        match w > 0.0 {
            true => self.polyline(&[pts[0], pts[1], pts[2], pts[3], pts[0]], w, color),
            false => self.fill(&pts, color),
        }
    }
}

/// 三次贝塞尔展平成 `n` 段折线，点追加到 `pts`（含起点，避免与上一段重复）。
pub(crate) fn cubic(pts: &mut Vec<(f32, f32)>, a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32), n: usize) {
    let start = if pts.last() == Some(&a) { 1 } else { 0 };
    for i in start..=n {
        let t = i as f32 / n as f32;
        let m = 1.0 - t;
        let (w0, w1, w2, w3) = (m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
        pts.push((a.0 * w0 + b.0 * w1 + c.0 * w2 + d.0 * w3, a.1 * w0 + b.1 * w1 + c.1 * w2 + d.1 * w3));
    }
}

/// 纹样的设计尺寸：(半高, 半宽)。半宽为 0 的样式横向铺满整行。
fn extent(style: u8) -> (f32, f32) {
    match style {
        2 => (5.7, 14.0),
        3 => (3.2, 0.0),
        4 => (2.0, 0.0),
        5 => (6.5, 31.0),
        7 => (2.5, 0.0),
        8.. => crate::rule_ornate::extent(style),
        _ => (1.0, 0.0),
    }
}

/// 在 `(x, y)` 起、宽 `width` 的一行里画 `style` 样式的分隔线：`ink` 为墨色，`acc` 为点缀色。
#[allow(clippy::too_many_arguments)]
pub fn rule_items(style: u8, base: f32, x: f32, y: f32, width: f32, ink: Color, acc: Color, out: &mut Vec<Item>) {
    let style = if (style as usize) < RULE_STYLES.len() { style } else { 0 };
    let line = crate::rule_line(base);
    let k = base / 16.0;
    let (h, hw) = extent(style);
    // 留出线宽与取整的余量，纹样放进一行；再按行宽收。
    let room = line / 2.0 - 1.5 - k;
    let mut s = k.min(room / h);
    if hw > 0.0 {
        s = s.min(width / 2.0 / (hw + 2.0));
    }
    let cy = (y + line / 2.0).round() + 0.5;
    let mut pen = Pen { cx: x + width / 2.0, cy, s, k, x0: x, x1: x + width, ink, acc, out };
    simple(&mut pen, style);
}

/// 简洁的八种；其余交给 `rule_ornate`。
fn simple(p: &mut Pen<'_>, style: u8) {
    let (x0, x1, cx, ink, acc) = (p.x0, p.x1, p.cx, p.ink, p.acc);
    match style {
        1 => p.hline(x0, x1, 0.0, 1.2, ink, Fade::Both),
        2 => {
            let gap = 14.0 * p.s;
            p.hline(x0, cx - gap, 0.0, 1.0, ink, Fade::In);
            p.hline(cx + gap, x1, 0.0, 1.0, ink, Fade::Out);
            p.diamond(0.0, 0.0, 5.66, 0.0, acc);
        }
        3 => {
            p.hline(x0, x1, -2.5, 1.4, ink, Fade::None);
            p.hline(x0, x1, 2.0, 0.6, ink, Fade::None);
        }
        4 => {
            // 珠串：每 10 单位一颗，逢 30 一颗大珠，从中心向两边排。
            let n = ((x1 - cx - 2.0 * p.s) / (10.0 * p.s)) as i32;
            for i in -n..=n {
                p.dot(i as f32 * 10.0, 0.0, if i % 3 == 0 { 2.0 } else { 1.1 }, ink);
            }
        }
        5 => {
            p.star(-26.0, 0.0, 5.0, ink);
            p.star(0.0, 0.0, 6.5, ink);
            p.star(26.0, 0.0, 5.0, ink);
        }
        6 => {
            // 缝线：7 实 5 空，从中心对称排。
            let (dash, step) = (7.0 * p.k, 12.0 * p.k);
            let n = ((x1 - cx) / step).ceil() as i32;
            let mut strokes = Vec::new();
            for i in -n..n {
                let a = (cx + i as f32 * step + 2.5 * p.k).max(x0);
                let b = (a + dash).min(x1);
                if b > a {
                    strokes.push(Stroke::Line(a, p.cy, b, p.cy));
                }
            }
            p.out.push(Item::path(strokes, p.k.max(0.5), ink));
        }
        7 => {
            // 波纹：每 15 单位一个半波，上下交替。
            let half = 7.5 * p.s;
            let n = ((x1 - x0) / (half * 2.0)) as i32;
            let left = -(n as f32) * 7.5;
            let mut pts = vec![(left, 0.0)];
            for i in 0..n {
                let (a, dy) = (left + i as f32 * 15.0, if i % 2 == 0 { -4.0 } else { 4.0 });
                // 二次曲线（控制点在 (7.5, dy)）写成三次：控制点各取三分之二处。
                let (c1, c2) = ((a + 5.0, dy * 2.0 / 3.0), (a + 10.0, dy * 2.0 / 3.0));
                cubic(&mut pts, (a, 0.0), c1, c2, (a + 15.0, 0.0), 6);
            }
            p.polyline(&pts, 1.0, ink);
        }
        8.. => crate::rule_ornate::ornate(p, style),
        _ => p.hline(x0, x1, 0.0, 1.0, ink, Fade::None),
    }
}

/// 旧版六种样式的编号换成新编号：细线、虚线→缝线、点线→珠串、双线、藤蔓→卷草、星号→三星。
pub fn rule_from_legacy(old: u8) -> u8 {
    match old {
        1 => 6,
        2 => 4,
        3 => 3,
        4 => 8,
        5 => 5,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_style_stays_inside_one_line() {
        let ink = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        for base in [11.0, 16.0, 21.0, 28.0] {
            for width in [120.0, 300.0, 700.0] {
                for (style, name) in RULE_STYLES {
                    let mut out = Vec::new();
                    rule_items(style, base, 0.0, 100.0, width, ink, ink, &mut out);
                    assert!(!out.is_empty(), "{name}");
                    let line = crate::rule_line(base);
                    for item in &out {
                        let r = match item {
                            Item::Fill { rect, .. } | Item::Path { rect, .. } | Item::Polygon { rect, .. } => *rect,
                            _ => panic!("意外的项"),
                        };
                        assert!(r.y >= 100.0 && r.y + r.h <= 100.0 + line, "{name} 字号 {base} 超出一行：{r:?}");
                        assert!(r.x >= -1.5 && r.x + r.w <= width + 1.5, "{name} 宽 {width} 超出行宽：{r:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn legacy_styles_map_into_range() {
        for old in 0..8 {
            assert!((rule_from_legacy(old) as usize) < RULE_STYLES.len());
        }
    }
}
