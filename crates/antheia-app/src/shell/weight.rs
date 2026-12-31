//! 字重控件：按字体实际提供的字重选形态。
//! 三档及以下用分段按钮；四档及以上用带刻度的滑杆，只停在字体有的字重上；
//! 可变字体（wght 轴）用步长 10 的连续滑杆，刻度标在命名实例上。
//! 预览（cpui 沿 wght 轴取字形）与分享卡片导出（resvg 把 font-weight 映射到 wght 轴）
//! 都支持连续字重，所以可变字体不必吸附到命名实例。

use cpui::Ui;

use super::controls::segmented;
use super::look::{rgb, selected_bg};

/// 控件形态。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WeightKind {
    /// 只有一档：没有可选的。
    None,
    /// 分段按钮。
    Segments(Vec<u16>),
    /// 滑杆，吸附到这些字重。
    Steps(Vec<u16>),
    /// 连续滑杆：轴的范围，刻度在命名实例上。
    Axis { min: u16, max: u16, ticks: Vec<u16> },
}

/// 由静态字重（可含命名实例）与可变轴的范围选形态。
pub(crate) fn kind(weights: &[u16], axis: Option<(u16, u16)>) -> WeightKind {
    let mut list: Vec<u16> = weights.iter().map(|w| (*w).clamp(100, 900)).collect();
    list.sort_unstable();
    list.dedup();
    if let Some((min, max)) = axis.filter(|(a, b)| a < b) {
        let mut ticks: Vec<u16> = list.iter().copied().filter(|w| (min..=max).contains(w)).collect();
        if ticks.len() < 2 {
            // 没有命名实例时，刻度标在整百上。
            ticks = (1..=9).map(|i| i * 100).filter(|w| (min..=max).contains(w)).collect();
        }
        return WeightKind::Axis { min, max, ticks };
    }
    match list.len() {
        0 | 1 => WeightKind::None,
        2 | 3 => WeightKind::Segments(list),
        _ => WeightKind::Steps(list),
    }
}

/// 把任意字重落到这种形态允许的值上：最近的一档，或轴上 10 的倍数。
pub(crate) fn snap(kind: &WeightKind, w: u16) -> u16 {
    match kind {
        WeightKind::None => w,
        WeightKind::Segments(list) | WeightKind::Steps(list) => {
            list.iter().copied().min_by_key(|v| v.abs_diff(w)).unwrap_or(w)
        }
        WeightKind::Axis { min, max, .. } => {
            let v = ((w as f32 / 10.0).round() * 10.0) as u16;
            v.clamp(*min, *max)
        }
    }
}

/// 一个字体家族的形态：静态字重取非斜体的各面，可变字体另带 wght 轴的范围。
pub(crate) fn family_kind(family: &cpui_render::FontFamily) -> WeightKind {
    let weights: Vec<u16> = family.faces.iter().filter(|f| !f.italic).map(|f| f.weight).collect();
    let axis = family.variable_weight.map(|r| (r.min.clamp(100, 900), r.max.clamp(100, 900)));
    kind(&weights, axis)
}

/// 字重的中文名：取最近的整百。
pub(crate) fn name(w: u16) -> &'static str {
    match ((w as f32 / 100.0).round() as u16).clamp(1, 9) {
        1 => "极细",
        2 => "特细",
        3 => "细",
        4 => "常规",
        5 => "中等",
        6 => "半粗",
        7 => "粗",
        8 => "特粗",
        _ => "极粗",
    }
}

/// 标签：名称加数值，如「半粗 600」。
pub(crate) fn label(w: u16) -> String {
    format!("{} {w}", name(w))
}

/// 分段按钮的文字：名称；两档同名时带上数值。
fn segment_labels(list: &[u16]) -> Vec<String> {
    list.iter()
        .map(|&w| {
            let twin = list.iter().filter(|&&o| name(o) == name(w)).count() > 1;
            if twin { w.to_string() } else { name(w).to_string() }
        })
        .collect()
}

/// cpui 滑块圆钮的直径：刻度与圆钮中心对齐要用。
const THUMB: f32 = 16.0;

