//! 设置面板：左侧分类，右侧开关、分段选择与下拉框。模态，遮罩外点击或 Esc 关闭。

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

const FILES: &[Toggle] = &[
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
];

const UPDATES: &[Toggle] = &[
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
];

const LINKS: &[Toggle] = &[(
    "打开链接前确认",
    "Ctrl+点击链接时先提示将用默认浏览器打开的网址",
    |s| s.confirm_links,
    |s, v| s.confirm_links = v,
)];

const MARKS: &[Toggle] = &[(
    "LaTeX 公式分隔符",
    "把 \\( … \\) 与 \\[ … \\] 当作公式（默认只认 $ 与 $$）",
    |s| s.latex_delimiters,
    |s, v| s.latex_delimiters = v,
)];

const TYPING: &[Toggle] = &[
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
    ("分享卡片", &[Face::Card, Face::CardEnglish]),
];

/// 设置面板里要在帧后执行的动作。
enum Act {
    Changed,
    UpdatePreferencesChanged,
    Mode(ViewMode),
    CheckUpdate,
    Font,
    Saved,
    Dissociate(String),
    Associate,
    NewFileDir,
    ResetNewFileDir,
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
        let hair = super::look::hair(ui);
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
                        .border(hair, rgb(t.border_strong))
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
                            super::look::vline(ui, rgb(t.border), None);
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
                Act::Dissociate(p) => self.dissociate_folder(std::path::Path::new(&p)),
                Act::Associate => self.choose_folder(ui),
                Act::NewFileDir => self.choose_new_file_dir(ui),
                Act::ResetNewFileDir => {
                    self.settings.new_file_dir.clear();
                    self.save_settings();
                }
            }
        }
    }

    fn settings_page(&mut self, ui: &mut Ui<'_>, tab: usize, acts: &mut Vec<Act>) {
        let t = self.theme.clone();
        match tab {
            0 => {
                group(ui, &t, "文件", |ui| {
                    self.toggles(ui, FILES, acts);
                    // 新文件位置：没有关联文件夹、也没保存过时，保存对话框从这里开始。
                    let docs = crate::platform::documents_dir();
                    let dir = super::save_dir::new_file_dir(&self.settings.new_file_dir, &docs);
                    let custom = !self.settings.new_file_dir.trim().is_empty();
                    let path = antheia_io::display_path(&dir);
                    row(ui, &t, "新文件位置", &path, |ui| {
                        if custom && ui.button("默认").outline().small().clicked() {
                            acts.push(Act::ResetNewFileDir);
                        }
                        if ui.button("选择…").outline().small().clicked() {
                            acts.push(Act::NewFileDir);
                        }
                    });
                });
                // 关联的文件夹：侧栏「文件夹」里的那些，重启后仍在。
                group(ui, &t, "关联的文件夹", |ui| {
                    for p in &self.settings.folders {
                        let name = antheia_io::display_path(std::path::Path::new(p));
                        ui.key(("assoc-folder", p.as_str()), |ui| {
                            row(ui, &t, &name, "", |ui| {
                                if ui.button("解除关联").outline().small().clicked() {
                                    acts.push(Act::Dissociate(p.clone()));
                                }
                            });
                        });
                    }
                    row(
                        ui,
                        &t,
                        "添加文件夹",
                        "列在侧栏「文件夹」里，重启后仍在；解除关联不删除任何文件",
                        |ui| {
                            if ui.button("添加…").outline().small().clicked() {
                                acts.push(Act::Associate);
                            }
                        },
                    );
                });
                group(ui, &t, "更新", |ui| self.toggles(ui, UPDATES, acts));
                group(ui, &t, "链接", |ui| self.toggles(ui, LINKS, acts));
            }
            1 => {
                group(ui, &t, "输入", |ui| self.toggles(ui, TYPING, acts));
                group(ui, &t, "Markdown", |ui| self.toggles(ui, MARKS, acts));
                let mode = self.mode;
                group(ui, &t, "视图", |ui| {
                    row(ui, &t, "视图模式", "也可在工具栏切换", |ui| {
                        if let Some(m) = segmented(ui, &t, &MODES, mode) {
                            acts.push(Act::Mode(m));
                        }
                    });
                });
            }
            2 => {
                group(ui, &t, "主题", |ui| self.toggles(ui, LOOKS, acts));
                group(ui, &t, "正文高亮", |ui| {
                    if let Some(preset) = super::settings_highlight::picker(
                        ui,
                        &t,
                        self.settings.highlight(),
                        self.settings_page_w,
                    ) {
                        self.settings.highlight_preset = preset.key().into();
                        acts.push(Act::Changed);
                    }
                });
                group(ui, &t, "版面", |ui| self.layout_rows(ui, acts));
                // 分隔线样式：卡片网格，所有分隔线与导出一起换。
                let current = self.settings.divider();
                let w = self.settings_page_w;
                let mut picked = None;
                group(ui, &t, "分隔线", |ui| {
                    picked = super::settings_rule::rule_picker(ui, &t, current, w);
                });
                if let Some(style) = picked {
                    self.settings.divider = Some(style);
                    acts.push(Act::Changed);
                }
                for &(name, faces) in FONT_GROUPS {
                    group(ui, &t, name, |ui| {
                        for &face in faces {
                            if self.font_row(ui, face) {
                                acts.push(Act::Font);
                            }
                        }
                    });
                }
            }
            3 => {
                let current =
                    crate::image_location::ImageLocation::from_key(&self.settings.image_location)
                        .key();
                let mut pick = None;
                group(ui, &t, "粘贴与拖入", |ui| {
                    row(ui, &t, "图片存到", "", |ui| {
                        pick = segmented(ui, &t, &IMAGE_DIRS, current)
                    });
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

    /// 「版面」组：正文字号与正文宽度。
    fn layout_rows(&mut self, ui: &mut Ui<'_>, acts: &mut Vec<Act>) {
        let t = self.theme.clone();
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
        // 正文宽度：拖动时实时生效，编辑、分栏、阅读都用它。
        let before = self.settings.body_width.clamp(0.5, 1.0);
        let mut width = before;
        let hint = "左端为经典版心，右端铺满窗口";
        row(ui, &t, "正文宽度", hint, |ui| {
            ui.text(format_args!("{:.0}%", width * 100.0))
                .text_size(12)
                .text_color(rgb(t.text_faint));
            // 不设步长：拖动时连续变化，每帧重排一次。
            ui.slider(&mut width, 0.5..=1.0).w(150);
            ui.text("铺满").text_size(12).text_color(rgb(t.text_faint));
        });
        if (width - before).abs() > f32::EPSILON {
            self.settings.body_width = width;
            acts.push(Act::Changed);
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

const GROUP_GAP: f32 = 22.0;

/// 一组设置：组首一行小标题，组内各行只靠间距分开，组与组之间留更大的间距。
pub(super) fn group(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    title: &str,
    body: impl FnOnce(&mut Ui<'_>),
) {
    ui.key(("settings-group", title), |ui| {
        ui.column().w_fill().gap(2).pb(GROUP_GAP).children(|ui| {
            ui.text(title).text_size(11.5).text_color(rgb(t.text_faint));
            body(ui);
        });
    });
}

/// 设置的一行：左边名称与说明，右边控件；行与行之间不画线，只靠间距分开。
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
        .py(7)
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
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
