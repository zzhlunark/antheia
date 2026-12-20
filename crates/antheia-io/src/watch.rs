//! 外部文件修改侦测 —— 事件驱动，不是轮询。
//!
//! ## 为什么必须换掉轮询
//!
//! 早先的实现是「每 2 秒 `fs::metadata` 看一次 mtime，然后重新排一个
//! 2 秒的定时器」。三个问题：
//!
//! 1. 永远在跑。窗口空闲、用户没碰键盘，进程依然每 2 秒醒一次去
//!    摸磁盘。笔记本上这就是白掉电，而且让进程永远进不了深度空闲。
//! 2. 最坏 2 秒才反应。用户在别的编辑器里改了文件、切回来，
//!    经常是「什么也没发生」—— 因为还没轮到下一次轮询。
//! 3. `mtime` 粒度不可靠。某些文件系统上 mtime 只有秒级精度，
//!    同一秒内「改一次、改回来」在轮询看来完全没变。
//!
//! `notify` 是声明在 `Cargo.toml` 里但一直没人用的依赖，本模块用上它。
//!
//! ## 只关心「内容变了」这一件事
//!
//! 编辑器自己的保存也会产生文件事件 —— 如果原样上报，每次 Ctrl+S
//! 都会立刻触发一次「外部修改」提示，自己吓自己。所以：
//!
//! - 事件里带上修改时间，比我们自己记的时间新才算外部改动
//! - 目录事件、`Access` 事件一律忽略（只过滤到目标文件）
//! - 一次保存常常产生多个事件（截断 + 写入 + 改属性），
//!   靠 debounce 合成一次，否则会弹好几个提示

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, SystemTime};

/// 一个被侦测到的外部改动。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalChange {
    pub path: PathBuf,
    /// 改动后的修改时间。调用方拿它与自己记录的时间比，
    /// 判断这是不是「我们自己刚保存」造成的。
    pub modified: Option<SystemTime>,
}

/// 空闲时着循环多久醒一次，只为了能看到停止信号。
///
/// 为什么不能无限期等：那样 `Drop for NotifyHandle` 的 `join()`
/// 会等到下一次文件改动才返回 —— 而那可能永远不来。
/// 真机上就是「Ctrl+N 直接卡死」。
const IDLE_POLL: Duration = Duration::from_millis(200);

/// 盯住一个文件的改动。drop 掉就停止侦测。
///
/// 侦测跑在独立线程上，不占 UI 线程；`receiver` 由调用方在自己的
/// 事件循环里非阻塞地取（或交给执行器去等）。
pub struct FileWatcher {
    rx: Receiver<ExternalChange>,
    /// 保留 handle：drop 它才能让后台线程停下来
    _stop: NotifyHandle,
    path: PathBuf,
}

impl FileWatcher {
    /// 开始盯 `path` 所在目录，只上报与 `path` 本身有关的事件。
    ///
    /// 监听的是目录而不是文件：很多编辑器（包括我们自己）保存时
    /// 是「写临时文件 + 重命名替换」，直接盯文件的话，文件被替换后
    /// 监听就失效了 —— 表现为「第一次保存能被发现，之后就再也发现不了」。
    pub fn watch(path: &Path) -> std::io::Result<Self> {
        let path = path.to_path_buf();
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let (tx, rx) = channel();
        let stop = NotifyHandle::spawn(dir, path.clone(), tx)?;
        Ok(Self {
            rx,
            _stop: stop,
            path,
        })
    }

    /// 被侦测的文件。
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 非阻塞取一个改动（没有就返回 `None`）。
    ///
    /// 调用方每帧调一次即可 —— 这是一个 `try_recv`，空闲时几乎零成本。
    pub fn try_recv(&self) -> Option<ExternalChange> {
        self.rx.try_recv().ok()
    }
}

/// 后台线程的停止把手。
struct NotifyHandle {
    stop_tx: std::sync::mpsc::Sender<()>,
    join: Option<std::thread::JoinHandle<()>>,
}

