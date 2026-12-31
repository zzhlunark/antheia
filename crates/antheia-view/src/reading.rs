//! 阅读（只读）时的按键：不画光标，方向键与翻页键直接滚动视口，
//! Ctrl+↑/↓ 跳到上一个、下一个标题。Shift 扩选、复制等仍走常规处理。

use cpui::{Key, KeyCode, Shortcut};

use crate::editor::DocEditor;

impl DocEditor {
    /// 只读时的导航键。`Some(true)` 已处理；`Some(false)` 交给外壳（如 Esc 退出阅读）；
    /// `None` 按常规按键处理。
    pub(crate) fn reading_key(&mut self, s: Shortcut) -> Option<bool> {
        let ctrl = s.mods.ctrl || s.mods.cmd;
        if s.mods.alt {
            return None;
        }
        let line = self.base * 1.6 * 2.0;
        let page = self.viewport_h * 0.85;
        let KeyCode::Named(key) = s.key else {
            return None;
        };
        // 带 Shift 的方向键照常扩选（选区看得见）；空格例外：Shift+空格向上翻页。
        if s.mods.shift && key != Key::Space {
            return None;
        }
        match (key, ctrl) {
            (Key::Up, false) => self.scroll_by(-line),
            (Key::Down, false) => self.scroll_by(line),
            (Key::Up, true) => self.jump_heading(false),
            (Key::Down, true) => self.jump_heading(true),
            (Key::PageUp, _) => self.scroll_by(-page),
            (Key::PageDown, _) => self.scroll_by(page),
            (Key::Space, false) => self.scroll_by(if s.mods.shift { -page } else { page }),
            (Key::Home, _) => self.scroll_to(0.0),
            (Key::End, _) => self.scroll_to(f32::MAX),
            (Key::Escape, false) => {
                // 先清掉选区；没有选区时交给外壳退出阅读。
                let sel = self.engine.buffer().selection();
                if sel.is_empty() {
                    return Some(false);
                }
                self.engine
                    .set_selection(antheia_engine::text::Selection::caret(sel.head));
                self.revision += 1;
            }
            _ => return None,
        }
        Some(true)
    }

    /// 滚到 `goal`（排版坐标里的滚动量，越界时在下一帧夹住）；减少动效时直接到位。
    pub(crate) fn scroll_to(&mut self, goal: f32) {
        if antheia_theme::motion::reduced() {
            self.glide = None;
            self.scroll_y = goal.min(1.0e7);
        } else {
            self.glide = Some((goal.min(1.0e7), std::time::Instant::now(), self.scroll_y));
        }
        self.revision += 1;
    }

    fn scroll_by(&mut self, dy: f32) {
        let from = self.glide.map_or(self.scroll_y, |g| g.0);
        self.scroll_to((from + dy).max(0.0));
    }

    /// 跳到下一个（`down`）或上一个标题：按「跳过去后视口的位置」比，停在标题上时再按会走到下一个。
    fn jump_heading(&mut self, down: bool) {
        let here = self.glide.map_or(self.scroll_y, |g| g.0);
        let heads: Vec<(usize, f32)> = self
            .outline()
            .into_iter()
            .filter_map(|h| Some((h.at, self.anchor_of(h.at)?)))
            .collect();
        let target = if down {
            heads.iter().find(|(_, y)| *y > here + 1.0)
        } else {
            heads.iter().rev().find(|(_, y)| *y < here - 1.0)
        };
        if let Some(&(at, _)) = target {
            self.jump_to(at);
        }
    }

    /// 跳到 `at` 时视口的滚动量：那一行落在视口上部 12% 处。
    pub(crate) fn anchor_of(&self, at: usize) -> Option<f32> {
        let laid = self.engine.laid()?;
        // 阅读时标题的 # 不排版，起点可能没有字形；退回到块顶。
        laid.point_of(at)
            .map(|p| p.1)
            .or_else(|| laid.block_of(at).and_then(|b| laid.tops.get(b).copied()))
            .map(|y| (y + crate::editor::PAD_TOP - self.viewport_h * 0.12).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use cpui::{Key, KeyCode, Mods, Shortcut};

    use crate::DocEditor;

    fn key(k: Key, mods: Mods) -> Shortcut {
        Shortcut { key: KeyCode::Named(k), mods }
    }

    #[test]
    fn reading_keys_scroll_without_moving_the_selection() {
        let mut e = DocEditor::new("# 一\n\n正文\n\n# 二\n", None);
        e.set_readonly(true);
        e.viewport_h = 400.0;
        let before = e.engine.buffer().selection();
        assert_eq!(e.reading_key(key(Key::PageDown, Mods::default())), Some(true));
        assert!(e.glide.is_some() || e.scroll_y > 0.0, "翻页滚动视口");
        assert_eq!(e.engine.buffer().selection(), before, "光标不动");
        // Shift+方向键照常扩选。
        let shift = Mods { shift: true, ..Mods::default() };
        assert_eq!(e.reading_key(key(Key::Down, shift)), None);
        // 没有选区时 Esc 交给外壳。
        assert_eq!(e.reading_key(key(Key::Escape, Mods::default())), Some(false));
    }
}
