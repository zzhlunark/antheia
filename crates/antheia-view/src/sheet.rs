//! 出图：用阅读视图同一套排版与绘制，把一段内容画到任意帧上（导出图片、预览）。
//!
//! 与屏幕绘制的区别只在于：不画光标、选区、滚动条，且只解码当前导出图块中的图片。

use std::sync::Arc;

use antheia_engine::typeset::{Faux, FontKind, ImageSlot, Item};
use cpui::{FontSystem, Frame, Rect};

use crate::editor::DocEditor;
use crate::fonts::Fonts;
use crate::measure::CpuiMeasure;
use crate::paint::paint_block;

impl DocEditor {
    /// 当前正文栏宽（逻辑像素），还没排过版时为经典版心。
    pub fn column(&self) -> f32 {
        if self.engine.laid().is_some() {
            self.key.width
        } else {
            crate::editor::MAX_COLUMN
        }
    }

    /// 按指定栏宽排版，只读取图片的尺寸。预览取消时在下一张图片前停止。
    pub fn lay_sheet(
        &mut self,
        fonts: &FontSystem,
        column: f32,
        cancelled: &dyn Fn() -> bool,
    ) -> f32 {
        self.lay_sheet_inner(fonts, column, cancelled);
        self.engine.laid().map_or(0.0, |laid| laid.height)
    }

    fn lay_sheet_inner(&mut self, fonts: &FontSystem, column: f32, cancelled: &dyn Fn() -> bool) {
        self.set_readonly(true);
        self.key.width = column;
        self.key.rule = self.rule_style;
        self.key.base = self.base;
        let theme = self.theme.clone();
        for _ in 0..3 {
            if cancelled() {
                break;
            }
            let key = self.key;
            self.engine.layout(key, &theme, &mut CpuiMeasure { fonts });
            let wanted = self.engine.take_wanted();
            if wanted.is_empty() {
                break;
            }
            for (path, _) in wanted {
                if cancelled() {
                    return;
                }
                let slot = match antheia_media::dimensions(&path) {
                    Ok((width, height, density)) => ImageSlot::Ready {
                        width,
                        height,
                        density,
                    },
                    Err(_) => ImageSlot::Failed,
                };
                self.engine.set_image(path, slot);
            }
            self.key.images += 1;
        }
    }

    /// 按图块的范围读取图片，并限制这一块缓存的总像素数。
    pub fn load_sheet_images(
        &mut self,
        y0: f32,
        y1: f32,
        scale: f32,
        pixel_budget: usize,
        cancelled: &dyn Fn() -> bool,
    ) {
        let paths = {
            let Some(laid) = self.engine.laid() else {
                return;
            };
            let mut images = std::collections::HashMap::<_, (u32, u32)>::new();
            let mut visible = Vec::new();
            let pixels = |extent: f32| {
                (extent * scale)
                    .round()
                    .clamp(1.0, antheia_media::MAX_SIDE as f32) as u32
            };
            for i in laid.block_at(y0)..laid.blocks.len() {
                let top = laid.tops[i];
                if top >= y1 {
                    break;
                }
                if cancelled() {
                    return;
                }
                let block = &laid.blocks[i].1;
                block.visible(y0 - top, y1 - top, &mut visible);
                for &index in &visible {
                    if let Item::Image { rect, path, .. } = &block.items[index as usize]
                        && top + rect.y < y1
                        && top + rect.bottom() > y0
                    {
                        let (width, height) = (pixels(rect.w), pixels(rect.h));
                        images
                            .entry(path.clone())
                            .and_modify(|size| {
                                size.0 = size.0.max(width);
                                size.1 = size.1.max(height);
                            })
                            .or_insert((width, height));
                    }
                }
            }
            images
        };
        let desired_pixels: u64 = paths
            .values()
            .map(|&(width, height)| u64::from(width) * u64::from(height))
            .sum();
        let factor = if desired_pixels > pixel_budget as u64 {
            (pixel_budget as f64 / desired_pixels as f64).sqrt() as f32
        } else {
            1.0
        };
        self.images.ready.clear();
        self.images.scaled.clear();
        for (path, (width, height)) in paths {
            if cancelled() {
                return;
            }
            let width = (width as f32 * factor).floor().max(1.0) as u32;
            let height = (height as f32 * factor).floor().max(1.0) as u32;
            if let Ok(decoded) = antheia_media::load_resized(&path, width, height) {
                let (width, height) = (decoded.rgba.width(), decoded.rgba.height());
                self.images.ready.insert(
                    path,
                    crate::images::Img {
                        width,
                        height,
                        rgba: Arc::new(decoded.rgba.into_raw()),
                    },
                );
            }
        }
    }

    /// 一个图块绘制完毕后释放像素。
    pub fn finish_sheet_tile(&mut self) {
        self.images.ready.clear();
        self.images.scaled.clear();
        self.images.wanted.borrow_mut().clear();
    }

    /// 画内容坐标 `[y0, y1)` 里的项；`origin` 是内容左上角（y = 0 处）的窗口坐标。
    pub fn paint_sheet(
        &self,
        frame: &mut Frame<'_>,
        origin: (f32, f32),
        y0: f32,
        y1: f32,
        clip: Rect,
    ) {
        let Some(laid) = self.engine.laid() else {
            return;
        };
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
                paint_block(
                    frame,
                    &self.images,
                    &failed,
                    &self.palette,
                    block,
                    &items,
                    origin,
                    self.theme.muted,
                    clip,
                );
                continue;
            }
            // 宽表格：滚动区里的项裁在显示范围内（与阅读视图一样，滚动条不画）。
            let (inside, outside): (Vec<u32>, Vec<u32>) = items
                .iter()
                .partition(|&&i| block.scroller_of(i as usize).is_some());
            paint_block(
                frame,
                &self.images,
                &failed,
                &self.palette,
                block,
                &outside,
                origin,
                self.theme.muted,
                clip,
            );
            for (k, s) in block.scrolls.iter().enumerate() {
                let mine: Vec<u32> = inside
                    .iter()
                    .copied()
                    .filter(|&i| block.scroller_of(i as usize) == Some(k))
                    .collect();
                let r = Rect::new(ox + s.rect.x, oy + top + s.rect.y, s.rect.w, s.rect.h)
                    .intersect(clip);
                paint_block(
                    frame,
                    &self.images,
                    &failed,
                    &self.palette,
                    block,
                    &mine,
                    origin,
                    self.theme.muted,
                    r,
                );
            }
        }
    }
}

/// 一行小字（页码），以 `center_x` 居中，用正文字体。
pub fn paint_label(
    frame: &mut Frame<'_>,
    text: &str,
    center_x: f32,
    baseline: f32,
    size: f32,
    color: cpui::Color,
    clip: Rect,
) {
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
