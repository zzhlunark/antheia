//! 关联的文件夹：打开文件夹就是把它关联到 antheia，关联的文件夹组成侧栏的文件树和快速打开的
//! 搜索范围，重启后仍在。每个文件夹记住上次在里面打开的文件和收起的目录，重新关联或下次启动时
//! 恢复。解除关联只从侧栏拿掉，不碰磁盘。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cpui::{FileDialog, Ui};

use super::tabs::Pending;
use super::{Side, Workbench};

impl Workbench {
    /// 弹出「打开文件夹」对话框，选中的文件夹关联进来。
    pub(crate) fn choose_folder(&mut self, ui: &mut Ui<'_>) {
        self.dialog(ui, Pending::Folder, FileDialog::open_folder().title("关联文件夹"));
    }

    /// 关联文件夹（已关联就只切过去），恢复它上次的状态，侧栏切到文件夹页。
    pub(crate) fn associate_folder(&mut self, dir: PathBuf) {
        let dir = antheia_io::canonical(&dir);
        if !dir.is_dir() {
            self.toast("不是文件夹");
            return;
        }
        let key = dir.to_string_lossy().into_owned();
        let fresh = !self.side_files.roots.contains(&dir);
        if fresh {
            self.side_files.roots.push(dir.clone());
            antheia_io::index::set_roots(&self.side_files.roots);
        }
        if !self.settings.folders.contains(&key) {
            self.settings.folders.push(key.clone());
        }
        if fresh && let Some(state) = self.settings.folder_states.get(&key).cloned() {
            self.restore_folder(&state, true);
        }
        self.side_files.folded.retain(|f| *f != dir);
        self.side_files.focus_root = Some(dir.clone());
        self.sidebar = Some(Side::Files);
        self.save_settings();
    }

    /// 解除关联：从侧栏拿掉（不碰磁盘），先记下它此刻的状态。
    pub(crate) fn dissociate_folder(&mut self, dir: &Path) {
        self.remember_folders();
        self.side_files.roots.retain(|r| r != dir);
        antheia_io::index::set_roots(&self.side_files.roots);
        let key = dir.to_string_lossy();
        self.settings.folders.retain(|p| *p != key);
        self.save_settings();
    }

    /// 重扫关联的文件夹（外部改了文件、或用户点了「刷新」）。
    pub(crate) fn refresh_folders(&mut self) {
        self.side_files.invalidate();
        self.toast("正在刷新文件夹");
    }

    /// 关联当前文件所在的文件夹。
    pub(crate) fn associate_current_dir(&mut self) {
        match self.unassociated_dir() {
            Some(dir) => self.associate_folder(dir),
            None if self.editor().path.is_none() => self.toast("文档还没有保存"),
            None => self.toast("所在的文件夹已经关联"),
        }
    }

    /// 启动时载入关联的文件夹（已不存在的跳过，但保留设置）；`tabs` 时也重新打开各自上次的文件。
    pub(crate) fn load_folders(&mut self, tabs: bool) {
        // 先拷一份：打开文件会存设置，存设置会改写状态。
        let states = self.settings.folder_states.clone();
        let dirs: Vec<PathBuf> = self.settings.folders.iter().map(PathBuf::from).filter(|d| d.is_dir()).collect();
        for d in &dirs {
            if !self.side_files.roots.contains(d) {
                self.side_files.roots.push(d.clone());
            }
        }
        antheia_io::index::set_roots(&self.side_files.roots);
        for d in &dirs {
            if let Some(state) = states.get(&*d.to_string_lossy()) {
                self.restore_folder(state, tabs);
            }
        }
    }

    /// 照着记录恢复收起的目录，`tabs` 时重新打开文件并切到当时在看的那个。
    fn restore_folder(&mut self, state: &crate::session::FolderState, tabs: bool) {
        for f in &state.folded {
            let f = PathBuf::from(f);
            if f.is_dir() && !self.side_files.folded.contains(&f) {
                self.side_files.folded.push(f);
            }
        }
        if !tabs {
            return;
        }
        for p in state.open.iter().map(PathBuf::from).filter(|p| p.is_file()) {
            self.open_path(p);
        }
        if let Some(p) = state.active.as_ref().map(PathBuf::from).filter(|p| p.is_file()) {
            self.open_path(p);
        }
    }

