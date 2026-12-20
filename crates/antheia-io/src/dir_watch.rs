//! 目录级改动侦测：一个目录里的 Markdown 文件新增、删除或改名时置位，供侧栏重读列表。
//! 只关心「列表可能变了」，不上报具体文件；内容修改由 [`crate::FileWatcher`] 负责。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use notify::{EventKind, RecursiveMode, Watcher as _};

use crate::is_markdown_path;

/// 盯住一个目录（不递归）。drop 掉就停止侦测。
pub struct DirWatcher {
    _watcher: notify::RecommendedWatcher,
    changed: Arc<AtomicBool>,
    dir: PathBuf,
}

impl DirWatcher {
    /// 开始盯 `dir`；有改动时置位并调用 `on_change`（在侦测线程上，用来叫醒界面）。
    pub fn watch(dir: &Path, on_change: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        let changed = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&changed);
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            if lists_change(&res) && !flag.swap(true, Ordering::Relaxed) {
                on_change();
            }
        })
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        watcher
            .watch(dir, RecursiveMode::NonRecursive)
            .map_err(|e| std::io::Error::other(e.to_string()))?;
        Ok(Self {
            _watcher: watcher,
            changed,
            dir: dir.to_path_buf(),
        })
    }

    /// 被侦测的目录。
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// 上次取之后是否有改动；取完清零。
    pub fn take_changed(&self) -> bool {
        self.changed.swap(false, Ordering::Relaxed)
    }
}

/// 新增、删除或改名会影响 Markdown 列表，通知丢失和监听错误也需要重新读取目录。
fn lists_change(result: &notify::Result<notify::Event>) -> bool {
    use notify::event::ModifyKind;
    let Ok(event) = result else {
        return true;
    };
    let kind = matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))
    );
    event.need_rescan() || kind && event.paths.iter().any(|p| is_markdown_path(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    use notify::event::{CreateKind, DataChange, ModifyKind, RenameMode};

    fn ev(kind: EventKind, path: &str) -> notify::Result<notify::Event> {
        Ok(notify::Event {
            kind,
            paths: vec![PathBuf::from(path)],
            attrs: Default::default(),
        })
    }

    #[test]
    fn only_markdown_add_remove_rename_count() {
        assert!(lists_change(&ev(
            EventKind::Create(CreateKind::File),
            "a.md"
        )));
        assert!(lists_change(&ev(
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)),
            "b.markdown"
        )));
        assert!(!lists_change(&ev(
            EventKind::Create(CreateKind::File),
            "a.png"
        )));
        assert!(!lists_change(&ev(
            EventKind::Modify(ModifyKind::Data(DataChange::Content)),
            "a.md"
        )));
        assert!(!lists_change(&ev(
            EventKind::Access(notify::event::AccessKind::Read),
            "a.md"
        )));
    }

    #[test]
    fn rescan_event_without_paths_marks_directory_changed() {
        use notify::event::Flag;

        let event = notify::Event::new(EventKind::Any).set_flag(Flag::Rescan);
        assert!(lists_change(&Ok(event)));
    }

    #[test]
    fn watcher_error_marks_directory_changed() {
        let error = notify::Error::generic("synthetic watcher error");
        assert!(lists_change(&Err(error)));
    }
}
