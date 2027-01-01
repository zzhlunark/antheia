//! 离屏出图。预览和 PNG 共用排版、切页以及局部绘制。

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use antheia_export::pages::Breaks;
use antheia_view::DocEditor;
use cpui::{App, Context, Frame, Offscreen, Rect, Sizing, Ui};

use super::{Geometry, plan};

const EXPORT_TILE: f32 = 1000.0;
pub(crate) const PREVIEW_TILE_H: f32 = 256.0;
const PREVIEW_IMAGE_PIXELS: usize = 2 * 1024 * 1024;
const EXPORT_IMAGE_PIXELS: usize = 48 * 1024 * 1024;

pub struct Job {
    pub source: String,
    pub path: Option<PathBuf>,
    pub theme: antheia_theme::Theme,
    pub fonts: antheia_view::Fonts,
    pub font_size: f32,
    pub rule: u8,
    pub geometry: Geometry,
}

pub struct Output {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Copy)]
struct Draw {
    slice: (f32, f32),
    offset: f32,
    page: Option<(usize, usize)>,
}

impl Draw {
    fn content_range(self, geometry: Geometry, height: f32) -> (f32, f32) {
        let (start, end) = self.slice;
        (
            start + (self.offset - geometry.pad_top).max(0.0),
            (start + self.offset + height - geometry.pad_top).min(end),
        )
    }
}

struct Painter {
    editor: DocEditor,
    geometry: Geometry,
    render_scale: f32,
    cancellation: Option<Arc<AtomicBool>>,
    laid: bool,
    draw: Option<Draw>,
    revision: u64,
}

impl App for Painter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.laid {
            self.laid = true;
            self.editor
                .lay_sheet(ui.font_system(), self.geometry.column, &|| {
                    self.cancellation
                        .as_ref()
                        .is_some_and(|cancelled| cancelled.load(Ordering::Acquire))
                });
        }
        ui.custom_area(1, Sizing::FILL, Sizing::FILL)
            .opaque()
            .revision(self.revision)
            .response();
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        let geometry = self.geometry;
        frame.rect(rect, antheia_view::paint::color(self.editor.theme.surface));
        let Some(draw) = self.draw else { return };
        let (start, end) = draw.slice;
        let top = rect.y + geometry.pad_top - draw.offset;
        let clip = Rect::new(rect.x, top, rect.w, end - start).intersect(rect);
        let (y0, y1) = draw.content_range(geometry, rect.h);
        if y1 > y0 {
            self.editor
                .paint_sheet(frame, (rect.x + geometry.pad_x, top - start), y0, y1, clip);
        }
        if let (Some((page, count)), Some((height, footer))) = (draw.page, geometry.page) {
            let baseline = rect.y + height - draw.offset - footer * 0.5 + 4.0;
            antheia_view::sheet::paint_label(
                frame,
                &format!("{page} / {count}"),
                rect.x + geometry.width * 0.5,
                baseline,
                11.0,
                antheia_view::paint::color(self.editor.theme.muted),
                rect,
            );
        }
    }
}

struct Renderer {
    target: Offscreen,
    context: Context,
    painter: Painter,
    slices: Vec<(f32, f32)>,
}

impl Renderer {
    fn new(
        job: Job,
        render_scale: f32,
        width_px: u32,
        height_px: u32,
        cancellation: Option<Arc<AtomicBool>>,
    ) -> Result<Self, String> {
        let logical = |pixels: u32| (pixels as f32 + 0.125) / render_scale;
        let mut target = Offscreen::with_fonts(
            logical(width_px),
            logical(height_px),
            render_scale,
            &job.fonts.font_set(),
        )
        .map_err(|error| error.to_string())?;
        let geometry = job.geometry;
        let mut editor = DocEditor::new(&job.source, job.path);
        editor.set_theme(&job.theme);
        editor.set_font_size(job.font_size);
        editor.rule_style = job.rule;
        let mut painter = Painter {
            editor,
            geometry,
            render_scale,
            cancellation,
            laid: false,
            draw: None,
            revision: 0,
        };
        let mut context = Context::new(cpui::Theme::light());
        context.frame(&mut target, &mut painter);
        if painter
            .cancellation
            .as_ref()
            .is_some_and(|cancelled| cancelled.load(Ordering::Acquire))
        {
            return Err("预览已取消".into());
        }
        let laid = painter.editor.engine.laid().ok_or("排版失败")?;
        let slices = plan(
            &Breaks::of(laid, &painter.editor.engine.parsed().blocks),
            &geometry,
        );
        Ok(Self {
            target,
            context,
            painter,
            slices,
        })
    }

    fn page_height(&self, index: usize) -> u32 {
        (self.painter.geometry.height_of(self.slices[index]) * self.painter.render_scale).ceil()
            as u32
    }

