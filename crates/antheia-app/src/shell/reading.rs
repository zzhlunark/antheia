//! 阅读模式的外框：标签、标题栏与模式切换都留在原位；侧栏默认收起（开关仍可打开），格式工具
//! 收起，卡片顶边一条 2px 的中性色进度线。光标不显示由视图层负责。

use cpui::Ui;

use super::frame::CARD_R;
use super::look::rgb;
use super::view_mode::ViewMode;
use super::Workbench;

/// 进度线在卡片顶边上的起点与长度：两端让开卡片圆角。
pub(crate) fn progress_span(card_x: f32, card_w: f32, ratio: f32) -> (f32, f32) {
    let w = (card_w - 2.0 * CARD_R).max(0.0);
    (card_x + CARD_R, w * ratio.clamp(0.0, 1.0))
}

impl Workbench {
    /// 侧栏此刻是否该显示：阅读时只有在阅读中手动打开过才显示。
    pub(crate) fn side_visible(&self) -> bool {
        self.sidebar.is_some() && (self.mode != ViewMode::Read || self.read_side)
    }

    /// 开关侧栏：阅读时只开合这一次阅读的侧栏，不改编辑时的设置。
    pub(crate) fn toggle_sidebar(&mut self) {
        if self.mode == ViewMode::Read {
            if self.sidebar.is_none() {
                self.sidebar = Some(self.side_last);
                self.read_side = true;
            } else {
                self.read_side = !self.read_side;
            }
            return;
        }
        self.sidebar = match self.sidebar {
            Some(_) => None,
            None => Some(self.side_last),
        };
        self.save_settings();
    }

    /// 换了显示模式：进入阅读时侧栏先收起。
    pub(crate) fn mode_switched(&mut self) {
        self.read_side = false;
    }

    /// 卡片顶边的阅读进度线：叠在卡片里工具栏那一层的顶上，坐标以卡片左上角为原点。
    pub(crate) fn read_progress(&mut self, ui: &mut Ui<'_>, card_w: f32) {
        let t = self.theme.clone();
        let (x, w) = progress_span(0.0, card_w, self.editor().scroll_ratio());
        if w > 0.5 {
            ui.row().w(w).h(2.0).rounded(1.0).bg(rgb(t.progress)).offset(x, 0.0).children(|_| {});
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Side;

    #[test]
    fn progress_stays_inside_the_card_corners() {
        assert_eq!(progress_span(248.0, 1184.0, 0.0), (258.0, 0.0));
        assert_eq!(progress_span(248.0, 1184.0, 1.0), (258.0, 1164.0));
        assert_eq!(progress_span(8.0, 100.0, 2.0).1, 80.0, "比例夹在 0..=1");
    }

    #[test]
    fn reading_hides_the_sidebar_until_toggled() {
        let mut wb = Workbench::new(Vec::new());
        wb.sidebar = Some(Side::Files);
        wb.set_mode(ViewMode::Read);
        assert!(!wb.side_visible(), "进入阅读：侧栏收起");
        wb.toggle_sidebar();
        assert!(wb.side_visible(), "阅读中仍可打开");
        wb.set_mode(ViewMode::Edit);
        assert!(wb.side_visible(), "回到编辑：按原设置显示");
        assert_eq!(wb.sidebar, Some(Side::Files));
    }
}
