//! 标签页与文件：新建、打开、保存（保留原编码与换行）、另存为、关闭（未保存时询问）。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use antheia_io::{Encoding, Eol};
use antheia_view::DocEditor;
use cpui::{FileDialog, FileDialogOutcome, Ui};

use super::confirm::{Choice, Confirm};
use super::{Tab, Workbench};
use crate::session;

/// 等系统文件对话框返回的用途。
#[derive(Clone, Debug)]
pub(crate) enum Pending {
    Open,
    Folder,
    SaveAs(u64),
    NewFileDir,
    MoveTo(PathBuf),
    Image,
    Export { pdf: bool },
    CardPng,
    SheetPng,
    CardImage,
}

const DIALOG: &str = "antheia-file-dialog";

impl Workbench {
    fn push_tab(
        &mut self,
        text: &str,
        path: Option<PathBuf>,
        encoding: Encoding,
        eol: Eol,
        mode: super::view_mode::ViewMode,
    ) {
        let mut editor = DocEditor::new(text, path);
        self.configure(&mut editor);
        let watcher = editor
            .path
            .as_deref()
            .and_then(|p| antheia_io::FileWatcher::watch(p).ok());
        let seen_gen = editor.engine.buffer().generation();
        let id = self.alloc_id();
        self.tabs.push(Tab {
            editor,
            mode,
            encoding,
            eol,
            preview: None,
            base: text.to_string(),
            watcher,
            slot: None,
            draft_snapshot: None,
            id,
            seen_gen,
            autosave_at: None,
        });
        self.activate_tab(self.tabs.len() - 1);
    }

    /// 新建空白标签。
    pub(crate) fn new_tab(&mut self) {
        let mode = super::view_mode::ViewMode::from_key(&self.settings.view_mode);
        self.push_tab("", None, Encoding::Utf8, Eol::default(), mode);
    }

    /// 打开 `path`；已打开时切过去。
    pub(crate) fn open_path(&mut self, path: PathBuf) {
        let path = antheia_io::canonical(&path);
        self.reveal_in_folders(&path);
        if let Some(i) = self
            .tabs
            .iter()
            .position(|t| t.editor.path.as_deref() == Some(path.as_path()))
        {
            self.activate_tab(i);
            return;
        }
        let plain_path = antheia_io::plain_path(&path);
        let recent_path = plain_path.to_string_lossy();
        let remembered_mode = self
            .settings
            .recent
            .iter()
            .find(|recent| recent.path == recent_path)
            .and_then(|recent| recent.view_mode)
            .and_then(super::view_mode::ViewMode::from_code);
        match antheia_io::read_text(&path) {
            Ok((text, encoding, eol)) => {
                // 当前是未改动的白纸时直接替换它。
                let blank = self.tabs.len() == 1 && {
                    let e = &self.tabs[0].editor;
                    e.path.is_none() && !e.dirty() && e.engine.buffer().len() == 0
                };
                if blank {
                    self.tabs.clear();
                }
                let mode = remembered_mode.unwrap_or_else(|| {
                    super::view_mode::ViewMode::from_key(&self.settings.view_mode)
                });
                self.push_tab(
                    &text.replace("\r\n", "\n"),
                    Some(path.clone()),
                    encoding,
                    eol,
                    mode,
                );
                session::touch_recent(&mut self.settings, &path, self.mode.code());
                self.save_settings();
            }
            Err(err) => self.toast(format!("打开失败：{err}")),
        }
    }

    /// 弹一个系统文件对话框；同一时间只弹一个。
    pub(crate) fn dialog(&mut self, ui: &mut Ui<'_>, what: Pending, dialog: FileDialog) {
        if !self.dialogs.is_empty() {
            return;
        }
        self.dialogs.push(what);
        ui.show_file_dialog(DIALOG, dialog);
    }

