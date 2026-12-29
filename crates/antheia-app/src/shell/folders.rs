//! 工作区文件夹：用户导入的文件夹组成侧栏「文件」树和快速打开的搜索范围。
//! 固定的文件夹存在设置里，下次启动自动载入；打开其中的文件时侧栏切到文件树并展开到它。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cpui::{FileDialog, Ui};

use super::tabs::Pending;
use super::{Side, Workbench};

impl Workbench {
    /// 弹出「打开文件夹」对话框。
    pub(crate) fn choose_folder(&mut self, ui: &mut Ui<'_>) {
        self.dialog(ui, Pending::Folder { pin: false }, FileDialog::open_folder().title("打开文件夹"));
    }

    /// 设置里「添加固定文件夹」：选中后打开并固定。
    pub(crate) fn choose_folder_to_pin(&mut self, ui: &mut Ui<'_>) {
        self.dialog(ui, Pending::Folder { pin: true }, FileDialog::open_folder().title("固定文件夹"));
    }

    /// 把文件夹加入工作区（已在就只切过去），侧栏切到文件树。
    pub(crate) fn open_folder(&mut self, dir: PathBuf) {
        let dir = antheia_io::canonical(&dir);
        if !dir.is_dir() {
            self.toast("不是文件夹");
            return;
        }
        let roots = &mut self.side_files.roots;
        if !roots.contains(&dir) {
            roots.push(dir.clone());
            antheia_io::index::set_roots(roots);
        }
        self.side_files.folded.retain(|f| *f != dir);
        self.sidebar = Some(Side::Files);
    }

    /// 从工作区移除（不碰磁盘）；固定的也一并取消固定。
    pub(crate) fn remove_folder(&mut self, dir: &Path) {
        self.side_files.roots.retain(|r| r != dir);
        antheia_io::index::set_roots(&self.side_files.roots);
        let key = dir.to_string_lossy();
        let before = self.settings.pinned_folders.len();
        self.settings.pinned_folders.retain(|p| *p != key);
        if before != self.settings.pinned_folders.len() {
            self.save_settings();
        }
    }

    pub(crate) fn is_pinned(&self, dir: &Path) -> bool {
        let key = dir.to_string_lossy();
        self.settings.pinned_folders.iter().any(|p| *p == key)
    }

    /// 固定 / 取消固定。
    pub(crate) fn toggle_pin(&mut self, dir: &Path) {
        let key = dir.to_string_lossy().into_owned();
        let pins = &mut self.settings.pinned_folders;
        match pins.iter().position(|p| *p == key) {
            Some(i) => {
                pins.remove(i);
            }
            None => pins.push(key),
        }
        self.save_settings();
    }

    /// 启动时载入固定的文件夹（已不存在的跳过，但保留设置）。
    pub(crate) fn load_pinned_folders(&mut self) {
        let dirs: Vec<PathBuf> = self.settings.pinned_folders.iter().map(PathBuf::from).filter(|d| d.is_dir()).collect();
        for d in dirs {
            if !self.side_files.roots.contains(&d) {
                self.side_files.roots.push(d);
            }
        }
        antheia_io::index::set_roots(&self.side_files.roots);
    }

    /// 打开的文件在固定文件夹里：侧栏（显示着时）切到文件树，并展开到它所在的目录。
    pub(crate) fn reveal_in_folders(&mut self, path: &Path) {
        let Some(root) = self.side_files.roots.iter().find(|r| path.starts_with(r)).cloned() else { return };
        if !self.is_pinned(&root) {
            return;
        }
        self.side_files.folded.retain(|f| !(f.starts_with(&root) && path.starts_with(f)));
        if self.sidebar.is_some() {
            self.sidebar = Some(Side::Files);
        }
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
