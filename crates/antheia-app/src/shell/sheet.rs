//! 导出图片：选项弹层的状态、后台出图、保存与复制。弹层的样子在 `sheet_panel.rs`。
//!
//! 预览只画第一张（长图只画开头一截），设定停止变化 120 毫秒后才动手。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpui::{Bitmap, FileDialog, Ui};

use super::tabs::Pending;
use super::{Job as Post, Workbench};
use crate::sheet::{self, SheetPrefs};

const DEBOUNCE: Duration = Duration::from_millis(120);
/// 预览框的逻辑尺寸。
pub(crate) const PREVIEW_W: f32 = 300.0;
pub(crate) const PREVIEW_H: f32 = 440.0;

/// 后台预览交回来的：轮次、第一张图、总张数。
type Preview = (u64, Result<(sheet::Output, usize), String>);

pub(crate) struct SheetDialog {
    pub prefs: SheetPrefs,
    /// 只导出选区。
    pub only_selection: bool,
    pub has_selection: bool,
    pub preview: Option<Bitmap>,
    /// 预览出错时的说明。
    pub error: Option<String>,
    /// 共几张（预览算出来的）。
    pub count: usize,
    /// 正在保存或复制。
    pub exporting: Arc<AtomicBool>,
    due: Option<Instant>,
    last: Option<(SheetPrefs, bool)>,
    round: u64,
    busy: bool,
    slot: Arc<Mutex<Option<Preview>>>,
}

impl Workbench {
    /// 打开导出图片：有选区时默认只导出选区。
    pub(crate) fn open_sheet(&mut self) {
        let has_selection = self.editor().has_selection();
        self.menu = None;
        self.sheet = Some(Box::new(SheetDialog {
            prefs: self.settings.image_export,
            only_selection: has_selection,
            has_selection,
            preview: None,
            error: None,
            count: 0,
            exporting: Default::default(),
            due: None,
            last: None,
            round: 0,
            busy: false,
            slot: Default::default(),
        }));
    }

    pub(crate) fn close_sheet(&mut self) {
        if let Some(d) = self.sheet.take()
            && self.settings.image_export != d.prefs
        {
            self.settings.image_export = d.prefs;
            self.save_settings();
        }
        self.focus_editor();
    }

    /// 按选择组一次出图。
    fn sheet_job(&self, prefs: SheetPrefs, only_selection: bool) -> sheet::Job {
        let e = self.editor();
        let text = e.text();
        let (range, _) = e.selected();
        let source = sheet::source_of(&text, range, only_selection).to_string();
        let theme = match prefs.theme {
            1 => crate::theme_bridge::load_theme_for_settings(&crate::session::Settings {
                dark_theme: false,
                ..self.settings.clone()
            }),
            2 => crate::theme_bridge::load_theme_for_settings(&crate::session::Settings {
                dark_theme: true,
                ..self.settings.clone()
            }),
            _ => self.theme.clone(),
        };
        sheet::Job {
            source,
            path: e.path.clone(),
            theme,
            fonts: self.fonts.clone(),
            font_size: e.base,
            rule: self.settings.divider(),
            geometry: prefs.geometry(e.column()),
        }
    }

    /// 每帧：收预览，到点就重画预览。
    pub(crate) fn sheet_tick(&mut self, ui: &mut Ui<'_>) {
        let sf = ui.scale_factor();
        let waker = self.waker.clone();
        let Some(d) = self.sheet.as_mut() else { return };
        if let Some((round, r)) = d.slot.lock().unwrap().take() {
            d.busy = false;
            if round == d.round {
                match r {
                    Ok((o, n)) => {
                        d.preview = Bitmap::from_rgba(o.width, o.height, o.rgba);
                        d.count = n;
                        d.error = None;
                    }
                    Err(e) => d.error = Some(e),
                }
            }
        }
        let now = Instant::now();
        let wanted = (d.prefs, d.only_selection);
        if d.last != Some(wanted) {
            d.last = Some(wanted);
            d.due = Some(if d.round == 0 { now } else { now + DEBOUNCE });
        }
        let Some(due) = d.due else { return };
        if now < due {
            ui.request_repaint_after(due - now);
            return;
        }
        if d.busy {
            return;
        }
        d.due = None;
        d.busy = true;
        d.round += 1;
        let (round, slot) = (d.round, d.slot.clone());
        let job = self.sheet_job(wanted.0, wanted.1);
        // 预览缩小着画：倍率取「框 / 图」再乘屏幕倍率；张数仍按真实倍率算。
        let full = job.geometry;
        let fit_h = full.page.map_or(f32::INFINITY, |p| PREVIEW_H / p.0);
        let k = (PREVIEW_W / full.width).min(fit_h).min(1.0);
        let only = sheet::First { scale: Some(k * sf), max_h: if full.page.is_some() { f32::MAX } else { PREVIEW_H / k } };
        std::thread::spawn(move || {
            let mut first = None;
            let r = sheet::render(job, Some(only), |_, _, o| {
                first = Some(o);
                Ok(())
            });
            let out = r.and_then(|n| first.map(|o| (o, n)).ok_or_else(|| "没有内容".to_string()));
            *slot.lock().unwrap() = Some((round, out));
            if let Some(w) = waker {
                w.wake();
            }
        });
    }

