//! 超过 500 行：右键、文件、路径与预设菜单共用一套画法与淡出逻辑，拆开后行宽估算与二级菜单定位要来回对照。
//! 右键菜单（自研）：跟着光标所在处给出不同的项，二级菜单在悬停时展开；文件列表的右键菜单
//! 也用它。菜单外按下即关闭。

use std::path::PathBuf;

use cpui::{Place, Ui};

use super::Workbench;
use super::commands::Cmd::{self, *};
use super::file_ops::FileAct;
use super::look::{hover, icon, rgb};
use super::menu_file::{PathAct, PathItem};

const ROW_H: f32 = 26.0;
const SEP_H: f32 = 9.0;
const PAD: f32 = 4.0;

#[derive(Clone, Copy)]
pub(crate) enum Row {
    Cmd(Cmd),
    File(FileAct),
    Group(&'static str, &'static str, &'static [Cmd]),
    /// 带路径的菜单项，下标指向 `Menu::items`。
    Path(usize),
    Sep,
}

const FORMAT: &[Cmd] = &[Bold, Italic, Strike, Code, Highlight, InsertLink];
const PARAGRAPH: &[Cmd] = &[
    Heading1,
    Heading2,
    Heading3,
    Paragraph,
    Quote,
    BulletList,
    NumberedList,
    TaskList,
    Indent,
    Outdent,
];
const INSERT: &[Cmd] = &[
    InsertTable,
    InsertImage,
    InsertCodeBlock,
    InsertMath,
    HorizontalRule,
];
const SHARE: &[Cmd] = &[ExportImage];
/// 分享菜单：图片在前，导出 HTML / PDF 在后（原标题栏的导出按钮都收在这里）。
const SHARE_ROWS: &[Row] = &[
    Row::Cmd(ExportImage),
    Row::Sep,
    Row::Cmd(ExportHtml),
    Row::Cmd(ExportPdf),
];
const TABLE: &[Cmd] = &[
    RowAbove,
    RowBelow,
    ColumnLeft,
    ColumnRight,
    DeleteRow,
    DeleteColumn,
];
const IMAGE: &[Cmd] = &[
    CropImage,
    Image25,
    Image50,
    Image75,
    Image100,
    ImageOriginal,
];

/// 打开着的菜单。
#[derive(Clone)]
pub(crate) struct Menu {
    at: (f32, f32),
    file: Option<PathBuf>,
    /// 带路径的菜单（文件夹、标题栏）的各项；空时是右键菜单或文件菜单。
    items: Vec<PathItem>,
    /// 分享菜单（工具栏「分享」在没有选区时弹出）。
    share: bool,
    /// 固定的几行（标题级别、插入、分享）；空时按上面的字段生成。
    preset: Vec<Row>,
    open: Option<usize>,
    /// 刚打开的那一帧（打开它的那次按下不算「点在外面」）。
    fresh: bool,
    /// 指针停到了别的项上：停够一会儿才换二级菜单（斜着移向二级菜单时会擦过下一项）。
    pending: Option<(Option<usize>, std::time::Instant)>,
}

/// 关闭前的菜单与它的各行，淡出时照着画。
pub(crate) type MenuGhost = (Menu, Vec<Row>);

enum Picked {
    Cmd(Cmd),
    File(FileAct),
    Path(PathAct),
}

impl Workbench {
    pub(crate) fn open_menu(&mut self, at: (f32, f32)) {
        self.menu = Some(Menu {
            at,
            open: None,
            file: None,
            items: Vec::new(),
            share: false,
            preset: Vec::new(),
            fresh: true,
            pending: None,
        });
    }

    pub(crate) fn open_file_menu(&mut self, file: PathBuf, at: (f32, f32)) {
        self.menu = Some(Menu {
            at,
            open: None,
            file: Some(file),
            items: Vec::new(),
            share: false,
            preset: Vec::new(),
            fresh: true,
            pending: None,
        });
    }

    /// 打开带路径的菜单。
    pub(crate) fn open_path_menu(&mut self, items: Vec<PathItem>, at: (f32, f32)) {
        self.menu = Some(Menu {
            at,
            open: None,
            file: None,
            items,
            share: false,
            preset: Vec::new(),
            fresh: true,
            pending: None,
        });
    }

    /// 分享：有选区直接做分享卡片，没有就在 `at`（默认工具栏的分享按钮下）弹出分享菜单。
    pub(crate) fn share(&mut self, at: Option<(f32, f32)>) {
        if self.editor().has_selection() {
            return self.open_card();
        }
        let at = at.or(self.share_at).unwrap_or((360.0, 120.0));
        self.open_preset_menu(SHARE_ROWS.to_vec(), at);
        if let Some(m) = &mut self.menu {
            m.share = true;
        }
    }

