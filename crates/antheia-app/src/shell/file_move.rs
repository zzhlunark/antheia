//! 移动文件：移到关联的文件夹或别处。目标已有同名文件时不覆盖，先问是否「保留两者」。
//! 移动或改名后，已打开的标签、历史版本、文件监视与最近列表都跟着新路径走。

use std::path::{Path, PathBuf};

use cpui::{FileDialog, Ui};

use super::Workbench;
use super::confirm::Confirm;
use super::tabs::Pending;

/// 移动的目标路径。已在该文件夹时为 `Ok(None)`；目标已有同名文件时为 `Err(目标)`。
pub(crate) fn move_target(from: &Path, dir: &Path) -> Result<Option<PathBuf>, PathBuf> {
    let Some(name) = from.file_name() else { return Ok(None) };
    if from.parent() == Some(dir) {
        return Ok(None);
    }
    let to = dir.join(name);
    if to.exists() { Err(to) } else { Ok(Some(to)) }
}

/// 「保留两者」时的新名字：名字后加 2、3…，直到不重名。
pub(crate) fn keep_both(to: &Path) -> PathBuf {
    let stem = to.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = to.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..)
        .map(|n| to.with_file_name(format!("{stem} {n}{ext}")))
        .find(|p| !p.exists())
        .unwrap_or_else(|| to.to_path_buf())
}

/// 把文件挪过去，绝不覆盖：目标已存在就报错。跨磁盘时先复制再删原文件。
pub(crate) fn move_no_clobber(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        return Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "目标位置已有同名文件"));
    }
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices && from.is_file() => {
            // 跨磁盘：create_new 保证复制时也不会覆盖。
            let mut src = std::fs::File::open(from)?;
            let mut dst = std::fs::OpenOptions::new().write(true).create_new(true).open(to)?;
            std::io::copy(&mut src, &mut dst)?;
            dst.sync_all()?;
            drop(dst);
            std::fs::remove_file(from)
        }
        Err(e) => Err(e),
    }
}

impl Workbench {
    /// 把 `path` 移到文件夹 `dir`；同名时先问。
    pub(crate) fn move_file(&mut self, path: PathBuf, dir: PathBuf) {
        match move_target(&path, &dir) {
            Ok(None) => self.toast("文件已在这个文件夹里"),
            Ok(Some(to)) => self.finish_move(&path, &to),
            Err(to) => {
                let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let mut c = Confirm::new(
                    &format!("「{name}」已存在"),
                    "目标文件夹里已有同名文件，不会覆盖它。可以换个名字保留两者。",
                    "保留两者",
                    move |w, _| {
                        let to = keep_both(&to);
                        w.finish_move(&path, &to);
                    },
                );
                c.detail = Some(antheia_io::display_path(&dir));
                self.ask(c);
            }
        }
    }

    fn finish_move(&mut self, from: &Path, to: &Path) {
        match move_no_clobber(from, to) {
            Ok(()) => {
                self.moved(from, to);
                let dir = to.parent().map(|d| d.file_name().unwrap_or(d.as_os_str()).to_string_lossy().into_owned());
                self.toast(format!("已移到「{}」", dir.unwrap_or_default()));
            }
            Err(e) => self.toast(format!("无法移动：{e}")),
        }
    }

    /// 文件已经从 `from` 挪到 `to`（改名或移动）：标签、历史版本、最近列表跟上。
    pub(crate) fn moved(&mut self, from: &Path, to: &Path) {
        self.side_files.invalidate();
        let post = self.post();
        crate::history::moved(from, to, move |error| post(super::Job::Toast(error)));
        self.retarget_tabs(from, Some(to));
        let old = antheia_io::plain_path(from).to_string_lossy().into_owned();
        let new = antheia_io::plain_path(to).to_string_lossy().into_owned();
        for r in &mut self.settings.recent {
            if r.path == old {
                r.path = new.clone();
            }
        }
        self.reveal_in_folders(to);
        self.save_settings();
    }

    /// 命令面板里作用于当前文件的命令：重命名、移动到…、在文件管理器中显示。
    pub(crate) fn current_file_cmd(&mut self, cmd: super::Cmd, ui: &mut Ui<'_>) {
        let Some(path) = self.editor().path.clone() else {
            return self.toast("文档还没有保存");
        };
        match cmd {
            super::Cmd::RenameFile => self.start_rename(path, true),
            super::Cmd::MoveFile => {
                // 菜单开在标题栏文件名下面。
                let (w, _) = ui.window_size();
                self.open_move_menu(path, ((w / 2.0 - 90.0).max(6.0), 40.0));
            }
            _ => crate::platform::reveal(&path),
        }
    }

    /// 「移动到…」里的「其他位置…」：系统选文件夹对话框。
    pub(crate) fn choose_move_dir(&mut self, ui: &mut Ui<'_>, path: PathBuf) {
        let mut d = FileDialog::open_folder().title("移动到");
        if let Some(dir) = path.parent() {
            d = d.directory(dir.to_path_buf());
        }
        self.dialog(ui, Pending::MoveTo(path), d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("antheia-move-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("dst")).unwrap();
        d
    }

    #[test]
    fn move_refuses_to_overwrite_existing_file() {
        let d = temp("clobber");
        let (from, other) = (d.join("a.md"), d.join("dst").join("a.md"));
        std::fs::write(&from, "新").unwrap();
        std::fs::write(&other, "旧").unwrap();
        assert_eq!(move_target(&from, &d.join("dst")), Err(other.clone()));
        assert!(move_no_clobber(&from, &other).is_err());
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "旧");
        assert!(from.exists());
        // 保留两者：换名挪过去。
        let both = keep_both(&other);
        assert_eq!(both, d.join("dst").join("a 2.md"));
        move_no_clobber(&from, &both).unwrap();
        assert_eq!(std::fs::read_to_string(&both).unwrap(), "新");
        assert!(!from.exists());
        // 已在目标文件夹里：不动。
        assert_eq!(move_target(&both, &d.join("dst")), Ok(None));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn rename_refuses_to_overwrite_existing_file() {
        let d = temp("rename");
        let (a, b) = (d.join("a.md"), d.join("b.md"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        assert!(super::super::file_ops::rename_target(&a, "b").is_err());
        assert!(super::super::file_ops::rename_target(&a, "b.md").is_err());
        assert_eq!(super::super::file_ops::rename_target(&a, "c"), Ok(Some(d.join("c.md"))));
        assert_eq!(super::super::file_ops::rename_target(&a, "a.md"), Ok(None));
        let _ = std::fs::remove_dir_all(&d);
    }
}
