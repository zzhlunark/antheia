//! 设置里的「关于」页，和「外观」页的字体选择（本机字体的下拉框，可以打字搜索）。

use cpui::Ui;

use super::Workbench;
use super::look::rgb;

const REPO: &str = "https://github.com/zzhlunark/antheia";

/// 字体的用途。
#[derive(Clone, Copy)]
pub(super) enum Face {
    Ui,
    Prose,
    English,
    Math,
    Mono,
    Script,
}

impl Workbench {
    pub(super) fn about_page(&mut self, ui: &mut Ui<'_>) -> bool {
        let t = self.theme.clone();
        let mut check = false;
        ui.column()
            .w_fill()
            .items_center()
            .gap(6)
            .pt(18)
            .pb(14)
            .children(|ui| {
                let c = t.text;
                let h = 52.0;
            let px = (h * ui.scale_factor()).round() as u32;
            if let Some(mark) = crate::icons::wordmark([c.r, c.g, c.b], px) {
                ui.image(&mark).size(h * crate::icons::wordmark_aspect(), h);
                }
                ui.text(format_args!("版本 {}", crate::update::CURRENT_VERSION))
                    .text_size(12.5)
                    .text_color(rgb(t.text_muted));
                ui.text("轻巧的 Markdown 编辑器，写什么看什么")
                    .text_size(12)
                    .text_color(rgb(t.text_faint));
            });
        ui.row().w_fill().h(1).bg(rgb(t.border)).children(|_| {});
        let link = |ui: &mut Ui<'_>, name: &str, value: &str, url: &'static str| {
            super::settings::row(ui, &t, name, value, |ui| {
            if ui.button("打开").outline().small().clicked() {
                    crate::platform::open_url(url);
                }
            });
        };
        link(ui, "代码仓库", "github.com/zzhlunark/antheia", REPO);
        super::settings::row(ui, &t, "许可证", "Apache-2.0", |ui| {
            if ui.button("打开").outline().small().clicked() {
                crate::legal::open_license();
            }
        });
        super::settings::row(
            ui,
            &t,
            "第三方声明",
            "用到的开源代码与字形",
            |ui| {
            if ui.button("打开").outline().small().clicked() {
                    crate::legal::open_third_party_notices();
                }
            },
        );
        super::settings::row(
            ui,
            &t,
            "检查更新",
            "从 GitHub 查最新的版本",
            |ui| {
            check = ui.button("立即检查").outline().small().clicked();
            },
        );
        check
    }

    /// 选字体的一行；返回是否换了。
    pub(super) fn font_row(&mut self, ui: &mut Ui<'_>, face: Face) -> bool {
        let t = self.theme.clone();
        let (name, hint, slot, weight) = match face {
            Face::Ui => ("界面字体", "菜单、按钮、侧栏", &mut self.settings.ui_font, &mut self.settings.ui_weight),
            Face::Prose => ("正文字体", "缺的字由系统字体补上", &mut self.settings.font_family, &mut self.settings.prose_weight),
            Face::English => ("英文字体", "正文中的拉丁文字，默认沿用正文字体", &mut self.settings.english_font, &mut self.settings.english_weight),
            Face::Math => ("公式字体", "Markdown 数学内容", &mut self.settings.math_font, &mut self.settings.math_weight),
            Face::Mono => ("代码字体", "只列等宽字体", &mut self.settings.mono_font, &mut self.settings.mono_weight),
            Face::Script => ("花体字体", "摘抄分享卡片", &mut self.settings.script_font, &mut self.settings.script_weight),
        };
        let before = (slot.clone(), *weight);
        super::settings::row(ui, &t, name, hint, |ui| {
            let Some((all, mono)) = crate::theme_bridge::installed() else {
                ui.text("正在读取本机字体…")
                    .text_size(12)
                    .text_color(rgb(t.text_faint));
                ui.request_repaint();
                return;
            };
            let names = if matches!(face, Face::Mono) { mono } else { all };
            let options = options(names);
            ui.key(("font", name), |ui| {
                ui.combobox(slot, &options).placeholder("默认").w(175);
            });
            let Some(family) = crate::theme_bridge::installed_families()
                .and_then(|families| families.iter().find(|family| family.name == *slot))
            else {
                return;
            };
            let choices = weight_options(family);
            if let Some((min, max)) = family
                .variable_weight
                .map(variable_range)
                .filter(|(min, max)| min < max)
            {
                ui.key(("font-weight-axis", name), |ui| {
                    ui.number_input(weight, min..=max).step(1).small().w(120);
                });
            } else if choices.len() > 1 {
                ui.key(("font-weight", name), |ui| {
                    ui.combobox(weight, &choices).placeholder("常规").w(116);
                });
            }
        });
        if *slot != before.0 {
            let selected = crate::theme_bridge::installed_families()
                .and_then(|families| families.iter().find(|family| family.name == *slot));
            *weight = selected.map_or(400, default_weight);
        }
        (slot.clone(), *weight) != before
    }
}

