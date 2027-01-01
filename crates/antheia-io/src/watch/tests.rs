use super::*;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

/// 这些测试共用进程级监视服务。macOS 的 FSEvents 偶尔会在事件丢失时发出
/// 不带路径的重扫，并行测试产生的文件事件会让另一个测试也收到合理的重扫。
/// 真实系统监视器测试串行运行，避免把测试之间的干扰当成同目录文件串线。
static WATCH_TEST_LOCK: Mutex<()> = Mutex::new(());

fn serialize_watcher_test() -> MutexGuard<'static, ()> {
    WATCH_TEST_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("antheia-watch-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn relative_to_current_dir(path: &Path) -> Option<PathBuf> {
    let current = std::env::current_dir().unwrap();
    let current: Vec<_> = current.components().collect();
    let target: Vec<_> = path.components().collect();
    if current.first() != target.first() {
        return None;
    }
    let shared = current
        .iter()
        .zip(&target)
        .take_while(|(a, b)| a == b)
        .count();
    let mut relative = PathBuf::new();
    for _ in &current[shared..] {
        relative.push("..");
    }
    for component in &target[shared..] {
        relative.push(component.as_os_str());
    }
    Some(relative)
}

#[test]
fn same_file_matches_literally_and_by_name() {
    let a = Path::new("docs/a.md");
    let b = Path::new("./docs/a.md");
    // canonicalize 对不存在的路径会失败，此时退化到文件名比较
    assert!(same_file(a, b), "文件名相同应当算命中");
    assert!(!same_file(a, Path::new("docs/b.md")), "文件名不同不该命中");
    assert!(same_file(a, a), "同一个路径必须命中");
}

#[test]
fn non_write_events_are_ignored() {
    let target = PathBuf::from("x.md");
    // 只有 Access 的事件不算「被改了」—— 否则我们自己读文件
    // 都会触发「外部修改」提示
    let ev = notify::Event {
        kind: notify::EventKind::Access(notify::event::AccessKind::Read),
        paths: vec![target.clone()],
        attrs: Default::default(),
    };
    assert!(
        change_from_event(&ev, &target).is_none(),
        "读文件不该算改动"
    );
}

#[test]
fn events_for_other_files_are_ignored() {
    let target = PathBuf::from("target.md");
    let ev = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Any),
        paths: vec![PathBuf::from("other.md")],
        attrs: Default::default(),
    };
    // 监听的是目录，同目录下的其它文件改动必须被过滤掉
    assert!(change_from_event(&ev, &target).is_none());
}

#[test]
fn rescans_are_scoped_by_path_unless_the_path_is_unknown() {
    use notify::event::Flag;

    let target = Path::new("target.md");
    let other = notify::Event::new(notify::EventKind::Access(notify::event::AccessKind::Read))
        .add_path(PathBuf::from("other.md"))
        .set_flag(Flag::Rescan);
    assert!(change_from_event(&other, target).is_none());

    let pathless = notify::Event::new(notify::EventKind::Any).set_flag(Flag::Rescan);
    assert_eq!(change_from_event(&pathless, target).unwrap().path, target);
}