    /// 出图并保存到 `target`（多张时自动编号），`None` 时复制第一张到剪贴板。
    pub(crate) fn sheet_export(&mut self, target: Option<PathBuf>) {
        let (prefs, only, flag) = match self.sheet.as_ref() {
            Some(d) => (d.prefs, d.only_selection, Some(d.exporting.clone())),
            None => (self.settings.image_export, false, None),
        };
        if flag.as_ref().is_some_and(|f| f.swap(true, Ordering::SeqCst)) {
            return;
        }
        let job = self.sheet_job(prefs, only);
        let post = self.post();
        std::thread::spawn(move || {
            let msg = export(job, target, &post);
            if let Some(f) = flag {
                f.store(false, Ordering::SeqCst);
            }
            if let Some(m) = msg {
                post(Post::Toast(m));
            }
        });
    }

    /// 「保存 PNG」：先选位置。
    pub(crate) fn sheet_save_dialog(&mut self, ui: &mut Ui<'_>) {
        let e = self.editor();
        let dir = e.path.as_ref().and_then(|p| p.parent()).map_or_else(super::tabs::home, |p| p.to_path_buf());
        let stem = e.path.as_ref().and_then(|p| p.file_stem()).map_or("untitled".to_string(), |s| s.to_string_lossy().into_owned());
        let d = FileDialog::save_file().title("导出为图片").directory(dir).file_name(format!("{stem}.png")).filter("PNG", &["png"]);
        self.dialog(ui, Pending::SheetPng, d);
    }

    /// 后台交回的 PNG 放进剪贴板。
    pub(crate) fn copy_png(&mut self, ui: &mut Ui<'_>, png: Vec<u8>, done: String) {
        match cpui::ClipboardImage::from_png(png) {
            Some(img) => {
                ui.copy_image(img);
                self.toast(done);
            }
            None => self.toast("复制失败"),
        }
    }
}

/// 后台出图；保存时逐张写盘，复制时只交回第一张。返回要提示的话（复制的提示随图一起交回）。
fn export(job: sheet::Job, target: Option<PathBuf>, post: &dyn Fn(Post)) -> Option<String> {
    let mut written = Vec::new();
    let mut first: Option<Vec<u8>> = None;
    let mut names = Vec::new();
    // 复制只画第一张。
    let only = target.is_none().then_some(sheet::First { scale: None, max_h: f32::MAX });
    let r = sheet::render(job, only, |i, n, o| {
        let png = sheet::encode_png(&o)?;
        match &target {
            Some(path) => {
                if names.is_empty() {
                    names = sheet::file_names(path, n);
                }
                std::fs::write(&names[i], png).map_err(|e| e.to_string())?;
                written.push(names[i].clone());
            }
            None => first = Some(png),
        }
        Ok(())
    });
    match (r, target) {
        (Err(e), _) => Some(format!("导出失败：{e}")),
        (Ok(n), Some(_)) if n > 1 => Some(format!("已保存 {n} 张图片到 {}", written[0].parent().map_or(String::new(), |p| p.display().to_string()))),
        (Ok(_), Some(_)) => Some(format!("已保存到 {}", written[0].display())),
        (Ok(n), None) => {
            let done = if n > 1 { format!("已复制第 1 张（共 {n} 张，完整的请用「保存 PNG」）") } else { "已复制图片".into() };
            post(Post::CopyPng(first?, done));
            None
        }
    }
}
