use cpui::{Key, KeyCode, Shortcut, Ui};

use super::Workbench;

impl Workbench {
    /// 外壳的快捷键：浮层优先，其次是命令表。
    pub(super) fn shortcuts(&mut self, ui: &mut Ui<'_>, keys: Vec<Shortcut>) {
        for shortcut in keys {
            let named = |key| {
                shortcut.key == KeyCode::Named(key) && !(shortcut.mods.ctrl || shortcut.mods.alt)
            };
            if self.show_settings && self.record_key(shortcut) {
                continue;
            }
            if self.confirm.is_some() {
                if named(Key::Enter) {
                    self.finish_confirm(true);
                } else if named(Key::Escape) {
                    self.finish_confirm(false);
                }
                continue;
            }
            if self.link_dialog.is_some() {
                if named(Key::Enter) {
                    self.finish_link(true);
                } else if named(Key::Escape) {
                    self.finish_link(false);
                }
                continue;
            }
            if self.card.is_some() {
                if named(Key::Escape) {
                    self.close_card();
                }
                continue;
            }
            if self.sheet.is_some() {
                if named(Key::Escape) {
                    self.close_sheet();
                }
                continue;
            }
            if self.history.is_some() {
                self.history_key(shortcut);
                continue;
            }
            if self.renaming.is_some() {
                if named(Key::Enter) {
                    self.commit_rename();
                } else if named(Key::Escape) {
                    self.renaming = None;
                    self.focus_editor();
                }
                continue;
            }
            if named(Key::Escape)
                && (self.menu.is_some() || self.show_settings || self.table_picker.is_some() || self.stats_at.is_some())
            {
                self.menu = None;
                self.stats_at = None;
                self.table_picker = None;
                self.show_settings = false;
                self.focus_editor();
                continue;
            }
            if self.menu.is_some() {
                self.menu = None;
            }
            if self.show_settings {
                continue;
            }
            if self.palette.is_some() && self.palette_key(shortcut) {
                continue;
            }
            if self.find.is_some() && self.find_key(shortcut) {
                continue;
            }
            // 阅读时 Esc（编辑器没拿去清选区）回到编辑。
            if named(Key::Escape) && self.mode == super::view_mode::ViewMode::Read {
                self.set_mode(super::view_mode::ViewMode::Edit);
                continue;
            }
            if let Some(command) = super::keymap::lookup(shortcut) {
                if command.needs_editor() && !self.editor().is_focused() {
                    continue;
                }
                command.run(self, ui);
            } else if let Some(i) = tab_key(shortcut).and_then(|n| super::tabbar::nth_tab(n, self.tabs.len())) {
                self.activate_tab(i);
            }
        }
    }
}

/// Alt+1…8：跳到第几个标签，Alt+9 跳到最后一个。没被别的命令占用时才生效。
fn tab_key(s: Shortcut) -> Option<u8> {
    if !s.mods.alt || s.mods.ctrl || s.mods.shift || s.mods.cmd {
        return None;
    }
    match s.key {
        KeyCode::Char(c) => c.to_digit(10).filter(|d| (1..=9).contains(d)).map(|d| d as u8),
        _ => None,
    }
}
