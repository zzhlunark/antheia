//! 窗口外框：标题栏（自绘，可拖动，标签在其中）、提示条。颜色全部来自主题。

use cpui::{Place, Ui};

use super::controls::icon_button;
use super::frame::{GRID, TITLE_BUTTON, TITLE_H};
use super::look::{hover, rgb};
use super::tabbar::FOOT;
use super::{Cmd, Workbench};
/// Windows 11 窗口圆角（逻辑像素）。
const CORNER: f32 = 8.0;
const WINDOW_BUTTON_W: f32 = 46.0;
const TITLE_ACTION_GAP: f32 = 2.0;
const SIDEBAR_BUTTON_X: f32 = 10.0;

/// 窗口描边的颜色与圆角：最大化时不画；失焦时淡一半；系统给窗口圆角时跟着圆。
pub(crate) fn window_edge(ui: &Ui<'_>, t: &antheia_theme::Theme) -> Option<(cpui::Color, f32)> {
    if ui.window_maximized() {
        return None;
    }
    let color = if ui.window_focused() {
        t.window_edge
    } else {
        t.window_edge.lerp(t.bg, 0.5)
    };
    let corner = if crate::platform::rounded_corners() {
        CORNER
    } else {
        0.0
    };
    Some((rgb(color), corner))
}

/// 贴着描边内侧的元素（关闭按钮）用的圆角。
pub(crate) fn inner_corner(ui: &Ui<'_>, t: &antheia_theme::Theme) -> f32 {
    window_edge(ui, t).map_or(0.0, |(_, r)| (r - 1.0).max(0.0))
}

impl Workbench {
    /// 标题栏浮在卡片顶边之上，侧栏开关、标签、主题、设置和窗口按钮以同一条中线
    /// 对齐（与标签文字同行）。阅读时同样如此，并在卡片顶边画阅读进度。
    pub(crate) fn titlebar(&mut self, ui: &mut Ui<'_>, card_x: f32) {
        let t = self.theme.clone();
        let mut run: Option<Cmd> = None;
        let maximized = ui.window_maximized();
        let (ww, _) = ui.window_size();
        let edge = if window_edge(ui, &t).is_some() {
            1.0
        } else {
            0.0
        };
        let tabs_x = super::frame::tabs_x(card_x) - FOOT;
        // 右侧：明暗切换、设置 + 一格 + 三个窗口按钮。
        let right = 2.0 * TITLE_BUTTON + TITLE_ACTION_GAP + GRID + 3.0 * WINDOW_BUTTON_W;
        let avail = (ww - 2.0 * edge - tabs_x - right - GRID).max(0.0);
        ui.stack().w_fill().h(TITLE_H + 2.0).children(|ui| {
            // 拖动区铺满整条，按钮叠在上面；双击最大化由系统处理。
            ui.row().w_fill().h(TITLE_H).drag_window().children(|_| {});
            ui.row()
                .w_fill()
                .h(TITLE_H + 2.0)
                .items_start()
                .children(|ui| {
                    ui.row()
                        .pl(SIDEBAR_BUTTON_X)
                        .h(TITLE_H)
                        .items_center()
                        .children(|ui| {
                            if icon_button(
                                ui,
                                &t,
                                "panel-left",
                                &Cmd::ToggleSidebar.label_with_key(),
                                TITLE_BUTTON,
                                false,
                            )
                            .clicked()
                            {
                                run = Some(Cmd::ToggleSidebar);
                            }
                        });
                    ui.row()
                        .pl((tabs_x - SIDEBAR_BUTTON_X - TITLE_BUTTON).max(0.0))
                        .items_start()
                        .children(|ui| {
                            self.title_tabs(ui, avail, tabs_x + edge, card_x + edge);
                        });
                    ui.spacer();
                    ui.row()
                        .h(TITLE_H)
                        .gap(TITLE_ACTION_GAP)
                        .pr(GRID)
                        .items_center()
                        .children(|ui| {
                            let theme_icon = if self.settings.dark_theme {
                                "sun"
                            } else {
                                "moon"
                            };
                            if icon_button(
                                ui,
                                &t,
                                theme_icon,
                                &Cmd::ToggleTheme.label_with_key(),
                                TITLE_BUTTON,
                                false,
                            )
                            .clicked()
                            {
                                run = Some(Cmd::ToggleTheme);
                            }
                            if icon_button(
                                ui,
                                &t,
                                "settings",
                                &Cmd::Settings.label_with_key(),
                                TITLE_BUTTON,
                                false,
                            )
                            .clicked()
                            {
                                run = Some(Cmd::Settings);
                            }
                        });
                    ui.row()
                        .h(TITLE_H)
                        .items_center()
                        .children(|ui| self.window_buttons(ui, maximized));
                });
        });
        if let Some(cmd) = run {
            cmd.run(self, ui);
        }
    }

