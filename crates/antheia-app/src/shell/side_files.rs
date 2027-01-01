//! 侧栏「最近」页，以及「文件夹」页共用的缓存：索引快照、文件树、筛选结果、最近列表。
//! 筛选时在最近文件与关联文件夹里模糊匹配（拼音首字母也行）。

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cpui::Ui;

use super::Workbench;
use super::frame::{GRID, ROW_H, ROW_R};
use super::look::{hover, icon, rgb};

/// 侧栏缓存的索引快照多久刷新一次。
const SNAPSHOT_TTL: Duration = Duration::from_secs(4);
/// 索引没建好时重取快照的间隔。
pub(super) const POLL: Duration = Duration::from_millis(150);
/// 文件树最多列多少个文件（再多就靠筛选）。
const LIST_LIMIT: usize = 2000;
/// 「最近」最多列几个。
const RECENT_LIMIT: usize = 20;

/// 侧栏文件相关的状态：筛选词、索引快照与各列表的缓存。
#[derive(Default)]
pub(crate) struct SideFiles {
    pub(crate) query: String,
    snapshot: Vec<PathBuf>,
    taken: Option<Instant>,
    ranked_query: Option<String>,
    ranked_recent: Vec<PathBuf>,
    ranked: Vec<PathBuf>,
    /// 关联的文件夹。
    pub(crate) roots: Vec<PathBuf>,
    /// 文件树，快照或文件夹变了才重排。
    pub(super) nodes: Vec<super::folders::Node>,
    tree_roots: Vec<PathBuf>,
    /// 收起的目录。
    pub(crate) folded: Vec<PathBuf>,
    /// 最近点过的关联文件夹（新文件默认存到这里）。
    pub(crate) focus_root: Option<PathBuf>,
    lists: Lists,
    /// 上一帧窗口是否有焦点（重新获得焦点时重读）。
    focused: bool,
}

/// 「最近」的缓存：最近列表变了或被标记失效时才重查文件是否还在。
#[derive(Default)]
struct Lists {
    loaded: bool,
    stale: bool,
    recent_src: Vec<String>,
    recent: Vec<PathBuf>,
}

impl Lists {
    /// 需要时重查；返回是否查过磁盘。`exists` 判断最近文件是否还在。
    fn sync<'a>(
        &mut self,
        recent: impl Iterator<Item = &'a str> + Clone,
        exists: impl Fn(&Path) -> bool,
    ) -> bool {
        let old = !self.loaded
            || self.stale
            || !recent
                .clone()
                .eq(self.recent_src.iter().map(String::as_str));
        if old {
            self.recent_src = recent.clone().map(str::to_owned).collect();
            self.recent = recent
                .map(PathBuf::from)
                .filter(|p| exists(p))
                .take(RECENT_LIMIT)
                .collect();
        }
        self.loaded = true;
        self.stale = false;
        old
    }
}

impl SideFiles {
    /// 我们改了磁盘（新建、改名、移动、删除）：重扫关联的文件夹，下一帧重读列表。
    pub(crate) fn invalidate(&mut self) {
        self.lists.stale = true;
        self.taken = None;
        antheia_io::index::rescan();
    }

    pub(super) fn paths(&mut self) -> &[PathBuf] {
        let roots_changed = self.tree_roots != self.roots;
        if roots_changed || self.taken.is_none_or(|t| t.elapsed() > SNAPSHOT_TTL) {
            let fresh = antheia_io::index::snapshot();
            // 索引还在建：过一小会儿就重取，刚关联的文件夹不必等满 4 秒才列出文件。
            self.taken = Some(if antheia_io::index::pending() {
                Instant::now() - SNAPSHOT_TTL + POLL
            } else {
                Instant::now()
            });
            // 重取快照后筛选结果重算（便宜）；树只在快照或文件夹变了时重排。
            self.ranked_query = None;
            if fresh != self.snapshot || roots_changed {
                self.snapshot = fresh;
                self.tree_roots = self.roots.clone();
                self.nodes = super::folders::tree(
                    &self.roots,
                    &self.snapshot[..self.snapshot.len().min(LIST_LIMIT)],
                );
            }
        }
        &self.snapshot
    }

