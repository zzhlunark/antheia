//! 分享卡片：把选中的文字做成分享图片。这里管状态、后台出图和导出；弹层的样子在 `card_panel.rs`。
//!
//! 预览在后台线程渲染，设定停止变化 80 毫秒后才动手；导出按 1080 宽的 2 倍出 PNG。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use antheia_card::{Align, Background, Backdrop, CardSpec, FontChoice, Ratio};
use cpui::{Bitmap, FileDialog, Ui};

use super::Workbench;
use super::tabs::Pending;
use crate::session::{CardPrefs, Settings};

/// 预览去抖。
const DEBOUNCE: Duration = Duration::from_millis(80);
/// 预览框的逻辑尺寸。
pub(crate) const PREVIEW_W: f32 = 360.0;
pub(crate) const PREVIEW_H: f32 = 500.0;
/// 模板缩略图的边长。
pub(crate) const THUMB: f32 = 58.0;

/// 后台线程交回来的东西。
#[derive(Default)]
struct Slot {
    preview: Option<(u64, u32, u32, Vec<u8>, f32)>,
    thumbs: Option<Vec<(u32, u32, Vec<u8>)>>,
    png: Option<Result<(Option<PathBuf>, Vec<u8>), String>>,
}

pub(crate) struct CardDialog {
    /// 可编辑的卡片文字（一行一段，`**粗**`、`*斜*`）。
    pub text: String,
    pub source: String,
    /// 从选区里跳过的内容。
    pub skipped: Vec<&'static str>,
    pub prefs: CardPrefs,
    /// 背景图片（路径与缩小后的像素）。
    pub backdrop: Option<(PathBuf, Backdrop)>,
    pub preview: Option<Bitmap>,
    pub thumbs: Vec<Bitmap>,
    /// 预览实际用的字号（切到手动时从它开始）。
    size: f32,
    /// 正在出图（预览 / 导出）。
    busy: bool,
    pub exporting: bool,
    due: Option<Instant>,
    last: Option<CardSpec>,
    round: u64,
    slot: Arc<Mutex<Slot>>,
}

/// 设置里的选择换成卡片设定。
fn ratio(i: u8) -> Ratio {
    match i {
        1 => Ratio::Square,
        2 => Ratio::Portrait34,
        3 => Ratio::Story916,
        4 => Ratio::Auto,
        _ => Ratio::Portrait45,
    }
}

impl CardDialog {
    /// 当前设定对应的卡片。
    pub(crate) fn spec(&self, settings: &Settings) -> CardSpec {
        let p = &self.prefs;
        let [chinese, english] = settings.card_fonts();
        let defaults = crate::theme_bridge::fonts(settings);
        let (family, weight) = card_font(&p.chinese_font, p.chinese_weight, chinese, &defaults.prose);
        let (english_family, english_weight) = card_font(&p.english_font, p.english_weight, english, &defaults.english);
        let background = match (p.background, &self.backdrop) {
            (1, _) => Background::Gradient,
            (2, _) => Background::Paper,
            (3, Some((_, b))) => Background::Image(b.clone()),
            _ => Background::Solid,
        };
        CardSpec {
            text: self.text.clone(),
            source: self.source.clone(),
            template: p.template.min(antheia_card::TEMPLATES.len() - 1),
            family,
            english_family,
            weight,
            english_weight,
            size: (p.size > 0.0).then_some(p.size),
            align: [Align::Left, Align::Center, Align::Right][(p.align as usize).min(2)],
            ratio: ratio(p.ratio),
            background,
        }
    }

    pub(crate) fn chars(&self) -> usize {
        antheia_card::count(&self.text)
    }

    pub(crate) fn last_size(&self) -> f32 {
        if self.size > 0.0 { self.size.round() } else { 56.0 }
    }

    pub(crate) fn over_limit(&self) -> bool {
        self.chars() > antheia_card::MAX_CHARS
    }
}

/// 局部字体优先，其次是卡片设置，再沿用正文的系统候选。
fn card_font(local: &str, local_weight: u16, default: (&str, u16), fallback: &[String]) -> (String, u16) {
    let name = if local.trim().is_empty() { default.0 } else { local };
    let weight = if local_weight != 0 { local_weight } else { inherited_weight(local, default) };
    let family = if name.trim().is_empty() {
        fallback.iter().map(|name| format!("'{name}'")).collect::<Vec<_>>().join(", ")
    } else {
        antheia_card::family(FontChoice::Serif, name)
    };
    (family, weight)
}

