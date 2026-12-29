//! 设置面板：左侧分类，右侧开关、分段选择与下拉框。模态，遮罩外点击或 Esc 关闭。
//! 「快捷键」「关于」两页和字体选择在 `settings_keys`、`settings_about`。

use cpui::{Place, Ui};

use super::Workbench;
use super::controls::{segmented, switch};
use super::look::{hover, icon, rgb, rgba, selected_bg};
use super::settings_about::Face;
use super::view_mode::ViewMode;
use crate::session::Settings;

const TABS: &[(&str, &str)] = &[
    ("通用", "settings"),
    ("编辑", "pencil"),
    ("外观", "brush"),
    ("图片", "crop"),
    ("快捷键", "keyboard"),
    ("关于", "info"),
];

type Toggle = (
    &'static str,
    &'static str,
    fn(&Settings) -> bool,
    fn(&mut Settings, bool),
);

const GENERAL: &[Toggle] = &[
    (
        "自动保存",
        "停止输入后自动写回原文件",
        |s| s.autosave,
        |s, v| s.autosave = v,
    ),
    (
        "显示文件扩展名",
        "标题栏与标签显示 .md",
        |s| s.show_file_extensions,
        |s, v| s.show_file_extensions = v,
    ),
    (
        "启动时检查更新",
        "「关于」里也可以手动检查",
        |s| s.check_updates,
        |s, v| s.check_updates = v,
    ),
    #[cfg(windows)]
    (
        "自动静默更新",
        "下载正式版，重启应用后自动安装",
        |s| s.auto_update,
        |s, v| s.auto_update = v,
    ),
    (
        "打开链接前确认",
        "Ctrl+点击链接时先提示将用默认浏览器打开的网址",
        |s| s.confirm_links,
        |s, v| s.confirm_links = v,
    ),
];

const EDITING: &[Toggle] = &[
    (
        "LaTeX 公式分隔符",
        "把 \\( … \\) 与 \\[ … \\] 当作公式（默认只认 $ 与 $$）",
        |s| s.latex_delimiters,
        |s, v| s.latex_delimiters = v,
    ),
    (
        "自动配对",
        "括号、引号、反引号成对输入；选中文字时包裹",
        |s| s.auto_pair,
        |s, v| s.auto_pair = v,
    ),
    (
        "智能标点",
        "-- 变破折号，... 变省略号",
        |s| s.smart_punct,
        |s, v| s.smart_punct = v,
    ),
];

const LOOKS: &[Toggle] = &[
    (
        "深色主题",
        "Ctrl+Shift+T 也可切换",
        |s| s.dark_theme,
        |s, v| s.dark_theme = v,
    ),
    (
        "减少动效",
        "浮层直接出现，光标不呼吸",
        |s| s.reduce_motion,
        |s, v| s.reduce_motion = v,
    ),
];

const MODES: [(ViewMode, &str); 4] = [
    (ViewMode::Edit, "编辑"),
    (ViewMode::Source, "源码"),
    (ViewMode::Split, "分栏"),
    (ViewMode::Read, "阅读"),
];
const IMAGE_DIRS: [(&str, &str); 3] = [
    ("same", "同目录"),
    ("assets", "assets/"),
    ("per-doc", "文档名.assets/"),
];
const FONT_GROUPS: &[(&str, &[Face])] = &[
    ("界面", &[Face::Ui]),
    (
        "正文",
        &[Face::Prose, Face::English, Face::Mono, Face::Math],
    ),
    ("卡片", &[Face::Card, Face::CardEnglish]),
];

/// 设置面板里要在帧后执行的动作。
enum Act {
    Changed,
    UpdatePreferencesChanged,
    Mode(ViewMode),
    CheckUpdate,
    Font,
    Saved,
    Unpin(String),
    AddPin,
}

impl Workbench {
    pub(crate) fn open_settings(&mut self) {
        self.show_settings = true;
        // 先在后台读本机字体，打开「外观」时多半已经读好。
        let _ = crate::theme_bridge::installed();
    }

    fn apply_setting_change(&mut self) {
        let dark = self.settings.dark_theme;
        if (self.theme.appearance == antheia_theme::Appearance::Dark) != dark {
            self.theme = crate::theme_bridge::load_theme(dark);
        }
        self.configure_all();
    }

