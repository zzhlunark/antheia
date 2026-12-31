//! 侧栏「文件夹」页：只列关联的文件夹，每个文件夹一组可折叠的文件树。组标题悬停时出现「…」，
//! 点开（或右键）可刷新、解除关联。当前文件所在的文件夹没关联时，顶上一行「关联此文件夹」。
//! 把文件拖到别的文件夹（组标题或子目录）上即移动过去。

use std::path::{Path, PathBuf};

use cpui::Ui;

use super::Workbench;
use super::frame::{GRID, ROW_H, ROW_R};
use super::look::{hover, icon, rgb};

/// 树里每深一层的缩进。
const INDENT: f32 = 20.0;
use super::side_files::{Act, DragFile, POLL, note};

impl Workbench {
    pub(crate) fn folder_list(&mut self, ui: &mut Ui<'_>) {
        let t = self.theme.clone();
        let current = self.editor().path.clone();
        let loose = self.unassociated_dir();
        let mut act = None;
        let sf = &mut self.side_files;
        sf.refresh(ui, &self.settings.recent);
        if antheia_io::index::pending() {
            ui.request_repaint_after(POLL);
        }
        sf.paths();
        // 借出缓存画这一帧，画完放回：每帧不复制列表。
        let nodes = std::mem::take(&mut sf.nodes);
        let folded = std::mem::take(&mut sf.folded);
        let roots = sf.roots.clone();
        ui.scroll().w_fill().h_fill().children(|ui| {
            if let Some(dir) = &loose {
                associate_row(ui, &t, dir, &mut act);
            }
            if roots.is_empty() {
                note(ui, &t, "还没有关联的文件夹");
            }
            // 折叠目录下的行跳过；每行记下所在的组（关联的文件夹）。
            let mut skip: Option<usize> = None;
            let mut root = PathBuf::new();
            for n in &nodes {
                if n.depth == 0 {
                    root = n.path.clone();
                }
                if skip.is_some_and(|d| n.depth > d) {
                    continue;
                }
                skip = None;
                if !n.dir {
                    let indent = INDENT * n.depth.saturating_sub(1) as f32;
                    self.file_or_rename(ui, "tree", &n.path, current.as_deref(), false, indent, &mut act);
                    if act.as_ref().is_some_and(|a| matches!(a, Act::Open(p) if *p == n.path)) {
                        self.side_files.focus_root = Some(root.clone());
                    }
                    continue;
                }
                let open = !folded.iter().any(|f| *f == n.path);
                if !open {
                    skip = Some(n.depth);
                }
                let is_root = n.depth == 0 && roots.contains(&n.path);
                // 只动画箭头，子项直接显隐。
                let turn = super::fold::fold(ui, n.path.to_string_lossy().as_ref(), open).height();
                let first = n.depth == 0 && roots.first() == Some(&n.path);
                if folder_row(ui, &t, &n.path, n.depth, turn, is_root, first, &mut act) {
                    self.side_files.focus_root = Some(root.clone());
                }
            }
        });
        // 拖着文件时，指针旁边带着文件名。
        if let Some(DragFile(p)) = ui.drag_payload::<DragFile>() {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ui.drag_preview(|ui| {
                ui.text(name).text_size(12.5).text_color(rgb(t.text));
            });
        }
        let sf = &mut self.side_files;
        sf.folded = folded;
        sf.nodes = nodes;
        self.side_act(act);
    }
}

/// 当前文件所在的文件夹还没关联：一行淡淡的提示，点一下就关联。
fn associate_row(ui: &mut Ui<'_>, t: &antheia_theme::Theme, dir: &Path, act: &mut Option<Act>) {
    let name = dir.file_name().map_or_else(|| antheia_io::display_path(dir), |n| n.to_string_lossy().into_owned());
    let hv = hover(t);
    ui.key(("associate", dir.to_string_lossy().as_ref()), |ui| {
        let (_, r) = ui
            .row()
            .w_fill()
            .h(ROW_H)
            .px(GRID)
            .gap(GRID)
            .items_center()
            .rounded(ROW_R)
            .hover(move |s| s.bg(hv))
            .children_with_response(|ui| {
                ui.glyph(icon("folder-plus"), 16.0, rgb(t.text_faint));
                ui.row().w_fill().min_w(0).children(|ui| {
                    ui.text(format!("关联此文件夹 · {name}")).text_size(12).text_color(rgb(t.text_faint)).truncate();
                });
            });
        super::tip::tip(&r, &antheia_io::display_path(dir));
        if r.clicked() {
            *act = Some(Act::Associate(dir.to_path_buf()));
        }
    });
}

