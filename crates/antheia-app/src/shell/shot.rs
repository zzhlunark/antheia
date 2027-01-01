//! 无头截图：`antheia --shot 输出.png [文件…]` 把整个窗口离屏画一帧存成 PNG，检查界面。
//! `--dark`、`--mode=edit|source|split|read`、`--active=N`、`--dirty=N`、`--scroll=比例`、`--size=宽x高`、`--scale=倍数`、`--settings`、`--palette`、`--menu`、`--card`、`--sheet` 打开对应的浮层再截；`--hover=x,y` 让指针停在某处。

use std::path::PathBuf;

use cpui::{Context, Offscreen};

use super::Workbench;

pub fn shot(args: &[String]) -> Result<(), String> {
    let out = args.first().ok_or("缺少输出路径")?;
    let files: Vec<PathBuf> = args[1..]
        .iter()
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let (w, h) = args
        .iter()
        .find_map(|a| a.strip_prefix("--size=").and_then(|s| s.split_once('x')))
        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
        .unwrap_or((1200.0, 800.0));
    let mut wb = Workbench::new(files);
    wb.settings.check_updates = false;
    wb.settings.auto_update = false;
    // 截图不受上次保存的设置影响：主题、侧栏宽度、视图模式都按参数来。
    let dark = flag("--dark");
    wb.settings.dark_theme = dark;
    wb.theme = crate::theme_bridge::load_theme_for_settings(&wb.settings);
    wb.settings.sidebar_w = super::frame::SIDE_W;
    wb.sidebar = Some(super::Side::Outline);
    wb.configure_all();
    // --dirty=N：第 N 个标签有未保存的改动。
    if let Some(i) = args
        .iter()
        .find_map(|a| a.strip_prefix("--dirty="))
        .and_then(|n| n.parse::<usize>().ok())
        && i < wb.tabs.len()
    {
        wb.tabs[i].editor.engine.insert_text(" ");
    }
    let mode = args.iter().find_map(|a| a.strip_prefix("--mode=")).map_or(
        super::view_mode::ViewMode::Edit,
        super::view_mode::ViewMode::from_key,
    );
    for i in 0..wb.tabs.len() {
        wb.tabs[i].mode = mode;
        wb.apply_mode_to(i);
    }
    wb.mode = mode;
    // --active=N：第 N 个标签（从 0 起）是活动标签。
    if let Some(i) = args
        .iter()
        .find_map(|a| a.strip_prefix("--active="))
        .and_then(|n| n.parse().ok())
    {
        wb.activate_tab(i);
    }
    let scale = args
        .iter()
        .find_map(|a| a.strip_prefix("--scale="))
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(1.0);
    let mut target =
        Offscreen::with_fonts(w, h, scale, &wb.fonts.font_set()).map_err(|e| e.to_string())?;
    let mut ctx = Context::new(super::look::ui_theme(&wb.theme, 16.0));
    let t = std::time::Instant::now();
    ctx.frame(&mut target, &mut wb);
    let first = t.elapsed();
    // --settings 或 --settings=N：打开设置，停在第 N 页。
    if let Some(page) = args.iter().find(|a| a.starts_with("--settings")) {
        wb.open_settings();
        wb.settings_tab = page
            .strip_prefix("--settings=")
            .and_then(|n| n.parse().ok())
            .unwrap_or(0);
    }
    if flag("--palette") {
        wb.open_palette(false);
    }
    if flag("--files") {
        wb.sidebar = Some(super::Side::Files);
    }
    if flag("--welcome") {
        wb.tabs[0].editor.path = None;
    }
    // --select=a,b：选中一段（字节偏移），看选区浮条。
    if let Some((a, b)) = args
        .iter()
        .find_map(|a| a.strip_prefix("--select="))
        .and_then(|s| s.split_once(','))
        .and_then(|(a, b)| Some((a.parse::<usize>().ok()?, b.parse::<usize>().ok()?)))
    {
        wb.editor_mut().select_range(a..b);
    }
    if flag("--menu") {
        wb.open_menu((400.0, 300.0));
    }
    // --click=x,y：在该处按下再松开（逻辑像素），可给多个。
    for (x, y) in args
        .iter()
        .filter_map(|a| a.strip_prefix("--click="))
        .filter_map(|s| s.split_once(','))
        .filter_map(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)))
    {
        ctx.input.pointer = Some((x, y));
        ctx.frame(&mut target, &mut wb);
        ctx.input.pressed = true;
        ctx.input.down = true;
        ctx.frame(&mut target, &mut wb);
        ctx.input.released = true;
        ctx.input.down = false;
        ctx.frame(&mut target, &mut wb);
        eprintln!(
            "点击 ({x}, {y})：设置={} 面板={} 菜单={}",
            wb.show_settings,
            wb.palette.is_some(),
            wb.menu.is_some()
        );
    }
    // --keys=a|b|…：依次按键或打字，一项一帧。认得的快捷键（Enter、Backspace、Ctrl+K…）当按键，其余当文字。
    if let Some(keys) = args.iter().find_map(|a| a.strip_prefix("--keys=")) {
        wb.focus_editor();
        ctx.frame(&mut target, &mut wb);
        for k in keys.split('|') {
            match cpui::Shortcut::parse(k).filter(|_| k.chars().count() > 1) {
                Some(s) => {
                    ctx.input.shortcuts.push(s);
                    if let cpui::KeyCode::Named(n) = s.key {
                        ctx.input.push_key(n);
                    }
                }
                None => ctx.input.text.push_str(k),
            }
            ctx.frame(&mut target, &mut wb);
            ctx.frame(&mut target, &mut wb);
        }
        let e = &wb.editor().engine;
        let (text, at) = (e.buffer().text(), e.buffer().selection().head);
        eprintln!("按键后：{:?}", format!("{}|{}", &text[..at], &text[at..]));
    }
    if flag("--link") {
        wb.open_link_dialog();
    }
    // --card：用选区打开分享卡片，等预览和模板缩略图出来（后台渲染）。
    if flag("--card") {
        wb.open_card();
        for _ in 0..500 {
            ctx.frame(&mut target, &mut wb);
            if wb
                .card
                .as_ref()
                .is_none_or(|c| c.preview.is_some() && !c.thumbs.is_empty())
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    // --sheet：打开导出图片，等第一张预览出来。
    if flag("--sheet") {
        wb.open_sheet();
        for _ in 0..1000 {
            ctx.frame(&mut target, &mut wb);
            if wb
                .sheet
                .as_ref()
                .is_none_or(|d| !d.tiles.is_empty() || d.error.is_some())
            {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if let Some(d) = &wb.sheet {
            eprintln!("导出图片：已渲染 {} 个预览块，共 {} 张，错误 {:?}", d.tiles.len(), d.count, d.error);
        }
    }
    // --scroll=比例：正文滚到这个位置（看阅读进度线）。
    if let Some(r) = args
        .iter()
        .find_map(|a| a.strip_prefix("--scroll="))
        .and_then(|n| n.parse::<f32>().ok())
    {
        wb.editor_mut().set_scroll_ratio(r);
        ctx.frame(&mut target, &mut wb);
    }
    // --hover=x,y：指针停在该处再截（看悬停才出现的按钮）。
    if let Some((x, y)) = args
        .iter()
        .find_map(|a| a.strip_prefix("--hover="))
        .and_then(|s| s.split_once(','))
        .and_then(|(x, y)| Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?)))
    {
        ctx.input.pointer = Some((x, y));
    }
    // --wait=毫秒：多等一会儿（文件夹索引等后台工作）。
    let wait = args
        .iter()
        .find_map(|a| a.strip_prefix("--wait="))
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    for _ in 0..30 + wait / 10 {
        std::thread::sleep(std::time::Duration::from_millis(10));
        ctx.frame(&mut target, &mut wb);
    }
    // --wheel=N：在正文上滚 N 格（走整块搬移），再和整帧重画的结果逐像素比对。
    if let Some(n) = args
        .iter()
        .find_map(|a| a.strip_prefix("--wheel="))
        .and_then(|s| s.parse::<i32>().ok())
    {
        let mut slow = std::time::Duration::ZERO;
        for _ in 0..n {
            ctx.input.pointer = Some((w * 0.6, h * 0.5));
            ctx.input.scroll = -1.0;
            let t = std::time::Instant::now();
            ctx.frame(&mut target, &mut wb);
            slow = slow.max(t.elapsed());
            for _ in 0..12 {
                std::thread::sleep(std::time::Duration::from_millis(16));
                let t = std::time::Instant::now();
                ctx.frame(&mut target, &mut wb);
                slow = slow.max(t.elapsed());
            }
        }
        let blitted = target.snapshot().pixels.clone();
        target.invalidate();
        ctx.frame(&mut target, &mut wb);
        let full = &target.snapshot().pixels;
        let diff = blitted
            .iter()
            .zip(full.iter())
            .filter(|(a, b)| a != b)
            .count();
        eprintln!("滚动 {n} 格：最慢一帧 {slow:?}，与整帧重画不同的像素 {diff}");
    }
    eprintln!("首帧 {first:?}");
    let s = target.snapshot();
    let mut img = image::RgbaImage::new(s.width, s.height);
    for (i, p) in s.pixels.iter().enumerate() {
        img.put_pixel(
            i as u32 % s.width,
            i as u32 / s.width,
            image::Rgba([(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]),
        );
    }
    img.save(out).map_err(|e| e.to_string())
}
