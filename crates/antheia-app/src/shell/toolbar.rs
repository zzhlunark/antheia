//! 卡片里的工具栏（卡片顶 +8，32px 扁平图标按钮，组间 16px 留白，不画分隔线）。
//! 左 = 撤销重做 | 行内格式 | 标题级别 ▾ | 列表 | 链接图片 | 插入 ▾，跟着光标所在处换（表格里换成
//! 表格操作，代码块与公式里只留提示，阅读时全部收起）；右 = 字数 ▾、分享、视图模式，四种模式下
//! 位置都不动。窗口窄时模式的文字换成图标（悬停有提示）。

use antheia_engine::Spot;
use cpui::Ui;

use super::controls::{Seg, icon_button, segmented_with};
use super::frame::{GRID, ROW_H, ROW_R};
use super::look::{hover, icon, rgb};
use super::menu::Row;
use super::view_mode::ViewMode;
use super::{Cmd, Workbench};

/// 组与组之间的留白。
const GROUP_GAP: f32 = 16.0;
/// 视图模式每段的宽度。
const MODE_W: f32 = 52.0;
/// 卡片窄于它时，视图模式只显示图标。
const NARROW: f32 = 760.0;

const MODES: [(ViewMode, &str); 4] =
    [(ViewMode::Edit, "编辑"), (ViewMode::Source, "源码"), (ViewMode::Split, "分栏"), (ViewMode::Read, "阅读")];
const MODE_ICONS: [&str; 4] = ["pencil", "code-xml", "columns-2", "book-open"];

/// 正文里的格式组。
const INLINE: &[Cmd] = &[Cmd::Bold, Cmd::Italic, Cmd::Strike, Cmd::Code, Cmd::Highlight];
const LISTS: &[Cmd] = &[Cmd::BulletList, Cmd::NumberedList, Cmd::TaskList];
const MEDIA: &[Cmd] = &[Cmd::InsertLink, Cmd::InsertImage];
/// 表格里：行内格式与表格操作。
const TABLE_INLINE: &[Cmd] = &[Cmd::Bold, Cmd::Italic, Cmd::Strike, Cmd::Code, Cmd::Highlight, Cmd::InsertLink];
const TABLE_OPS: &[Cmd] =
    &[Cmd::RowAbove, Cmd::RowBelow, Cmd::ColumnLeft, Cmd::ColumnRight, Cmd::DeleteRow, Cmd::DeleteColumn];

/// 标题级别菜单。
pub(crate) const HEADINGS: &[Row] = &[
    Row::Cmd(Cmd::Heading1),
    Row::Cmd(Cmd::Heading2),
    Row::Cmd(Cmd::Heading3),
    Row::Cmd(Cmd::Heading4),
    Row::Cmd(Cmd::Heading5),
    Row::Cmd(Cmd::Heading6),
    Row::Sep,
    Row::Cmd(Cmd::Paragraph),
];
/// 「插入」菜单。
pub(crate) const INSERTS: &[Row] = &[
    Row::Cmd(Cmd::InsertTable),
    Row::Cmd(Cmd::InsertCodeBlock),
    Row::Cmd(Cmd::InsertMath),
    Row::Cmd(Cmd::HorizontalRule),
    Row::Cmd(Cmd::Quote),
];

/// 工具栏这一帧点出来的事。
enum Act {
    Run(Cmd),
    Menu(&'static [Row], (f32, f32)),
    Stats((f32, f32)),
    Share((f32, f32)),
    Mode(ViewMode),
}

impl Workbench {
    /// 卡片宽 `card_w`（决定模式控件是否只显示图标）。
    pub(crate) fn toolbar(&mut self, ui: &mut Ui<'_>, card_w: f32) {
        let t = self.theme.clone();
        let reading = self.mode == ViewMode::Read;
        let spot = self.editor().spot();
        let level = caret_heading(self.editor());
        let mut act = None;
        let words = self.word_label();
        ui.row().w_fill().h(ROW_H + 2.0 * GRID).px(12).py(GRID).items_center().children(|ui| {
            // 左：格式组，跟着光标所在处换；放不下时裁掉尾部，不挤压右侧。
            ui.row().w_fill().min_w(0).h(ROW_H).gap(GROUP_GAP).items_center().overflow_hidden().children(|ui| {
                if reading {
                    return;
                }
                group(ui, &t, &[Cmd::Undo, Cmd::Redo], &mut act);
                let fade = super::controls::appear(ui, ("tools", format!("{spot:?}")));
                ui.row().gap(GROUP_GAP).items_center().opacity(0.3 + 0.7 * fade).children(|ui| match spot {
                    Spot::Block => {
                        ui.text("代码与公式按原文编辑").text_size(12).text_color(rgb(t.text_faint));
                    }
                    Spot::Table => {
                        group(ui, &t, TABLE_INLINE, &mut act);
                        group(ui, &t, TABLE_OPS, &mut act);
                    }
                    Spot::Prose => {
                        group(ui, &t, INLINE, &mut act);
                        let label = if level == 0 { "正文".to_string() } else { format!("H{level}") };
                        let r = drop_button(ui, &t, None, &label, true, "标题级别");
                        if r.clicked() {
                            act = Some(Act::Menu(HEADINGS, below(&r)));
                        }
                        group(ui, &t, LISTS, &mut act);
                        group(ui, &t, MEDIA, &mut act);
                        let r = drop_button(ui, &t, Some("plus"), "插入", false, "插入表格、代码块、公式、分隔线…");
                        if r.clicked() {
                            act = Some(Act::Menu(INSERTS, below(&r)));
                        }
                    }
                });
            });
            // 右：字数、分享、视图模式，四种模式下位置相同。
            ui.row().gap(4).items_center().children(|ui| {
                let r = drop_button(ui, &t, None, &words, false, "字数、行列、编码与换行");
                if r.clicked() {
                    act = Some(Act::Stats(below(&r)));
                }
                let r = icon_button(ui, &t, "share", &share_tip(), ROW_H, false);
                self.share_at = Some(below(&r));
                if r.clicked() {
                    act = Some(Act::Share(below(&r)));
                }
                ui.row().pl(GROUP_GAP - 4.0).children(|ui| {
                    let narrow = card_w < NARROW;
                    let seg = Seg { seg_w: Some(if narrow { 36.0 } else { MODE_W }), h: 28.0, icons: narrow.then_some(&MODE_ICONS[..]) };
                    if let Some(m) = segmented_with(ui, &t, &MODES, self.mode, seg) {
                        act = Some(Act::Mode(m));
                    }
                });
            });
        });
        match act {
            Some(Act::Run(cmd)) => {
                cmd.run(self, ui);
                self.focus_editor();
            }
            Some(Act::Menu(rows, at)) => self.open_preset_menu(rows.to_vec(), at),
            Some(Act::Stats(at)) => self.stats_at = Some(at),
            Some(Act::Share(at)) => self.share(Some(at)),
            Some(Act::Mode(m)) => self.set_mode(m),
            None => {}
        }
    }

