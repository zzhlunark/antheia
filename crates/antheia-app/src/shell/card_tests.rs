//! 分享卡片的入口：取选区文字、默认出处、没有选区时提示、关掉时记住选择。

use super::Workbench;
use crate::session::{CardPrefs, Settings};

fn bench(text: &str) -> Workbench {
    let mut wb = Workbench::new(Vec::new());
    wb.editor_mut().set_text(text);
    wb
}

#[test]
fn 选中文字打开分享卡片_出处默认取一级标题() {
    let src = "# 山居笔记\n\n静水**流深**，![图](a.png)沧笙踏歌。\n";
    let mut wb = bench(src);
    let a = src.find("静").unwrap();
    wb.editor_mut().select_range(a..src.len());
    wb.open_card();
    let c = wb.card.as_ref().expect("打开了");
    assert_eq!(c.text, "静水**流深**，沧笙踏歌。");
    assert_eq!(c.source, "山居笔记");
    assert_eq!(c.skipped, ["图片"]);
    assert_eq!(c.chars(), 10);
}

#[test]
fn 没有选区只提示不打开() {
    let mut wb = bench("一段文字");
    wb.open_card();
    assert!(wb.card.is_none());
    assert!(wb.toast.as_ref().is_some_and(|(m, _)| m.contains("选中")));
}

#[test]
fn 关掉时记住这次的选择() {
    let src = "一段文字";
    let mut wb = bench(src);
    wb.editor_mut().select_range(0..src.len());
    wb.open_card();
    let c = wb.card.as_mut().unwrap();
    c.prefs.template = 3;
    c.prefs.ratio = 4;
    wb.close_card();
    assert!(wb.card.is_none());
    assert_eq!((wb.settings.card.template, wb.settings.card.ratio), (3, 4));
}

#[test]
fn 分享卡片有快捷键也在命令面板里() {
    use super::Cmd;
    assert!(Cmd::ALL.contains(&Cmd::QuoteCard));
    assert_eq!(Cmd::QuoteCard.info(), ("分享卡片…", "Ctrl+Shift+J"));
    assert_eq!(Cmd::QuoteCard.icon(), "share");
}

#[test]
fn 分享_有选区开卡片_没有选区弹分享菜单() {
    let src = "一段文字";
    let mut wb = bench(src);
    wb.share(Some((10.0, 10.0)));
    assert!(wb.card.is_none());
    assert!(wb.share_menu_open());
    wb.menu = None;
    wb.editor_mut().select_range(0..src.len());
    wb.share(None);
    assert!(wb.card.is_some());
    assert!(!wb.share_menu_open());
}

fn card_with_settings(settings: Settings) -> Workbench {
    let text = "静水流深 Still waters run deep.";
    let mut wb = bench(text);
    wb.settings = settings;
    wb.fonts = crate::theme_bridge::fonts(&wb.settings);
    wb.editor_mut().select_range(0..text.len());
    wb.open_card();
    wb
}

fn assert_fonts(wb: &Workbench, chinese: &str, english: &str, weights: (u16, u16)) {
    let spec = wb.card.as_ref().expect("分享卡片已打开").spec(&wb.settings);
    let family = |name| antheia_card::family(antheia_card::FontChoice::Serif, name);
    assert_eq!(spec.family, family(chinese));
    assert_eq!(spec.english_family, family(english));
    assert_eq!((spec.weight, spec.english_weight), weights);
}

#[test]
fn 卡片中英字体字重继承并支持单独覆盖() {
    let mut wb = card_with_settings(Settings {
        font_family: "Chinese".into(),
        english_font: "English".into(),
        prose_weight: 500,
        english_weight: 600,
        card_font: "Card Chinese".into(),
        card_english_font: "Card English".into(),
        card_weight: 700,
        card_english_weight: 300,
        ..Settings::default()
    });
    assert_fonts(&wb, "Card Chinese", "Card English", (700, 300));

    let prefs = &mut wb.card.as_mut().unwrap().prefs;
    prefs.chinese_font = "Local Chinese".into();
    prefs.chinese_weight = 500;
    prefs.english_font = "Local English".into();
    prefs.english_weight = 800;
    assert_fonts(&wb, "Local Chinese", "Local English", (500, 800));

    wb.close_card();
    assert_eq!(wb.settings.card.english_weight, 800);
    wb.open_card();
    assert_fonts(&wb, "Local Chinese", "Local English", (500, 800));
}

#[test]
fn 旧卡片选择迁移到中文字体字段() {
    let mut settings = Settings {
        card_font: "Legacy Script".into(),
        card_weight: 500,
        card: CardPrefs { font: 2, ..CardPrefs::default() },
        ..Settings::default()
    };
    settings.card.english_font = "Legacy English".into();
    let wb = card_with_settings(settings);
    let prefs = &wb.card.as_ref().unwrap().prefs;
    assert_eq!(prefs.chinese_font, "Legacy Script");
    assert_eq!(prefs.english_font, "Legacy English");
    assert_eq!(prefs.font, 0);
    assert_eq!(wb.card.as_ref().unwrap().spec(&wb.settings).weight, 500);
}