    /// 最小化、最大化 / 还原、关闭：宽 46 的整高按钮，关闭悬停为警示红。
    fn window_buttons(&mut self, ui: &mut Ui<'_>, maximized: bool) {
        let t = self.theme.clone();
        let (h, danger, muted, white) = (
            hover(&t),
            rgb(t.danger),
            rgb(t.text_muted),
            rgb(t.accent_text),
        );
        let max_icon = if maximized { "restore" } else { "maximize" };
        for (i, (icon, tip)) in [
            ("minus", "最小化"),
            (max_icon, if maximized { "还原" } else { "最大化" }),
            ("x", "关闭"),
        ]
        .into_iter()
        .enumerate()
        {
            let close = i == 2;
            let hot = ui.local(("win-hot", i), || false);
            // Windows 上最大化按钮的鼠标消息归系统（贴靠布局），悬停状态从那边取。
            #[cfg(windows)]
            let snap_hot = i == 1 && crate::platform::snap::hot();
            #[cfg(not(windows))]
            let snap_hot = false;
            let corner = if close { inner_corner(ui, &t) } else { 0.0 };
            let (_, r) = ui
                .row()
                .size(WINDOW_BUTTON_W, TITLE_H)
                .center()
                .when(corner > 0.0, |c| c.rounded_tr(corner))
                .when(snap_hot, |c| c.bg(h))
                .hover(move |s| s.bg(if close { danger } else { h }))
                .children_with_response(|ui| {
                    let color = if close && hot { white } else { muted };
                    ui.glyph(super::look::icon(icon), 14.0, color);
                });
            ui.local_mut(("win-hot", i), || false, |v| *v = r.hovered());
            #[cfg(windows)]
            if i == 1 {
                let rect = r.rect();
                crate::platform::snap::set_max_button(
                    (rect.x, rect.y, rect.x + rect.w, rect.y + rect.h),
                    self.waker.clone(),
                );
            }
            super::tip::tip(&r, tip);
            if r.clicked() {
                match i {
                    0 => ui.minimize_window(),
                    1 => ui.set_window_maximized(!maximized),
                    _ => self.closing = self.request_close_window(),
                }
            }
        }
    }

    /// 底部居中的短暂提示：淡入上浮。
    pub(crate) fn toast_panel(&mut self, ui: &mut Ui<'_>) {
        let Some((msg, at)) = self.toast.clone() else {
            return;
        };
        let t = self.theme.clone();
        let alive = at.elapsed() < super::TOAST_LIFE;
        // 进场淡入上浮，到点后淡出下沉，走完才移除。
        let key = ("toast", msg.clone(), format!("{at:?}"));
        let k = if alive {
            super::controls::appear(ui, key)
        } else {
            super::controls::disappear(ui, key)
        };
        if !alive && k < 0.02 {
            self.toast = None;
            return;
        }
        let (w, h) = ui.window_size();
        let hair = super::look::hair(ui);
        let width = (msg.chars().count() as f32 * 13.0 + 40.0).min(w - 40.0);
        ui.overlay(Place::At(
            (w - width) / 2.0,
            h - 80.0 + antheia_theme::motion::ENTER_SHIFT * (1.0 - k),
        ))
        .w(width)
        .px(14)
        .py(7)
        .rounded(super::frame::CARD_R)
        .bg(rgb(t.surface))
        .border(hair, rgb(t.border_strong))
        .shadow_sm()
        .opacity(k)
        .children(|ui| {
            ui.text(&msg)
                .text_size(13)
                .text_color(rgb(t.text))
                .text_align(cpui::Align::Center)
                .w_fill();
        });
    }
}