    /// 字数按钮上的字：阅读时是阅读时长，否则是字数（有选区时「选中 / 全部」）。
    fn word_label(&self) -> String {
        let s = self.editor().stats();
        if self.mode == ViewMode::Read {
            format!("约 {} 分钟", s.minutes.max(1))
        } else if s.selected > 0 {
            format!("{} / {} 字", thousands(s.selected), thousands(s.words))
        } else {
            format!("{} 字", thousands(s.words))
        }
    }

    /// 字数统计：命令面板与快捷键打开同一个浮层（锚在工具栏字数按钮下）。
    pub(crate) fn show_stats(&mut self) {
        self.stats_at = Some(self.share_at.map_or((600.0, 96.0), |(x, y)| (x - 120.0, y)));
    }
}

/// 一组图标按钮。
fn group(ui: &mut Ui<'_>, t: &antheia_theme::Theme, cmds: &[Cmd], act: &mut Option<Act>) {
    ui.row().items_center().children(|ui| {
        for &c in cmds {
            if icon_button(ui, t, c.icon(), &c.label_with_key(), ROW_H, false).clicked() {
                *act = Some(Act::Run(c));
            }
        }
    });
}

/// 带下拉箭头的文字按钮（标题级别、插入、字数）。
fn drop_button(ui: &mut Ui<'_>, t: &antheia_theme::Theme, ic: Option<&str>, label: &str, strong: bool, tip: &str) -> cpui::Response {
    let h = hover(t);
    let (_, r) = ui
        .row()
        .h(ROW_H)
        .px(GRID)
        .gap(4)
        .items_center()
        .rounded(ROW_R)
        .hover(move |s| s.bg(h))
        .children_with_response(|ui| {
            if let Some(ic) = ic {
                ui.glyph(icon(ic), 14.0, rgb(t.text_muted));
            }
            let color = if strong { rgb(t.text) } else if ic.is_some() { rgb(t.text_muted) } else { rgb(t.text_faint) };
            {
                let text = ui.text(label).text_size(if strong { 13.0 } else { 12.5 }).text_color(color);
                if strong {
                    text.font_semibold();
                }
            }
            ui.glyph(icon("chevron-down"), 12.0, rgb(t.text_faint));
        });
    super::tip::tip(&r, tip);
    r
}

/// 浮层从按钮正下方弹出的位置。
fn below(r: &cpui::Response) -> (f32, f32) {
    let rect = r.rect();
    (rect.x, rect.y + rect.h + 4.0)
}

/// 光标所在行的标题级别（0 = 正文）。
pub(crate) fn caret_heading(e: &antheia_view::DocEditor) -> u8 {
    let b = e.engine.buffer();
    let range = b.line_range(b.line_of(b.selection().head));
    let line = b.slice(range);
    let hashes = line.bytes().take_while(|&c| c == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') { hashes as u8 } else { 0 }
}

/// 千分位：1284 → 「1,284」。
pub(crate) fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// 「分享」按钮的提示：快捷键跟随用户设置。
fn share_tip() -> String {
    match super::keymap::label(Cmd::QuoteCard) {
        k if k.is_empty() => "分享与导出".into(),
        k => format!("分享与导出 · {k}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_groups_digits() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1284), "1,284");
        assert_eq!(thousands(1234567), "1,234,567");
    }

    #[test]
    fn caret_heading_reads_the_line_prefix() {
        let mut e = antheia_view::DocEditor::new("## 标题\n正文\n####### 七个\n#无空格", None);
        e.select_range(3..3);
        assert_eq!(caret_heading(&e), 2);
        e.select_range(10..10);
        assert_eq!(caret_heading(&e), 0);
        e.select_range(17..17);
        assert_eq!(caret_heading(&e), 0, "超过六个 # 不是标题");
    }
}