/// 文件夹行。关联的文件夹本身是组标题：淡色小字，折叠箭头在右，悬停时箭头左边出现「…」菜单；
/// 子目录是「文件夹图标 + 名字」的 32px 行。悬停显示完整路径。返回是否点了这一行。
#[allow(clippy::too_many_arguments)]
fn folder_row(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    dir: &Path,
    depth: usize,
    turn: f32,
    root: bool,
    first: bool,
    act: &mut Option<Act>,
) -> bool {
    let name = dir.file_name().map_or_else(|| antheia_io::display_path(dir), |n| n.to_string_lossy().into_owned());
    let hv = hover(t);
    let mut clicked = false;
    ui.key(("dir", dir.to_string_lossy().as_ref()), |ui| {
        let hot = ui.local("hot", || false);
        let lit = ui.local("drop", || false);
        let sel = rgb(t.segment_bg);
        let faint = rgb(t.text_faint);
        let (_, r) = if root {
            ui.row()
                .w_fill()
                .h(24)
                .when(!first, |c| c.mt(GRID * 2.0))
                .pl(GRID)
                .pr(GRID)
                .gap(4)
                .items_center()
                .rounded(super::frame::SMALL_R)
                .when(lit, |c| c.bg(sel))
                .children_with_response(|ui| {
                    ui.row().w_fill().min_w(0).children(|ui| {
                        ui.text(&name).text_size(12).text_color(faint).font_medium().truncate();
                    });
                    if hot && super::controls::icon_button(ui, t, "ellipsis", "刷新、解除关联…", 20.0, false).clicked() {
                        *act = Some(Act::FolderMenu(dir.to_path_buf(), ui.pointer().unwrap_or((0.0, 0.0))));
                    }
                    super::fold::chevron(ui, 12.0, turn, faint);
                })
        } else {
            ui.row()
                .w_fill()
                .h(ROW_H)
                .pl(GRID + INDENT * depth.saturating_sub(1) as f32)
                .pr(GRID)
                .gap(GRID)
                .items_center()
                .rounded(ROW_R)
                .when(lit, |c| c.bg(sel))
                .hover(move |s| s.bg(hv))
                .children_with_response(|ui| {
                    ui.glyph(icon("folder"), 16.0, faint);
                    ui.row().w_fill().min_w(0).children(|ui| {
                        ui.text(&name).text_size(13).text_color(rgb(t.text)).truncate();
                    });
                    if hot || turn < 0.999 {
                        super::fold::chevron(ui, 12.0, turn, faint);
                    }
                })
        };
        // 文件拖到这一行上：松手即移进来。
        let mut target = ui.drop_target::<DragFile>(&r);
        let on = target.hovered();
        if let Some(DragFile(p)) = target.drop() {
            *act = Some(Act::Move(p, dir.to_path_buf()));
        }
        if on != lit {
            ui.local_mut("drop", || false, |v| *v = on);
            ui.request_repaint();
        }
        let over = super::controls::over(ui, &r);
        ui.local_mut("hot", || false, |h| *h = over);
        if hot != over {
            ui.request_repaint();
        }
        super::tip::tip(&r, &antheia_io::display_path(dir));
        if root && r.secondary_clicked() {
            *act = Some(Act::FolderMenu(dir.to_path_buf(), ui.pointer().unwrap_or((0.0, 0.0))));
        } else if r.clicked() && act.is_none() && !on {
            *act = Some(Act::Fold(dir.to_path_buf()));
            clicked = true;
        }
    });
    clicked
}
