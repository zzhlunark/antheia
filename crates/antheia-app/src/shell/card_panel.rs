//! 分享卡片弹层：左边预览，右边模板、字体、字号、对齐、比例、背景、出处和文字，底部复制与保存。

use cpui::{Place, Ui};

use super::Workbench;
use super::card::{PREVIEW_W, THUMB};
use super::controls::{icon_button, segmented, switch};
use super::look::{rgb, rgba};

const RATIOS: [(u8, &str); 5] = [(1, "1:1"), (0, "4:5"), (2, "3:4"), (3, "9:16"), (4, "自适应")];
const BACKS: [(u8, &str); 4] = [(0, "纯色"), (1, "渐变"), (2, "纸纹"), (3, "图片")];
const ALIGNS: [(u8, &str, &str); 3] = [(0, "align-left", "左对齐"), (1, "align-center", "居中"), (2, "align-right", "右对齐")];

enum Act {
    Close,
    Copy,
    Save,
    PickImage,
}

/// 一行：左边标签，右边控件。
fn font_field(ui: &mut Ui<'_>, t: &antheia_theme::Theme, label: &str, value: &mut String, default: &str) {
    super::settings::row(ui, t, label, "", |ui| {
        let Some((all, _)) = crate::theme_bridge::installed() else {
            ui.text("正在读取本机字体…").text_size(12).text_color(rgb(t.text_faint));
            ui.request_repaint();
            return;
        };
        let mut selected = if value.is_empty() { default.to_string() } else { value.clone() };
        let options = super::settings_about::selected_options(super::settings_about::options(all), &selected);
        if ui.combobox(&mut selected, &options).placeholder("默认").w_fill().changed() {
            *value = selected;
        }
    });
}

/// 字重一行：控件按字体实际有的字重选形态，「跟随默认」沿用设置。右栏窄时标签在上。
fn weight_field(ui: &mut Ui<'_>, t: &antheia_theme::Theme, label: &str, font: &str, weight: &mut u16, default: (&str, u16), defaults: &[String]) {
    let name = [font, default.0].into_iter().chain(defaults.iter().map(String::as_str)).find(|n| !n.trim().is_empty());
    let family = name.and_then(|n| crate::theme_bridge::installed_families().and_then(|f| f.iter().find(|f| f.name == n)));
    let mut kind = family.map_or(super::weight::WeightKind::None, super::weight::family_kind);
    // 只有一个字重的字体：卡片可用合成字重，仍给常用几档。
    if kind == super::weight::WeightKind::None {
        kind = super::weight::kind(&[400, 500, 600, 700], None);
    }
    let fallback = super::card::inherited_weight(font, default);
    let (ww, _) = ui.window_size();
    let right = (ww - 48.0).clamp(560.0, 900.0) - PREVIEW_W - 81.0;
    if right >= 420.0 {
        super::settings::row(ui, t, label, "", |ui| {
            super::weight::weight_control(ui, t, label, &kind, weight, fallback, true);
        });
    } else {
        ui.column().w_fill().gap(6).py(7).children(|ui| {
            ui.text(label).text_size(13).text_color(rgb(t.text));
            super::weight::weight_control(ui, t, label, &kind, weight, fallback, true);
        });
    }
}

impl Workbench {
    pub(crate) fn card_panel(&mut self, ui: &mut Ui<'_>) {
        self.card_tick(ui);
        let Some(mut c) = self.card.take() else { return };
        let t = self.theme.clone();
        let k = super::controls::appear(ui, "card-in");
        let mut act = None;
        let mut on_card = false;
        let (ww, wh) = ui.window_size();
        let card_w = (ww - 48.0).clamp(560.0, 900.0);
        let card_h = (wh - 64.0).clamp(420.0, 640.0);
        let (_, scrim) = ui.overlay(Place::Fill).fill().center().bg(rgba(t.scrim).alpha(rgba(t.scrim).a * k * 0.6)).children_with_response(|ui| {
            let (_, card) = ui
                .column()
        .size(card_w, card_h)
                .rounded(12)
                .bg(rgb(t.bg))
                .border(1, rgb(t.border_strong))
                .shadow_lg()
                .opacity(k)
                .offset(0, antheia_theme::motion::ENTER_SHIFT * (1.0 - k))
                .children_with_response(|ui| {
                    // 标题栏。
                    ui.row().w_fill().h(46).px(16).gap(8).items_center().children(|ui| {
                        ui.glyph(super::look::icon("share"), 16.0, rgb(t.accent));
                        ui.text("分享卡片").text_size(14).text_color(rgb(t.text));
                        ui.spacer();
                        if icon_button(ui, &t, "x", "关闭 · Esc", 26.0, false).clicked() {
                            act = Some(Act::Close);
                        }
                    });
                    super::look::hline(ui, rgb(t.border));
                    ui.row().w_fill().h_fill().children(|ui| {
                        // 预览：背景是面板色，卡片居中。
                        ui.stack().w(PREVIEW_W + 40.0).h_fill().bg(rgb(t.surface)).center().children(|ui| match &c.preview {
                            Some(b) => {
                                let sf = ui.scale_factor();
                                let (w, h) = b.size();
                                ui.column().shadow_md().children(|ui| {
                                    ui.image(b).size(w as f32 / sf, h as f32 / sf);
                                });
                            }
                            None => {
                                ui.text("正在生成预览…").text_size(12).text_color(rgb(t.text_faint));
                            }
                        });
                        super::look::vline(ui, rgb(t.border), None);
                        ui.scroll().fill().px(20).py(16).children(|ui| {
                            ui.column().w_fill().gap(14).children(|ui| self.card_controls(ui, &t, &mut c, &mut act));
                        });
                    });
                    super::look::hline(ui, rgb(t.border));
                    ui.row().w_fill().h(54).px(16).gap(8).items_center().children(|ui| {
                        ui.text("导出 1080 像素宽的 2 倍图").text_size(11.5).text_color(rgb(t.text_faint));
                        ui.spacer();
                        let dim = c.over_limit() || c.exporting;
                        ui.row().gap(8).opacity(if dim { 0.5 } else { 1.0 }).children(|ui| {
                            if ui.button("复制图片").outline().clicked() {
                                act = Some(Act::Copy);
                            }
                            if ui.button("保存 PNG").primary().clicked() {
                                act = Some(Act::Save);
                            }
                        });
                    });
                });
            on_card = card.hovered() || super::controls::over(ui, &card);
        });
        if act.is_none() && scrim.clicked() && !on_card {
            act = Some(Act::Close);
        }
        self.card = Some(c);
        match act {
            Some(Act::Close) => self.close_card(),
            Some(Act::Copy) => self.card_export(None),
            Some(Act::Save) => {
                if self.card.as_ref().is_some_and(|c| !c.over_limit()) {
                    self.card_save_dialog(ui);
                } else {
                    self.card_export(None);
                }
            }
            Some(Act::PickImage) => self.card_image_dialog(ui),
            None => {}
        }
    }