    /// 打开固定几行的菜单（工具栏的下拉按钮）。
    pub(crate) fn open_preset_menu(&mut self, preset: Vec<Row>, at: (f32, f32)) {
        self.open_menu(at);
        if let Some(m) = &mut self.menu {
            m.preset = preset;
        }
    }

    /// 开着的是不是分享菜单。
    #[cfg(test)]
    pub(crate) fn share_menu_open(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| m.share)
    }

    fn menu_rows(&self, m: &Menu) -> Vec<Row> {
        use antheia_engine::Spot;
        if !m.items.is_empty() {
            return (0..m.items.len())
                .map(|i| {
                    if m.items[i].act == PathAct::Sep {
                        Row::Sep
                    } else {
                        Row::Path(i)
                    }
                })
                .collect();
        }
        if !m.preset.is_empty() {
            return m.preset.clone();
        }
        if m.file.is_some() {
            return FileAct::ALL
                .iter()
                .map(|a| a.map_or(Row::Sep, Row::File))
                .collect();
        }
        let e = self.editor();
        let (spot, sel) = (e.spot(), e.has_selection());
        let mut rows = Vec::new();
        if sel {
            rows.extend([Row::Cmd(Cut), Row::Cmd(Copy)]);
        }
        rows.extend([Row::Cmd(Paste), Row::Cmd(PastePlain), Row::Sep]);
        // 图片不论写成 `![]()` 还是设了宽度后的 `<img>`（后者是 HTML 块）都给图片菜单。
        if spot != Spot::Table && e.caret_line_has_image() {
            rows.push(Row::Group("图片", "crop", IMAGE));
        }
        match spot {
            Spot::Table => {
                if sel {
                    rows.extend([
                        Row::Cmd(Bold),
                        Row::Cmd(Italic),
                        Row::Cmd(Code),
                        Row::Cmd(InsertLink),
                        Row::Sep,
                    ]);
                }
                rows.extend(TABLE.iter().map(|&c| Row::Cmd(c)));
                rows.push(Row::Sep);
                rows.push(Row::Group("格式", "bold", FORMAT));
            }
            Spot::Block => {}
            Spot::Prose if sel => {
                rows.extend([
                    Row::Cmd(Bold),
                    Row::Cmd(Italic),
                    Row::Cmd(Highlight),
                    Row::Cmd(InsertLink),
                ]);
                rows.push(Row::Group("更多格式", "strikethrough", FORMAT));
                rows.push(Row::Group("段落", "heading-1", PARAGRAPH));
                rows.push(Row::Cmd(QuoteCard));
            }
            Spot::Prose => {
                rows.push(Row::Group("段落", "heading-1", PARAGRAPH));
                rows.push(Row::Group("插入", "plus", INSERT));
                rows.push(Row::Group("格式", "bold", FORMAT));
                rows.push(Row::Group("分享", "share", SHARE));
            }
        }
        if !matches!(rows.last(), Some(Row::Sep)) {
            rows.push(Row::Sep);
        }
        rows.extend([Row::Cmd(Find), Row::Cmd(SelectAll)]);
        rows
    }

