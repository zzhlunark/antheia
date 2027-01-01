//! 视图模式：编辑（所见即所得）、源码、分栏（左源码右预览）、阅读（只读）。

use antheia_view::DocEditor;
use cpui::{Shortcut, Sizing, Ui};

use super::look::rgb;
use super::{TAG_EDITOR, TAG_PREVIEW, Workbench};

/// 视图模式。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ViewMode {
    Edit,
    Source,
    Split,
    Read,
}

impl ViewMode {
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Edit),
            1 => Some(Self::Source),
            2 => Some(Self::Split),
            3 => Some(Self::Read),
            _ => None,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Self::Edit => 0,
            Self::Source => 1,
            Self::Split => 2,
            Self::Read => 3,
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "source" => Self::Source,
            "split" => Self::Split,
            "read" => Self::Read,
            _ => Self::Edit,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Edit => "edit",
            Self::Source => "source",
            Self::Split => "split",
            Self::Read => "read",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Edit => "编辑",
            Self::Source => "源码",
            Self::Split => "分栏",
            Self::Read => "阅读",
        }
    }
}

impl Workbench {
    /// 把设置（主题、字号、键入辅助）套到一个编辑器上。
    pub(crate) fn configure(&self, e: &mut DocEditor) {
        antheia_md::delims::set_latex_delimiters(self.settings.latex_delimiters);
        antheia_theme::motion::set_reduced(self.settings.reduce_motion);
        let s = &self.settings;
        e.set_theme(&self.theme);
        e.set_font_size(if s.font_size > 0.0 { s.font_size } else { 16.0 });
        e.typing = antheia_engine::Typing {
            auto_pair: s.auto_pair,
            smart_punct: s.smart_punct,
        };
        e.waker = self.waker.clone();
        e.passthrough = super::keymap::taken_from_editor();
        e.body_width = s.body_width.clamp(0.5, 1.0);
        e.rule_style = s.divider();
    }

    /// 设置变了：所有编辑器重新套一遍，并记下设置。
    pub(crate) fn configure_all(&mut self) {
        let mut tabs = std::mem::take(&mut self.tabs);
        for t in &mut tabs {
            self.configure(&mut t.editor);
            if let Some(p) = &mut t.preview {
                self.configure(p);
            }
        }
        self.tabs = tabs;
        self.theme_dirty = true;
        self.save_settings();
    }

    pub(crate) fn set_mode(&mut self, mode: ViewMode) {
        let mode = if self.tabs[self.active].mode == mode && mode != ViewMode::Edit {
            ViewMode::Edit
        } else {
            mode
        };
        self.tabs[self.active].mode = mode;
        self.mode = mode;
        self.mode_switched();
        self.settings.view_mode = self.mode.key().into();
        if let Some(path) = self.tabs[self.active].editor.path.as_deref() {
            crate::session::set_recent_view_mode(&mut self.settings, path, mode.code());
        }
        self.save_settings();
        self.apply_mode_to(self.active);
        self.focus_editor();
        self.toast(format!("{}模式", self.mode.label()));
    }

    pub(crate) fn apply_mode_to(&mut self, i: usize) {
        let mode = self.tabs[i].mode;
        if mode == ViewMode::Split && self.tabs[i].preview.is_none() {
            let editor = &self.tabs[i].editor;
            let mut preview = DocEditor::new(&editor.text(), editor.path.clone());
            self.configure(&mut preview);
            preview.set_readonly(true);
            self.tabs[i].preview = Some(preview);
        }
        let tab = &mut self.tabs[i];
        tab.editor
            .set_source_mode(matches!(mode, ViewMode::Source | ViewMode::Split));
        tab.editor.set_readonly(mode == ViewMode::Read);
        if mode == ViewMode::Split {
            if let Some(preview) = &mut tab.preview {
                preview.sync_text_from(&tab.editor);
            }
        } else {
            tab.preview = None;
        }
    }

