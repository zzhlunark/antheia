//! 带路径的小菜单：文件夹组标题的「刷新 / 解除关联」、标题栏文件名的「重命名 / 移动到… /
//! 另存为… / 在资源管理器中显示」，以及「移动到…」列出的关联文件夹。画法沿用右键菜单。

use std::path::{Path, PathBuf};

use cpui::Ui;

use super::Workbench;

/// 菜单项要做的事。
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum PathAct {
    Sep,
    Refresh,
    Reveal(PathBuf),
    Dissociate(PathBuf),
    Rename(PathBuf),
    MoveMenu(PathBuf),
    MoveInto(PathBuf, PathBuf),
    MoveOther(PathBuf),
    Save,
    SaveAs,
    /// 「全部标签」里点了某个标签（按稳定编号）。
    Tab(u64),
}

/// 菜单的一行：名字、图标、动作。
#[derive(Clone, Debug)]
pub(crate) struct PathItem {
    pub label: String,
    pub icon: &'static str,
    pub act: PathAct,
}

fn item(label: impl Into<String>, icon: &'static str, act: PathAct) -> PathItem {
    PathItem { label: label.into(), icon, act }
}

fn sep() -> PathItem {
    item("", "", PathAct::Sep)
}

/// 「在资源管理器中显示」按系统换说法。
pub(crate) fn reveal_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "在访达中显示"
    } else if cfg!(windows) {
        "在资源管理器中显示"
    } else {
        "在文件管理器中显示"
    }
}

fn dir_name(dir: &Path) -> String {
    dir.file_name().map_or_else(|| antheia_io::display_path(dir), |n| n.to_string_lossy().into_owned())
}

impl Workbench {
    /// 关联文件夹组标题的菜单。
    pub(crate) fn open_folder_menu(&mut self, dir: PathBuf, at: (f32, f32)) {
        let items = vec![
            item("刷新", "refresh", PathAct::Refresh),
            item(reveal_label(), "folder-open", PathAct::Reveal(dir.clone())),
            sep(),
            item("解除关联", "unlink", PathAct::Dissociate(dir)),
        ];
        self.open_path_menu(items, at);
    }

    /// 标题栏文件名的菜单；未命名的文档只有「保存…」。
    pub(crate) fn open_title_menu(&mut self, at: (f32, f32)) {
        let items = match self.editor().path.clone() {
            None => vec![item("保存…", "save", PathAct::Save)],
            Some(p) => vec![
                item("重命名", "pen-line", PathAct::Rename(p.clone())),
                item("移动到…", "move", PathAct::MoveMenu(p.clone())),
                item("另存为…", "save", PathAct::SaveAs),
                sep(),
                item(reveal_label(), "folder-open", PathAct::Reveal(p)),
            ],
        };
        self.open_path_menu(items, at);
    }

    /// 标签放不下时的「全部标签」：每个标签一行，未保存的带「●」。
    pub(crate) fn open_tab_list(&mut self, at: (f32, f32)) {
        let items = (0..self.tabs.len())
            .map(|i| {
                let dot = if self.tabs[i].editor.dirty() { " ●" } else { "" };
                let icon = if i == self.active { "check" } else { "file" };
                item(format!("{}{dot}", self.tab_name(i)), icon, PathAct::Tab(self.tabs[i].id))
            })
            .collect();
        self.open_path_menu(items, at);
    }

    /// 「移动到…」：关联的文件夹排在前面一键移过去，最后是「其他位置…」。
    pub(crate) fn open_move_menu(&mut self, path: PathBuf, at: (f32, f32)) {
        let here = path.parent().map(Path::to_path_buf);
        let mut items: Vec<PathItem> = self
            .side_files
            .roots
            .iter()
            .filter(|r| Some(*r) != here.as_ref())
            .map(|r| item(dir_name(r), "folder", PathAct::MoveInto(path.clone(), r.clone())))
            .collect();
        if !items.is_empty() {
            items.push(sep());
        }
        items.push(item("其他位置…", "folder-open", PathAct::MoveOther(path)));
        self.open_path_menu(items, at);
    }

    pub(crate) fn run_path_act(&mut self, ui: &mut Ui<'_>, act: PathAct, at: (f32, f32)) {
        match act {
            PathAct::Sep => {}
            PathAct::Refresh => self.refresh_folders(),
            PathAct::Reveal(p) => crate::platform::reveal(&p),
            PathAct::Dissociate(d) => self.dissociate_folder(&d),
            PathAct::Rename(p) => self.start_rename(p, true),
            PathAct::MoveMenu(p) => self.open_move_menu(p, at),
            PathAct::MoveInto(p, d) => self.move_file(p, d),
            PathAct::MoveOther(p) => self.choose_move_dir(ui, p),
            PathAct::Save => self.save(ui),
            PathAct::SaveAs => self.save_as(ui),
            PathAct::Tab(id) => {
                if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                    self.activate_tab(i);
                }
            }
        }
    }
}