/// 字重跟随默认时实际用的字重：沿用设置里同一字体的字重，换了字体则用常规。
pub(super) fn inherited_weight(local: &str, default: (&str, u16)) -> u16 {
    if local.trim().is_empty() || local == default.0 { default.1 } else { 400 }
}

/// 读一张背景图，缩到长边 640 以内（反正要模糊）。
fn load_backdrop(path: &Path) -> Option<Backdrop> {
    let d = antheia_media::load(path).ok()?;
    let img = d.rgba;
    let k = (640.0 / img.width().max(img.height()) as f32).min(1.0);
    let img = if k < 1.0 {
        image::imageops::resize(&img, ((img.width() as f32 * k) as u32).max(1), ((img.height() as f32 * k) as u32).max(1), image::imageops::FilterType::Triangle)
    } else {
        img
    };
    Some(Backdrop { width: img.width(), height: img.height(), rgba: img.into_raw().into() })
}

impl Workbench {
    /// 打开分享卡片：取选中的文字。
    pub(crate) fn open_card(&mut self) {
        let (_, picked) = self.editor().selected();
        let ex = antheia_card::from_markdown(&picked);
        if ex.text.trim().is_empty() {
            self.toast(if picked.trim().is_empty() { "先选中要做成卡片的文字" } else { "选中的内容里没有可用的文字" });
            return;
        }
        let mut prefs = self.settings.card.clone();
        if prefs.chinese_font.is_empty() {
            prefs.chinese_font = match prefs.font {
                1 => "SimSun".into(),
                2 if !self.settings.card_font.is_empty() => self.settings.card_font.clone(),
                2 => "KaiTi".into(),
                _ => String::new(),
            };
        }
        prefs.font = 0;
        let backdrop = (prefs.background == 3 && !prefs.image.is_empty())
            .then(|| PathBuf::from(&prefs.image))
            .and_then(|p| load_backdrop(&p).map(|b| (p, b)));
        self.menu = None;
        self.card = Some(Box::new(CardDialog {
            text: ex.text,
            source: self.doc_title(),
            skipped: ex.skipped,
            prefs,
            backdrop,
            preview: None,
            thumbs: Vec::new(),
            size: 0.0,
            busy: false,
            exporting: false,
            due: None,
            last: None,
            round: 0,
            slot: Default::default(),
        }));
    }