    fn card_controls(&self, ui: &mut Ui<'_>, t: &antheia_theme::Theme, c: &mut super::card::CardDialog, act: &mut Option<Act>) {
        // 模板：缩略图加名字，选中的描强调色边。
        ui.row().w_fill().gap(8).children(|ui| {
            for (i, tpl) in antheia_card::TEMPLATES.iter().enumerate() {
                let on = c.prefs.template == i;
                let (_, r) = ui.column().gap(4).items_center().children_with_response(|ui| {
                    let border = if on { rgb(t.accent) } else { rgb(t.border) };
                    ui.stack().size(THUMB + 4.0, THUMB + 4.0).p(1).rounded(7).border(if on { 2 } else { 1 }, border).center().children(|ui| {
                        if let Some(b) = c.thumbs.get(i) {
                            ui.image(b).size(THUMB, THUMB);
                        }
                    });
                    ui.text(tpl.name).text_size(11.5).text_color(if on { rgb(t.accent) } else { rgb(t.text_muted) });
                });
                if r.clicked() {
                    c.prefs.template = i;
                }
            }
        });
        let [chinese, english] = self.settings.card_fonts();
        font_field(ui, t, "中文字体", &mut c.prefs.chinese_font, chinese.0);
        font_field(ui, t, "英文字体", &mut c.prefs.english_font, english.0);
        weight_field(ui, t, "中文字重", &c.prefs.chinese_font, &mut c.prefs.chinese_weight, chinese, &self.fonts.prose);
        weight_field(ui, t, "英文字重", &c.prefs.english_font, &mut c.prefs.english_weight, english, &self.fonts.english);
        super::settings::row(ui, t, "字号", "", |ui| {
            let auto = c.prefs.size <= 0.0;
            if switch(ui, t, "card-auto-size", auto) {
                c.prefs.size = if auto { c.last_size() } else { 0.0 };
            }
            ui.text(if auto { "自动" } else { "手动" }).text_size(12).text_color(rgb(t.text_faint));
            if !auto {
                let mut size = c.prefs.size;
                ui.slider(&mut size, 28.0..=110.0).step(1.0).w(140);
                ui.text(format_args!("{size:.0}")).text_size(12).text_color(rgb(t.text_faint));
                c.prefs.size = size;
            }
        });
        super::settings::row(ui, t, "对齐", "", |ui| {
            ui.row().gap(2).children(|ui| {
                for (v, icon, tip) in ALIGNS {
                    if icon_button(ui, t, icon, tip, 28.0, c.prefs.align == v).clicked() {
                        c.prefs.align = v;
                    }
                }
            });
        });
        super::settings::row(ui, t, "比例", "", |ui| {
            if let Some(v) = segmented(ui, t, &RATIOS, c.prefs.ratio) {
                c.prefs.ratio = v;
            }
        });
        super::settings::row(ui, t, "背景", "", |ui| {
            if let Some(v) = segmented(ui, t, &BACKS, c.prefs.background) {
                if v == 3 && c.backdrop.is_none() {
                    *act = Some(Act::PickImage);
                } else {
                    c.prefs.background = v;
                }
            }
            if c.prefs.background == 3 && ui.button("换图").outline().small().clicked() {
                *act = Some(Act::PickImage);
            }
        });
        super::settings::row(ui, t, "出处", "", |ui| {
            ui.text_input(&mut c.source).placeholder("留空则不显示").small().w_fill();
        });
        ui.column().w_fill().gap(6).children(|ui| {
            ui.row().w_fill().items_center().children(|ui| {
                ui.text("文字").text_size(12.5).text_color(rgb(t.text_muted));
                ui.spacer();
                let n = c.chars();
                let color = if c.over_limit() { rgb(t.danger) } else { rgb(t.text_faint) };
                ui.text(format_args!("当前 {n} 字，上限 {}", antheia_card::MAX_CHARS)).text_size(11.5).text_color(color);
            });
            ui.text_input(&mut c.text).multiline(6).w_fill();
            ui.text("一行一段；**粗体**、*斜体*").text_size(11).text_color(rgb(t.text_faint));
            if !c.skipped.is_empty() {
                ui.text(format_args!("已跳过：{}（卡片只放文字）", c.skipped.join("、"))).text_size(11).text_color(rgb(t.text_faint));
            }
        });
    }
}
