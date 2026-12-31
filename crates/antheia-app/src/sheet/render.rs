//! 离屏出图：一张离屏画布按块（分页为一整页，长图每块 1000 逻辑像素）画，再拼成整张。

use std::path::PathBuf;

use antheia_export::pages::Breaks;
use antheia_view::DocEditor;
use cpui::{App, Context, Frame, Offscreen, Rect, Sizing, Ui};

use super::{Geometry, plan};

/// 长图每次画多高（逻辑像素）。
const TILE: f32 = 1000.0;

/// 一次出图要的全部东西（可整个交给后台线程）。
pub struct Job {
    pub source: String,
    /// 文档路径：相对路径的图片从这里找。
    pub path: Option<PathBuf>,
    pub theme: antheia_theme::Theme,
    pub fonts: antheia_view::Fonts,
    pub font_size: f32,
    pub rule: u8,
    pub geometry: Geometry,
}

/// 一张图（未预乘的 RGBA）。
pub struct Output {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// 这一帧画哪段：内容范围、图内竖直偏移、页码（第几页、共几页）。
#[derive(Clone, Copy)]
struct Draw {
    slice: (f32, f32),
    offset: f32,
    page: Option<(usize, usize)>,
}

struct Painter {
    ed: DocEditor,
    g: Geometry,
    laid: bool,
    draw: Option<Draw>,
    rev: u64,
}

impl App for Painter {
    fn ui(&mut self, ui: &mut Ui<'_>) {
        if !self.laid {
            self.laid = true;
            self.ed.lay_sheet(ui.font_system(), self.g.column, self.g.scale);
        }
        ui.custom_area(1, Sizing::FILL, Sizing::FILL).opaque().revision(self.rev).response();
    }

    fn paint(&mut self, _tag: u32, frame: &mut Frame<'_>, rect: Rect) {
        let g = self.g;
        frame.rect(rect, antheia_view::paint::color(self.ed.theme.surface));
        let Some(d) = self.draw else { return };
        let (s, e) = d.slice;
        // 内容 y = s 处在窗口里的位置；只画这张图该放的那段。
        let top = rect.y + g.pad_top - d.offset;
        let clip = Rect::new(rect.x, top, rect.w, e - s).intersect(rect);
        let y0 = s + (d.offset - g.pad_top).max(0.0);
        let y1 = (s + d.offset + rect.h - g.pad_top).min(e);
        if y1 > y0 {
            self.ed.paint_sheet(frame, (rect.x + g.pad_x, top - s), y0, y1, clip);
        }
        if let (Some((p, n)), Some((h, footer))) = (d.page, g.page) {
            let base = rect.y + h - d.offset - footer * 0.5 + 4.0;
            let muted = antheia_view::paint::color(self.ed.theme.muted);
            let label = format!("{p} / {n}");
            antheia_view::sheet::paint_label(frame, &label, rect.x + rect.w / 2.0, base, 11.0, muted, rect);
        }
    }
}

/// 只画第一张：可另给绘制倍率（预览缩小着画），高度至多 `max_h`（逻辑像素）。
#[derive(Clone, Copy, Debug)]
pub struct First {
    pub scale: Option<f32>,
    pub max_h: f32,
}

/// 出图：每画好一张交给 `each`（序号、总张数、图）；给了 `first` 时只画第一张。
/// 切页按 `job.geometry` 的倍率算，所以预览报的张数与真正导出的一致。返回总张数。
pub fn render(
    job: Job,
    first: Option<First>,
    mut each: impl FnMut(usize, usize, Output) -> Result<(), String>,
) -> Result<usize, String> {
    let plan_g = job.geometry;
    let mut g = plan_g;
    if let Some(s) = first.and_then(|f| f.scale) {
        g.scale = s;
    }
    let preview = first.map(|f| f.max_h);
    let mut ed = DocEditor::new(&job.source, job.path);
    ed.set_theme(&job.theme);
    ed.set_font_size(job.font_size);
    ed.rule_style = job.rule;
    let tile = match (g.page, preview) {
        (Some((h, _)), _) => h,
        (None, Some(max)) => TILE.min(max.ceil()).max(1.0),
        (None, None) => TILE,
    };
    let mut target =
        Offscreen::with_fonts(g.width, tile, g.scale, &job.fonts.font_set()).map_err(|e| e.to_string())?;
    let mut ctx = Context::new(cpui::Theme::light());
    let mut app = Painter { ed, g, laid: false, draw: None, rev: 0 };
    ctx.frame(&mut target, &mut app);
    let slices = {
        let laid = app.ed.engine.laid().ok_or("排版失败")?;
        plan(&Breaks::of(laid, &app.ed.engine.parsed().blocks), &plan_g)
    };
    let total = slices.len();
    let count = if preview.is_some() { 1 } else { total };
    for (i, &slice) in slices.iter().take(count).enumerate() {
        let (pw, full) = g.pixels(slice);
        let ph = preview.map_or(full, |m| full.min((m * g.scale).ceil() as u32)).max(1);
        let mut rgba = vec![0u8; pw as usize * ph as usize * 4];
        let mut row = 0u32;
        while row < ph {
            app.draw = Some(Draw { slice, offset: row as f32 / g.scale, page: g.page.map(|_| (i + 1, total)) });
            app.rev += 1;
            target.invalidate();
            ctx.frame(&mut target, &mut app);
            let s = target.snapshot();
            let rows = s.height.min(ph - row);
            let cols = s.width.min(pw) as usize;
            for y in 0..rows as usize {
                let src = &s.pixels[y * s.width as usize..][..cols];
                let at = ((row as usize + y) * pw as usize) * 4;
                for (x, p) in src.iter().enumerate() {
                    let px = &mut rgba[at + x * 4..at + x * 4 + 4];
                    px.copy_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]);
                }
            }
            if rows == 0 {
                break;
            }
            row += rows;
        }
        each(i, total, Output { width: pw, height: ph, rgba })?;
    }
    Ok(total)
}

/// 编成 PNG。
pub fn encode_png(o: &Output) -> Result<Vec<u8>, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::write_buffer_with_format(&mut out, &o.rgba, o.width, o.height, image::ColorType::Rgba8, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

/// 只排版，交回切页依据（测试用）。
#[cfg(test)]
pub(crate) fn breaks(job: Job) -> Result<Breaks, String> {
    let g = job.geometry;
    let mut ed = DocEditor::new(&job.source, job.path);
    ed.set_theme(&job.theme);
    ed.set_font_size(job.font_size);
    let mut target = Offscreen::with_fonts(g.width, 100.0, 1.0, &job.fonts.font_set()).map_err(|e| e.to_string())?;
    let mut ctx = Context::new(cpui::Theme::light());
    let mut app = Painter { ed, g, laid: false, draw: None, rev: 0 };
    ctx.frame(&mut target, &mut app);
    let laid = app.ed.engine.laid().ok_or("排版失败")?;
    Ok(Breaks::of(laid, &app.ed.engine.parsed().blocks))
}
