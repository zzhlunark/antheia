//! 媒体管线：把图片地址变成像素。全部同步函数，调用方放到后台线程执行。
//!
//! - 本地文件：位图（png/jpg/gif/webp/bmp/ico）与 SVG。
//! - 远程地址（http/https）：下载（限时、限大小）后按内容判断格式。
//! - 输出未预乘的 RGBA，以及「每逻辑像素多少像素」的密度，排版据此按逻辑尺寸占位。

pub mod crop;
mod decode;
mod fetch;

pub use decode::{Decoded, decode_bytes};
pub use fetch::{download, download_with_progress, get_text};

use std::path::Path;

/// 单边像素上限：再大的图也缩到这个尺寸以内，控制显存。
pub const MAX_SIDE: u32 = 4096;
/// 本地文件的读取上限。
const MAX_FILE: u64 = 64 * 1024 * 1024;

/// 读取并解码 `key`：本地路径，或排版层传来的 `http(s)://` 地址。
pub fn load(key: &Path) -> Result<Decoded, String> {
    let s = key.to_string_lossy();
    let bytes = if s.starts_with("http://") || s.starts_with("https://") {
        fetch::get(&s)?
    } else {
        let len = std::fs::metadata(key).map_err(|e| e.to_string())?.len();
        if len > MAX_FILE {
            return Err("图片文件过大".into());
        }
        std::fs::read(key).map_err(|e| e.to_string())?
    };
    decode_bytes(&bytes)
}

/// Read only image dimensions, without retaining decoded pixels.
pub fn dimensions(key: &Path) -> Result<(u32, u32, u32), String> {
    let text = key.to_string_lossy();
    let bytes = if text.starts_with("http://") || text.starts_with("https://") {
        fetch::get(&text)?
    } else {
        let length = std::fs::metadata(key)
            .map_err(|error| error.to_string())?
            .len();
        if length > MAX_FILE {
            return Err("图片文件过大".into());
        }
        std::fs::read(key).map_err(|error| error.to_string())?
    };
    decode::dimensions(&bytes)
}

/// Decode an image for a bounded preview tile and resize it before returning its pixels.
pub fn load_resized(key: &Path, width: u32, height: u32) -> Result<Decoded, String> {
    let mut decoded = load(key)?;
    if decoded.rgba.dimensions() != (width, height) {
        decoded.rgba = image::imageops::resize(
            &decoded.rgba,
            width.max(1),
            height.max(1),
            image::imageops::FilterType::CatmullRom,
        );
        decoded.density = 1;
    }
    Ok(decoded)
}
