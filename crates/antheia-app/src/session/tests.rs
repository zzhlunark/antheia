//! 会话数据的单元测试：恢复草稿标识、显示文件名、表格列宽往返。

use super::*;

#[cfg(test)]
mod slot_tests {
    use super::slot_of_file_name;

    #[test]
    fn recovery_file_names_accept_legacy_and_unique_identifiers() {
        assert_eq!(slot_of_file_name("recovery-0.json"), Some("0".into()));
        assert_eq!(slot_of_file_name("recovery-7.json"), Some("7".into()));
        assert_eq!(
            slot_of_file_name("recovery-42-1730000000000000000-3.json"),
            Some("42-1730000000000000000-3".into())
        );
    }

    #[test]
    fn new_recovery_identifiers_are_unique_and_valid() {
        let first = crate::session::next_recovery_slot();
        let second = crate::session::next_recovery_slot();

        assert_ne!(first, second);
        assert!(slot_of_file_name(&format!("recovery-{first}.json")).is_some());
        assert!(slot_of_file_name(&format!("recovery-{second}.json")).is_some());
    }

    /// 不相关的文件不能被当成恢复快照。
    #[test]
    fn unrelated_files_are_not_recovery_snapshots() {
        for name in [
            "settings.json",
            "recovery.json",
            "recovery-.json",
            "recovery-x.json",
            "recovery-1.tmp",
            "recovery-1-2.json",
            "recovery-1-2-a.json",
            "recovery-1/2/3.json",
        ] {
            assert_eq!(slot_of_file_name(name), None, "{name}");
        }
    }
}

#[cfg(test)]
mod file_name_tests {
    use super::display_file_name;
    use std::path::Path;

    #[test]
    fn markdown_extensions_are_hidden_only_when_requested() {
        assert!(!crate::session::Settings::default().show_file_extensions);
        assert_eq!(
            display_file_name(Path::new("notes/蛇我其谁.MD"), false),
            "蛇我其谁"
        );
        assert_eq!(
            display_file_name(Path::new("notes/蛇我其谁.MD"), true),
            "蛇我其谁.MD"
        );
        assert_eq!(
            display_file_name(Path::new("notes/image.png"), false),
            "image.png"
        );
    }
}

#[cfg(test)]
mod auto_update_setting_tests {
    use super::Settings;

    #[test]
    fn automatic_updates_are_on_for_new_and_older_settings() {
        assert!(Settings::default().auto_update);
        let old_settings = r#"{"autosave":true,"sidebar":true,"sidebar_tab":"outline","view_mode":"edit","font_size":16.0,"recent":[]}"#;
        let loaded: Settings = serde_json::from_str(old_settings).unwrap();
        assert!(loaded.auto_update);
        let disabled = old_settings.replace(
            "\"autosave\":true",
            "\"autosave\":true,\"auto_update\":false",
        );
        let loaded: Settings = serde_json::from_str(&disabled).unwrap();
        assert!(!loaded.auto_update);
    }
}

#[cfg(test)]
mod data_directory_tests {
    use super::migrate_data_dir;

    #[test]
    fn legacy_data_directory_is_moved_to_the_new_name() {
        let root = std::env::temp_dir().join(format!(
            "antheia-data-migration-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let legacy = root.join("Antheia-MD");
        let current = root.join("Antheia");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("settings.json"), "{}").unwrap();

        assert_eq!(migrate_data_dir(current.clone(), legacy.clone()), current);
        assert_eq!(
            std::fs::read_to_string(current.join("settings.json")).unwrap(),
            "{}"
        );
        assert!(!legacy.exists());

        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn highlight_preset_defaults_to_gray_and_round_trips() {
    use antheia_theme::HighlightPreset;

    assert_eq!(Settings::default().highlight(), HighlightPreset::Gray);
    let mut previous = serde_json::to_value(Settings::default()).unwrap();
    previous.as_object_mut().unwrap().remove("highlight_preset");
    let old: Settings = serde_json::from_value(previous.clone()).unwrap();
    assert_eq!(old.highlight(), HighlightPreset::Gray);
    previous["highlight_preset"] = "other".into();
    let unknown: Settings = serde_json::from_value(previous).unwrap();
    assert_eq!(unknown.highlight(), HighlightPreset::Gray);

    let selected = Settings {
        highlight_preset: HighlightPreset::Green.key().into(),
        ..Settings::default()
    };
    let json = serde_json::to_string(&selected).unwrap();
    let round_trip: Settings = serde_json::from_str(&json).unwrap();
    assert_eq!(round_trip.highlight(), HighlightPreset::Green);
}

#[cfg(test)]
mod font_setting_tests {
    use super::Settings;

    #[test]
    fn older_settings_keep_existing_fonts_and_default_new_font_roles() {
        let old = r#"{"autosave":true,"sidebar":true,"sidebar_tab":"outline","view_mode":"edit","font_size":16.0,"font_family":"Georgia","ui_font":"Arial","mono_font":"Consolas","recent":[]}"#;
        let loaded: Settings = serde_json::from_str(old).unwrap();

        assert_eq!(loaded.font_family, "Georgia");
        assert_eq!(loaded.ui_font, "Arial");
        assert_eq!(loaded.mono_font, "Consolas");
        assert!(loaded.english_font.is_empty());
        assert!(loaded.math_font.is_empty());
        assert!(loaded.card_font.is_empty());
        assert!(loaded.card_english_font.is_empty());
        assert_eq!(
            [
                loaded.prose_weight,
                loaded.english_weight,
                loaded.mono_weight,
                loaded.math_weight,
                loaded.ui_weight,
                loaded.card_weight,
                loaded.card_english_weight,
            ],
            [400; 7]
        );
    }

    #[test]
    fn legacy_script_font_settings_load_as_chinese_card_font() {
        let mut legacy = serde_json::to_value(Settings::default()).unwrap();
        let object = legacy.as_object_mut().unwrap();
        object.remove("card_font");
        object.remove("card_weight");
        object.insert("script_font".into(), "KaiTi".into());
        object.insert("script_weight".into(), 500.into());
        let loaded: Settings = serde_json::from_value(legacy).unwrap();

        assert_eq!(loaded.card_font, "KaiTi");
        assert_eq!(loaded.card_weight, 500);
        assert!(loaded.card_english_font.is_empty());
    }

    #[test]
    fn card_font_defaults_follow_matching_prose_roles() {
        let settings = Settings {
            font_family: "Chinese".into(),
            english_font: "Latin".into(),
            prose_weight: 500,
            english_weight: 600,
            ..Settings::default()
        };

        assert_eq!(settings.card_fonts(), [("Chinese", 500), ("Latin", 600)]);
    }
}

#[cfg(test)]
mod recent_view_mode_tests {
    use super::RecentFile;

    #[test]
    fn older_recent_file_records_default_to_no_view_mode() {
        let recent: RecentFile =
            serde_json::from_str(r#"{"path":"notes.md","opened_at":1,"cursor":5,"scroll":0.25}"#)
        .unwrap();

        assert_eq!(recent.view_mode, None);
    }

    #[test]
    fn recent_file_view_mode_round_trips_as_a_small_integer() {
        let recent = RecentFile {
            path: "notes.md".into(),
            opened_at: 1,
            cursor: 5,
            scroll: 0.25,
            view_mode: Some(2),
        };
        let json = serde_json::to_string(&recent).unwrap();
        let loaded: RecentFile = serde_json::from_str(&json).unwrap();

        assert_eq!(loaded.view_mode, Some(2));
    }
}