    fn rank(&mut self, query: &str, recent: &[PathBuf]) -> &[PathBuf] {
        self.paths();
        if self.ranked_query.as_deref() != Some(query) || self.ranked_recent != recent {
            let mut paths: Vec<&str> = self
                .snapshot
                .iter()
                .chain(recent)
                .filter_map(|path| path.to_str())
                .collect();
            paths.sort_unstable();
            paths.dedup();
            self.ranked = antheia_io::index::rank(paths.into_iter(), query, 80);
            self.ranked_query = Some(query.to_owned());
            self.ranked_recent = recent.to_vec();
        }
        &self.ranked
    }

    /// 窗口重新获得焦点时重读；再按需重查最近列表。
    pub(super) fn refresh(&mut self, ui: &Ui<'_>, recent: &[crate::session::RecentFile]) {
        let focused = ui.window_focused();
        if focused && !self.focused {
            self.lists.stale = true;
            self.taken = None;
        }
        self.focused = focused;
        self.lists
            .sync(recent.iter().map(|r| r.path.as_str()), Path::exists);
    }
}

/// 侧栏里点出来的事，画完一帧再统一处理。
pub(super) enum Act {
    Open(PathBuf),
    Menu(PathBuf, (f32, f32)),
    FolderMenu(PathBuf, (f32, f32)),
    Fold(PathBuf),
    Associate(PathBuf),
    /// 把文件拖到了文件夹上：移过去。
    Move(PathBuf, PathBuf),
}

/// 拖动中的文件（拖到文件夹组或子目录上即移动）。
pub(super) struct DragFile(pub PathBuf);

impl Workbench {
    /// 「最近」页：筛选框 + 最近打开的文件；输入后在最近文件与关联文件夹里搜。
    pub(crate) fn recent_list(&mut self, ui: &mut Ui<'_>) {
        let t = self.theme.clone();
        let current = self.editor().path.clone();
        let mut act = None;
        ui.row().w_fill().pb(GRID).children(|ui| {
            ui.text_input(&mut self.side_files.query)
                .placeholder("筛选文件 · 拼音首字母也行")
                .icon(icon("search"))
                .clearable()
                .small()
                .w_fill();
        });
        let q = self.side_files.query.trim().to_string();
        self.side_files.refresh(ui, &self.settings.recent);
        let sf = &mut self.side_files;
        let recent = std::mem::take(&mut sf.lists.recent);
        if !q.is_empty() {
            if antheia_io::index::pending() {
                ui.request_repaint_after(POLL);
            }
            sf.rank(&q, &recent);
        }
        let hits = if q.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut sf.ranked)
        };
        ui.scroll().w_fill().h_fill().children(|ui| {
            if q.is_empty() {
                if recent.is_empty() {
                    note(ui, &t, "没有最近文件");
                }
                for p in &recent {
                    self.file_or_rename(ui, "recent", p, current.as_deref(), true, 0.0, &mut act);
                }
            } else {
                if hits.is_empty() {
                    note(ui, &t, "没有匹配的文件");
                }
                for p in &hits {
                    self.file_or_rename(ui, "hit", p, current.as_deref(), true, 0.0, &mut act);
                }
            }
        });
        let sf = &mut self.side_files;
        sf.lists.recent = recent;
        if !q.is_empty() {
            sf.ranked = hits;
        }
        self.side_act(act);
    }

    /// 处理侧栏这一帧点出来的事。
    pub(super) fn side_act(&mut self, act: Option<Act>) {
        match act {
            Some(Act::Open(p)) => self.open_path(p),
            Some(Act::Menu(p, at)) => self.open_file_menu(p, at),
            Some(Act::FolderMenu(p, at)) => self.open_folder_menu(p, at),
            Some(Act::Fold(dir)) => {
                let f = &mut self.side_files.folded;
                match f.iter().position(|d| *d == dir) {
                    Some(i) => {
                        f.remove(i);
                    }
                    None => f.push(dir),
                }
            }
            Some(Act::Associate(dir)) => self.associate_folder(dir),
            Some(Act::Move(p, dir)) => self.move_file(p, dir),
            None => {}
        }
    }

    /// 侧栏里的一个文件；正在重命名时是输入框。`group` 区分同一文件出现在不同列表里的行，
    /// `indent` 是树里的缩进（行的色块仍占满整宽）。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn file_or_rename(
        &mut self,
        ui: &mut Ui<'_>,
        group: &str,
        p: &Path,
        current: Option<&Path>,
        show_dir: bool,
        indent: f32,
        act: &mut Option<Act>,
    ) -> Option<cpui::Response> {
        if let Some(r) = self.renaming.as_mut().filter(|r| r.path == p) {
            ui.key(("rename", group, p.to_string_lossy().as_ref()), |ui| {
                ui.row()
                    .w_fill()
                    .h(ROW_H)
                    .pl(indent)
                    .items_center()
                    .children(|ui| {
                        ui.text_input(&mut r.name).autofocus();
                    });
            });
            return None;
        }
        let t = self.theme.clone();
        Some(file_row(ui, &t, group, p, current, show_dir, indent, act))
    }
}