    /// 对话框关了：按当初的用途处理选中的路径。
    pub(crate) fn dialog_results(&mut self, ui: &mut Ui<'_>) {
        let Some(paths) = completed_dialog_paths(ui.file_dialog_outcome(DIALOG)) else {
            return;
        };
        let Some(what) = self.dialogs.pop() else {
            return;
        };
        let Some(paths) = paths else { return };
        match what {
            Pending::Open => {
                for p in paths {
                    self.open_path(p);
                }
            }
            Pending::Folder => {
                for p in paths {
                    self.associate_folder(p);
                }
            }
            Pending::SaveAs(id) => {
                if let (Some(path), Some(i)) =
                    (paths.first(), self.tabs.iter().position(|t| t.id == id))
                    && self.write_tab(i, path)
                {
                    if let Some(dir) = path.parent() {
                        self.settings.last_save_dir = dir.to_string_lossy().into_owned();
                        self.save_settings();
                    }
                    self.toast("已保存");
                }
            }
            Pending::MoveTo(file) => {
                if let Some(dir) = paths.first() {
                    self.move_file(file, dir.clone());
                }
            }
            Pending::NewFileDir => {
                if let Some(dir) = paths.first() {
                    self.settings.new_file_dir = dir.to_string_lossy().into_owned();
                    self.save_settings();
                }
            }
            Pending::Image => {
                for p in paths.iter().filter(|p| super::paste::is_image(p)) {
                    self.insert_image_file(p);
                }
            }
            Pending::CardPng => self.card_export(paths.first().cloned()),
            Pending::SheetPng => {
                if let Some(p) = paths.first() {
                    self.sheet_export(Some(p.clone()));
                }
            }
            Pending::CardImage => {
                if let Some(p) = paths.first() {
                    self.card_set_image(p);
                }
            }
            Pending::Export { pdf } => {
                if let Some(target) = paths.first() {
                    self.export_to(pdf, target.clone());
                }
            }
        }
    }

    /// 弹出「打开」对话框。
    pub(crate) fn choose_files(&mut self, ui: &mut Ui<'_>) {
        let dir = self
            .editor()
            .path
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(home);
        let d = FileDialog::open_files()
            .title("打开")
            .directory(dir)
            .filter("Markdown", &["md", "markdown", "mdown", "txt"])
            .filter("所有文件", &["*"]);
        self.dialog(ui, Pending::Open, d);
    }

    /// 保存当前标签；没有路径时弹保存对话框（目录、文件名预先填好）。
    pub(crate) fn save(&mut self, ui: &mut Ui<'_>) {
        let i = self.active;
        let Some(path) = self.tabs[i].editor.path.clone() else {
            return self.save_new(ui, "保存");
        };
        self.write_tab(i, &path);
    }

    pub(crate) fn write_tab(&mut self, i: usize, path: &Path) -> bool {
        let tab = &self.tabs[i];
        let saved = tab.editor.text();
        let text = tab.eol.apply(&saved);
        let same_file =
            tab.editor.path.as_deref().is_some_and(|current| {
                antheia_io::canonical(current) == antheia_io::canonical(path)
            });
        let encoding = if !same_file && tab.encoding == Encoding::Unknown {
            Encoding::Utf8
        } else {
            tab.encoding
        };
        let result = if same_file {
            antheia_io::write_atomic_encoded_if_unchanged(path, &text, encoding, &tab.base, tab.eol)
                .map_err(|error| error.to_string())
        } else {
            antheia_io::write_atomic_encoded(path, &text, encoding)
                .map_err(|error| error.to_string())
        };
        match result {
            Ok(()) => {
                let tab = &mut self.tabs[i];
                if tab.watcher.as_ref().is_none_or(|w| w.path() != path) {
                    tab.watcher = antheia_io::FileWatcher::watch(path).ok();
                }
                tab.base = saved;
                tab.encoding = encoding;
                super::recovery::clear_recovery_slot(tab);
                tab.editor.path = Some(path.to_path_buf());
                tab.editor.engine.set_doc_path(Some(path.to_path_buf()));
                tab.editor.mark_saved();
                if !same_file {
                    self.side_files.invalidate();
                }
                let mode = self.tabs[i].mode.code();
                session::touch_recent(&mut self.settings, path, mode);
                self.save_settings();
                let post = self.post();
                crate::history::record(path, self.tabs[i].base.clone(), move |error| {
                    post(super::Job::Toast(error))
                });
                true
            }
            Err(err) => {
                self.toast(format!("保存失败：{err}"));
                false
            }
        }
    }