    pub(crate) fn settings_panel(&mut self, ui: &mut Ui<'_>) {
        let open = self.show_settings;
        let t = self.theme.clone();
        let mut acts = Vec::new();
        let mut on_card = false;
        let mut tab = self.settings_tab;
        // 窗口随主窗口缩放：最大 960×680，不超过窗口的八成。
        let (ww, wh) = ui.window_size();
        let (cw, ch) = (
            (ww * 0.8).min(960.0).max(360.0),
            (wh * 0.8).min(680.0).max(300.0),
        );
        let page_w = (cw - 161.0).max(160.0);
        self.settings_page_w = page_w - 48.0;
        let shown = super::fade::fade(ui, "settings-open", open, |ui, k| {
            ui.overlay(Place::Fill)
                .fill()
                .center()
                .bg(rgba(t.scrim).alpha(rgba(t.scrim).a * k))
                .children_with_response(|ui| {
            let (_, card) = ui
                .row()
                        .size(cw, ch)
                .rounded(12)
                .overflow_hidden()
                .bg(rgb(t.bg))
                .border(1, rgb(t.border_strong))
                .shadow_lg()
                .opacity(k)
                .offset(0, antheia_theme::motion::ENTER_SHIFT * (1.0 - k))
                .items_stretch()
                .children_with_response(|ui| {
                            ui.column()
                                .w(160)
                                .h_fill()
                                .gap(2)
                                .p(10)
                                .bg(rgb(t.surface))
                                .children(|ui| {
                        ui.row().px(10).pt(4).pb(10).children(|ui| {
                            ui.text("设置").text_size(15).text_color(rgb(t.text));
                        });
                        for (i, &(name, ic)) in TABS.iter().enumerate() {
                            let on = tab == i;
                            let (h, sel) = (hover(&t), selected_bg(&t));
                                        let color =
                                            if on { rgb(t.accent) } else { rgb(t.text_muted) };
                            let (_, r) = ui
                                .row()
                                .w_fill()
                                .gap(8)
                                .px(10)
                                .py(6)
                                .rounded(6)
                                .items_center()
                                .when(on, |c| c.bg(sel))
                                .hover(move |s| if on { s } else { s.bg(h) })
                                .children_with_response(|ui| {
                                    ui.glyph(icon(ic), 14.0, color);
                                    ui.text(name).text_size(13).text_color(color);
                                });
                            if r.clicked() {
                                tab = i;
                            }
                        }
                    });
                    ui.row().w(1).h_fill().bg(rgb(t.border)).children(|_| {});
                    // 换页：新页淡入并轻轻上移。
                    let p = super::controls::appear(ui, ("settings-page", tab));
                            // 限宽：内容的最小宽度不能把滚动区撑出卡片，右侧控件才不会被裁掉。
                            ui.scroll()
                                .fill()
                                .max_w(page_w)
                                .pl(22)
                                .pr(26)
                                .py(14)
                                .children(|ui| {
                                    ui.column()
                                        .w_fill()
                                        .opacity(p)
                                        .offset(0, antheia_theme::motion::ENTER_SHIFT * (1.0 - p))
                                        .children(|ui| self.settings_page(ui, tab, &mut acts));
                    });
                });
            on_card = card.hovered();
                })
                .1
        });
        let Some(scrim) = shown else { return };
        if !open {
            return;
        }
        self.settings_tab = tab;
        if open && scrim.clicked() && !on_card {
            self.show_settings = false;
            self.recording = None;
            self.focus_editor();
        }
        for a in acts {
            match a {
                Act::Changed => self.apply_setting_change(),
                Act::UpdatePreferencesChanged => {
                    self.apply_setting_change();
                    self.update_preference_changed();
                }
                Act::Mode(m) => self.set_mode(m),
                Act::CheckUpdate => self.check_update(),
                Act::Font => {
                    self.fonts = super::fonts(&self.settings);
                    self.fonts_dirty = true;
                    self.save_settings();
                }
                Act::Saved => self.save_settings(),
                Act::Unpin(p) => self.toggle_pin(std::path::Path::new(&p)),
                Act::AddPin => self.choose_folder_to_pin(ui),
            }
        }
    }

