//! 出图：SVG 交给 resvg 光栅化；图片背景先按覆盖方式铺好、模糊、压暗，再把文字画上去。

use image::imageops::{self, FilterType};
use resvg::tiny_skia::{Color, IntSize, Pixmap, Transform};

use crate::paint::svg_of;
use crate::{Backdrop, Background, CardSpec, Layout, layout};

/// 一张出好的卡片：不透明的 RGBA。
#[derive(Clone, Debug)]
pub struct Rendered {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub layout: Layout,
}

/// 按 `scale` 倍出图（导出用 2，预览按需要缩小）。
pub fn render(spec: &CardSpec, scale: f32) -> Option<Rendered> {
    let lay = layout(spec);
    let (w, h) = ((lay.width * scale).round().max(1.0) as u32, (lay.height * scale).round().max(1.0) as u32);
    let mut pixmap = match &spec.background {
        Background::Image(b) => Pixmap::from_vec(backdrop(b, w, h)?, IntSize::from_wh(w, h)?)?,
        _ => {
            // 先铺满底色：缩放后最后一行像素可能只盖到一半。
            let mut p = Pixmap::new(w, h)?;
            let c = crate::style::template(spec.template).bg;
            p.fill(Color::from_rgba8(c[0], c[1], c[2], 255));
            p
        }
    };
    let photo = matches!(spec.background, Background::Image(_));
    let tree = crate::measure::tree(&svg_of(spec, &lay, !photo))?;
    resvg::render(&tree, Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    // 底是不透明的，预乘与否没有区别。
    Some(Rendered { width: w, height: h, rgba: pixmap.take(), layout: lay })
}

/// 编码成 PNG。
pub fn encode_png(r: &Rendered) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(r.width, r.height, r.rgba.clone())?;
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// 图片铺满 `w`×`h`（裁去多余部分），模糊后压暗，四周再暗一些。
fn backdrop(b: &Backdrop, w: u32, h: u32) -> Option<Vec<u8>> {
    let src = image::RgbaImage::from_raw(b.width, b.height, b.rgba.to_vec())?;
    // 先缩到很小再模糊、放大：又快又柔。
    let small_w = (w / 12).max(8);
    let small_h = (h / 12).max(8);
    let k = (small_w as f32 / b.width as f32).max(small_h as f32 / b.height as f32);
    let (fw, fh) = (((b.width as f32 * k).ceil() as u32).max(small_w), ((b.height as f32 * k).ceil() as u32).max(small_h));
    let fitted = imageops::resize(&src, fw, fh, FilterType::Triangle);
    let crop = imageops::crop_imm(&fitted, (fw - small_w) / 2, (fh - small_h) / 2, small_w, small_h).to_image();
    let blurred = imageops::blur(&crop, 2.2);
    let mut big = imageops::resize(&blurred, w, h, FilterType::CatmullRom);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let rmax = (cx * cx + cy * cy).sqrt();
    for (x, y, p) in big.enumerate_pixels_mut() {
        let d = (((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt() / rmax).clamp(0.0, 1.0);
        let k = 0.52 - 0.18 * d * d;
        for c in &mut p.0[..3] {
            *c = (*c as f32 * k) as u8;
        }
        p.0[3] = 255;
    }
    Some(big.into_raw())
}
