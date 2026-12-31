//! 出图：用阅读视图同一套排版与绘制，把一段内容画到任意帧上（导出图片、预览）。
//!
//! 与屏幕绘制的区别只在于：不画光标、选区、滚动条，图片同步读入并按出图倍率重采样。

use std::sync::Arc;

use antheia_engine::typeset::{Faux, FontKind, ImageSlot, Item};
use cpui::{FontSystem, Frame, Rect};

use crate::editor::DocEditor;
use crate::fonts::Fonts;
use crate::images::Img;
use crate::measure::CpuiMeasure;
use crate::paint::paint_block;

impl DocEditor {
    /// 当前正文栏宽（逻辑像素），还没排过版时为经典版心。
    pub fn column(&self) -> f32 {
        if self.engine.laid().is_some() { self.key.width } else { crate::editor::MAX_COLUMN }
    }

    /// 按栏宽 `column`（逻辑像素）只读排版，图片当场读入并按 `scale` 重采样；返回内容高度。
    pub fn lay_sheet(&mut self, fonts: &FontSystem, column: f32, scale: f32) -> f32 {
        self.set_readonly(true);
        self.key.width = column;
        self.key.rule = self.rule_style;
        self.key.base = self.base;
        let theme = self.theme.clone();
        // 图片登记尺寸后要重排，最多三轮（图片里不会再引出图片）。
        for _ in 0..3 {
            let key = self.key;
            self.engine.layout(key, &theme, &mut CpuiMeasure { fonts });
            let wanted = self.engine.take_wanted();
            if wanted.is_empty() {
                break;
            }
            for (path, _) in wanted {
                let slot = match antheia_media::load(&path) {
                    Ok(d) => {
                        let (width, height) = d.rgba.dimensions();
                        self.images.ready.insert(
                            path.clone(),
                            Img { width, height, rgba: Arc::new(d.rgba.into_raw()) },
                        );
                        ImageSlot::Ready { width, height, density: d.density }
                    }
                    Err(_) => ImageSlot::Failed,
                };
                self.engine.set_image(path, slot);
            }
            self.key.images += 1;
        }
        self.resample_now(scale);
        self.engine.laid().map_or(0.0, |l| l.height)
    }

    /// 每张图按出图后的像素大小重采样一份，画的时候原样贴上。
    fn resample_now(&mut self, scale: f32) {
        let Some(laid) = self.engine.laid() else { return };
        let mut todo = Vec::new();
        for (_, block) in &laid.blocks {
            for it in &block.items {
                if let Item::Image { rect, path, .. } = it {
                    let w = (rect.w * scale).round().max(1.0) as u32;
                    let h = (rect.h * scale).round().max(1.0) as u32;
                    todo.push((path.clone(), w, h));
                }
            }
        }
        for (path, w, h) in todo {
            let Some(src) = self.images.ready.get(&path) else { continue };
            if (src.width, src.height) == (w, h)
                || self.images.scaled.get(&path).is_some_and(|m| m.contains_key(&(w, h)))
            {
                continue;
            }
            let Some(buf) =
                image::ImageBuffer::<image::Rgba<u8>, &[u8]>::from_raw(src.width, src.height, src.rgba.as_slice())
            else {
                continue;
            };
            let out = image::imageops::resize(&buf, w, h, image::imageops::FilterType::CatmullRom);
            let img = Img { width: w, height: h, rgba: Arc::new(out.into_raw()) };
            self.images.scaled.entry(path).or_default().insert((w, h), img);
        }
    }

    /// 画内容坐标 `[y0, y1)` 里的项；`origin` 是内容左上角（y = 0 处）的窗口坐标。
    pub fn paint_sheet(&self, frame: &mut Frame<'_>, origin: (f32, f32), y0: f32, y1: f32, clip: Rect) {
        let Some(laid) = self.engine.laid() else { return };
        let failed = |p: &std::path::Path| self.engine.image_failed(p);
        let mut items = Vec::new();
        let (ox, oy) = origin;
        for i in laid.block_at(y0)..laid.blocks.len() {
            let top = laid.tops[i];
            if top >= y1 {
                break;
            }
            let block = &laid.blocks[i].1;
            block.visible(y0 - top, y1 - top, &mut items);
            let origin = (ox, oy + top);
            if block.scrolls.is_empty() {
                paint_block(frame, &self.images, &failed, &self.palette, block, &items, origin, self.theme.muted, clip);
                continue;
            }
            // 宽表格：滚动区里的项裁在显示范围内（与阅读视图一样，滚动条不画）。
            let (inside, outside): (Vec<u32>, Vec<u32>) =
                items.iter().partition(|&&i| block.scroller_of(i as usize).is_some());
            paint_block(frame, &self.images, &failed, &self.palette, block, &outside, origin, self.theme.muted, clip);
            for (k, s) in block.scrolls.iter().enumerate() {
                let mine: Vec<u32> =
                    inside.iter().copied().filter(|&i| block.scroller_of(i as usize) == Some(k)).collect();
                let r = Rect::new(ox + s.rect.x, oy + top + s.rect.y, s.rect.w, s.rect.h).intersect(clip);
                paint_block(frame, &self.images, &failed, &self.palette, block, &mine, origin, self.theme.muted, r);
            }
        }
    }
}

/// 一行小字（页码），以 `center_x` 居中，用正文字体。
pub fn paint_label(frame: &mut Frame<'_>, text: &str, center_x: f32, baseline: f32, size: f32, color: cpui::Color, clip: Rect) {
    let font = |c| Fonts::font_for_char(FontKind::Prose, Faux::default(), size, c);
    let width: f32 = text.chars().map(|c| frame.advance(font(c), c)).sum();
    let mut pen = center_x - width / 2.0;
    for c in text.chars() {
        if !c.is_whitespace() {
            frame.glyph(font(c), (pen, baseline), c, color, clip);
        }
        pen += frame.advance(font(c), c);
    }
}
