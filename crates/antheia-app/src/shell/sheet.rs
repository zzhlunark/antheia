//! 导出图片面板状态、懒预览与导出工作。

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use cpui::{Bitmap, FileDialog, Response, Ui};

use super::tabs::Pending;
use super::{Job as Post, Workbench};
use crate::sheet::{self, SheetPrefs};

const DEBOUNCE: Duration = Duration::from_millis(120);
pub(crate) const PREVIEW_W: f32 = 300.0;
const PREVIEW_PADDING: f32 = 12.0;
const PREVIEW_GAP: f32 = 16.0;
pub(super) const PREVIEW_OVERSCAN: f32 = 128.0;
const PREVIEW_CACHE_BYTES: usize = 8 * 1024 * 1024;

type Tile = (PreviewRequest, Bitmap);

enum PreviewReply {
    Ready(PreviewLayout),
    Tile(Tile),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct PreviewRequest {
    page: usize,
    row: u32,
}

pub(super) struct PreviewTile {
    pub request: PreviewRequest,
    pub top: f32,
    pub height: f32,
}

struct PreviewPage {
    top: f32,
    pixels: u32,
}

pub(super) struct PreviewLayout {
    pages: Vec<PreviewPage>,
    pub height: f32,
    scale: f32,
    tile_height: u32,
}

impl PreviewLayout {
    fn new(heights: Vec<u32>, (width, tile_height): (u32, u32), logical_width: f32) -> Self {
        let scale = width as f32 / logical_width;
        let mut next = PREVIEW_PADDING;
        let pages = heights
            .into_iter()
            .map(|pixels| {
                let top = next;
                next += pixels as f32 / scale + PREVIEW_GAP;
                PreviewPage { top, pixels }
            })
            .collect();
        Self {
            pages,
            height: next - PREVIEW_GAP + PREVIEW_PADDING,
            scale,
            tile_height,
        }
    }

    fn tile(&self, request: PreviewRequest) -> PreviewTile {
        let page = &self.pages[request.page];
        let height_px = self.tile_height.min(page.pixels - request.row);
        PreviewTile {
            request,
            top: page.top + request.row as f32 / self.scale,
            height: height_px as f32 / self.scale,
        }
    }

    /// 跳过视口以前的页，只枚举屏内的图块。
    pub(super) fn visible_tiles(&self, view: Range<f32>) -> Vec<PreviewTile> {
        let first = self
            .pages
            .partition_point(|page| page.top + page.pixels as f32 / self.scale <= view.start);
        let mut tiles = Vec::new();
        for (page, area) in self
            .pages
            .iter()
            .enumerate()
            .skip(first)
            .take_while(|(_, area)| area.top < view.end)
        {
            let first_row = ((view.start - area.top).max(0.0) * self.scale) as u32;
            let first_row = first_row / self.tile_height * self.tile_height;
            for row in (first_row..area.pixels).step_by(self.tile_height as usize) {
                let tile = self.tile(PreviewRequest { page, row });
                if tile.top >= view.end {
                    break;
                }
                tiles.push(tile);
            }
        }
        tiles
    }
}

#[derive(Clone, Copy, PartialEq)]
struct PreviewSpec {
    prefs: SheetPrefs,
    only_selection: bool,
    width: f32,
    scale: f32,
    geometry: sheet::Geometry,
}

pub(crate) struct SheetDialog {
    pub prefs: SheetPrefs,
    pub only_selection: bool,
    pub has_selection: bool,
    pub error: Option<String>,
    pub count: usize,
    pub exporting: Arc<AtomicBool>,
    pub(super) scroll: Option<Response>,
    pub(super) layout: Option<PreviewLayout>,
    pub(super) tiles: Vec<Tile>,
    due: Option<Instant>,
    spec: Option<PreviewSpec>,
}

impl SheetDialog {
    pub(super) fn bitmap(&self, request: PreviewRequest) -> Option<&Bitmap> {
        self.tiles
            .iter()
            .find(|(key, _)| *key == request)
            .map(|(_, bitmap)| bitmap)
    }

