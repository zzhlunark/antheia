//! 关联的文件夹：打开即关联，重启后仍在侧栏；每个文件夹记住自己上次打开的文件与收起的目录。
//! 旧版的「固定文件夹」读入时并入关联。

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Settings;

/// 一个关联文件夹上次的样子：重新关联或下次启动时照着恢复。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FolderState {
    /// 这个文件夹里打开着的文件，按标签顺序。
    pub open: Vec<String>,
    /// 当时正在看的那一个。
    pub active: Option<String>,
    /// 收起的目录（含文件夹本身）。
    pub folded: Vec<String>,
}

/// 最多记住多少个文件夹的状态（解除关联的也留着，重新关联时还能恢复）。
pub const FOLDER_STATE_LIMIT: usize = 32;

/// 把旧版固定的文件夹并入关联的文件夹，去重，旧字段清空（不再写回）。
pub fn migrate_folders(settings: &mut Settings) {
    for p in std::mem::take(&mut settings.pinned_folders) {
        if !settings.folders.contains(&p) {
            settings.folders.push(p);
        }
    }
    let mut seen = std::collections::HashSet::new();
    settings.folders.retain(|p| seen.insert(p.clone()));
}

/// 按当前打开的文件更新各关联文件夹的状态；`tabs` 是标签顺序的路径，`active` 是当前文件。
/// 没关联的文件夹保留旧记录；超出上限时丢掉不在关联里的旧记录。
pub fn record_folder_states(
    states: &mut BTreeMap<String, FolderState>,
    roots: &[&Path],
    tabs: &[&Path],
    active: Option<&Path>,
    folded: &[&Path],
) {
    let text = |p: &Path| p.to_string_lossy().into_owned();
    let within = |list: &[&Path], root: &Path| -> Vec<String> {
        list.iter().filter(|p| p.starts_with(root)).map(|p| text(p)).collect()
    };
    for root in roots {
        let state = FolderState {
            open: within(tabs, root),
            active: active.filter(|p| p.starts_with(root)).map(text),
            folded: within(folded, root),
        };
        states.insert(text(root), state);
    }
    if states.len() > FOLDER_STATE_LIMIT {
        let keep: Vec<String> = roots.iter().map(|r| r.to_string_lossy().into_owned()).collect();
        let extra: Vec<String> = states.keys().filter(|k| !keep.contains(k)).cloned().collect();
        for k in extra.into_iter().take(states.len() - FOLDER_STATE_LIMIT) {
            states.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_folders_migrate_into_associated() {
        let json = r#"{"autosave":true,"sidebar":true,"sidebar_tab":"files","view_mode":"edit",
            "font_size":16.0,"recent":[],"pinned_folders":["C:/a","C:/b","C:/a"]}"#;
        let mut s: Settings = serde_json::from_str(json).unwrap();
        migrate_folders(&mut s);
        assert_eq!(s.folders, vec!["C:/a".to_string(), "C:/b".to_string()]);
        assert!(s.pinned_folders.is_empty());
        // 旧字段不再写回。
        let out = serde_json::to_string(&s).unwrap();
        assert!(!out.contains("pinned_folders"));
        // 已关联的不重复。
        s.pinned_folders = vec!["C:/b".into(), "C:/c".into()];
        migrate_folders(&mut s);
        assert_eq!(s.folders, vec!["C:/a".to_string(), "C:/b".into(), "C:/c".into()]);
    }

    #[test]
    fn folder_state_records_tabs_active_and_folded_per_root() {
        let mut states = BTreeMap::new();
        states.insert("/old".to_string(), FolderState { open: vec!["/old/x.md".into()], ..Default::default() });
        let (a, b) = (Path::new("/a"), Path::new("/b"));
        let tabs = [Path::new("/a/1.md"), Path::new("/b/2.md"), Path::new("/c/3.md"), Path::new("/a/sub/4.md")];
        record_folder_states(&mut states, &[a, b], &tabs, Some(Path::new("/a/sub/4.md")), &[Path::new("/a/sub")]);
        assert_eq!(
            states["/a"],
            FolderState {
                open: vec!["/a/1.md".into(), "/a/sub/4.md".into()],
                active: Some("/a/sub/4.md".into()),
                folded: vec!["/a/sub".into()],
            }
        );
        assert_eq!(states["/b"], FolderState { open: vec!["/b/2.md".into()], ..Default::default() });
        // 解除关联的文件夹保留上次的记录。
        assert_eq!(states["/old"].open, vec!["/old/x.md".to_string()]);
    }

    #[test]
    fn folder_states_are_capped_keeping_associated_ones() {
        let mut states = BTreeMap::new();
        for i in 0..FOLDER_STATE_LIMIT + 5 {
            states.insert(format!("/gone{i:02}"), FolderState::default());
        }
        let a = Path::new("/a");
        record_folder_states(&mut states, &[a], &[], None, &[]);
        assert_eq!(states.len(), FOLDER_STATE_LIMIT);
        assert!(states.contains_key("/a"));
    }
}
