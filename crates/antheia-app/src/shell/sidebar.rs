//! 侧栏：坐在外框底色上（没有自己的底色与边线），顶上是「大纲 · 文件夹 · 最近」分段控件，与卡片
//! 工具栏顶边对齐；底部一行「打开文件夹」。可拖它与卡片之间的空隙调宽（双击恢复默认），开合有
//! 动画（收起时裁切，不挤压文字）。

use cpui::{CursorIcon, Ui};

use super::controls::{Seg, segmented_with};
use super::frame::{GRID, ROW_H, ROW_R};
use super::look::{hover, icon, rgb};
use super::{Cmd, Side, Workbench};

pub(crate) const SIDE_MIN: f32 = 160.0;
pub(crate) const SIDE_MAX: f32 = 480.0;
pub(crate) const SIDE_DEFAULT: f32 = super::frame::SIDE_W;

const PAGES: [(Side, &str); 3] = [(Side::Outline, "大纲"), (Side::Files, "文件夹"), (Side::Recent, "最近")];

impl Workbench {
    /// 侧栏这一块：左外边距 + 内容 + 右侧拖动缝；`k` 是开合进度。
    pub(crate) fn sidebar_panel(&mut self, ui: &mut Ui<'_>, k: f32) {
        if let Some(side) = self.sidebar {
            self.side_last = side;
        }
        let width = self.settings.sidebar_w.clamp(SIDE_MIN, SIDE_MAX);
        let side = self.side_last;
        let mut switch_to = None;
        let mut open_folder = false;
        let t = self.theme.clone();
        ui.row().w(super::frame::card_x(width, k)).h_fill().children(|ui| {
            ui.row().w(GRID).h_fill().children(|_| {});
            if k < 0.001 {
                return;
            }
            ui.row().w((width * k).round()).h_fill().overflow_hidden().opacity(0.4 + 0.6 * k).children(|ui| {
                // 内容按全宽排，收起时外层裁切，文字不被挤压。
                ui.column().w(width).h_fill().pt(GRID).pb(GRID).gap(GRID).children(|ui| {
                    let seg = Seg { seg_w: Some((width - 4.0) / 3.0), h: ROW_H, icons: None };
                    switch_to = segmented_with(ui, &t, &PAGES, side, seg);
                    ui.column().w_fill().h_fill().children(|ui| match side {
                        Side::Outline => self.outline_list(ui),
                        Side::Files => self.folder_list(ui),
                        Side::Recent => self.recent_list(ui),
                    });
                    open_folder = plain_row(ui, &t, "plus", "打开文件夹", &Cmd::OpenFolder.label_with_key()).clicked();
                });
            });
            self.side_grip(ui, width, k);
        });
        if let Some(which) = switch_to {
            self.sidebar = Some(which);
            self.settings.sidebar_tab = which.key().into();
            self.save_settings();
        }
        if open_folder {
            self.choose_folder(ui);
        }
    }

    /// 侧栏与卡片之间那一格：拖动调宽，双击恢复默认宽度。平时看不见，悬停换成调宽指针。
    fn side_grip(&mut self, ui: &mut Ui<'_>, width: f32, k: f32) {
        let dragging = ui.local("side-drag", || None::<(f32, f32)>);
        let (_, r) = ui.row().w(GRID * k).h_fill().children_with_response(|_| {});
        if r.hovered() || dragging.is_some() {
            ui.set_cursor(CursorIcon::ResizeHorizontal);
        }
        let px = ui.pointer().map_or(0.0, |p| p.0);
        if r.double_clicked() {
            self.settings.sidebar_w = SIDE_DEFAULT;
            self.save_settings();
            return;
        }
        match dragging {
            None if r.pressed() => ui.local_mut("side-drag", || None::<(f32, f32)>, |d| *d = Some((px, width))),
            Some((x0, w0)) if ui.input().down => {
                self.settings.sidebar_w = (w0 + px - x0).clamp(SIDE_MIN, SIDE_MAX).round();
            }
            Some(_) => {
                ui.local_mut("side-drag", || None::<(f32, f32)>, |d| *d = None);
                self.save_settings();
            }
            None => {}
        }
    }

    fn outline_list(&mut self, ui: &mut Ui<'_>) {
        let t = self.theme.clone();
        let items = self.editor().outline();
        let reading = self.editor().reading_at();
        let min = items.iter().map(|h| h.level).min().unwrap_or(1);
        let active = items.iter().rposition(|h| h.at <= reading);
        let follow = active != self.outline_seen;
        self.outline_seen = active;
        let mut jump = None;
        ui.scroll().w_fill().h_fill().children(|ui| {
            if items.is_empty() {
                super::side_files::note(ui, &t, "没有标题");
            }
            for (i, h) in items.iter().enumerate() {
                let on = active == Some(i);
                let rest = rgb(if h.level <= min { t.text } else { t.text_muted });
                let (hv, block) = (hover(&t), rgb(t.segment_bg));
                ui.key(("outline", i), |ui| {
                    // 跟读位置换行时，中性色块淡入淡出（品牌色只给当前文件）。
                    let a = super::controls::toggle(ui, "lit", on, antheia_theme::motion::FAST);
                    let color = rest.mix(rgb(t.text), a);
                    let (_, r) = ui
                        .row()
                        .w_fill()
                        .h(ROW_H)
                        .pl(GRID + 16.0 * (h.level - min) as f32)
                        .pr(GRID)
                        .items_center()
                        .rounded(ROW_R)
                        .when(a > 0.01, |c| c.bg(block.alpha(a)))
                        .hover(move |s| if on { s } else { s.bg(hv) })
                        .children_with_response(|ui| {
                            let text = ui.text(&h.title).text_size(13).text_color(color).truncate();
                            if on {
                                text.font_medium()
                            } else {
                                text
                            };
                        });
                    if on && follow {
                        ui.scroll_into_view(&r);
                    }
                    if r.pressed() {
                        jump = Some(h.at);
                    }
                });
            }
        });
        if let Some(at) = jump {
            self.editor_mut().jump_to(at);
            self.focus_editor();
        }
    }
}

/// 侧栏里一行朴素的「图标 + 文字」按钮（底部的「打开文件夹」）。
pub(crate) fn plain_row(ui: &mut Ui<'_>, t: &antheia_theme::Theme, ic: &str, label: &str, tip: &str) -> cpui::Response {
    let hv = hover(t);
    let (_, r) = ui
        .row()
        .w_fill()
        .h(ROW_H)
        .px(GRID)
        .gap(GRID)
        .items_center()
        .rounded(ROW_R)
        .hover(move |s| s.bg(hv))
        .children_with_response(|ui| {
            ui.glyph(icon(ic), 16.0, rgb(t.text_muted));
            ui.text(label).text_size(13).text_color(rgb(t.text_muted));
        });
    super::tip::tip(&r, tip);
    r
}