    pub(crate) fn menu_panel(&mut self, ui: &mut Ui<'_>) {
        let open_now = self.menu.is_some();
        if let Some(m) = self.menu.clone() {
            let rows = self.menu_rows(&m);
            self.ghosts.menu = Some((m, rows));
        }
        let Some((m, rows)) = self.ghosts.menu.clone() else {
            return;
        };
        let t = self.theme.clone();
        let width = rows_width(&rows, &m.items);
        // 贴着指针，放不下就往左 / 往上翻，不出窗口。
        let (ww, wh) = ui.window_size();
        let height = PAD * 2.0
            + rows
                .iter()
                .map(|r| if matches!(r, Row::Sep) { SEP_H } else { ROW_H })
                .sum::<f32>();
        let hair = super::look::hair(ui);
        let mut m = m;
        if m.at.0 + width > ww - 6.0 {
            m.at.0 = (m.at.0 - width).max(6.0);
        }
        if m.at.1 + height > wh - 6.0 {
            m.at.1 = (m.at.1 - height).max(6.0);
        }
        // 二级菜单按它自己的内容定宽，右边放不下就开到左边。
        let sub_width = rows
            .iter()
            .filter_map(|r| {
                if let Row::Group(_, _, c) = r {
                    Some(cmds_width(c))
                } else {
                    None
                }
            })
            .fold(0.0, f32::max);
        let sub_x = if m.at.0 + width + sub_width > ww - 6.0 {
            m.at.0 - sub_width + 2.0
        } else {
            m.at.0 + width - 2.0
        };
        let mut picked = None;
        let mut open = m.open;
        let mut want: Option<Option<usize>> = None;
        let mut sub_at = None;
        let mut inside = false;
        // 往上翻开的菜单从下往上浮，往下开的从上往下落；二级菜单从它展开的一侧滑出来。
        let up = m.at.1 < self.ghosts.menu.as_ref().map_or(m.at.1, |o| o.0.at.1);
        let dy = if up { -1.0 } else { 1.0 } * antheia_theme::motion::ENTER_SHIFT;
        let left = sub_x < m.at.0;
        let panel = |ui: &mut Ui<'_>,
                     at: (f32, f32),
                     w: f32,
                     k: f32,
                     slide: (f32, f32),
                     f: &mut dyn FnMut(&mut Ui<'_>)| {
            let (_, r) = ui
                .overlay(Place::At(at.0, at.1))
                .w(w)
                .p(PAD)
                .rounded(super::frame::CARD_R)
                .bg(rgb(t.surface))
                .border(hair, rgb(t.border_strong))
                .shadow_sm()
                .opacity(k)
                .offset(slide.0 * (1.0 - k), slide.1 * (1.0 - k))
                .flex_col()
                .children_with_response(|ui| f(ui));
            super::controls::over(ui, &r)
        };
        let mut inside_sub = false;
        let shown = super::fade::fade(ui, "menu-in", open_now, |ui, k| {
            // 遮罩：菜单外按下（左键或右键）就关。
            let (_, scrim) = ui
                .overlay(Place::Fill)
                .fill()
                .children_with_response(|_| {});
            inside |= panel(ui, m.at, width, k, (0.0, -dy), &mut |ui| {
                let mut y = PAD;
                for (i, row) in rows.iter().enumerate() {
                    match *row {
                        Row::Sep => {
                            ui.row().w_fill().py(4).children(|ui| {
                                super::look::hline(ui, rgb(t.border));
                            });
                            y += SEP_H;
                        }
                        Row::Cmd(cmd) => {
                            let (name, key) = (cmd.info().0, super::keymap::label(cmd));
                            let r =
                                item(ui, &t, cmd.icon(), short(name), &key, false, false, false);
                            if r.hovered() {
                                want = Some(None);
                            }
                            if r.clicked() {
                                picked = Some(Picked::Cmd(cmd));
                            }
                            y += ROW_H;
                        }
                        Row::File(act) => {
                            let (name, ic, key) = act.info();
                            let r =
                                item(ui, &t, ic, name, key, false, false, act == FileAct::Delete);
                            if r.clicked() {
                                picked = Some(Picked::File(act));
                            }
                            y += ROW_H;
                        }
                        Row::Path(i) => {
                            let it = &m.items[i];
                            if item(ui, &t, it.icon, &it.label, "", false, false, false).clicked() {
                                picked = Some(Picked::Path(it.act.clone()));
                            }
                            y += ROW_H;
                        }
                        Row::Group(name, ic, cmds) => {
                            let r = item(ui, &t, ic, name, "", true, open == Some(i), false);
                            if r.clicked() || (r.hovered() && open.is_none()) {
                                open = Some(i);
                            } else if r.hovered() {
                                want = Some(Some(i));
                            }
                            if open == Some(i) {
                                sub_at = Some((y, cmds));
                            }
                            y += ROW_H;
                        }
                    }
                }
            });
            if let Some((y, cmds)) = sub_at {
                let sub_h = PAD * 2.0 + ROW_H * cmds.len() as f32;
                let sub_y = (m.at.1 + y - PAD).min(wh - sub_h - 6.0).max(6.0);
                let ks = super::controls::appear(ui, ("submenu", y as i32));
                let sx = if left { 1.0 } else { -1.0 } * antheia_theme::motion::ENTER_SHIFT * 1.5;
                let w = cmds_width(cmds);
                inside_sub = panel(ui, (sub_x, sub_y), w, ks.min(k), (sx, 0.0), &mut |ui| {
                    for &c in cmds {
                        let (name, key) = (c.info().0, super::keymap::label(c));
                        if item(ui, &t, c.icon(), short(name), &key, false, false, false).clicked()
                        {
                            picked = Some(Picked::Cmd(c));
                        }
                    }
                });
                inside |= inside_sub;
            }
            scrim
        });
        let Some(scrim) = shown else {
            self.ghosts.menu = None;
            return;
        };
        if !open_now {
            return;
        }
        // 指针停在二级菜单上：不换；停在别的项上够久：换。
        let pending = match want.filter(|w| *w != open && !inside_sub) {
            Some(w) => match m.pending {
                Some((p, since)) if p == w => {
                    let waited = since.elapsed();
                    if waited >= antheia_theme::motion::SUBMENU_DELAY {
                        open = w;
                        None
                    } else {
                        ui.request_repaint_after(antheia_theme::motion::SUBMENU_DELAY - waited);
                        Some((p, since))
                    }
                }
                _ => {
                    ui.request_repaint_after(antheia_theme::motion::SUBMENU_DELAY);
                    Some((w, std::time::Instant::now()))
                }
            },
            None => None,
        };
        if let Some(menu) = self.menu.as_mut() {
            menu.open = open;
            menu.pending = pending;
            menu.fresh = false;
        }
        let pressed_outside =
            !m.fresh && !inside && (scrim.clicked() || ui.input().secondary || ui.input().pressed);
        match picked {
            // 「插入」菜单里的表格：换成选行列数的小格子。
            Some(Picked::Cmd(InsertTable)) if !m.preset.is_empty() => {
                self.menu = None;
                self.open_table_picker(m.at.0, m.at.1);
            }
            Some(Picked::Cmd(cmd)) => {
                self.menu = None;
                cmd.run(self, ui);
                self.focus_editor();
            }
            Some(Picked::File(act)) => {
                self.menu = None;
                self.run_file_act(act, m.file.unwrap_or_default(), m.at);
            }
            Some(Picked::Path(act)) => {
                self.menu = None;
                self.run_path_act(ui, act, m.at);
            }
            None if pressed_outside => self.menu = None,
            None => {}
        }
    }
}