    pub(super) fn trim_tiles(&mut self, near: Range<f32>) {
        let Some(layout) = &self.layout else { return };
        self.tiles.retain(|(request, _)| {
            let tile = layout.tile(*request);
            tile.top < near.end && tile.top + tile.height > near.start
        });
        let bytes = |tile: &Tile| {
            let (width, height) = tile.1.size();
            width as usize * height as usize * 4
        };
        let mut total = self.tiles.iter().map(bytes).sum::<usize>();
        while total > PREVIEW_CACHE_BYTES {
            total -= bytes(&self.tiles.remove(0));
        }
    }
}

pub(crate) struct PreviewWork {
    requests: SyncSender<PreviewRequest>,
    replies: Receiver<Result<PreviewReply, String>>,
    pending: bool,
    cancelled: Arc<AtomicBool>,
}

impl Drop for PreviewWork {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

static PREVIEW_TASK_ACTIVE: AtomicBool = AtomicBool::new(false);

struct PreviewTask {
    wake: Option<cpui::Waker>,
}

impl Drop for PreviewTask {
    fn drop(&mut self) {
        PREVIEW_TASK_ACTIVE.store(false, Ordering::Release);
        if let Some(wake) = &self.wake {
            wake.wake();
        }
    }
}

impl Workbench {
    pub(crate) fn open_sheet(&mut self) {
        let has_selection = self.editor().has_selection();
        self.menu = None;
        self.sheet_preview = None;
        self.sheet = Some(Box::new(SheetDialog {
            prefs: self.settings.image_export,
            only_selection: has_selection,
            has_selection,
            error: None,
            count: 0,
            exporting: Arc::new(AtomicBool::new(false)),
            scroll: None,
            layout: None,
            tiles: Vec::new(),
            due: None,
            spec: None,
        }));
    }

    pub(crate) fn close_sheet(&mut self) {
        if let Some(dialog) = self.sheet.take()
            && self.settings.image_export != dialog.prefs
        {
            self.settings.image_export = dialog.prefs;
            self.save_settings();
        }
        self.sheet_preview = None;
        self.focus_editor();
    }

    fn sheet_job(&self, prefs: SheetPrefs, only_selection: bool) -> sheet::Job {
        let editor = self.editor();
        let text = editor.text();
        let (range, _) = editor.selected();
        let source = sheet::source_of(&text, range, only_selection).to_owned();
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
            path: editor.path.clone(),
            theme,
            fonts: self.fonts.clone(),
            font_size: editor.base,
            rule: self.settings.divider(),
            geometry: prefs.geometry(editor.column()),
        }
    }

    pub(crate) fn sheet_tick(&mut self, ui: &mut Ui<'_>, width: f32) {
        let geometry_body_width = self.editor().column();
        let Some(dialog) = self.sheet.as_mut() else {
            return;
        };
        let scale = ui.scale_factor().clamp(1.0, 2.0);
        let spec = PreviewSpec {
            prefs: dialog.prefs,
            only_selection: dialog.only_selection,
            width,
            scale,
            geometry: dialog.prefs.geometry(geometry_body_width),
        };
        let now = Instant::now();
        if dialog.spec != Some(spec) {
            let initial = dialog.spec.is_none();
            self.sheet_preview = None;
            dialog.spec = Some(spec);
            dialog.error = None;
            dialog.count = 0;
            dialog.layout = None;
            dialog.tiles.clear();
            if let Some(response) = dialog.scroll.take() {
                ui.set_scroll_offset(&response, 0);
            }
            dialog.due = Some(if initial { now } else { now + DEBOUNCE });
        }

        if let Some(due) = dialog.due {
            if now < due {
                ui.request_repaint_after(due - now);
            } else if PREVIEW_TASK_ACTIVE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                dialog.due = None;
                let job = self.sheet_job(spec.prefs, spec.only_selection);
                self.start_sheet_preview(job, spec);
            } else {
                // 等待取消的任务退出，退出时会唤醒界面。定时请求也覆盖离屏上下文。
                ui.request_repaint_after(Duration::from_millis(100));
            }
        }

        let (Some(work), Some(dialog)) = (self.sheet_preview.as_mut(), self.sheet.as_mut()) else {
            return;
        };
        if let Ok(reply) = work.replies.try_recv() {
            work.pending = false;
            match reply {
                Ok(PreviewReply::Ready(layout)) => {
                    dialog.count = layout.pages.len();
                    dialog.layout = Some(layout);
                }
                Ok(PreviewReply::Tile(tile)) => dialog.tiles.push(tile),
                Err(error) => dialog.error = Some(error),
            }
        }
    }

