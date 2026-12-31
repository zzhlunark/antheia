//! 正文高亮预设的默认值、稳定键名和对比度。

use super::*;

#[test]
fn highlight_presets_carry_body_text_in_both_appearances() {
    for t in [&DARK, &LIGHT] {
        assert_eq!(t.highlight, HighlightPreset::Gray.color(t.appearance));
        assert_eq!(t.highlight.r, t.highlight.g);
        assert_eq!(t.highlight.g, t.highlight.b);
        for (preset, _) in HighlightPreset::ALL {
            let color = preset.color(t.appearance);
            let contrast = t.text.contrast(color);
            assert_ne!(color, t.bg);
            assert!(contrast >= 4.5, "{} {preset:?}: {contrast:.2}:1", t.name);
        }
    }
}

#[test]
fn highlight_presets_have_stable_keys_and_a_gray_fallback() {
    assert_eq!(HighlightPreset::default(), HighlightPreset::Gray);
    for (preset, _) in HighlightPreset::ALL {
        assert_eq!(HighlightPreset::from_key(preset.key()), preset);
    }
    assert_eq!(HighlightPreset::from_key("unknown"), HighlightPreset::Gray);
}
