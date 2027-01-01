//! 设置里的「关于」页，和「外观」页的字体选择（本机字体的下拉框，可以打字搜索）。

use cpui::Ui;

use super::Workbench;
use super::look::rgb;

const REPO: &str = "https://github.com/zzhlunark/antheia";

/// 字体的用途。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Face {
    Ui,
    Prose,
    English,
    Math,
    Mono,
    Card,
    CardEnglish,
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
            .pb(22)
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
        let open = |ui: &mut Ui<'_>, name: &str, value: &str, go: &dyn Fn()| {
            super::settings::row(ui, &t, name, value, |ui| {
                if ui.button("打开").outline().small().clicked() {
                    go();
                }
            });
        };
        super::settings::group(ui, &t, "项目", |ui| {
            open(ui, "代码仓库", "github.com/zzhlunark/antheia", &|| {
                crate::platform::open_url(REPO);
            });
            open(ui, "许可证", "Apache-2.0", &crate::legal::open_license);
            open(
                ui,
                "第三方声明",
                "用到的开源代码与字形",
                &crate::legal::open_third_party_notices,
            );
        });
        super::settings::group(ui, &t, "更新", |ui| {
            #[cfg(windows)]
            let update = self.update.status();
            #[cfg(windows)]
            let busy = update.as_ref().is_some_and(|status| status.busy);
            #[cfg(windows)]
            let staged = self.update.has_staged();
            #[cfg(not(windows))]
            let staged = false;
            let hint = if staged {
                "下载完成，点击后自动安装并重启"
            } else if cfg!(windows) {
                "点击后自动下载、安装并重启最新版"
            } else {
                "从 GitHub 查最新的版本"
            };
            super::settings::row(ui, &t, "检查更新", hint, |ui| {
                #[cfg(windows)]
                {
                    use super::update::UpdateProgress;

                    ui.column().items_end().gap(6).children(|ui| {
                        if let Some(status) = update {
                            ui.text(&status.text)
                                .text_size(12)
                                .text_color(if status.failed {
                                    rgb(t.danger)
                                } else {
                                    rgb(t.text_muted)
                                })
                                .text_align(cpui::Align::End);
                            if let Some(progress) = status.progress {
                                let fraction = match progress {
                                    UpdateProgress::Indeterminate => None,
                                    UpdateProgress::Determinate(value) => Some(value),
                                };
                                ui.progress(fraction).w(220);
                            }
                        }
                        if !busy {
                            check = ui
                                .button(if staged { "重启并更新" } else { "立即检查" })
                                .outline()
                                .small()
                                .clicked();
                        }
                    });
                }
                #[cfg(not(windows))]
                {
                    check = ui.button("立即检查").outline().small().clicked();
                }
            });
        });
        check
    }

    /// 选字体的一行；返回是否换了。
    pub(super) fn font_row(&mut self, ui: &mut Ui<'_>, face: Face) -> bool {
        let t = self.theme.clone();
        // 字体下拉框加字重控件放不下一行时，上下排。
        let stacked = self.settings_page_w < 600.0;
        let (name, slot, weight) = match face {
            Face::Ui => (
                "界面字体",
                &mut self.settings.ui_font,
                &mut self.settings.ui_weight,
            ),
            Face::Prose => (
                "正文字体",
                &mut self.settings.font_family,
                &mut self.settings.prose_weight,
            ),
            Face::English => (
                "英文字体",
                &mut self.settings.english_font,
                &mut self.settings.english_weight,
            ),
            Face::Math => (
                "公式字体",
                &mut self.settings.math_font,
                &mut self.settings.math_weight,
            ),
            Face::Mono => (
                "代码字体",
                &mut self.settings.mono_font,
                &mut self.settings.mono_weight,
            ),
            Face::Card => (
                "中文字体",
                &mut self.settings.card_font,
                &mut self.settings.card_weight,
            ),
            Face::CardEnglish => (
                "英文字体",
                &mut self.settings.card_english_font,
                &mut self.settings.card_english_weight,
            ),
        };
        let before = (slot.clone(), *weight);
        let mut controls = |ui: &mut Ui<'_>| {
            let Some((all, mono)) = crate::theme_bridge::installed() else {
                ui.text("正在读取本机字体…")
                    .text_size(12)
                    .text_color(rgb(t.text_faint));
                ui.request_repaint();
                return;
            };
            let names = if matches!(face, Face::Mono) {
                mono
            } else {
                all
            };
            let options = selected_options(options(names), slot);
            ui.key(("font", face), |ui| {
                let width = if stacked {
                    cpui::Sizing::FILL
                } else {
                    175.0.into()
                };
                ui.combobox(slot, &options).placeholder("默认").w(width);
            });
            let Some(family) = crate::theme_bridge::installed_families()
                .and_then(|families| families.iter().find(|family| family.name == *slot))
            else {
                return;
            };
            // 字重控件按字体实际有的字重选形态；「跟随默认」回到字体的默认字重。
            let kind = super::weight::family_kind(family);
            let fallback = default_weight(family);
            let tag = format!("{face:?}");
            if stacked {
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    ui.text("字重").text_size(12).text_color(rgb(t.text_muted));
                    super::weight::weight_control(ui, &t, &tag, &kind, weight, fallback, false);
                });
            } else {
                super::weight::weight_control(ui, &t, &tag, &kind, weight, fallback, false);
            }
        };
        if stacked {
            ui.column().w_fill().gap(8).py(7).children(|ui| {
                ui.text(name).text_size(13).text_color(rgb(t.text));
                controls(ui);
            });
        } else {
            super::settings::row(ui, &t, name, "", controls);
        }
        if *slot != before.0 {
            let selected = crate::theme_bridge::installed_families()
                .and_then(|families| families.iter().find(|family| family.name == *slot));
            *weight = selected.map_or(400, default_weight);
        }
        (slot.clone(), *weight) != before
    }
}

pub(super) fn default_weight(family: &cpui_render::FontFamily) -> u16 {
    family
        .variable_weight
        .map(|range| range.default.clamp(100, 900))
        .or_else(|| {
            family
                .faces
                .iter()
                .filter(|face| !face.italic)
            .min_by_key(|face| face.weight.abs_diff(400))
                .map(|face| face.weight.clamp(100, 900))
        })
        .unwrap_or(400)
}

/// 下拉框的选项：第一项「默认」（空串），其后是字体名；同一份字体表只做一次。
pub(super) fn options(names: &'static [String]) -> &'static [(String, String)] {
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

/// 已存的字体尚未被本机扫描到时，仍显示其名字；常规选项直接借用缓存。
pub(super) fn selected_options<'a>(
    options: &'a [(String, String)],
    selected: &str,
) -> std::borrow::Cow<'a, [(String, String)]> {
    if selected.is_empty() || options.iter().any(|(value, _)| value == selected) {
        return std::borrow::Cow::Borrowed(options);
    }
    let mut options = options.to_vec();
    options.push((selected.to_string(), selected.to_string()));
    std::borrow::Cow::Owned(options)
}

#[cfg(test)]
mod font_tests {
    use super::selected_options;

    #[test]
    fn selected_font_is_added_only_when_missing_from_the_cached_options() {
        let options = [("Installed".to_owned(), "Installed".to_owned())];
        let known = selected_options(&options, "Installed");
        assert!(matches!(known, std::borrow::Cow::Borrowed(_)));
        let unknown = selected_options(&options, "Removed Font");
        assert!(matches!(unknown, std::borrow::Cow::Owned(_)));
        assert_eq!(
            unknown.last().map(|(_, label)| label.as_str()),
            Some("Removed Font")
        );
    }
}