    fn start_sheet_preview(&mut self, job: sheet::Job, spec: PreviewSpec) {
        let (requests, next) = sync_channel::<PreviewRequest>(1);
        let (send, replies) = sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let wake = self.waker.clone();
        self.sheet_preview = Some(Box::new(PreviewWork {
            requests,
            replies,
            pending: true,
            cancelled: cancelled.clone(),
        }));
        thread::spawn(move || {
            let task = PreviewTask { wake };
            let reply = |result| {
                if cancelled.load(Ordering::Acquire) || send.send(result).is_err() {
                    return false;
                }
                if let Some(wake) = &task.wake {
                    wake.wake();
                }
                true
            };
            // FontSystem 绑定到创建 Offscreen 的线程。
            let mut renderer =
                match sheet::PreviewRenderer::new(job, spec.scale, spec.width, cancelled.clone()) {
                    Ok(renderer) => renderer,
                    Err(error) => {
                        reply(Err(error));
                        return;
                    }
                };
            let layout =
                PreviewLayout::new(renderer.page_heights(), renderer.tile_size(), spec.width);
            if !reply(Ok(PreviewReply::Ready(layout))) {
                return;
            }
            while let Ok(request) = next.recv() {
                if cancelled.load(Ordering::Acquire) {
                    break;
                }
                let result = renderer
                    .render_tile(request.page, request.row)
                    .and_then(|output| {
                        Bitmap::from_rgba(output.width, output.height, output.rgba)
                            .map(|bitmap| PreviewReply::Tile((request, bitmap)))
                            .ok_or_else(|| "无法创建预览图片".to_owned())
                    });
                if !reply(result) {
                    break;
                }
            }
        });
    }

    pub(super) fn request_sheet_tile(&mut self, request: PreviewRequest) {
        if let Some(work) = self.sheet_preview.as_mut()
            && !work.pending
            && work.requests.try_send(request).is_ok()
        {
            work.pending = true;
        }
    }

    pub(crate) fn sheet_export(&mut self, target: Option<PathBuf>) {
        let (prefs, only, flag) = match self.sheet.as_ref() {
            Some(dialog) => (
                dialog.prefs,
                dialog.only_selection,
                Some(dialog.exporting.clone()),
            ),
            None => (self.settings.image_export, false, None),
        };
        if flag
            .as_ref()
            .is_some_and(|flag| flag.swap(true, Ordering::SeqCst))
        {
            return;
        }
        let job = self.sheet_job(prefs, only);
        let post = self.post();
        thread::spawn(move || {
            let message = export(job, target, &post);
            if let Some(flag) = flag {
                flag.store(false, Ordering::SeqCst);
            }
            if let Some(message) = message {
                post(Post::Toast(message));
            }
        });
    }

    pub(crate) fn sheet_save_dialog(&mut self, ui: &mut Ui<'_>) {
        let editor = self.editor();
        let directory = editor
            .path
            .as_ref()
            .and_then(|path| path.parent())
            .map_or_else(super::tabs::home, |path| path.to_path_buf());
        let stem = editor
            .path
            .as_ref()
            .and_then(|path| path.file_stem())
            .map_or("untitled".to_owned(), |stem| {
                stem.to_string_lossy().into_owned()
            });
        let dialog = FileDialog::save_file()
            .title("导出为图片")
            .directory(directory)
            .file_name(format!("{stem}.png"))
            .filter("PNG", &["png"]);
        self.dialog(ui, Pending::SheetPng, dialog);
    }

    pub(crate) fn copy_png(&mut self, ui: &mut Ui<'_>, png: Vec<u8>, done: String) {
        match cpui::ClipboardImage::from_png(png) {
            Some(image) => {
                ui.copy_image(image);
                self.toast(done);
            }
            None => self.toast("复制失败"),
        }
    }
}

fn export(job: sheet::Job, target: Option<PathBuf>, post: &dyn Fn(Post)) -> Option<String> {
    let mut written = Vec::new();
    let mut names = Vec::new();
    let mut first = None;
    let result = sheet::render(job, target.is_none(), |index, count, output| {
        let png = sheet::encode_png(&output)?;
        match &target {
            Some(path) => {
                if names.is_empty() {
                    names = sheet::file_names(path, count);
                }
                std::fs::write(&names[index], png).map_err(|error| error.to_string())?;
                written.push(names[index].clone());
            }
            None => first = Some(png),
        }
        Ok(())
    });
    match (result, target) {
        (Err(error), _) => Some(format!("导出失败：{error}")),
        (Ok(count), Some(_)) if count > 1 => Some(format!(
            "已保存 {count} 张图片到 {}",
            written[0]
                .parent()
                .map_or(String::new(), |path| path.display().to_string())
        )),
        (Ok(_), Some(_)) => Some(format!("已保存到 {}", written[0].display())),
        (Ok(count), None) => {
            let message = if count > 1 {
                format!("已复制第 1 张（共 {count} 张，完整内容请用「保存 PNG」）")
            } else {
                "已复制图片".into()
            };
            post(Post::CopyPng(first?, message));
            None
        }
    }
}
