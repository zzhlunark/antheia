//! 导出图片的入口：有选区时默认只导出选区、关掉时记住选择、命令在命令面板里。

use super::{Cmd, Workbench};

fn bench(text: &str) -> Workbench {
    let mut wb = Workbench::new(Vec::new());
    wb.editor_mut().set_text(text);
    wb
}

#[test]
fn 有选区时默认只导出选区() {
    let src = "# 标题\n\n第一段\n\n第二段\n";
    let mut wb = bench(src);
    wb.open_sheet();
    let d = wb.sheet.as_ref().expect("打开了");
    assert!(!d.has_selection && !d.only_selection);
    wb.close_sheet();
    wb.editor_mut().select_range(0..5);
    wb.open_sheet();
    let d = wb.sheet.as_ref().unwrap();
    assert!(d.has_selection && d.only_selection);
}

#[test]
fn 关掉时记住导出图片的选择() {
    let mut wb = bench("一段文字");
    wb.open_sheet();
    let d = wb.sheet.as_mut().unwrap();
    d.prefs.mode = 1;
    d.prefs.paper = 1;
    d.prefs.scale = 1;
    wb.close_sheet();
    assert!(wb.sheet.is_none());
    let p = wb.settings.image_export;
    assert_eq!((p.mode, p.paper, p.scale), (1, 1, 1));
    wb.open_sheet();
    assert_eq!(wb.sheet.as_ref().unwrap().prefs, p);
}

#[test]
fn 导出图片在命令面板里() {
    assert!(Cmd::ALL.contains(&Cmd::ExportImage));
    assert!(
        !Cmd::ALL
            .iter()
            .any(|&cmd| super::keymap::id(cmd) == "CopyImage")
    );
    assert_eq!(Cmd::ExportImage.info().0, "导出为图片…");
}