    /// 另存为。
    pub(crate) fn save_as(&mut self, ui: &mut Ui<'_>) {
        let tab = &self.tabs[self.active];
        let current = tab.editor.path.clone();
        if current.is_none() {
            return self.save_new(ui, "另存为");
        }
        let dir = current
            .as_ref()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(home);
        let name = current
            .as_ref()
            .and_then(|p| p.file_name())
            .map_or("未命名.md".into(), |n| n.to_string_lossy().into_owned());
        let d = FileDialog::save_file()
            .title("另存为")
            .directory(dir)
            .file_name(name)
            .filter("Markdown", &["md"]);
        self.dialog(ui, Pending::SaveAs(tab.id), d);
    }

    /// 关闭第 `i` 个标签；未保存时先问。
    pub(crate) fn close_tab(&mut self, i: usize) {
        if !self.tabs[i].editor.dirty() {
            return self.remove_tab(i);
        }
        let name = self.tab_name(i);
        let id = self.tabs[i].id;
        let c = Confirm::choices(
            &format!("「{name}」还没有保存"),
            "关闭后改动会丢失。",
            &["保存", "不保存"],
            move |w, choice, _| {
                let Some(i) = w.tabs.iter().position(|t| t.id == id) else {
                    return;
                };
                match choice {
                    Choice::Button(0) => {
                        if let Some(path) = w.tabs[i].editor.path.clone() {
                            if w.write_tab(i, &path) {
                                w.remove_tab(i);
                            }
                        } else {
                            w.activate_tab(i);
                            w.toast("未命名的文档请先另存为");
                        }
                    }
                    Choice::Button(_) => w.remove_tab(i),
                    Choice::Cancel => {}
                }
            },
        );
        self.ask(c);
    }

    pub(crate) fn remove_tab(&mut self, i: usize) {
        if i >= self.tabs.len() {
            return;
        }
        let active_id = (i != self.active).then(|| self.tabs[self.active].id);
        let tab = self.tabs.remove(i);
        if let Some(slot) = tab.slot {
            crate::session::clear_recovery(&slot);
        }
        if self.tabs.is_empty() {
            self.new_tab();
        }
        let active = active_id
            .and_then(|id| self.tabs.iter().position(|tab| tab.id == id))
            .unwrap_or_else(|| i.min(self.tabs.len() - 1));
        self.activate_tab(active);
    }

    /// 按稳定 ID 移动标签，保留活动编辑器和分栏预览的状态。
    pub(crate) fn reorder_tab(&mut self, id: u64, to: usize) {
        let Some(from) = self.tabs.iter().position(|tab| tab.id == id) else {
            return;
        };
        if from == to || to >= self.tabs.len() {
            return;
        }
        if from < to {
            self.tabs[from..=to].rotate_left(1);
        } else {
            self.tabs[to..=from].rotate_right(1);
        }
        self.active = super::tabbar::index_after_move(self.active, from, to);
    }

