//! 导出图片弹层：可滚动的长图或分页预览、导出选项与操作。

use std::sync::atomic::Ordering;

use cpui::{Place, Style, Ui};

use super::Workbench;
use super::controls::{icon_button, segmented};
use super::look::{rgb, rgba};
use super::sheet::{PREVIEW_OVERSCAN, PREVIEW_W, SheetDialog};

const PREVIEW_INSET: f32 = 40.0;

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
        let (ww, wh) = ui.window_size();
        let card_w = (ww - 32.0).clamp(480.0, 820.0);
        let card_h = (wh - 64.0).clamp(320.0, 600.0);
        let preview_w = (card_w * 0.42).min(PREVIEW_W + PREVIEW_INSET);
        self.sheet_tick(ui, preview_w - PREVIEW_INSET);
        let Some(mut d) = self.sheet.take() else {
            return;
        };
        let t = self.theme.clone();
        let k = super::controls::appear(ui, "sheet-in");
        let mut act = None;
        let mut on_card = false;
        let body = self.editor().column();
        let busy = d.exporting.load(Ordering::SeqCst);
        let (_, scrim) = ui
            .overlay(Place::Fill)
            .fill()
            .center()
            .bg(rgba(t.scrim).alpha(rgba(t.scrim).a * k * 0.6))
            .children_with_response(|ui| {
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
                        ui.row()
                            .w_fill()
                            .h(46)
                            .px(16)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                ui.glyph(super::look::icon("image"), 16.0, rgb(t.accent));
                                ui.text("导出为图片").text_size(14).text_color(rgb(t.text));
                                ui.spacer();
                                if icon_button(ui, &t, "x", "关闭 · Esc", 26.0, false).clicked()
                                {
                                    act = Some(Act::Close);
                                }
                            });
                        super::look::hline(ui, rgb(t.border));
                        ui.row().w_fill().h_fill().children(|ui| {
                            self.sheet_preview_pane(ui, &t, &mut d, preview_w, card_h - 104.0);
                            super::look::vline(ui, rgb(t.border), None);
                            ui.scroll().fill().px(20).py(8).children(|ui| {
                                ui.column()
                                    .w_fill()
                                    .children(|ui| sheet_controls(ui, &t, &mut d));
                            });
                        });
                        super::look::hline(ui, rgb(t.border));
                        ui.row()
                            .w_fill()
                            .h(54)
                            .px(16)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                ui.text(summary(&d, body))
                                    .text_size(11.5)
                                    .text_color(rgb(t.text_faint))
                                    .truncate();
                                ui.spacer();
                                ui.row()
                                    .gap(8)
                                    .opacity(if busy { 0.5 } else { 1.0 })
                                    .children(|ui| {
                                        if ui.button("复制为图片").outline().clicked() && !busy
                                        {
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

    pub(super) fn sheet_preview_pane(
        &mut self,
        ui: &mut Ui<'_>,
        t: &antheia_theme::Theme,
        d: &mut SheetDialog,
        width: f32,
        view_height: f32,
    ) {
        let offset = d.scroll.map_or(0.0, |view| ui.scroll_offset(&view));
        let visible = offset..offset + view_height;
        let near = (offset - PREVIEW_OVERSCAN).max(0.0)..visible.end + PREVIEW_OVERSCAN;
        d.trim_tiles(near.clone());
        let (_, response) = ui
            .scroll()
            .w(width)
            .h(view_height)
            .bg(rgb(t.surface))
            .children_with_response(|ui| {
                if let Some(error) = &d.error {
                    preview_message(ui, width, view_height, error, rgb(t.danger));
                } else if let Some(layout) = &d.layout {
                    let image_width = width - PREVIEW_INSET;
                    let left = (width - image_width) * 0.5;
                    let background = rgb(match d.prefs.theme {
                        1 => antheia_theme::LIGHT.bg,
                        2 => antheia_theme::DARK.bg,
                        _ => t.bg,
                    });
                    let tiles = layout.visible_tiles(near);
                    let request = tiles
                        .iter()
                        .filter(|tile| d.bitmap(tile.request).is_none())
                        .min_by_key(|tile| {
                            if tile.top < visible.end && tile.top + tile.height > visible.start {
                                0
                            } else {
                                1
                            }
                        });
                    if let Some(tile) = request {
                        self.request_sheet_tile(tile.request);
                    }
                    ui.stack().w_fill().h(layout.height).children(|ui| {
                        for tile in tiles {
                            let style = Style::row()
                                .size(image_width, tile.height)
                                .absolute()
                                .left(left)
                                .top(tile.top);
                            ui.container(style.bg(background)).children(|ui| {
                                if let Some(bitmap) = d.bitmap(tile.request) {
                                    ui.image(bitmap).size(image_width, tile.height);
                                }
                            });
                        }
                    });
                } else {
                    preview_message(ui, width, view_height, "正在生成预览…", rgb(t.text_faint));
                }
            });
        d.scroll = Some(response);
    }
}

fn preview_message(ui: &mut Ui<'_>, width: f32, height: f32, message: &str, color: cpui::Color) {
    ui.row().size(width, height).center().children(|ui| {
        ui.text(message).text_size(12).text_color(color);
    });
}

/// 一行选项；行与分段控件都带组标记，免得与别的弹层同名控件串了悬停。
fn option<T: Copy + PartialEq>(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    name: &str,
    options: &[(T, &str)],
    value: &mut T,
) {
    ui.key(("sheet-opt", name), |ui| {
        ui.row()
            .w_fill()
            .gap(10)
            .py(7)
            .items_center()
            .children(|ui| {
                ui.text(name).text_size(13).text_color(rgb(t.text));
                ui.spacer();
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