/// 家族提供的静态字重。
fn weight_options(family: &cpui_render::FontFamily) -> Vec<(u16, String)> {
    weight_choices(&family.faces, family.variable_weight.as_ref())
}

fn variable_range(range: cpui_render::FontWeightRange) -> (u16, u16) {
    (range.min.clamp(100, 900), range.max.clamp(100, 900))
}

fn weight_choices(
    faces: &[cpui_render::FontFace],
    variable_weight: Option<&cpui_render::FontWeightRange>,
) -> Vec<(u16, String)> {
    use std::collections::BTreeMap;

    let mut names = BTreeMap::new();
    for face in faces.iter().filter(|face| !face.italic) {
        let weight = face.weight.clamp(100, 900);
        let label = if weight % 100 == 0 {
            weight_label(weight).to_string()
        } else {
            face.name.clone()
        };
        names.entry(weight).or_insert(label);
    }
    if let Some(range) = variable_weight {
        let weight = range.default.clamp(100, 900);
        names.entry(weight).or_insert_with(|| format!("Variable {weight}"));
    }
    names.into_iter().map(|(weight, name)| (weight, format!("{name} · {weight}"))).collect()
}

fn default_weight(family: &cpui_render::FontFamily) -> u16 {
    family.variable_weight.map(|range| range.default.clamp(100, 900))
        .or_else(|| family.faces.iter().filter(|face| !face.italic)
            .min_by_key(|face| face.weight.abs_diff(400))
            .map(|face| face.weight.clamp(100, 900)))
        .unwrap_or(400)
}

fn weight_label(weight: u16) -> &'static str {
    match weight {
        100 => "Thin", 200 => "Extra Light", 300 => "Light", 400 => "Regular",
        500 => "Medium", 600 => "Semibold", 700 => "Bold", 800 => "Extra Bold",
        900 => "Black", _ => "Weight",
    }
}

/// 下拉框的选项：第一项「默认」（空串），其后是字体名；同一份字体表只做一次。
fn options(names: &'static [String]) -> &'static [(String, String)] {
    use std::sync::OnceLock;
    static ALL: OnceLock<Vec<(String, String)>> = OnceLock::new();
    static MONO: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let cell = if crate::theme_bridge::installed()
        .is_some_and(|(all, _)| std::ptr::eq(all.as_slice(), names))
    {
        &ALL
    } else {
        &MONO
    };
    cell.get_or_init(|| {
        std::iter::once((String::new(), "默认".to_string()))
            .chain(names.iter().map(|n| (n.clone(), n.clone())))
            .collect()
    })
}

#[cfg(test)]
mod font_weight_tests {
    use super::{variable_range, weight_choices};

    #[test]
    fn static_weight_options_keep_font_weights_and_ignore_italic() {
        let faces = [
            cpui_render::FontFace { name: "Light".into(), weight: 300, italic: false },
            cpui_render::FontFace { name: "Book".into(), weight: 380, italic: false },
            cpui_render::FontFace { name: "Regular".into(), weight: 400, italic: false },
            cpui_render::FontFace { name: "Italic".into(), weight: 400, italic: true },
        ];
        let options = weight_choices(&faces, None);
        assert_eq!(options.iter().map(|(weight, _)| *weight).collect::<Vec<_>>(), [300, 380, 400]);
    }

    #[test]
    fn variable_weight_keeps_its_exact_axis_range_and_default() {
        let range = cpui_render::FontWeightRange { min: 350, default: 425, max: 750 };
        assert_eq!(variable_range(range), (350, 750));
        let faces = [cpui_render::FontFace { name: "Regular".into(), weight: 400, italic: false }];
        let options = weight_choices(&faces, Some(&range));
        assert_eq!(options.iter().map(|(weight, _)| *weight).collect::<Vec<_>>(), [400, 425]);
    }
}
