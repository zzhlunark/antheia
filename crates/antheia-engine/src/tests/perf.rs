//! 粗测：约 1MB、空行与代码块交错的文档排版一次的耗时（`cargo test -- --ignored --nocapture` 手动跑）。

use super::*;

#[test]
#[ignore]
fn layout_of_a_megabyte_with_many_blank_lines() {
    let unit = "一段正文。\n\n\n```\ncode\n```\n\n";
    let text = unit.repeat(1_000_000 / unit.len());
    let start = std::time::Instant::now();
    let e = open(&text, 0);
    println!("layout {} 字节：{:?}", text.len(), start.elapsed());
    assert!(e.buffer().len() > 900_000);
}
