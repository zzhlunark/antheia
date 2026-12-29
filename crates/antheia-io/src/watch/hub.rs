//! 全进程共用的文件监视服务：一个 notify 监视器、一条线程，按目录引用计数。
//!
//! 打开的文件（[`crate::FileWatcher`]）与侧栏目录（[`crate::DirWatcher`]）都在这里登记。同一目录
//! 只向系统注册一次；事件按订阅分发并各自去抖：最后一个相关事件之后安静 [`QUIET`] 才上报，
//! 持续有事件时最迟 [`MAX_DELAY`] 也会上报。没有待报事件时线程一直睡着，不定时醒来；最后一个
//! 订阅撤销时停线程、放掉监视器。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher as _};

use super::ExternalChange;

/// 去抖：最后一个相关事件之后安静这么久才上报（一次保存的截断、写入、改属性、改名合成一次）。
pub(crate) const QUIET: Duration = Duration::from_millis(200);
/// 事件不断时最迟多久也报一次，免得同目录别的文件一直在写时迟迟不报。
pub(crate) const MAX_DELAY: Duration = Duration::from_millis(1000);

/// 订阅者要什么。
pub(crate) enum Want {
    /// 某个文件的内容改动。
    File { target: PathBuf, tx: Sender<ExternalChange> },
    /// 目录里 Markdown 列表可能变了：置位并叫醒界面。
    Dir { notify: Box<dyn Fn() + Send> },
}

struct Sub {
    id: u64,
    /// 规范化后的目录，事件按它归属。
    dir: PathBuf,
    want: Want,
}

enum Msg {
    Event(notify::Result<notify::Event>),
    Stop,
}

struct Hub {
    watcher: notify::RecommendedWatcher,
    tx: Sender<Msg>,
    join: Option<std::thread::JoinHandle<()>>,
    dirs: HashMap<PathBuf, usize>,
    subs: Vec<Sub>,
    next: u64,
}

static HUB: Mutex<Option<Hub>> = Mutex::new(None);

fn lock() -> std::sync::MutexGuard<'static, Option<Hub>> {
    HUB.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 登记一个订阅，返回撤销用的编号。`dir` 是要监视的目录。
pub(crate) fn subscribe(dir: &Path, want: Want) -> std::io::Result<u64> {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut guard = lock();
    if guard.is_none() {
        *guard = Some(start()?);
    }
    let hub = guard.as_mut().expect("hub started");
    let count = hub.dirs.entry(dir.clone()).or_insert(0);
    if *count == 0 {
        if let Err(e) = hub.watcher.watch(&dir, RecursiveMode::NonRecursive) {
            hub.dirs.remove(&dir);
            let idle = hub.subs.is_empty();
            let stopped = idle.then(|| guard.take()).flatten();
            drop(guard);
            stop(stopped);
            return Err(std::io::Error::other(e.to_string()));
        }
    }
    *count += 1;
    hub.next += 1;
    let id = hub.next;
    hub.subs.push(Sub { id, dir, want });
    Ok(id)
}

/// 撤销订阅；目录没人用了就不再监视，订阅全撤了就停线程。
pub(crate) fn unsubscribe(id: u64) {
    let mut guard = lock();
    let Some(hub) = guard.as_mut() else { return };
    let Some(at) = hub.subs.iter().position(|s| s.id == id) else { return };
    let sub = hub.subs.remove(at);
    if let Some(count) = hub.dirs.get_mut(&sub.dir) {
        *count -= 1;
        if *count == 0 {
            hub.dirs.remove(&sub.dir);
            let _ = hub.watcher.unwatch(&sub.dir);
        }
    }
    let stopped = hub.subs.is_empty().then(|| guard.take()).flatten();
    // 先放锁再等线程：线程分发事件时也要拿这把锁。
    drop(guard);
    stop(stopped);
}

fn stop(hub: Option<Hub>) {
    let Some(mut hub) = hub else { return };
    let _ = hub.tx.send(Msg::Stop);
    if let Some(join) = hub.join.take() {
        let _ = join.join();
    }
}

