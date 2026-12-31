//! 导出图片弹层：左边第一张（长图开头）的预览，右边范围、宽度、主题、倍率、方式，底部复制与保存。

use std::sync::atomic::Ordering;

use cpui::{Place, Ui};

use super::Workbench;
use super::controls::{icon_button, segmented};
use super::look::{rgb, rgba};
use super::sheet::{PREVIEW_H, PREVIEW_W};

const RANGES: [(bool, &str); 2] = [(false, "全文"), (true, "选区")];
const WIDTHS: [(u8, &str); 2] = [(0, "手机"), (1, "跟随正文宽度")];
const THEMES: [(u8, &str); 3] = [(0, "跟随"), (1, "浅色"), (2, "深色")];
const SCALES: [(u8, &str); 2] = [(1, "1x"), (2, "2x")];
const MODES: [(u8, &str); 2] = [(0, "长图"), (1, "分页")];
const PAPERS: [(u8, &str); 2] = [(0, "手机 3:4"), (1, "A4")];

enum Act {
    Close,
    Copy,
    Save,
}

impl Workbench {
    pub(crate) fn sheet_panel(&mut self, ui: &mut Ui<'_>) {
        self.sheet_tick(ui);
        let Some(mut d) = self.sheet.take() else { return };
        let t = self.theme.clone();
        let k = super::controls::appear(ui, "sheet-in");
        let mut act = None;
        let mut on_card = false;
        let (ww, wh) = ui.window_size();
        let card_w = (ww - 48.0).clamp(560.0, 820.0);
        let card_h = (wh - 64.0).clamp(420.0, 600.0);
        let body = self.editor().column();
        let busy = d.exporting.load(Ordering::SeqCst);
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
                    ui.row().w_fill().h(46).px(16).gap(8).items_center().children(|ui| {
                        ui.glyph(super::look::icon("image"), 16.0, rgb(t.accent));
                        ui.text("导出为图片").text_size(14).text_color(rgb(t.text));
                        ui.spacer();
                        if icon_button(ui, &t, "x", "关闭 · Esc", 26.0, false).clicked() {
                            act = Some(Act::Close);
                        }
                    });
                    super::look::hline(ui, rgb(t.border));
                    ui.row().w_fill().h_fill().children(|ui| {
                        // 预览：面板色底，图居中，长图只看开头。
                        ui.stack().w(PREVIEW_W + 40.0).h_fill().bg(rgb(t.surface)).center().children(|ui| match (&d.preview, &d.error) {
                            (_, Some(e)) => {
                                ui.text(e).text_size(12).text_color(rgb(t.danger));
                            }
                            (Some(b), None) => {
                                let sf = ui.scale_factor();
                                let (w, h) = b.size();
                                ui.column().shadow_md().border(1, rgb(t.border)).children(|ui| {
                                    ui.image(b).size(w as f32 / sf, (h as f32 / sf).min(PREVIEW_H));
                                });
                            }
                            (None, None) => {
                                ui.text("正在生成预览…").text_size(12).text_color(rgb(t.text_faint));
                            }
                        });
                        super::look::vline(ui, rgb(t.border), None);
                        ui.scroll().fill().px(20).py(8).children(|ui| {
                            ui.column().w_fill().children(|ui| sheet_controls(ui, &t, &mut d));
                        });
                    });
                    super::look::hline(ui, rgb(t.border));
                    ui.row().w_fill().h(54).px(16).gap(8).items_center().children(|ui| {
                        ui.text(summary(&d, body)).text_size(11.5).text_color(rgb(t.text_faint)).truncate();
                        ui.spacer();
                        ui.row().gap(8).opacity(if busy { 0.5 } else { 1.0 }).children(|ui| {
                            if ui.button("复制为图片").outline().clicked() && !busy {
                                act = Some(Act::Copy);
                            }
                            if ui.button("保存 PNG").primary().clicked() && !busy {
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
        self.sheet = Some(d);
        match act {
            Some(Act::Close) => self.close_sheet(),
            Some(Act::Copy) => self.sheet_export(None),
            Some(Act::Save) => self.sheet_save_dialog(ui),
            None => {}
        }
    }
}

/// 一行选项；行与分段控件都带组标记，免得与别的弹层同名控件串了悬停。
fn option<T: Copy + PartialEq>(ui: &mut Ui<'_>, t: &antheia_theme::Theme, name: &str, options: &[(T, &str)], value: &mut T) {
    ui.key(("sheet-opt", name), |ui| {
        super::settings::row(ui, t, name, "", |ui| {
            if let Some(v) = segmented(ui, t, options, *value) {
                *value = v;
            }
        });
    });
}

fn sheet_controls(ui: &mut Ui<'_>, t: &antheia_theme::Theme, d: &mut super::sheet::SheetDialog) {
    if d.has_selection {
        option(ui, t, "范围", &RANGES, &mut d.only_selection);
    }
    option(ui, t, "方式", &MODES, &mut d.prefs.mode);
    if d.prefs.mode == 1 {
        option(ui, t, "页面", &PAPERS, &mut d.prefs.paper);
    }
    option(ui, t, "宽度", &WIDTHS, &mut d.prefs.width);
    option(ui, t, "主题", &THEMES, &mut d.prefs.theme);
    option(ui, t, "倍率", &SCALES, &mut d.prefs.scale);
    let hint = if d.prefs.mode == 1 {
        "按行切页，放得下的代码块、表格不拆开；页脚带页码。"
    } else {
        "超过 16000 像素高时自动分成几张，文件名依次编号。"
    };
    ui.row().h(8).children(|_| {});
    ui.text(hint).text_size(11).text_color(rgb(t.text_faint));
}

/// 底部一行：尺寸与张数。
fn summary(d: &super::sheet::SheetDialog, body: f32) -> String {
    let g = d.prefs.geometry(body);
    let w = (g.width * g.scale).round();
    let n = d.count.max(1);
    match g.page {
        Some((h, _)) => format!("{w:.0} × {:.0} 像素 · 共 {n} 页", (h * g.scale).round()),
        None if n > 1 => format!("{w:.0} 像素宽 · 分成 {n} 张"),
        None => format!("{w:.0} 像素宽的长图"),
    }
}
