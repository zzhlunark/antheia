//! 窗口骨架的几何：8px 网格、标题栏、侧栏、嵌入的编辑卡片。只放尺寸与纯计算，颜色取主题。

/// 网格单位：外边距、间隙都是它的倍数。
pub(crate) const GRID: f32 = 8.0;
/// 标题栏高度；卡片顶边就在这里。
pub(crate) const TITLE_H: f32 = 40.0;
/// 标题栏中的应用按钮边长（窗口按钮另有系统热区）。
pub(crate) const TITLE_BUTTON: f32 = 28.0;
/// 侧栏内容宽度（不含两侧各一格的外边距）。
pub(crate) const SIDE_W: f32 = 232.0;
/// 卡片圆角；菜单、浮层同值。
pub(crate) const CARD_R: f32 = 10.0;
/// 输入框、小按钮的圆角。
pub(crate) const SMALL_R: f32 = 6.0;
/// 工具栏按钮、侧栏行、分段控件槽的圆角。
pub(crate) const ROW_R: f32 = 8.0;
/// 侧栏行高、工具栏按钮边长。
pub(crate) const ROW_H: f32 = 32.0;
/// 卡片内容离卡片边的内缩：正文自绘区不压到卡片的圆角上（圆角 10 至少要 3）。
pub(crate) const CARD_INSET: f32 = 4.0;

/// 卡片左边缘的 x：侧栏开着时让出侧栏宽 `side_w` 与两侧外边距，收起时贴一格外边距；
/// `k` 是开合进度 0..=1（动画中平滑过渡）。
pub(crate) fn card_x(side_w: f32, k: f32) -> f32 {
    GRID + (side_w + GRID) * k.clamp(0.0, 1.0)
}

/// 第一个标签的正文左边缘；侧栏开合时与编辑卡片同步移动。
pub(crate) fn tabs_x(card_x: f32) -> f32 {
    52.0 + (card_x - GRID).max(0.0)
}

/// 同心圆角：外圆角减去内边距，不小于 0。
pub(crate) fn inner_radius(outer: f32, padding: f32) -> f32 {
    (outer - padding).max(0.0)
}

impl super::Workbench {
    /// 嵌入的编辑卡片：右、下各留一格外边距，圆角 10，一个物理像素的细边；里面是工具栏与正文。
    /// `card_w` 是卡片宽度。返回编辑器没用掉的按键。
    pub(crate) fn card(&mut self, ui: &mut cpui::Ui<'_>, card_w: f32) -> Vec<cpui::Shortcut> {
        use super::look::rgb;
        let t = self.theme.clone();
        let hair = super::look::hair(ui);
        let mut keys = Vec::new();
        ui.column()
            .fill()
            .mr(GRID)
            .mb(GRID)
            .bg(rgb(t.bg))
            .rounded(CARD_R)
            .border(hair, rgb(t.border))
            .children(|ui| {
                ui.key("toolbar", |ui| {
                    // 阅读时卡片顶边叠一条进度线。
                    ui.stack().w_fill().children(|ui| {
                        self.toolbar(ui, card_w);
                        if self.mode == super::view_mode::ViewMode::Read {
                            self.read_progress(ui, card_w);
                        }
                    });
                });
                ui.key("doc", |ui| {
                    ui.stack()
                        .fill()
                        .px(CARD_INSET)
                        .pb(CARD_INSET)
                        .children(|ui| {
                            keys = self.doc_area(ui);
                            if self.welcome_visible() {
                                self.welcome(ui);
                            }
                            if self.find.is_some() {
                                self.find_panel(ui);
                            }
                        });
                });
            });
        keys
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_and_tabs_follow_the_sidebar_together() {
        assert_eq!(card_x(SIDE_W, 1.0), 248.0);
        assert_eq!(card_x(SIDE_W, 0.0), GRID);
        assert_eq!(tabs_x(GRID), 52.0);
        assert_eq!(tabs_x(248.0), 292.0);
        assert_eq!(inner_radius(ROW_R, 2.0), SMALL_R);
        assert_eq!(inner_radius(4.0, 8.0), 0.0);
    }
}