    /// 切换当前标签并同步界面模式镜像。
    pub(crate) fn activate_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let changing_tab = self.tabs.get(self.active).map(|tab| tab.id) != Some(self.tabs[i].id);
        if changing_tab {
            if let Some(previous) = self.tabs.get_mut(self.active) {
                previous.preview = None;
            }
            self.sync_ratio = -1.0;
        }
        self.active = i;
        if self.mode != self.tabs[i].mode {
            self.mode_switched();
        }
        self.mode = self.tabs[i].mode;
        self.apply_mode_to(i);
        self.focus_editor();
    }

    /// 分栏：预览跟着源码的正文与滚动位置走。
    pub(crate) fn sync_preview(&mut self, i: usize) {
        let tab = &mut self.tabs[i];
        let Some(preview) = &mut tab.preview else {
            return;
        };
        preview.sync_text_from(&tab.editor);
    }

    /// 正文区：一个编辑器，或分栏时左右两个。返回编辑器没用掉的按键。
    pub(crate) fn doc_area(&mut self, ui: &mut Ui<'_>) -> Vec<Shortcut> {
        let border = rgb(self.theme.border);
        let tab = &mut self.tabs[self.active];
        match &mut tab.preview {
            None => {
                tab.editor
                    .show(ui, TAG_EDITOR, Sizing::FILL, Sizing::FILL)
                    .1
            }
            Some(preview) => {
                let mut keys = Vec::new();
                ui.row().fill().items_stretch().children(|ui| {
                    keys = tab
                        .editor
                        .show(ui, TAG_EDITOR, Sizing::FILL, Sizing::FILL)
                        .1;
                    super::look::vline(ui, border, None);
                    let (_, more) = preview.show(ui, TAG_PREVIEW, Sizing::FILL, Sizing::FILL);
                    if !tab.editor.is_focused() {
                        keys = more;
                    }
                });
                // 两侧同步滚动：谁动了就带动另一侧。
                let (a, b) = (tab.editor.scroll_ratio(), preview.scroll_ratio());
                if (a - self.sync_ratio).abs() > 0.001 {
                    self.sync_ratio = a;
                    preview.set_scroll_ratio(a);
                } else if (b - self.sync_ratio).abs() > 0.001 {
                    self.sync_ratio = b;
                    tab.editor.set_scroll_ratio(b);
                }
                keys
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ViewMode;
    use crate::shell::Workbench;

    #[test]
    fn compact_view_mode_codes_are_stable_and_reject_unknown_values() {
        for (code, mode) in [
            (0, ViewMode::Edit),
            (1, ViewMode::Source),
            (2, ViewMode::Split),
            (3, ViewMode::Read),
        ] {
            assert_eq!(ViewMode::from_code(code), Some(mode));
            assert_eq!(mode.code(), code);
        }
        assert_eq!(ViewMode::from_code(4), None);
    }

    #[test]
    fn view_modes_follow_tabs_and_only_active_split_keeps_a_preview() {
        let mut workbench = Workbench::new(Vec::new());
        let first = workbench.tabs[0].id;
        workbench.set_mode(ViewMode::Source);

        workbench.new_tab();
        let second = workbench.tabs[1].id;
        workbench.set_mode(ViewMode::Split);
        assert!(workbench.tabs[1].preview.is_some());

        workbench.activate_tab(0);
        assert_eq!(workbench.mode, ViewMode::Source);
        assert_eq!(
            workbench.sync_ratio, -1.0,
            "切换标签后预览滚动同步从当前编辑器重新建立"
        );
        assert_eq!(workbench.tabs[0].id, first);
        assert!(
            workbench.tabs[1].preview.is_none(),
            "非活动标签不保留分栏预览内存"
        );

        workbench.reorder_tab(first, 1);
        assert_eq!(workbench.tabs[workbench.active].id, first);
        assert_eq!(workbench.mode, ViewMode::Source);
        workbench.activate_tab(0);
        assert_eq!(workbench.tabs[0].id, second);
        assert_eq!(workbench.mode, ViewMode::Split);
        assert!(
            workbench.tabs[0].preview.is_some(),
            "再次激活分栏标签时按需重建预览"
        );
    }
}