fn start() -> std::io::Result<Hub> {
    let (tx, rx) = channel();
    let events = tx.clone();
    let watcher = notify::recommended_watcher(move |res| {
        // 发送失败说明服务正在停，忽略。
        let _ = events.send(Msg::Event(res));
    })
    .map_err(|e| std::io::Error::other(e.to_string()))?;
    let join = std::thread::Builder::new()
        .name("antheia-watch".into())
        .spawn(move || run(rx))
        .map_err(std::io::Error::other)?;
    Ok(Hub { watcher, tx, join: Some(join), dirs: HashMap::new(), subs: Vec::new(), next: 0 })
}

/// 待报的改动：首次与最近一次相关事件的时刻。
struct Pending {
    first: Instant,
    last: Instant,
    change: Option<ExternalChange>,
}

impl Pending {
    fn due(&self) -> Instant {
        (self.last + QUIET).min(self.first + MAX_DELAY)
    }
}

fn run(rx: Receiver<Msg>) {
    let mut pending: HashMap<u64, Pending> = HashMap::new();
    loop {
        let msg = match pending.values().map(Pending::due).min() {
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(due) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
        };
        match msg {
            Ok(Msg::Event(result)) => collect(&result, &mut pending),
            Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        flush(&mut pending);
    }
}

/// 把一个事件记到相关订阅的待报表里。
fn collect(result: &notify::Result<notify::Event>, pending: &mut HashMap<u64, Pending>) {
    let now = Instant::now();
    let parents = event_dirs(result);
    let guard = lock();
    let Some(hub) = guard.as_ref() else { return };
    for sub in &hub.subs {
        if parents.as_ref().is_some_and(|dirs| !dirs.contains(&sub.dir)) {
            continue;
        }
        let change = match &sub.want {
            Want::File { target, .. } => match super::change_from_result(result, target) {
                Some(change) => Some(change),
                None => continue,
            },
            Want::Dir { .. } => {
                if !crate::dir_watch::lists_change(result) {
                    continue;
                }
                None
            }
        };
        let entry = pending.entry(sub.id).or_insert(Pending { first: now, last: now, change: None });
        entry.last = now;
        if let Some(change) = change {
            match &mut entry.change {
                Some(prev) => prev.modified = change.modified,
                None => entry.change = Some(change),
            }
        }
    }
}

/// 事件涉及的目录（规范化）；`None` 表示可能涉及任何目录（监听出错、需要重扫或没有路径）。
fn event_dirs(result: &notify::Result<notify::Event>) -> Option<Vec<PathBuf>> {
    let event = result.as_ref().ok().filter(|e| !e.need_rescan() && !e.paths.is_empty())?;
    let mut dirs: Vec<PathBuf> = Vec::new();
    for parent in event.paths.iter().filter_map(|p| p.parent()) {
        let dir = parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf());
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    Some(dirs)
}

/// 上报到期的改动。订阅已撤销的直接丢掉。
fn flush(pending: &mut HashMap<u64, Pending>) {
    let now = Instant::now();
    let due: Vec<u64> = pending.iter().filter(|(_, p)| p.due() <= now).map(|(id, _)| *id).collect();
    if due.is_empty() {
        return;
    }
    let guard = lock();
    for id in due {
        let Some(p) = pending.remove(&id) else { continue };
        let Some(sub) = guard.as_ref().and_then(|h| h.subs.iter().find(|s| s.id == id)) else { continue };
        match (&sub.want, p.change) {
            (Want::File { tx, .. }, Some(change)) => {
                let _ = tx.send(change);
            }
            (Want::Dir { notify }, _) => notify(),
            _ => {}
        }
    }
}

/// 某目录当前的订阅数（测试用）。
#[cfg(test)]
pub(crate) fn refs(dir: &Path) -> usize {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    lock().as_ref().map_or(0, |h| h.dirs.get(&dir).copied().unwrap_or(0))
}