pub(super) fn note(ui: &mut Ui<'_>, t: &antheia_theme::Theme, text: &str) {
    ui.row().px(GRID).py(GRID).children(|ui| {
        ui.text(text).text_size(13).text_color(rgb(t.text_faint));
    });
}

/// 一个文件：文件图标 + 名字，`show_dir` 时在名字后面淡淡标上所在文件夹。当前文件是整宽的
/// 海棠红淡底色块（品牌色唯一的用处）。同一个文件可能同时在几组里出现，`group` 把它们分开，
/// 不然悬停、提示会认错行。
#[allow(clippy::too_many_arguments)]
pub(super) fn file_row(
    ui: &mut Ui<'_>,
    t: &antheia_theme::Theme,
    group: &str,
    p: &Path,
    current: Option<&Path>,
    show_dir: bool,
    indent: f32,
    act: &mut Option<Act>,
) -> cpui::Response {
    let on = current == Some(p);
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let dir = p
        .parent()
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hv = hover(t);
    let tint = if matches!(group, "recent" | "hit") {
        rgb(t.surface_alt)
    } else {
        rgb(t.brand_tint)
    };
    ui.key(("file", group, p.to_string_lossy().as_ref()), |ui| {
        let (_, r) = ui
            .row()
            .w_fill()
            .h(ROW_H)
            .pl(GRID + indent)
            .pr(GRID)
            .gap(GRID)
            .items_center()
            .rounded(ROW_R)
            .when(on, |c| c.bg(tint))
            .hover(move |s| if on { s } else { s.bg(hv) })
            .children_with_response(|ui| {
                ui.glyph(
                    icon("file"),
                    16.0,
                    if on { rgb(t.text) } else { rgb(t.text_faint) },
                );
                ui.row().w_fill().min_w(0).children(|ui| {
                    let label = ui
                        .text(&name)
                        .text_size(13)
                        .text_color(rgb(t.text))
                        .truncate();
                    if on {
                        label.font_medium();
                    }
                });
                if show_dir && !dir.is_empty() {
                    ui.row().max_w(90).children(|ui| {
                        ui.text(&dir)
                            .text_size(11.5)
                            .text_color(rgb(t.text_faint))
                            .truncate();
                    });
                }
            });
        super::tip::tip(&r, &antheia_io::display_path(p));
        if r.clicked() {
            *act = Some(Act::Open(p.to_path_buf()));
        }
        if r.secondary_clicked() {
            *act = Some(Act::Menu(
                p.to_path_buf(),
                ui.pointer().unwrap_or((0.0, 0.0)),
            ));
        }
        // 按住拖动：拖到「文件夹」页的文件夹上就移过去。
        ui.drag_source(&r, || DragFile(p.to_path_buf()));
        r
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_rank_matches_sorted_deduplicated_pool() {
        let mut files = SideFiles {
            snapshot: (0..100)
                .rev()
                .map(|i| PathBuf::from(format!("C:/notes/笔记-{i:03}.md")))
                .collect(),
            taken: Some(Instant::now()),
            ..Default::default()
        };
        let recent = vec![
            files.snapshot[3].clone(),
            PathBuf::from("C:/recent/笔记.md"),
        ];
        let mut pool: Vec<&str> = files
            .snapshot
            .iter()
            .chain(&recent)
            .filter_map(|p| p.to_str())
            .collect();
        pool.sort_unstable();
        pool.dedup();
        let expected = antheia_io::index::rank(pool.into_iter(), "bj", 80);

        let hits = files.rank("bj", &recent);
        assert_eq!(hits, expected);
        assert_eq!(hits.len(), 80);
        assert_eq!(
            hits.iter().collect::<std::collections::BTreeSet<_>>().len(),
            hits.len()
        );
        assert_eq!(files.rank("bj", &recent), expected);
    }

    #[test]
    fn rank_cache_tracks_query_and_recent_changes() {
        let mut files = SideFiles {
            taken: Some(Instant::now()),
            ..Default::default()
        };
        let mut recent = vec![
            PathBuf::from("C:/recent/beta.md"),
            PathBuf::from("C:/recent/alpha.md"),
        ];
        assert_eq!(files.rank("alpha", &recent), &recent[1..]);
        assert_eq!(files.rank("beta", &recent), &recent[..1]);

        recent[0] = PathBuf::from("C:/recent/beta-new.md");
        assert_eq!(files.rank("beta", &recent), &recent[..1]);

        recent.clear();
        assert!(files.rank("beta", &recent).is_empty());
    }

    #[test]
    fn recent_reloads_only_when_list_or_stale_changes() {
        use std::cell::Cell;
        let checks = Cell::new(0);
        let exists = |p: &Path| {
            checks.set(checks.get() + 1);
            !p.ends_with("gone.md")
        };
        let mut lists = Lists::default();
        let recent = ["C:/r/1.md", "C:/r/gone.md"];
        assert!(lists.sync(recent.iter().copied(), exists));
        assert_eq!(lists.recent, vec![PathBuf::from("C:/r/1.md")]);
        // 同一最近列表：不查盘。
        assert!(!lists.sync(recent.iter().copied(), exists));
        assert_eq!(checks.get(), 2);
        // 最近列表变了。
        assert!(lists.sync(["C:/r/2.md"].into_iter(), exists));
        assert_eq!((checks.get(), lists.recent.len()), (3, 1));
        // 标记失效：重查，之后恢复缓存。
        lists.stale = true;
        assert!(lists.sync(["C:/r/2.md"].into_iter(), exists));
        assert!(!lists.sync(["C:/r/2.md"].into_iter(), exists));
        assert_eq!(checks.get(), 4);
    }

    #[test]
    fn snapshot_refresh_invalidates_rank_cache() {
        let mut files = SideFiles {
            taken: Some(Instant::now() - SNAPSHOT_TTL - Duration::from_secs(1)),
            ranked_query: Some("snapshot-refresh".into()),
            ranked: vec![PathBuf::from("cached-result.md")],
            ..Default::default()
        };
        files.paths();
        assert!(files.ranked_query.is_none());

        let expected = antheia_io::index::rank(
            files.snapshot.iter().filter_map(|p| p.to_str()),
            "snapshot-refresh",
            80,
        );
        assert_eq!(files.rank("snapshot-refresh", &[]), expected);
        assert_eq!(files.ranked_query.as_deref(), Some("snapshot-refresh"));
    }
}