/// 画字重控件。`weight` 为 0 表示跟随默认，`fallback` 是此时实际用的字重；
/// `follow` 为 false 时「跟随默认」把字重设回 `fallback`（外观设置里没有 0 这一档）。
/// 返回是否改了。`tag` 区分同一页上的多个控件。
pub(crate) fn weight_control(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    tag: &str,
    kind: &WeightKind,
    weight: &mut u16,
    fallback: u16,
    follow: bool,
) -> bool {
    let before = *weight;
    let following = if follow { *weight == 0 } else { *weight == fallback };
    let shown = if *weight == 0 { fallback } else { *weight };
    ui.key(("weight", tag), |ui| {
        ui.row().gap(8).items_center().children(|ui| match kind {
            WeightKind::None => {
                ui.text(label(shown)).text_size(12).text_color(rgb(t.text_faint));
            }
            WeightKind::Segments(list) => {
                default_chip(ui, t, following, || *weight = if follow { 0 } else { fallback });
                let labels = segment_labels(list);
                let options: Vec<(u16, &str)> =
                    list.iter().copied().zip(labels.iter().map(String::as_str)).collect();
                if let Some(v) = segmented(ui, t, &options, snap(kind, shown))
                    && (v != shown || following)
                {
                    *weight = v;
                }
            }
            WeightKind::Steps(list) => {
                default_chip(ui, t, following, || *weight = if follow { 0 } else { fallback });
                let at = list.iter().position(|&v| v == snap(kind, shown)).unwrap_or(0);
                let mut i = at as f32;
                let last = (list.len() - 1) as f32;
                ui.column().gap(2).children(|ui| {
                    ui.slider(&mut i, 0.0..=last).step(1.0).w(120);
                    let marks: Vec<f32> = (0..list.len()).map(|k| k as f32 / last).collect();
                    ticks(ui, t, &marks);
                });
                let i = (i.round() as usize).min(list.len() - 1);
                if i != at {
                    *weight = list[i];
                }
                value_label(ui, t, shown, following);
            }
            WeightKind::Axis { min, max, ticks: named } => {
                default_chip(ui, t, following, || *weight = if follow { 0 } else { fallback });
                let (lo, hi) = (*min as f32, *max as f32);
                let mut v = (shown as f32).clamp(lo, hi);
                let start = v;
                ui.column().gap(2).children(|ui| {
                    ui.slider(&mut v, lo..=hi).step(10.0).w(120);
                    let marks: Vec<f32> = named.iter().map(|&w| (w as f32 - lo) / (hi - lo)).collect();
                    ticks(ui, t, &marks);
                });
                if (v - start).abs() > 0.5 {
                    *weight = snap(kind, v.round() as u16);
                }
                value_label(ui, t, shown, following);
            }
        });
    });
    *weight != before
}

/// 「跟随默认」小按钮：选中时取强调色淡底。
fn default_chip(ui: &mut Ui<'_>, t: &antheia_theme::Theme, on: bool, reset: impl FnOnce()) {
    let color = if on { rgb(t.accent) } else { rgb(t.text_muted) };
    let (bg, h) = (selected_bg(t), super::look::hover(t));
    let (_, r) = ui
        .row()
        .px(8)
        .h(24)
        .rounded(6)
        .items_center()
        .when(on, |c| c.bg(bg))
        .hover(move |s| if on { s } else { s.bg(h) })
        .children_with_response(|ui| {
            ui.text("跟随默认").text_size(12).text_color(color);
        });
    if r.clicked() && !on {
        reset();
    }
}

/// 滑杆右边的数值：「半粗 600」，跟随默认时淡一些。
fn value_label(ui: &mut Ui<'_>, t: &antheia_theme::Theme, w: u16, following: bool) {
    let color = if following { rgb(t.text_faint) } else { rgb(t.text_muted) };
    ui.text(label(w)).text_size(12).text_color(color).w(60);
}

/// 滑杆下的刻度：`marks` 是 0..=1 的位置，与圆钮中心对齐，一个物理像素宽。
fn ticks(ui: &mut Ui<'_>, t: &antheia_theme::Theme, marks: &[f32]) {
    let hair = super::look::hair(ui);
    let color = rgb(t.text_faint);
    let marks = marks.to_vec();
    let _ = ui.canvas(120.0, 4.0).paint(move |p| {
        let (w, h) = p.size();
        for f in &marks {
            let x = f.clamp(0.0, 1.0) * (w - THUMB) + THUMB / 2.0;
            p.rect(cpui::Rect::new(x - hair / 2.0, 0.0, hair, h), color);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn few_weights_use_segments_and_many_use_a_stepped_slider() {
        assert_eq!(kind(&[400], None), WeightKind::None);
        assert_eq!(kind(&[400, 700], None), WeightKind::Segments(vec![400, 700]));
        assert_eq!(kind(&[700, 300, 400, 400], None), WeightKind::Segments(vec![300, 400, 700]));
        assert_eq!(kind(&[300, 400, 500, 700], None), WeightKind::Steps(vec![300, 400, 500, 700]));
    }

    #[test]
    fn variable_fonts_get_a_continuous_axis_with_named_ticks() {
        let k = kind(&[300, 400, 700, 950], Some((200, 800)));
        assert_eq!(k, WeightKind::Axis { min: 200, max: 800, ticks: vec![300, 400, 700] });
        // 没有命名实例：刻度落在整百上。
        let k = kind(&[400], Some((350, 620)));
        assert_eq!(k, WeightKind::Axis { min: 350, max: 620, ticks: vec![400, 500, 600] });
        // 轴退化成一点时当作静态字体。
        assert_eq!(kind(&[400], Some((400, 400))), WeightKind::None);
    }

    #[test]
    fn snapping_lands_on_weights_the_font_has() {
        let steps = kind(&[300, 400, 500, 700, 900], None);
        assert_eq!(snap(&steps, 640), 700);
        assert_eq!(snap(&steps, 420), 400);
        let axis = kind(&[], Some((250, 750)));
        assert_eq!(snap(&axis, 433), 430);
        assert_eq!(snap(&axis, 100), 250);
        assert_eq!(snap(&axis, 999), 750);
    }

    #[test]
    fn labels_name_the_weight_and_value() {
        assert_eq!(label(600), "半粗 600");
        assert_eq!(label(380), "常规 380");
        assert_eq!(segment_labels(&[380, 400, 700]), vec!["380", "400", "粗"]);
    }
}