    /// 把各关联文件夹此刻的状态记进设置（不写盘）。
    pub(crate) fn remember_folders(&mut self) {
        if !self.folder_memory {
            return;
        }
        let roots: Vec<&Path> = self.side_files.roots.iter().map(PathBuf::as_path).collect();
        let tabs: Vec<&Path> = self.tabs.iter().filter_map(|t| t.editor.path.as_deref()).collect();
        let active = self.tabs.get(self.active).and_then(|t| t.editor.path.as_deref());
        let folded: Vec<&Path> = self.side_files.folded.iter().map(PathBuf::as_path).collect();
        crate::session::record_folder_states(&mut self.settings.folder_states, &roots, &tabs, active, &folded);
    }

    /// 当前文件所在、还没关联的文件夹（侧栏据此提示「关联此文件夹」）。
    pub(crate) fn unassociated_dir(&self) -> Option<PathBuf> {
        let path = self.editor().path.as_deref()?;
        if self.side_files.roots.iter().any(|r| path.starts_with(r)) {
            return None;
        }
        path.parent().filter(|d| !d.as_os_str().is_empty()).map(Path::to_path_buf)
    }

    /// 打开的文件在关联的文件夹里：文件树展开到它所在的目录（不抢侧栏当前页）。
    pub(crate) fn reveal_in_folders(&mut self, path: &Path) {
        let Some(root) = self.side_files.roots.iter().find(|r| path.starts_with(r)).cloned() else { return };
        self.side_files.folded.retain(|f| !(f.starts_with(&root) && path.starts_with(f)));
    }
}

/// 文件树的一行。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Node {
    pub path: PathBuf,
    pub depth: usize,
    pub dir: bool,
    /// 目录下（含子目录）的文件数；文件为 0。
    pub count: usize,
}

/// 把各工作区文件夹下的文件排成扁平的树：根、子目录、文件依次排列，目录在前。
pub(crate) fn tree(roots: &[PathBuf], files: &[PathBuf]) -> Vec<Node> {
    let mut out = Vec::new();
    for root in roots {
        // 目录 → 直接子目录 / 文件。
        let mut dirs: BTreeMap<PathBuf, (Vec<PathBuf>, Vec<PathBuf>)> = BTreeMap::new();
        dirs.entry(root.clone()).or_default();
        let mut counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
        for f in files.iter().filter(|f| f.starts_with(root)) {
            let mut child = f.clone();
            let mut parent = f.parent();
            let mut is_file = true;
            while let Some(p) = parent {
                *counts.entry(p.to_path_buf()).or_default() += 1;
                let e = dirs.entry(p.to_path_buf()).or_default();
                let list = if is_file { &mut e.1 } else { &mut e.0 };
                if !list.contains(&child) {
                    list.push(child.clone());
                }
                if p == root {
                    break;
                }
                is_file = false;
                child = p.to_path_buf();
                parent = p.parent();
            }
        }
        walk(root, 0, &dirs, &counts, &mut out);
    }
    out
}

fn walk(dir: &Path, depth: usize, dirs: &BTreeMap<PathBuf, (Vec<PathBuf>, Vec<PathBuf>)>, counts: &BTreeMap<PathBuf, usize>, out: &mut Vec<Node>) {
    out.push(Node { path: dir.to_path_buf(), depth, dir: true, count: counts.get(dir).copied().unwrap_or(0) });
    let Some((subs, files)) = dirs.get(dir) else { return };
    let mut subs = subs.clone();
    subs.sort();
    for s in &subs {
        walk(s, depth + 1, dirs, counts, out);
    }
    let mut files = files.clone();
    files.sort();
    out.extend(files.into_iter().map(|path| Node { path, depth: depth + 1, dir: false, count: 0 }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_nests_dirs_before_files_and_counts() {
        let root = PathBuf::from("/w");
        let files: Vec<PathBuf> = ["/w/b.md", "/w/sub/a.md", "/w/sub/deep/c.md", "/x/out.md"].iter().map(PathBuf::from).collect();
        let t = tree(std::slice::from_ref(&root), &files);
        let rows: Vec<(String, usize, bool, usize)> = t.iter().map(|n| (n.path.to_string_lossy().into_owned(), n.depth, n.dir, n.count)).collect();
        assert_eq!(
            rows,
            vec![
                ("/w".into(), 0, true, 3),
                ("/w/sub".into(), 1, true, 2),
                ("/w/sub/deep".into(), 2, true, 1),
                ("/w/sub/deep/c.md".into(), 3, false, 0),
                ("/w/sub/a.md".into(), 2, false, 0),
                ("/w/b.md".into(), 1, false, 0),
            ]
        );
    }
}