    /// 文档标题：第一个一级标题，没有就用文件名。
    fn doc_title(&self) -> String {
        let e = self.editor();
        let text = e.text();
        let h1 = text.lines().find_map(|l| l.strip_prefix("# ")).map(|s| s.trim().trim_end_matches('#').trim().to_string());
        h1.filter(|s| !s.is_empty())
            .or_else(|| e.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()))
            .unwrap_or_default()
    }

    pub(crate) fn close_card(&mut self) {
        if let Some(c) = self.card.take() {
            // 记住这次的选择。
            if self.settings.card != c.prefs {
                self.settings.card = c.prefs;
                self.save_settings();
            }
        }
        self.focus_editor();
    }

    /// 每帧：收后台结果，到点就开始渲染预览。
    pub(crate) fn card_tick(&mut self, ui: &mut Ui<'_>) {
        let waker = self.waker.clone();
        let sf = ui.scale_factor();
        let mut toast = None;
        let Some(c) = self.card.as_mut() else { return };
        let mut slot = std::mem::take(&mut *c.slot.lock().unwrap());
        if let Some((g, w, h, rgba, size)) = slot.preview.take() {
            c.busy = false;
            if g == c.round {
                c.preview = Bitmap::from_rgba(w, h, rgba);
                c.size = size;
            }
        }
        if let Some(t) = slot.thumbs.take() {
            c.thumbs = t.into_iter().filter_map(|(w, h, p)| Bitmap::from_rgba(w, h, p)).collect();
        }
        if let Some(r) = slot.png.take() {
            c.exporting = false;
            toast = Some(match r {
                Ok((None, png)) => match cpui::ClipboardImage::from_png(png) {
                    Some(img) => {
                        ui.copy_image(img);
                        "已复制图片".to_string()
                    }
                    None => "复制失败".to_string(),
                },
                Ok((Some(path), png)) => match std::fs::write(&path, png) {
                    Ok(()) => format!("已保存到 {}", path.display()),
                    Err(e) => format!("保存失败：{e}"),
                },
                Err(e) => e,
            });
        }
        if c.thumbs.is_empty() && c.round == 0 {
            spawn_thumbs(c.slot.clone(), waker.clone(), sf);
        }
        let spec = c.spec(&self.settings);
        let now = Instant::now();
        if c.last.as_ref() != Some(&spec) {
            c.last = Some(spec.clone());
            // 第一次立刻出，之后去抖。
            c.due = Some(if c.round == 0 { now } else { now + DEBOUNCE });
        }
        if let Some(due) = c.due {
            if now < due {
                ui.request_repaint_after(due - now);
            } else if !c.busy {
                c.due = None;
                c.busy = true;
                c.round += 1;
                let (gen_, slot) = (c.round, c.slot.clone());
                std::thread::spawn(move || {
                    let lay = antheia_card::layout(&spec);
                    let scale = (PREVIEW_W / lay.width).min(PREVIEW_H / lay.height) * sf;
                    let out = antheia_card::render(&spec, scale);
                    let mut s = slot.lock().unwrap();
                    s.preview = Some(out.map_or((gen_, 0, 0, Vec::new(), 0.0), |r| (gen_, r.width, r.height, r.rgba, r.layout.size)));
                    drop(s);
                    if let Some(w) = waker {
                        w.wake();
                    }
                });
            }
        }
        if let Some(m) = toast {
            self.toast(m);
        }
    }

    /// 导出：`path` 为 `None` 时复制到剪贴板。
    pub(crate) fn card_export(&mut self, path: Option<PathBuf>) {
        let waker = self.waker.clone();
        let Some(c) = self.card.as_mut() else { return };
        if c.over_limit() {
            return self.toast(format!("超过 {} 字，先删减一些", antheia_card::MAX_CHARS));
        }
        if c.exporting {
            return;
        }
        c.exporting = true;
        let (spec, slot) = (c.spec(&self.settings), c.slot.clone());
        std::thread::spawn(move || {
            let png = antheia_card::render(&spec, 2.0).and_then(|r| antheia_card::encode_png(&r)).ok_or_else(|| "出图失败".to_string());
            slot.lock().unwrap().png = Some(png.map(|p| (path, p)));
            if let Some(w) = waker {
                w.wake();
            }
        });
    }

    /// 「保存 PNG」：先选位置。
    pub(crate) fn card_save_dialog(&mut self, ui: &mut Ui<'_>) {
        let e = self.editor();
        let dir = e.path.as_ref().and_then(|p| p.parent()).map_or_else(super::tabs::home, |p| p.to_path_buf());
        let stem = e.path.as_ref().and_then(|p| p.file_stem()).map_or("分享".to_string(), |s| s.to_string_lossy().into_owned());
        let d = FileDialog::save_file().title("保存分享卡片").directory(dir).file_name(format!("{stem}-分享卡片.png")).filter("PNG", &["png"]);
        self.dialog(ui, Pending::CardPng, d);
    }

    /// 选背景图片。
    pub(crate) fn card_image_dialog(&mut self, ui: &mut Ui<'_>) {
        let d = FileDialog::open_file().title("选择背景图片").filter("图片", &["png", "jpg", "jpeg", "webp", "bmp", "gif"]);
        self.dialog(ui, Pending::CardImage, d);
    }

    /// 文件对话框选好了背景图片。
    pub(crate) fn card_set_image(&mut self, path: &Path) {
        let Some(b) = load_backdrop(path) else { return self.toast("这张图片打不开") };
        if let Some(c) = self.card.as_mut() {
            c.prefs.background = 3;
            c.prefs.image = path.to_string_lossy().into_owned();
            c.backdrop = Some((path.to_path_buf(), b));
        }
    }
}

/// 六个模板的缩略图（一次）。
fn spawn_thumbs(slot: Arc<Mutex<Slot>>, waker: Option<cpui::Waker>, sf: f32) {
    std::thread::spawn(move || {
        let thumbs = (0..antheia_card::TEMPLATES.len())
            .filter_map(|t| {
                let spec = CardSpec { text: "清欢".into(), template: t, ratio: Ratio::Square, size: Some(320.0), ..Default::default() };
                antheia_card::render(&spec, THUMB * sf / antheia_card::WIDTH).map(|r| (r.width, r.height, r.rgba))
            })
            .collect();
        slot.lock().unwrap().thumbs = Some(thumbs);
        if let Some(w) = waker {
            w.wake();
        }
    });
}