/// 菜单里不用重复所在的地方：在表格上右键，「表格：」就不写了；括号里的用法说明也留给命令
/// 面板。
fn short(name: &str) -> &str {
    let name = ["表格：", "图片：", "图片"]
        .iter()
        .find_map(|p| name.strip_prefix(p))
        .unwrap_or(name);
    name.split('（').next().unwrap_or(name)
}

/// 估一行字的宽度：汉字、全角符号按字号，其余按字号的六成。宁宽勿窄，免得折行。
fn text_w(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| if c.len_utf8() >= 3 { size } else { size * 0.6 })
        .sum()
}

/// 一行要多宽：边距、图标、名称、快捷键、二级菜单的箭头。
fn row_w(name: &str, key: &str, sub: bool) -> f32 {
    let key_w = if key.is_empty() {
        0.0
    } else {
        24.0 + text_w(key, 11.5)
    };
    16.0 + 14.0 + 8.0 + text_w(short(name), 13.0) + key_w + if sub { 20.0 } else { 0.0 }
}

/// 菜单随内容定宽，不小于一个舒服的最小宽，也不会宽得离谱。
fn fit(w: f32) -> f32 {
    (w + PAD * 2.0 + 2.0).clamp(160.0, 420.0)
}

fn rows_width(rows: &[Row], items: &[PathItem]) -> f32 {
    fit(rows
        .iter()
        .map(|r| match *r {
            Row::Path(i) => row_w(&items[i].label, "", false),
            Row::Cmd(c) => row_w(c.info().0, &super::keymap::label(c), false),
            Row::File(a) => row_w(a.info().0, a.info().2, false),
            Row::Group(name, _, _) => row_w(name, "", true),
            Row::Sep => 0.0,
        })
        .fold(0.0, f32::max))
}

fn cmds_width(cmds: &[Cmd]) -> f32 {
    fit(cmds
        .iter()
        .map(|c| row_w(c.info().0, &super::keymap::label(*c), false))
        .fold(0.0, f32::max))
}

/// 菜单的一行：图标、名称、快捷键，有二级菜单时右边一个箭头。
#[allow(clippy::too_many_arguments)]
fn item(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    ic: &str,
    name: &str,
    key: &str,
    sub: bool,
    open: bool,
    danger: bool,
) -> cpui::Response {
    let h = hover(t);
    let color = if danger { rgb(t.danger) } else { rgb(t.text) };
    let (_, r) = ui
        .row()
        .w_fill()
        .h(ROW_H)
        .px(8)
        .gap(8)
        .items_center()
        .rounded(super::frame::SMALL_R)
        .when(open, |c| c.bg(h))
        .hover(move |s| s.bg(h))
        .children_with_response(|ui| {
            ui.glyph(icon(ic), 14.0, rgb(t.text_muted));
            ui.text(name)
                .text_size(13)
                .text_color(color)
                .w_fill()
                .truncate();
            ui.text(key).text_size(11.5).text_color(rgb(t.text_faint));
            if sub {
                ui.glyph(icon("chevron-right"), 12.0, rgb(t.text_faint));
            }
        });
    r
}
