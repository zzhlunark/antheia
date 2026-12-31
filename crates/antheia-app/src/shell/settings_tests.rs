//! 设置页的高亮预设、字体分组与布局回归。

use std::time::{Duration, Instant};

use cpui::accesskit::{Node, Role};
use cpui::{App, Context, Offscreen, Theme, Ui};

use super::super::Workbench;

struct AppearancePage(Workbench);

impl App for AppearancePage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        self.0.settings_page(ui, 2, &mut Vec::new());
    }
}

struct SettingsPage(Workbench);

impl App for SettingsPage {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        super::super::controls::next_frame();
        self.0.settings_panel(ui);
    }
}

fn installed_fonts() -> &'static (Vec<String>, Vec<String>) {
    let started = Instant::now();
    while crate::theme_bridge::installed().is_none() {
        assert!(
            started.elapsed() < Duration::from_secs(30),
            "本机字体扫描完成"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    crate::theme_bridge::installed().expect("本机字体列表")
}

struct FontLayout {
    ctx: Context,
    content_width: f32,
}

impl FontLayout {
    fn new(window_width: f32) -> Self {
        let cw = (window_width * 0.8).min(960.0).max(360.0);
        let page_w = (cw - 161.0).max(160.0);
        let mut wb = Workbench::new(Vec::new());
        wb.show_settings = true;
        wb.settings_tab = 2;
        let content_width = page_w - 48.0;
        let mut app = SettingsPage(wb);
        let mut ctx = Context::new(Theme::light());
        let mut target = Offscreen::new(window_width, 1800.0, 1.0).expect("字体设置页");
        ctx.frame(&mut target, &mut app);
        ctx.frame(&mut target, &mut app);
        ctx.frame(&mut target, &mut app);
        Self { ctx, content_width }
    }

    fn combo_nodes(&self) -> Vec<Node> {
        self.ctx
            .accessibility()
            .nodes
            .into_iter()
            .filter_map(|(_, node)| (node.role() == Role::ComboBox).then_some(node))
            .collect()
    }
}

#[test]
fn fonts_are_grouped_by_use_without_explanatory_text() {
    let mut app = AppearancePage(Workbench::new(Vec::new()));
    let mut ctx = Context::new(Theme::light());
    let mut target = Offscreen::new(900.0, 1800.0, 1.0).expect("字体设置页面");
    ctx.frame(&mut target, &mut app);
    let tree = ctx.accessibility();
    let labels: Vec<_> = tree
        .nodes
        .iter()
        .filter_map(|(_, node)| node.label().or(node.value()))
        .collect();
    let expected = [
        "界面",
        "界面字体",
        "正文",
        "正文字体",
        "英文字体",
        "代码字体",
        "公式字体",
        "分享卡片",
        "中文字体",
        "英文字体",
    ];
    let font_start = labels
        .iter()
        .position(|label| *label == "界面")
        .expect("界面分组");
    let font_labels: Vec<_> = labels[font_start..]
        .iter()
        .copied()
        .filter(|label| *label != "正在读取本机字体…" && *label != "默认")
        .collect();
    assert_eq!(font_labels, expected);
}

#[test]
fn highlight_presets_fit_at_the_minimum_window_width() {
    let width = 520.0;
    let layout = FontLayout::new(width);
    let tree = layout.ctx.accessibility();
    let content_left = (width - width * 0.8) / 2.0 + 161.0 + 22.0;
    let content_right = content_left + layout.content_width;
    for expected in ["正文高亮", "灰色", "黄色", "绿色", "蓝色"] {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label().or(node.value()) == Some(expected))
            .unwrap_or_else(|| panic!("缺少设置项：{expected}"));
        let bounds = node.bounds().unwrap();
        assert!(
            bounds.x0 >= f64::from(content_left) - 2.0
                && bounds.x1 <= f64::from(content_right) + 2.0,
            "高亮预设越出设置页：{bounds:?}"
        );
    }
}

#[test]
fn font_controls_stay_inside_the_settings_page_at_narrow_and_wide_sizes() {
    let _ = installed_fonts();
    for width in [520.0, 800.0, 1200.0] {
        let layout = FontLayout::new(width);
        let fields = layout.combo_nodes();
        assert!(fields.len() >= 7, "外观页应有字体下拉框");
        let bounds: Vec<_> = fields.iter().filter_map(|node| node.bounds()).collect();
        assert_eq!(bounds.len(), fields.len());
        let card_width = (width * 0.8).min(960.0).max(360.0);
        let content_left = (width - card_width) / 2.0 + 161.0 + 22.0;
        let content_right = content_left + layout.content_width;
        for bounds in &bounds {
            assert!(bounds.x0 >= f64::from(content_left) - 2.0 && bounds.y0 >= 0.0);
            assert!(
                bounds.x1 <= f64::from(content_right) + 2.0,
                "字体控件越出设置页 {bounds:?}"
            );
            // The settings page scrolls vertically. Accessibility keeps offscreen
            // controls in the tree, so their y coordinate may extend past the
            // offscreen surface while the horizontal bounds remain testable.
            assert!(bounds.y1 >= bounds.y0);
        }
        if width <= 800.0 {
            let x = bounds[0].x0;
            assert!(
                bounds.iter().all(|bounds| (bounds.x0 - x).abs() < 1.0),
                "窄窗字体控件应竖排"
            );
            assert!(
                bounds.windows(2).all(|pair| pair[0].y1 <= pair[1].y0),
                "窄窗字体控件不应重叠"
            );
        } else {
            assert!(
                bounds
                    .iter()
                    .all(|bounds| bounds.x0 > f64::from(content_left + 100.0)),
                "宽窗字体下拉应位于标签右侧"
            );
        }
    }
}