#[test]
fn a_rescan_of_the_parent_directory_still_rechecks_the_target() {
    use notify::event::Flag;

    let dir = test_dir("rescan-parent");
    let target = dir.join("target.md");
    std::fs::write(&target, "content").unwrap();
    let event = notify::Event::new(notify::EventKind::Any)
        .add_path(dir.clone())
        .set_flag(Flag::Rescan);
    assert_eq!(change_from_event(&event, &target).unwrap().path, target);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn watcher_error_requests_a_disk_recheck() {
    let target = Path::new("target.md");
    let error = notify::Error::generic("synthetic watcher error");
    assert_eq!(
        change_from_result(&Err(error), target).unwrap().path,
        target
    );
}

#[test]
fn both_rename_paths_are_checked() {
    use notify::event::{ModifyKind, RenameMode};

    let target = PathBuf::from("target.md");
    let rename = notify::EventKind::Modify(ModifyKind::Name(RenameMode::Both));
    let into = notify::Event::new(rename)
        .add_path(PathBuf::from("temporary"))
        .add_path(target.clone());
    let away = notify::Event::new(rename)
        .add_path(target.clone())
        .add_path(PathBuf::from("renamed.md"));
    assert!(change_from_event(&into, &target).is_some());
    assert!(change_from_event(&away, &target).is_some());
}

#[test]
fn a_modify_event_for_the_target_is_reported() {
    let dir = std::env::temp_dir().join(format!("antheia-watch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.md");
    std::fs::write(&file, "hi").unwrap();
    let ev = notify::Event {
        kind: notify::EventKind::Modify(notify::event::ModifyKind::Any),
        paths: vec![file.clone()],
        attrs: Default::default(),
    };
    let c = change_from_event(&ev, &file).expect("目标文件被改应当上报");
    assert_eq!(c.path, file);
    assert!(c.modified.is_some(), "应当带上 mtime");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 端到端：真的改文件，真的收到事件。
#[test]
fn a_real_write_is_detected() {
    let _serial = serialize_watcher_test();
    let dir = std::env::temp_dir().join(format!("antheia-watch-e2e-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.md");
    std::fs::write(&file, "before").unwrap();

    let w = FileWatcher::watch(&file).expect("应当能开始侦测");
    // 等侦测器真正就绪（不同平台上注册需要一点时间）
    std::thread::sleep(Duration::from_millis(150));
    std::fs::write(&file, "after").unwrap();

    // debounce 200ms + 余量
    let mut got = None;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(25));
        if let Some(c) = w.try_recv() {
            got = Some(c);
            break;
        }
    }
    assert!(got.is_some(), "真实写入必须被侦测到");
    assert_eq!(got.unwrap().path, file);
    let _ = std::fs::remove_dir_all(&dir);
}

fn wait_for_change(watcher: &FileWatcher) -> ExternalChange {
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        if let Some(change) = watcher.try_recv() {
            return change;
        }
    }
    panic!("文件系统改动未在测试窗口内到达");
}

#[test]
fn atomic_replace_keeps_directory_watch_alive() {
    let _serial = serialize_watcher_test();
    let dir = test_dir("replace");
    let file = dir.join("note.md");
    std::fs::write(&file, "before").unwrap();
    let watcher = FileWatcher::watch(&file).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    crate::write_atomic(&file, "after").unwrap();
    assert_eq!(wait_for_change(&watcher).path, file);

    std::fs::write(&file, "after again").unwrap();
    assert_eq!(wait_for_change(&watcher).path, file);
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn delete_and_recreate_is_reported() {
    let _serial = serialize_watcher_test();
    let dir = test_dir("recreate");
    let file = dir.join("note.md");
    std::fs::write(&file, "before").unwrap();
    let watcher = FileWatcher::watch(&file).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    std::fs::remove_file(&file).unwrap();
    let removed = wait_for_change(&watcher);
    assert_eq!(removed.path, file);
    assert!(removed.modified.is_none());
    std::fs::write(&file, "recreated").unwrap();
    let recreated = wait_for_change(&watcher);
    assert_eq!(recreated.path, file);
    assert!(recreated.modified.is_some());
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn rename_away_and_back_keeps_directory_watch_alive() {
    let _serial = serialize_watcher_test();
    let dir = test_dir("rename");
    let file = dir.join("note.md");
    let renamed = dir.join("renamed.md");
    std::fs::write(&file, "before").unwrap();
    let watcher = FileWatcher::watch(&file).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    std::fs::rename(&file, &renamed).unwrap();
    assert_eq!(wait_for_change(&watcher).path, file);
    std::fs::rename(&renamed, &file).unwrap();
    assert_eq!(wait_for_change(&watcher).path, file);
    std::fs::write(&file, "after").unwrap();
    assert_eq!(wait_for_change(&watcher).path, file);
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn relative_path_events_match_the_registered_path() {
    let _serial = serialize_watcher_test();
    let dir = test_dir("relative");
    let file = dir.join("note.md");
    std::fs::write(&file, "before").unwrap();
    let Some(relative_file) = relative_to_current_dir(&file) else {
        std::fs::remove_dir_all(&dir).unwrap();
        return;
    };
    assert!(relative_file.is_relative());
    let watcher = FileWatcher::watch(&relative_file).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    std::fs::write(&file, "after").unwrap();
    let change = wait_for_change(&watcher);
    assert_eq!(change.path, relative_file);
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
}

/// drop 一个 watcher 必须很快返回（回归测试）。
///
/// 这条测的是真机上一个致命 bug：后台线程等文件事件时看不到停止信号，
/// 撤销时的 `join()` 会一直等下去 —— 文件不动就永不返回。真机表现是
/// 「Ctrl+N（新建标签）直接卡死」：换文档要停掉旧 watcher。现在停止是
/// 通道里的一条消息，线程立刻醒来。
///
/// 用一个真实文件（watcher 要读目录）但没有后续改动，然后测 drop 耗时。
/// 阈值取 3 秒：修好后实测在毫秒量级，离阈值很远；
/// 而 bug 状态下是永不返回。
#[test]
fn dropping_a_watcher_returns_promptly() {
    let _serial = serialize_watcher_test();
    let dir = std::env::temp_dir().join(format!("antheia-watch-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("doc.md");
    std::fs::write(&file, "# hi\n").unwrap();

    let watcher = FileWatcher::watch(&file).expect("watcher 应该能起来");
    let start = std::time::Instant::now();
    drop(watcher);
    let took = start.elapsed();

    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        took < std::time::Duration::from_secs(3),
        "drop watcher 花了 {took:?} —— 后台线程大概又卡在无超时的 recv 上了"
    );
}

#[test]
fn files_and_directory_share_one_watch_per_directory() {
    let _serial = serialize_watcher_test();
    let dir = test_dir("shared");
    let (a, b) = (dir.join("a.md"), dir.join("b.md"));
    std::fs::write(&a, "a").unwrap();
    std::fs::write(&b, "b").unwrap();
    let wa = FileWatcher::watch(&a).unwrap();
    let wb = FileWatcher::watch(&b).unwrap();
    let wd = crate::DirWatcher::watch(&dir, || {}).unwrap();
    assert_eq!(hub::refs(&dir), 3);
    std::thread::sleep(Duration::from_millis(150));

    // 改 a 只报给 a。
    std::fs::write(&a, "a2").unwrap();
    assert_eq!(wait_for_change(&wa).path, a);
    std::thread::sleep(hub::QUIET * 2);
    #[cfg(target_os = "macos")]
    {
        // FSEvents 在事件可能丢失时会要求所有监视目标重新读盘。应用按内容
        // 比对，这种重扫不会误报为修改；但通知仍必须指向订阅者自己的文件。
        while let Some(change) = wb.try_recv() {
            assert_eq!(change.path, b);
        }
        let _ = wd.take_changed();
    }
    #[cfg(not(target_os = "macos"))]
    {
        assert!(wb.try_recv().is_none());
        assert!(!wd.take_changed(), "内容修改不影响列表");
    }

    drop((wa, wb, wd));
    assert_eq!(hub::refs(&dir), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn directory_changes_are_debounced_into_one_wake() {
    let _serial = serialize_watcher_test();
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let dir = test_dir("burst");
    let other = test_dir("burst-other");
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&wakes);
    let watcher = crate::DirWatcher::watch(&dir, move || {
        count.fetch_add(1, Ordering::Relaxed);
    })
    .unwrap();
    let _elsewhere = crate::DirWatcher::watch(&other, || {}).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    // 别的目录和非 Markdown 文件不算。
    std::fs::write(other.join("x.md"), "x").unwrap();
    std::fs::write(dir.join("image.png"), "png").unwrap();
    std::thread::sleep(hub::QUIET * 3);
    assert!(!watcher.take_changed());
    assert_eq!(wakes.load(Ordering::Relaxed), 0);

    // 一阵新增、改名只叫醒一次。
    for i in 0..5 {
        std::fs::write(dir.join(format!("n{i}.md")), "n").unwrap();
    }
    std::fs::rename(dir.join("n0.md"), dir.join("m0.md")).unwrap();
    let mut changed = false;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(25));
        if watcher.take_changed() {
            changed = true;
            break;
        }
    }
    assert!(changed, "目录改动未在测试窗口内到达");
    std::thread::sleep(hub::QUIET * 2);
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    drop(watcher);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}