    fn settings_page(&mut self, ui: &mut Ui<'_>, tab: usize, acts: &mut Vec<Act>) {
        let t = self.theme.clone();
        match tab {
            0 => {
                self.toggles(ui, GENERAL, acts);
                // 固定的文件夹：启动时自动载入侧栏。
                for p in &self.settings.pinned_folders {
                    let name = antheia_io::display_path(std::path::Path::new(p));
                    row(
                        ui,
                        &t,
                        &name,
                        "固定的文件夹 · 启动时自动载入",
                        |ui| {
                            if ui.button("取消固定").outline().small().clicked() {
                                acts.push(Act::Unpin(p.clone()));
                            }
                        },
                    );
                }
                row(
                    ui,
                    &t,
                    "固定文件夹",
                    "下次启动自动载入到侧栏「文件」",
                    |ui| {
                        if ui.button("添加…").outline().small().clicked() {
                            acts.push(Act::AddPin);
                        }
                    },
                );
            }
            1 => {
                self.toggles(ui, EDITING, acts);
                let mode = self.mode;
                row(ui, &t, "视图模式", "也可在工具栏切换", |ui| {
                    if let Some(m) = segmented(ui, &t, &MODES, mode) {
                        acts.push(Act::Mode(m));
                    }
                });
            }
            2 => {
                self.toggles(ui, LOOKS, acts);
                let size = if self.settings.font_size > 0.0 {
                    self.settings.font_size
                } else {
                    16.0
                };
                let mut next = size;
                row(ui, &t, "正文字号", "Ctrl+= / Ctrl+-", |ui| {
                    if ui.button("−").outline().small().clicked() {
                        next = (size - 1.0).max(11.0);
                    }
                    ui.text(format_args!("{size:.0}px"))
                        .text_size(13)
                        .w(44)
                        .text_align(cpui::Align::Center);
                    if ui.button("+").outline().small().clicked() {
                        next = (size + 1.0).min(28.0);
                    }
                });
                if next != size {
                    self.settings.font_size = next;
                    acts.push(Act::Changed);
                }
                // 分隔线样式：卡片网格，所有分隔线与导出一起换。
                let current = self.settings.divider();
                if let Some(style) =
                    super::settings_rule::rule_picker(ui, &t, current, self.settings_page_w)
                {
                    self.settings.divider = Some(style);
                    acts.push(Act::Changed);
                }
                // 正文宽度：拖动时实时生效，编辑、分栏、阅读都用它。
                let before = self.settings.body_width.clamp(0.5, 1.0);
                let mut width = before;
                row(
                    ui,
                    &t,
                    "正文宽度",
                    "左端为经典版心，右端铺满窗口",
                    |ui| {
                        ui.text(format_args!("{:.0}%", width * 100.0))
                            .text_size(12)
                            .text_color(rgb(t.text_faint));
                        // 不设步长：拖动时连续变化，每帧重排一次。
                        ui.slider(&mut width, 0.5..=1.0).w(150);
                        ui.text("铺满").text_size(12).text_color(rgb(t.text_faint));
                    },
                );
                if (width - before).abs() > f32::EPSILON {
                    self.settings.body_width = width;
                    acts.push(Act::Changed);
                }
                for &(name, faces) in FONT_GROUPS {
                    ui.row().w_fill().pt(18).pb(5).children(|ui| {
                        ui.text(name).text_size(13).text_color(rgb(t.text_muted));
                    });
                    for &face in faces {
                    if self.font_row(ui, face) {
                        acts.push(Act::Font);
                    }
                }
            }
            }
            3 => {
                let current =
                    crate::image_location::ImageLocation::from_key(&self.settings.image_location)
                        .key();
                let mut pick = None;
                row(ui, &t, "粘贴、拖入的图片存到", "", |ui| {
                    pick = segmented(ui, &t, &IMAGE_DIRS, current)
                });
                if let Some(key) = pick {
                    self.settings.image_location = key.into();
                    acts.push(Act::Saved);
                }
            }
            4 => self.keys_page(ui),
            _ => {
                if self.about_page(ui) {
                    acts.push(Act::CheckUpdate);
                }
            }
        }
    }

    fn toggles(&mut self, ui: &mut Ui<'_>, list: &'static [Toggle], acts: &mut Vec<Act>) {
        let t = self.theme.clone();
        for &(name, hint, get, set) in list {
            let on = get(&self.settings);
            let mut flip = false;
            row(ui, &t, name, hint, |ui| flip = switch(ui, &t, name, on));
            if flip {
                set(&mut self.settings, !on);
                acts.push(if name == "启动时检查更新" || name == "自动静默更新" {
                    Act::UpdatePreferencesChanged
                } else {
                    Act::Changed
                });
            }
        }
    }
}

/// 设置的一行：左边名称与说明，右边控件，底部细线。
pub(super) fn row(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    name: &str,
    hint: &str,
    control: impl FnOnce(&mut Ui<'_>),
) {
    ui.row()
        .w_fill()
        .gap(16)
        .py(9)
        .items_center()
        .children(|ui| {
            // 标签列留最小宽度，挤压时说明换行，不会一字一行。
            ui.column().w_fill().min_w(120).gap(2).children(|ui| {
            ui.text(name).text_size(13).text_color(rgb(t.text));
            if !hint.is_empty() {
                ui.text(hint).text_size(11.5).text_color(rgb(t.text_faint));
            }
        });
        control(ui);
    });
    ui.row().w_fill().h(1).bg(rgb(t.border)).children(|_| {});
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
