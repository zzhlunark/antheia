//! 字数浮层：工具栏「1,284 字 ▾」点开，列出字数、字符、段落、行列、编码、换行与阅读时长
//! （原来状态栏里的信息都在这里）。点外面或 Esc 关闭。

use cpui::{Place, Ui};

use super::Workbench;
use super::frame::{CARD_R, GRID};
use super::look::rgb;
use super::toolbar::thousands;

const WIDTH: f32 = 220.0;

impl Workbench {
    pub(crate) fn stats_panel(&mut self, ui: &mut Ui<'_>) {
        let open = self.stats_at.is_some();
        let at = self.stats_at.unwrap_or_else(|| ui.local("stats-at", || (0.0, 0.0)));
        ui.local_mut("stats-at", || (0.0, 0.0), |v| *v = at);
        let t = self.theme.clone();
        let rows = self.stats_rows();
        let hair = super::look::hair(ui);
        let (ww, _) = ui.window_size();
        let x = at.0.min(ww - WIDTH - GRID).max(GRID);
        let shown = super::fade::fade(ui, "stats-in", open, |ui, k| {
            let (_, scrim) = ui.overlay(Place::Fill).fill().children_with_response(|_| {});
            let (_, panel) = ui
                .overlay(Place::At(x, at.1))
                .w(WIDTH)
                .p(GRID)
                .rounded(CARD_R)
                .bg(rgb(t.surface))
                .border(hair, rgb(t.border_strong))
                .shadow_sm()
                .opacity(k)
                .offset(0, -antheia_theme::motion::ENTER_SHIFT * (1.0 - k))
                .flex_col()
                .children_with_response(|ui| {
                    for (name, value) in &rows {
                        ui.row().w_fill().h(26).px(GRID).items_center().children(|ui| {
                            ui.text(name).text_size(12.5).text_color(rgb(t.text_muted)).w_fill();
                            ui.text(value).text_size(12.5).text_color(rgb(t.text));
                        });
                    }
                });
            (scrim, super::controls::over(ui, &panel))
        });
        if let Some((scrim, inside)) = shown
            && open
            && !inside
            && (scrim.clicked() || ui.input().secondary)
        {
            self.stats_at = None;
        }
    }

    /// 浮层里的各行：名称与值。
    fn stats_rows(&self) -> Vec<(&'static str, String)> {
        let e = self.editor();
        let s = e.stats();
        let (line, col) = e.caret_line_col();
        let tab = &self.tabs[self.active];
        let eol = if tab.eol == antheia_io::Eol::Crlf { "CRLF" } else { "LF" };
        let mut rows = vec![
            ("字数", thousands(s.words)),
            ("字符", thousands(s.chars)),
            ("段落", thousands(s.paragraphs)),
            ("行", thousands(s.lines)),
            ("光标", format!("行 {line}，列 {col}")),
            ("编码", tab.encoding.name().to_string()),
            ("换行", eol.to_string()),
            ("阅读", format!("约 {} 分钟", s.minutes.max(1))),
        ];
        if s.selected > 0 {
            rows.insert(1, ("选中", thousands(s.selected)));
        }
        rows
    }
}
