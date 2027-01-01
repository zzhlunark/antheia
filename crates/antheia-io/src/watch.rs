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
//! - 迟到的事件（例如 macOS FSEvents 在开始监视后补发的旧事件）只会让应用多读一次磁盘，
//!   应用按内容比对，内容没变就什么也不做

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::SystemTime;

mod hub;

/// 一个被侦测到的外部改动。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalChange {
    pub path: PathBuf,
    /// 改动后的修改时间。调用方拿它与自己记录的时间比，
    /// 判断这是不是「我们自己刚保存」造成的。
    pub modified: Option<SystemTime>,
}

/// 盯住一个文件的改动。drop 掉就撤销订阅。
///
/// 所有文件与目录共用一个监视服务（[`hub`]）：一个系统监视器、一条线程，同目录只注册一次。
/// `try_recv` 由调用方在自己的事件循环里非阻塞地取。
pub struct FileWatcher {
    rx: Receiver<ExternalChange>,
    _sub: Subscription,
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
        let (tx, rx) = channel();
        let want = hub::Want::File { target: path.clone(), tx };
        let sub = Subscription(hub::subscribe(&parent_dir(&path), want)?);
        Ok(Self { rx, _sub: sub, path })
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

/// 文件所在目录；没有父目录时是当前目录。
fn parent_dir(path: &Path) -> PathBuf {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 服务里的一份订阅，drop 时撤销。
pub(crate) struct Subscription(u64);

impl Subscription {
    /// 登记一个目录订阅：列表可能变了时调用 `notify`（在监视线程上，已去抖）。
    pub(crate) fn dir(dir: &Path, notify: impl Fn() + Send + 'static) -> std::io::Result<Self> {
        hub::subscribe(dir, hub::Want::Dir { notify: Box::new(notify) }).map(Self)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        hub::unsubscribe(self.0);
    }
}

/// 从一个 notify 事件里提取「目标文件被改了」的信息。
///
/// 普通事件按目标路径与种类过滤。
/// - 路径必须是目标文件本身（监听的是目录，同目录别的文件不算）
/// - 普通事件只接受修改、创建或删除，忽略普通的访问事件。
/// - 重扫事件若带路径，只影响该路径覆盖的目标；只有没有路径时才表示所有目标都可能变化。
/// - 文件名比较用规范化后的路径，避免 `.\a.md` 与 `a.md` 不等
fn change_from_event(event: &notify::Event, target: &Path) -> Option<ExternalChange> {
    use notify::EventKind;

    if event.need_rescan() {
        let relevant = event.paths.is_empty()
            || event
                .paths
                .iter()
                .any(|path| same_file(path, target) || path_covers_target(path, target));
        return relevant.then(|| rescan_change(target));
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

/// `path` 是目标文件本身或它的父目录时，对该路径的重扫才可能涉及目标。
fn path_covers_target(path: &Path, target: &Path) -> bool {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let target = target.canonicalize().unwrap_or_else(|_| target.to_path_buf());
    target.starts_with(path)
}

/// 监听错误也可能伴随事件丢失，通过已有通道触发一次磁盘重读，由应用比对内容。
fn change_from_result(
    result: &notify::Result<notify::Event>,
    target: &Path,
) -> Option<ExternalChange> {
    match result {
        Ok(event) => change_from_event(event, target),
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
