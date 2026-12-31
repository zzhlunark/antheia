//! 导出：HTML 与 PDF 都从编辑器同一套解析和排版结果生成，导出的样子就是编辑时看到的样子。
//!
//! 全部是可无头调用的同步函数，调用方放到后台线程执行。

mod html;
mod lay;
mod measure;
pub mod pages;
mod pdf;
mod svg;

pub use antheia_engine::Theme;
pub use html::html;
pub use pdf::{Chrome, pdf};

/// 导出用的分隔线样式（编号见 `RULE_STYLES`），由应用在导出前设定。
static RULE_STYLE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// 设定导出 HTML、PDF 时分隔线的样式，与编辑器一致。
pub fn set_rule_style(style: u8) {
    RULE_STYLE.store(style, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn rule_style() -> u8 {
    RULE_STYLE.load(std::sync::atomic::Ordering::Relaxed)
}

fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}
