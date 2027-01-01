use std::path::Path;

use super::*;

fn fonts() -> antheia_view::Fonts {
    antheia_view::Fonts {
        prose: vec!["Noto Sans CJK SC".into(), "DejaVu Sans".into()],
        english: vec!["DejaVu Sans".into()],
        mono: vec!["DejaVu Sans Mono".into()],
        ..Default::default()
    }
}

fn job(source: &str, prefs: SheetPrefs) -> Job {
    Job {
        source: source.into(),
        path: None,
        theme: if prefs.theme == 2 {
            antheia_theme::DARK.clone()
        } else {
            antheia_theme::LIGHT.clone()
        },
        fonts: fonts(),
        font_size: 16.0,
        rule: 0,
        geometry: prefs.geometry(720.0),
    }
}

fn long_doc(n: usize) -> String {
    let mut s = String::from("# Title\n\n");
    for i in 0..n {
        s.push_str(&format!("Paragraph {i}: the quick brown fox jumps over the lazy dog, again and again until the line wraps.\n\n"));
        if i % 7 == 3 {
            s.push_str("```\nfn main() {\n    println!(\"hi\");\n}\n```\n\n");
        }
        if i % 11 == 5 {
            s.push_str("| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n\n");
        }
    }
    s
}

const PAGED: SheetPrefs = SheetPrefs {
    width: 0,
    theme: 1,
    scale: 2,
    mode: 1,
    paper: 0,
};
const LONG: SheetPrefs = SheetPrefs {
    width: 0,
    theme: 1,
    scale: 2,
    mode: 0,
    paper: 0,
};

#[test]
fn pages_never_cut_inside_a_line() {
    for paper in [0, 1] {
        let prefs = SheetPrefs { paper, ..PAGED };
        let b = breaks(job(&long_doc(80), prefs)).expect("排版");
        let g = prefs.geometry(720.0);
        let slices = plan(&b, &g);
        assert!(slices.len() > 3);
        for &(s, e) in &slices {
            assert!(e - s <= g.room() + 0.01);
            for &(a, z) in b.lines() {
                assert!(
                    !(a < e - 0.01 && z > e + 0.01 && e < b.total()),
                    "第 {e} 处切开了行 {a}–{z}"
                );
                assert!(
                    !(s > 0.0 && a < s - 0.01 && z > s + 0.01),
                    "第 {s} 处切开了行 {a}–{z}"
                );
            }
        }
        let last_end = slices.last().unwrap().1;
        assert!(last_end <= b.total());
        assert!(b.lines().iter().all(|&(_, line_end)| line_end <= last_end + 0.01));
    }
}

#[test]
fn long_image_splits_under_the_limit() {
    for scale in [1, 2] {
        let prefs = SheetPrefs { scale, ..LONG };
        let g = prefs.geometry(720.0);
        let b = breaks(job(&long_doc(400), prefs)).expect("排版");
        let slices = plan(&b, &g);
        assert!(b.total() * g.scale > LIMIT_PX);
        assert!(slices.len() >= 2);
        for &s in &slices {
            let (w, h) = g.pixels(s);
            assert!(h as f32 <= LIMIT_PX, "{h} 超过上限");
            assert_eq!(w, (PHONE_W * g.scale) as u32);
        }
    }
}

