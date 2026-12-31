//! 主题与字体：读取用户的主题覆盖；字体都用本机的，设置里从本机字体中选。

use std::sync::OnceLock;

use antheia_theme::Theme;
use antheia_view::Fonts;

use crate::session::Settings;

pub fn load_theme(dark: bool) -> Theme {
    let mut theme = if dark {
        antheia_theme::DARK.clone()
    } else {
        antheia_theme::LIGHT.clone()
    };
    if let Ok(text) = std::fs::read_to_string(crate::session::data_dir().join("custom.toml"))
        && let Ok(overrides) = antheia_theme::ThemeOverride::parse(&text)
    {
        overrides.apply_to(&mut theme);
    }
    theme
}

/// 在浅色或深色主题上应用已保存的正文高亮预设。
pub(crate) fn load_theme_for_settings(settings: &Settings) -> Theme {
    let mut theme = load_theme(settings.dark_theme);
    apply_highlight_preset(&mut theme, settings);
    theme
}

pub(crate) fn apply_highlight_preset(theme: &mut Theme, settings: &Settings) {
    theme.highlight = settings.highlight().color(theme.appearance);
}

/// 正文、英文、代码、公式、界面字体及字重。
pub(crate) fn fonts(settings: &Settings) -> Fonts {
    let chain = |pick: &str, defaults: &[&str]| {
        let picked = Some(pick.trim())
            .filter(|p| !p.is_empty())
            .map(String::from);
        picked
            .into_iter()
            .chain(defaults.iter().map(|d| d.to_string()))
            .collect()
    };
    const SANS: &[&str] = &[
        "Segoe UI",
        "Microsoft YaHei UI",
        "PingFang SC",
        "Noto Sans CJK SC",
        "Noto Sans",
        "DejaVu Sans",
    ];
    let prose: Vec<String> = chain(&settings.font_family, SANS);
    let english = if settings.english_font.trim().is_empty() {
        prose.clone()
    } else {
        chain(&settings.english_font, &[])
    };
    Fonts {
        prose,
        english,
        mono: chain(
            &settings.mono_font,
            &[
                "Cascadia Mono",
                "Consolas",
                "JetBrains Mono",
                "Menlo",
                "DejaVu Sans Mono",
            ],
        ),
        math: chain(
            &settings.math_font,
            &["Cambria Math", "STIX Two Math", "Latin Modern Math"],
        ),
        ui: chain(&settings.ui_font, SANS),
        prose_weight: settings.prose_weight,
        english_weight: if settings.english_font.trim().is_empty() {
            settings.prose_weight
        } else {
            settings.english_weight
        },
        mono_weight: settings.mono_weight,
        math_weight: settings.math_weight,
        ui_weight: settings.ui_weight,
    }
}

/// 本机字体的名字：全部，和其中的等宽字体。读字体文件较慢，第一次要时在后台读，读好之前为 `None`。
pub(crate) fn installed() -> Option<&'static (Vec<String>, Vec<String>)> {
    static LIST: OnceLock<(Vec<String>, Vec<String>)> = OnceLock::new();
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        std::thread::spawn(|| {
            let all = cpui_render::installed_fonts();
            let names = |mono: bool| {
                all.iter()
                    .filter(|f| !mono || f.monospaced)
                    .map(|f| f.name.clone())
                    .collect()
            };
            let _ = LIST.set((names(false), names(true)));
        });
    });
    LIST.get()
}

/// The installed font metadata, ready after the background font scan completes.
pub(crate) fn installed_families() -> Option<&'static [cpui_render::FontFamily]> {
    installed().map(|_| cpui_render::installed_fonts())
}

#[cfg(test)]
mod tests {
    use antheia_theme::{Appearance, HighlightPreset};

    use super::{apply_highlight_preset, fonts, load_theme_for_settings};
    use crate::session::Settings;

    #[test]
    fn english_font_and_weight_follow_prose_until_overridden() {
        let settings = Settings {
            font_family: "Georgia".into(),
            prose_weight: 500,
            ..Settings::default()
        };

        let selected = fonts(&settings);

        assert_eq!(selected.prose.first().map(String::as_str), Some("Georgia"));
        assert_eq!(selected.english, selected.prose);
        assert_eq!(selected.english_weight, 500);
    }

    #[test]
    fn role_fonts_and_weights_reach_the_view_font_set() {
        let settings = Settings {
            font_family: "Body".into(),
            english_font: "English".into(),
            math_font: "Math".into(),
            ui_font: "Interface".into(),
            mono_font: "Code Mono".into(),
            prose_weight: 400,
            english_weight: 600,
            math_weight: 700,
            ui_weight: 500,
            mono_weight: 300,
            ..Settings::default()
        };

        let set = fonts(&settings).font_set();

        assert_eq!(set.stacks[0].weight.unwrap().0, 400);
        assert_eq!(set.stacks[1].weight.unwrap().0, 600);
        assert_eq!(set.stacks[2].weight.unwrap().0, 700);
        assert_eq!(set.weights.ui.0, 500);
        assert_eq!(set.weights.mono.0, 300);
    }

    #[test]
    fn highlight_preset_is_applied_for_both_appearances() {
        for dark_theme in [false, true] {
            let settings = Settings {
                dark_theme,
                highlight_preset: HighlightPreset::Blue.key().into(),
                ..Settings::default()
            };
            let theme = load_theme_for_settings(&settings);
            assert_eq!(
                theme.highlight,
                HighlightPreset::Blue.color(theme.appearance)
            );
        }
    }

    #[test]
    fn highlight_uses_the_export_appearance_on_light_paper() {
        let settings = Settings {
            dark_theme: true,
            highlight_preset: HighlightPreset::Green.key().into(),
            ..Settings::default()
        };
        let mut paper = antheia_theme::LIGHT.clone();
        apply_highlight_preset(&mut paper, &settings);
        assert_eq!(
            paper.highlight,
            HighlightPreset::Green.color(Appearance::Light)
        );
        assert_eq!(
            paper.search_highlight,
            antheia_theme::LIGHT.search_highlight
        );
        assert_eq!(paper.syntax, antheia_theme::LIGHT.syntax);
    }
}