    /// 关窗前：有未保存的标签就问一次。返回是否允许直接关闭。
    pub(crate) fn request_close_window(&mut self) -> bool {
        let dirty: Vec<usize> = (0..self.tabs.len())
            .filter(|&i| self.tabs[i].editor.dirty())
            .collect();
        if dirty.is_empty() {
            self.save_settings();
            crate::history::flush();
            #[cfg(windows)]
            return self.start_staged_update();
            #[cfg(not(windows))]
            return true;
        }
        let c = Confirm::choices(
            &format!("有 {} 个文档还没有保存", dirty.len()),
            "关闭后改动会丢失。",
            &["全部保存", "不保存"],
            move |w, choice, _| match choice {
                Choice::Button(0) => {
                    for i in 0..w.tabs.len() {
                        if w.tabs[i].editor.dirty()
                            && let Some(path) = w.tabs[i].editor.path.clone()
                        {
                            w.write_tab(i, &path);
                        }
                    }
                    if w.tabs.iter().all(|t| !t.editor.dirty()) {
                        w.save_settings();
                        crate::history::flush();
                        #[cfg(windows)]
                        {
                            w.closing = w.start_staged_update();
                        }
                        #[cfg(not(windows))]
                        {
                            w.closing = true;
                        }
                    } else {
                        w.toast("未命名的文档请先另存为");
                    }
                }
                Choice::Button(_) => {
                    for t in &mut w.tabs {
                        super::recovery::clear_recovery_slot(t);
                    }
                    w.save_settings();
                    crate::history::flush();
                    #[cfg(windows)]
                    {
                        w.closing = w.start_staged_update();
                    }
                    #[cfg(not(windows))]
                    {
                        w.closing = true;
                    }
                }
                Choice::Cancel => {
                    #[cfg(windows)]
                    w.update_restart_cancelled();
                }
            },
        );
        self.ask(c);
        false
    }

    /// 标签显示名。
    pub(crate) fn tab_name(&self, i: usize) -> String {
        self.tabs[i]
            .editor
            .path
            .as_ref()
            .map_or("未命名".into(), |p| {
                session::display_file_name(p, self.settings.show_file_extensions)
            })
    }

    pub(crate) fn window_title(&self) -> String {
        format!("{} — Antheia", self.tab_name(self.active))
    }

    /// 自动保存：设置打开且文档有路径时，停止输入一段时间后写盘（按原编码）。
    pub(crate) fn schedule_autosave(&mut self, i: usize) {
        let e = &self.tabs[i].editor;
        if !self.settings.autosave || e.path.is_none() || !e.dirty() {
            return;
        }
        let delay = Duration::from_millis(self.settings.autosave_ms.max(500));
        self.tabs[i].autosave_at = Some(Instant::now() + delay);
    }
}

/// 返回已结束对话框的路径；取消和不可用也算结束，避免残留 pending 状态阻塞下一次打开。
fn completed_dialog_paths(outcome: Option<FileDialogOutcome<'_>>) -> Option<Option<Vec<PathBuf>>> {
    match outcome {
        None => None,
        Some(FileDialogOutcome::Chosen(paths)) => Some(Some(paths.to_vec())),
        Some(FileDialogOutcome::Cancelled | FileDialogOutcome::Unavailable) | Some(_) => Some(None),
    }
}

#[cfg(test)]
mod tests {
    use super::completed_dialog_paths;
    use cpui::FileDialogOutcome;
    use std::path::PathBuf;

    #[test]
    fn cancelled_file_dialog_is_completed_without_paths() {
        assert_eq!(
            completed_dialog_paths(Some(FileDialogOutcome::Cancelled)),
            Some(None)
        );
        assert_eq!(
            completed_dialog_paths(Some(FileDialogOutcome::Unavailable)),
            Some(None)
        );
    }

    #[test]
    fn pending_file_dialog_waits_and_chosen_paths_are_copied() {
        assert_eq!(completed_dialog_paths(None), None);
        let paths = [PathBuf::from("a.md"), PathBuf::from("b.md")];
        assert_eq!(
            completed_dialog_paths(Some(FileDialogOutcome::Chosen(&paths))),
            Some(Some(paths.to_vec()))
        );
    }
}

pub(crate) fn home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}