#[test]
fn terminal_blanks_after_an_image_do_not_create_an_empty_png() {
    let image_path =
        std::env::temp_dir().join(format!("antheia-sheet-last-{}.png", std::process::id()));
    let red = image::RgbaImage::from_pixel(240, 88, image::Rgba([240, 0, 0, 255]));
    red.save(&image_path).unwrap();
    let file_name = image_path.file_name().unwrap().to_string_lossy();
    let mut source = format!("# Preview start\n\n![]({file_name})\n\n");
    for i in 1..=365 {
        source.push_str(&format!(
            "Paragraph {i} checks the scrolling preview and the real export layout.\n\n"
        ));
    }
    source.push_str(&format!("## Final preview marker\n\n![]({file_name})\n\n"));
    let mut job = job(&source, PAGED);
    job.path = Some(image_path.with_extension("md"));
    job.fonts = crate::theme_bridge::fonts(&crate::session::Settings::default());
    let geometry = job.geometry;
    let laid = breaks(job).unwrap();
    std::fs::remove_file(image_path).unwrap();
    let last_content = laid
        .lines()
        .iter()
        .map(|&(_, bottom)| bottom)
        .fold(0.0, f32::max);
    assert!(laid.total() - last_content > 1.0);
    let room_before_tail = (last_content + laid.total()) * 0.5;
    let geometry = Geometry {
        page: Some((
            room_before_tail + geometry.pad_top + geometry.pad_bottom + geometry.page.unwrap().1,
            geometry.page.unwrap().1,
        )),
        ..geometry
    };
    let slices = plan(&laid, &geometry);
    assert_eq!(
        slices.len(),
        1,
        "最后一张图片落在边界前时，末尾空行不能单独占页"
    );
    assert!(slices[0].1 >= last_content, "完整保留图片");
}

#[test]
fn output_size_is_width_times_scale() {
    for (scale, mode, width) in [(1, 0, 0), (2, 0, 0), (2, 1, 0), (1, 1, 1), (2, 0, 1)] {
        let prefs = SheetPrefs {
            scale,
            mode,
            width,
            ..LONG
        };
        let g = prefs.geometry(720.0);
        let mut sizes = Vec::new();
        let n = render(
            job("# Hi\n\nSome text.\n\n- a\n- b\n", prefs),
            false,
            |_, _, o| {
                assert_eq!(o.rgba.len(), (o.width * o.height * 4) as usize);
                sizes.push((o.width, o.height));
                Ok(())
            },
        )
        .expect("出图");
        assert_eq!(n, 1);
        let k = f32::from(scale);
        assert_eq!(sizes[0].0, (g.width * k) as u32);
        if let Some((h, _)) = g.page {
            assert_eq!(sizes[0].1, (h * k) as u32);
            assert!(
                (g.width / h - 0.75).abs() < 0.01 || (h / g.width - 297.0 / 210.0).abs() < 0.01
            );
        }
    }
    assert_eq!(
        SheetPrefs { width: 1, ..LONG }.geometry(640.0).width,
        640.0 + 80.0
    );
}

#[test]
fn paged_render_draws_content_and_background() {
    let mut first = None;
    let n = render(
        job(&long_doc(30), SheetPrefs { theme: 2, ..PAGED }),
        false,
        |i, _, o| {
            if i == 0 {
                first = Some(o);
            }
            Ok(())
        },
    )
    .expect("出图");
    assert!(n > 1);
    let o = first.unwrap();
    // 深色纸面上有比背景亮的字。
    let bg = &o.rgba[..3];
    assert!(o.rgba.chunks(4).any(|p| p[0] > bg[0].saturating_add(80)));
}

#[test]
fn selection_range_is_respected() {
    let text = "# A\n\nfirst paragraph\n\nsecond paragraph\n\nthird paragraph\n";
    let at = text.find("second").unwrap();
    let sel = at..at + "second paragraph".len();
    assert_eq!(source_of(text, sel.clone(), true), "second paragraph");
    assert_eq!(source_of(text, sel.clone(), false), text);
    assert_eq!(source_of(text, 3..3, true), text);
    let whole = breaks(job(text, LONG)).unwrap().total();
    let part = breaks(job(source_of(text, sel, true), LONG))
        .unwrap()
        .total();
    assert!(part > 0.0 && part < whole / 2.0);
}

#[test]
fn file_names_number_the_parts() {
    let p = Path::new("/tmp/doc.png");
    assert_eq!(file_names(p, 1), vec![p.to_path_buf()]);
    let names = file_names(p, 3);
    assert_eq!(names[0], Path::new("/tmp/doc-01.png"));
    assert_eq!(names[2], Path::new("/tmp/doc-03.png"));
}

