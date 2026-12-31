//! 保存新文件：对话框预先选好目录（侧栏所在的关联文件夹 → 上次保存的位置 → 设置里的
//! 「新文件位置」），文件名取第一个标题。从不悄悄保存。

use std::path::{Path, PathBuf};

use cpui::{FileDialog, Ui};

use super::Workbench;
use super::tabs::Pending;

/// 「新文件位置」没设置时用的子目录（放在系统的文档目录下）。
pub(crate) const DEFAULT_SUBDIR: &str = "Antheia";
/// 文件名最多保留多少个字符（不含扩展名）。
const NAME_MAX: usize = 60;

/// 新文件保存对话框的起始目录：侧栏所在的关联文件夹，否则上次保存的位置，否则设置值
/// （空串为「文档/Antheia」）。返回目录与它是否来自设置（来自设置时按需创建）。
pub(crate) fn pick_save_dir(
    sidebar: Option<&Path>,
    last: Option<&Path>,
    setting: &str,
    documents: &Path,
    is_dir: impl Fn(&Path) -> bool,
) -> (PathBuf, bool) {
    if let Some(d) = sidebar.filter(|d| is_dir(d)) {
        return (d.to_path_buf(), false);
    }
    if let Some(d) = last.filter(|d| is_dir(d)) {
        return (d.to_path_buf(), false);
    }
    (new_file_dir(setting, documents), true)
}

/// 设置里的「新文件位置」，空串为「文档/Antheia」。
pub(crate) fn new_file_dir(setting: &str, documents: &Path) -> PathBuf {
    match setting.trim() {
        "" => documents.join(DEFAULT_SUBDIR),
        s => PathBuf::from(s),
    }
}

/// 从正文的第一个标题取文件名（不含扩展名）：去掉标记和文件名里不能用的字符，
/// 太长截断；没有标题或清理后为空时为「未命名」。
pub(crate) fn name_from_heading(text: &str) -> String {
    let mut fence = false;
    for line in text.lines() {
        let l = line.trim_start();
        if l.starts_with("```") || l.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        let hashes = l.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && l[hashes..].starts_with([' ', '\t']) {
            let name = sanitize(l[hashes..].trim().trim_end_matches('#'));
            if !name.is_empty() {
                return name;
            }
        }
    }
    "未命名".into()
}

/// 清理成合法的文件名：去掉 Markdown 标记、非法字符与控制字符，合并空白，去掉首尾的点和空格，
/// 避开 Windows 保留名。
pub(crate) fn sanitize(raw: &str) -> String {
    let mut out = String::new();
    for c in raw.chars() {
        let c = match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '`' | '[' | ']' | '#' => ' ',
            c if c.is_control() => ' ',
            c => c,
        };
        if c == ' ' && (out.is_empty() || out.ends_with(' ')) {
            continue;
        }
        out.push(c);
    }
    // 只去掉成对包着文字的强调标记，词里的下划线保留。
    let mut name: String = out.trim().to_string();
    for m in ["**", "__", "~~", "==", "*", "_"] {
        if name.len() > 2 * m.len() && name.starts_with(m) && name.ends_with(m) {
            name = name[m.len()..name.len() - m.len()].to_string();
        }
    }
    let name: String = name.chars().take(NAME_MAX).collect();
    let name = name.trim_matches(|c: char| c == '.' || c == ' ').to_string();
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.as_bytes()[3].is_ascii_digit());
    if reserved { format!("{name}_") } else { name }
}

impl Workbench {
    /// 侧栏「文件夹」页当前所在的关联文件夹：最近点过的那组；只关联了一个时就是它。
    pub(crate) fn sidebar_folder(&self) -> Option<PathBuf> {
        if self.sidebar != Some(super::Side::Files) {
            return None;
        }
        let roots = &self.side_files.roots;
        self.side_files.focus_root.clone().filter(|r| roots.contains(r)).or_else(|| (roots.len() == 1).then(|| roots[0].clone()))
    }

    /// 未命名文档按 Ctrl+S：弹保存对话框，目录与文件名都预先填好。
    pub(crate) fn save_new(&mut self, ui: &mut Ui<'_>, title: &str) {
        let tab = &self.tabs[self.active];
        let docs = crate::platform::documents_dir();
        let last = Some(PathBuf::from(&self.settings.last_save_dir)).filter(|p| !p.as_os_str().is_empty());
        let side = self.sidebar_folder();
        let (dir, from_setting) = pick_save_dir(side.as_deref(), last.as_deref(), &self.settings.new_file_dir, &docs, Path::is_dir);
        if from_setting {
            // 默认位置第一次用到时才建。
            let _ = std::fs::create_dir_all(&dir);
        }
        let name = format!("{}.md", name_from_heading(&tab.editor.text()));
        let d = FileDialog::save_file().title(title).directory(dir).file_name(name).filter("Markdown", &["md"]);
        let id = tab.id;
        self.dialog(ui, Pending::SaveAs(id), d);
    }

    /// 设置里「新文件位置」的「选择…」。
    pub(crate) fn choose_new_file_dir(&mut self, ui: &mut Ui<'_>) {
        let current = new_file_dir(&self.settings.new_file_dir, &crate::platform::documents_dir());
        let d = FileDialog::open_folder().title("新文件位置").directory(current);
        self.dialog(ui, Pending::NewFileDir, d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_dir_prefers_sidebar_then_last_then_setting() {
        let docs = Path::new("/home/u/Documents");
        let (side, last) = (Path::new("/w/notes"), Path::new("/w/last"));
        let all = |_: &Path| true;
        assert_eq!(pick_save_dir(Some(side), Some(last), "", docs, all), (side.to_path_buf(), false));
        assert_eq!(pick_save_dir(None, Some(last), "", docs, all), (last.to_path_buf(), false));
        assert_eq!(pick_save_dir(None, None, "", docs, all), (docs.join("Antheia"), true));
        assert_eq!(pick_save_dir(None, None, " /x/new ", docs, all), (PathBuf::from("/x/new"), true));
        // 不存在的目录跳过。
        let only_last = |p: &Path| p == last;
        assert_eq!(pick_save_dir(Some(side), Some(last), "", docs, only_last), (last.to_path_buf(), false));
        let none = |_: &Path| false;
        assert_eq!(pick_save_dir(Some(side), Some(last), "/x/new", docs, none), (PathBuf::from("/x/new"), true));
    }

    #[test]
    fn file_name_comes_from_first_heading_sanitized() {
        assert_eq!(name_from_heading("正文\n\n# 周报：第 3 周 #\n## 次标题"), "周报：第 3 周");
        assert_eq!(name_from_heading("# a: b"), "a b");
        assert_eq!(name_from_heading("```\n# 代码里的注释\n```\n## **重点** a/b?"), "重点 a b");
        assert_eq!(name_from_heading("#没有空格不是标题\n正文"), "未命名");
        assert_eq!(name_from_heading(""), "未命名");
        assert_eq!(name_from_heading("# ...\n# 第二个"), "第二个");
        assert_eq!(name_from_heading("# **加粗标题**"), "加粗标题");
        assert_eq!(name_from_heading("# CON"), "CON_");
        assert_eq!(name_from_heading("# snake_case_name"), "snake_case_name");
        let long = format!("# {}", "长".repeat(100));
        assert_eq!(name_from_heading(&long).chars().count(), 60);
    }
}