    fn draw_rows(&mut self, index: usize, row: u32, rgba: &mut [u8]) -> Result<(), String> {
        let scale = self.painter.render_scale;
        let geometry = self.painter.geometry;
        let draw = Draw {
            slice: self.slices[index],
            offset: row as f32 / scale,
            page: geometry.page.map(|_| (index + 1, self.slices.len())),
        };
        let cancelled = || {
            self.painter
                .cancellation
                .as_ref()
                .is_some_and(|flag| flag.load(Ordering::Acquire))
        };
        let width = self.target.snapshot().width as usize;
        let rows = rgba.len() / (width * 4);
        let (y0, y1) = draw.content_range(geometry, rows as f32 / scale);
        let pixel_budget = if self.painter.cancellation.is_some() {
            PREVIEW_IMAGE_PIXELS
        } else {
            EXPORT_IMAGE_PIXELS
        };
        self.painter
            .editor
            .load_sheet_images(y0, y1, scale, pixel_budget, &cancelled);
        if cancelled() {
            self.painter.editor.finish_sheet_tile();
            return Err("预览已取消".into());
        }
        self.painter.draw = Some(draw);
        self.painter.revision += 1;
        self.target.invalidate();
        self.context.frame(&mut self.target, &mut self.painter);
        self.painter.editor.finish_sheet_tile();
        for (pixel, color) in self
            .target
            .snapshot()
            .pixels
            .iter()
            .zip(rgba.chunks_exact_mut(4))
        {
            color.copy_from_slice(&[(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8, 255]);
        }
        Ok(())
    }
}

/// 一个面板复用排版，按请求只生成视口所需的瓦片。
pub struct PreviewRenderer(Renderer);

impl PreviewRenderer {
    pub fn new(
        job: Job,
        device_scale: f32,
        preview_width: f32,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let width = (preview_width * device_scale).round().max(1.0) as u32;
        let height = (PREVIEW_TILE_H * device_scale).ceil().max(1.0) as u32;
        let scale = width as f32 / job.geometry.width;
        Renderer::new(job, scale, width, height, Some(cancelled)).map(Self)
    }

    pub fn tile_size(&self) -> (u32, u32) {
        let snapshot = self.0.target.snapshot();
        (snapshot.width, snapshot.height)
    }

    pub fn page_heights(&self) -> Vec<u32> {
        (0..self.0.slices.len())
            .map(|i| self.0.page_height(i))
            .collect()
    }

    pub fn render_tile(&mut self, page: usize, row: u32) -> Result<Output, String> {
        if page >= self.0.slices.len() {
            return Err("找不到预览页面".into());
        }
        let (width, tile_height) = self.tile_size();
        let height = self
            .0
            .page_height(page)
            .saturating_sub(row)
            .min(tile_height);
        if height == 0 {
            return Err("找不到预览图块".into());
        }
        let mut rgba = vec![0; width as usize * height as usize * 4];
        self.0.draw_rows(page, row, &mut rgba)?;
        Ok(Output {
            width,
            height,
            rgba,
        })
    }
}

pub fn render(
    job: Job,
    first_only: bool,
    mut each: impl FnMut(usize, usize, Output) -> Result<(), String>,
) -> Result<usize, String> {
    let geometry = job.geometry;
    let render_scale = geometry.scale;
    let (width, _) = geometry.pixels((0.0, 0.0));
    let tile_height = (geometry.page.map_or(EXPORT_TILE, |(height, _)| height) * render_scale)
        .ceil()
        .max(1.0) as u32;
    let mut renderer = Renderer::new(job, render_scale, width, tile_height, None)?;
    let total = renderer.slices.len();
    let count = if first_only { 1 } else { total };
    for index in 0..count {
        let height = renderer.page_height(index);
        let stride = width as usize * 4;
        let mut rgba = vec![0; stride * height as usize];
        for (tile, buffer) in rgba.chunks_mut(tile_height as usize * stride).enumerate() {
            renderer.draw_rows(index, tile as u32 * tile_height, buffer)?;
        }
        each(
            index,
            total,
            Output {
                width,
                height,
                rgba,
            },
        )?;
    }
    Ok(total)
}

pub fn encode_png(output: &Output) -> Result<Vec<u8>, String> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(
        &mut bytes,
        &output.rgba,
        output.width,
        output.height,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    )
    .map_err(|error| error.to_string())?;
    Ok(bytes.into_inner())
}

#[cfg(test)]
pub(crate) fn breaks(job: Job) -> Result<Breaks, String> {
    let width = (job.geometry.width).round() as u32;
    let renderer = Renderer::new(job, 1.0, width, 1, Some(Arc::new(AtomicBool::new(false))))?;
    let laid = renderer.painter.editor.engine.laid().ok_or("排版失败")?;
    Ok(Breaks::of(
        laid,
        &renderer.painter.editor.engine.parsed().blocks,
    ))
}