#[test]
fn prefs_round_trip_through_settings() {
    let mut s = crate::session::Settings::default();
    s.image_export = SheetPrefs {
        width: 1,
        theme: 2,
        scale: 1,
        mode: 1,
        paper: 1,
    };
    let json = serde_json::to_string(&s).unwrap();
    let back: crate::session::Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(back.image_export, s.image_export);
    // 旧设置没有这一项：用默认。
    let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
    v.as_object_mut().unwrap().remove("image_export");
    let old: crate::session::Settings = serde_json::from_value(v).unwrap();
    assert_eq!(old.image_export, SheetPrefs::default());
}

#[test]
fn preview_uses_export_page_count_and_renders_the_final_tile() {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    let mut source = long_doc(400);
    source.push_str("Final paragraph.\n");
    for prefs in [LONG, PAGED] {
        let geometry = prefs.geometry(720.0);
        let slices = plan(&breaks(job(&source, prefs)).expect("排版"), &geometry);
        assert!(slices.len() > 1);
        let mut preview = PreviewRenderer::new(
            job(&source, prefs),
            1.5,
            300.0,
            Arc::new(AtomicBool::new(false)),
        )
        .expect("预览");
        let (width, tile_height) = preview.tile_size();
        assert_eq!((width, tile_height), (450, 384));
        let heights = preview.page_heights();
        let expected = slices
            .iter()
            .map(|&slice| {
                (geometry.height_of(slice) * (width as f32 / geometry.width)).ceil() as u32
            })
            .collect::<Vec<_>>();
        assert_eq!(heights, expected);
        let page = heights.len() - 1;
        let row = (heights[page] - 1) / tile_height * tile_height;
        let last = preview.render_tile(page, row).expect("末尾图块");
        assert_eq!(last.width, width);
        assert_eq!(last.height, heights[page] - row);
        assert!(preview.render_tile(page, heights[page]).is_err());
        if prefs.mode == 1 {
            let bg = &last.rgba[..3];
            assert!(
                last.rgba.chunks_exact(4).any(|p| p[..3] != *bg),
                "末页页码应可见"
            );
        }
    }
}

#[test]
fn copies_only_the_first_image_at_export_resolution() {
    let source = long_doc(36);
    let mut rendered = 0;
    let pages = render(job(&source, PAGED), true, |index, count, output| {
        assert_eq!(index, 0);
        assert!(count > 1);
        assert_eq!(
            (output.width, output.height),
            PAGED.geometry(720.0).pixels((0.0, 0.0))
        );
        rendered += 1;
        Ok(())
    })
    .expect("复制");
    assert!(pages > 1);
    assert_eq!(rendered, 1);
}

/// 设了 `ANTHEIA_SHEET_SAMPLES=目录` 时把示例文档导出成长图与分页，人工看效果。
#[test]
fn write_samples_when_asked() {
    let Some(dir) = std::env::var_os("ANTHEIA_SHEET_SAMPLES") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let doc = std::env::var("ANTHEIA_SHEET_DOC")
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_else(|| long_doc(60));
    for (name, prefs) in [
        ("long", LONG),
        ("paged", PAGED),
        (
            "a4-dark",
            SheetPrefs {
                paper: 1,
                theme: 2,
                ..PAGED
            },
        ),
    ] {
        let target = dir.join(format!("r24-export-{name}.png"));
        let names = std::cell::RefCell::new(Vec::new());
        render(job(&doc, prefs), false, |i, n, o| {
            if names.borrow().is_empty() {
                *names.borrow_mut() = file_names(&target, n);
            }
            std::fs::write(&names.borrow()[i], encode_png(&o)?).map_err(|e| e.to_string())
        })
        .expect("出图");
    }
}