impl NotifyHandle {
    fn spawn(
        dir: PathBuf,
        target: PathBuf,
        tx: std::sync::mpsc::Sender<ExternalChange>,
    ) -> std::io::Result<Self> {
        use notify::{RecursiveMode, Watcher as _};

        let (raw_tx, raw_rx) = channel::<notify::Result<notify::Event>>();
        let mut watcher = notify::recommended_watcher(move |res| {
            // 发送失败说明接收端已经没了（正在关闭），忽略即可
            let _ = raw_tx.send(res);
        })
        .map_err(|e| std::io::Error::other(e.to_string()))?;
        watcher
            .watch(&dir, RecursiveMode::NonRecursive)
            .map_err(|e| std::io::Error::other(e.to_string()))?;

        let (stop_tx, stop_rx) = channel::<()>();
        let join = std::thread::Builder::new()
            .name("antheia-file-watch".into())
            .spawn(move || {
                // `watcher` 必须活在这个线程里，drop 了侦测就停了
                let _watcher = watcher;
                let mut pending: Option<ExternalChange> = None;
                loop {
                    // 有待上报的改动时用「带超时的收」来等 debounce，
                    // 否则无限期等待（不轮询，线程真正睡着）
                    // 这里不能用无超时的 `recv()`。
                    //
                    // 无超演示的话，线程会一直睡在 `recv()` 上，而停止信号
                    // 只在下一条文件事件到来后才被看到。于是
                    // `Drop for NotifyHandle` 里的 `join()` 会无限期等下去 —— 真机上
                    // 表现为「Ctrl+N 直接卡死」：新标签要停掉旧的 watcher。
                    //
                    // 带超时就能周期性醒来看一眼停止信号。空闲时每 200ms
                    // 醒一次，开销可忽略（不碰磁盘，只是一次系统调用），
                    // 而且这个线程一个文档只有一条。
                    let recv = raw_rx.recv_timeout(IDLE_POLL);
                    match recv {
                        Ok(result) => {
                            if let Some(change) = change_from_result(result, &target) {
                                // 合成：把最后一个改动留着，等安静了再发
                                pending = Some(match pending.take() {
                                    Some(mut prev) => {
                                        prev.modified = change.modified;
                                        prev
                                    }
                                    None => change,
                                });
                            }
                        }
                        Err(RecvTimeoutError::Timeout) => {
                            // 两种超时共用一个分支，靠 `pending` 区分：
                            //
                            // * 有待上报的改动 → 这是 debounce 窗口到了，上报；
                            // * 没有 → 空闲超时，什么都不做，回到循环顶
                            //   再看停止信号（这就是改成 `recv_timeout` 的目的）。
                            if let Some(c) = pending.take()
                                && tx.send(c).is_err()
                            {
                                break; // 调用方没了
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                    // 停止信号优先：每轮都看一眼
                    if stop_rx.try_recv().is_ok() {
                        break;
                    }
                }
            })
            .map_err(std::io::Error::other)?;

        Ok(Self {
            stop_tx,
            join: Some(join),
        })
    }
}

impl Drop for NotifyHandle {
    fn drop(&mut self) {
        // 先发停止信号（可能已经把接收端 drop 了，失败也无所谓），
        // 后台线程会从 recv 的 Err 分支退出
        let _ = self.stop_tx.send(());
        if let Some(j) = self.join.take() {
            // join 可能阻塞一会儿（线程正睡在空闲轮询里），
            // 但最长就是一个 IDLE_POLL，可以接受
            let _ = j.join();
        }
    }
}

/// 从一个 notify 事件里提取「目标文件被改了」的信息。
///
/// 普通事件按目标路径与种类过滤，重扫标记表示任何文件都可能变化，跳过这些过滤。
/// - 路径必须是目标文件本身（监听的是目录，同目录别的文件不算）
/// - 普通事件只接受修改、创建或删除，忽略普通的访问事件。
/// - 文件名比较用规范化后的路径，避免 `.\a.md` 与 `a.md` 不等
fn change_from_event(event: &notify::Event, target: &Path) -> Option<ExternalChange> {
    use notify::EventKind;

    if event.need_rescan() {
        return Some(rescan_change(target));
    }
    let is_write = matches!(
        event.kind,
        EventKind::Modify(_) | EventKind::Create(_) | EventKind::Remove(_)
    );
    if !is_write {
        return None;
    }
    // 事件路径里有一个与我们目标一致才算
    let hit = event.paths.iter().any(|p| same_file(p, target));
    if !hit {
        return None;
    }
    Some(rescan_change(target))
}

/// 监听错误也可能伴随事件丢失，通过已有通道触发一次磁盘重读，由应用比对内容。
fn change_from_result(
    result: notify::Result<notify::Event>,
    target: &Path,
) -> Option<ExternalChange> {
    match result {
        Ok(event) => change_from_event(&event, target),
        Err(_) => Some(rescan_change(target)),
    }
}

fn rescan_change(target: &Path) -> ExternalChange {
    let modified = std::fs::metadata(target)
        .and_then(|metadata| metadata.modified())
        .ok();
    ExternalChange {
        path: target.to_path_buf(),
        modified,
    }
}

/// 两个路径是否指同一个文件。先比字面，再退化到「文件名相同」，
/// 因为 notify 在不同平台上给的路径形式不一致（有时是 8.3 短名、
/// 有时带 `\\?\` 前缀）。
fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(ca), Ok(cb)) => ca == cb,
        _ => a.file_name().is_some_and(|n| Some(n) == b.file_name()),
    }
}

#[cfg(test)]
mod tests;
