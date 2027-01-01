//! 超过 500 行：编辑器会话与恢复数据兼容旧设置，并保存窗口、文件夹、分享卡片等用户状态。
//!
//! 会话文件只保存轻量状态，不把它混进文档模型，避免输入时序列化整篇文档。
//! 所有写入都采用临时文件替换，进程异常时最多损失最后一次状态更新。

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

mod folders;
mod recovery;

pub use folders::*;
pub use recovery::*;
#[cfg(test)]
mod tests;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct RecentFile {
    pub path: String,
    pub opened_at: u64,
    pub cursor: usize,
    pub scroll: f32,
    /// 四种视图模式的紧凑编号。旧设置没有该字段时沿用全局默认模式。
    #[serde(default)]
    pub view_mode: Option<u8>,
}

/// 主窗口的几何（逻辑像素）+ 是否最大化。
///
/// 关窗时写入，启动时还原。没有时（首次运行 / 手删过配置）用系统的
/// 默认摆放 —— 不猜一个「居中」出来。
#[derive(Clone, Copy, Debug, Serialize, Deserialize, Default)]
pub struct WindowGeom {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    #[serde(default)]
    pub maximized: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub autosave: bool,
    pub sidebar: bool,
    pub sidebar_tab: String,
    pub view_mode: String,
    pub font_size: f32,
    /// 正文、界面、代码的字体（本机字体的名字）。空串 = 用系统常见的候选；选了的放在候选
    /// 之前，缺字时照样往后找，不会出豆腐块。
    #[serde(default)]
    pub font_family: String,
    #[serde(default)]
    pub ui_font: String,
    #[serde(default)]
    pub mono_font: String,
    /// 英文文字专用字体。空串表示沿用正文。
    #[serde(default)]
    pub english_font: String,
    /// 公式字体。空串表示使用系统数学字体。
    #[serde(default)]
    pub math_font: String,
    /// 分享卡片中文字体。空串表示沿用正文，兼容旧版花体字体设置。
    #[serde(default, alias = "script_font")]
    pub card_font: String,
    /// 分享卡片英文字体。空串表示沿用正文中的英文字体。
    #[serde(default)]
    pub card_english_font: String,
    /// 各类文字字重，取值为 100–900。
    #[serde(default = "default_font_weight")]
    pub prose_weight: u16,
    #[serde(default = "default_font_weight")]
    pub english_weight: u16,
    #[serde(default = "default_font_weight")]
    pub mono_weight: u16,
    #[serde(default = "default_font_weight")]
    pub math_weight: u16,
    #[serde(default = "default_font_weight")]
    pub ui_weight: u16,
    #[serde(default = "default_font_weight", alias = "script_weight")]
    pub card_weight: u16,
    #[serde(default = "default_font_weight")]
    pub card_english_weight: u16,
    /// 改过的快捷键：命令名 → 组合键（空串为清除），见 `shell::keymap`。
    #[serde(default)]
    pub keys: std::collections::BTreeMap<String, String>,
    /// 深色主题（false = 浅色）。旧配置缺省当深色。
    #[serde(default = "default_true")]
    pub dark_theme: bool,
    /// 正文高亮（==…==）预设：gray / yellow / green / blue。
    #[serde(default = "default_highlight_preset")]
    pub highlight_preset: String,
    /// 打字机模式：光标所在行始终垂直居中。
    #[serde(default)]
    pub typewriter: bool,
    /// 专注模式：非当前段落淡化。
    #[serde(default)]
    pub focus_mode: bool,
    /// 自动配对 + 智能引号。默认开（Typora / Obsidian 的默认行为），
    /// 旧 settings.json 没有这个字段时也要是开的，所以用 `default_true`。
    #[serde(default = "default_true")]
    pub auto_pair: bool,
    /// 智能标点：`--` → `—`、`...` → `…`，中文上下文里 `"` → `“”`。
    ///
    /// 与 `auto_pair` 分开是刻意的：写代码的人常关配对，中文写作的人
    /// 两个都要。合成一个开关会逼用户二选一。
    ///
    /// 只在输入时转换。不做「渲染时转换」—— 那要改写显示字符，
    /// 会破坏「源码字节 ↔ 显示字符」的对应关系（光标定位全靠它）。
    #[serde(default = "default_true")]
    pub smart_punct: bool,
    /// 图片附件的存放策略（对齐 Typora「插入本地图片时」的三档）。
    ///
    /// 存成字符串而不是直接序列化枚举：旧配置缺这个字段时走 `default`，
    /// 配置文件被人手改坏时 `from_key` 回落到默认值 —— 两种情况下
    /// 程序都能正常起来。
    #[serde(default = "default_image_location")]
    pub image_location: String,
    /// 列表缩进参考线：嵌套列表的每一层画一条淡竖线。
    ///
    /// 默认关。Obsidian 默认开，但这条线在浅色主题下容易显脏，
    /// 而本项目的视觉基调是「接近纸」；让想要的人自己打开更稳妥。
    #[serde(default)]
    pub indent_guides: bool,
    /// 启动后自动检查更新（GitHub Releases，失败静默）。默认开：
    /// 用户不主动点「检查更新」也该知道有新版。命令面板的「检查更新」
    /// 是手动入口，不受这个开关管 —— 点了就要有回应。
    #[serde(default = "default_true")]
    pub check_updates: bool,
    /// 下载正式版并在应用重启时自动安装。默认开。
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// 按住退格键越删越快（字符 → 词 → 行 → 段）。默认开：
    /// 系统的等速重复在长删除时太慢，而前 10 次重复仍是逐字符删除，
    /// 手抖多按两下不会误删。不想要就在设置里关掉。
    #[serde(default = "default_true")]
    pub backspace_rush: bool,
    /// 自动保存的静默期（毫秒）。旧 settings.json 没有这个字段，
    /// 反序列化时回落到默认值，不判整个文件无效。
    #[serde(default = "default_autosave_ms")]
    pub autosave_ms: u64,
    /// 显示行号栏。默认关：多数写作场景不需要，而它要从正文的
    /// 横向空间里扣掉一块（窄窗口下正文会变窄）。
    #[serde(default)]
    pub line_numbers: bool,
    /// 文档名称是否显示 Markdown 扩展名。默认隐藏，让文件列表更简洁。
    #[serde(default)]
    pub show_file_extensions: bool,

    /// 侧栏宽度（逻辑像素）。用户拖右侧边缘决定，范围见
    /// `editor::SIDEBAR_W_MIN` / `SIDEBAR_W_MAX`。
    ///
    /// 存的是原始值，启动时由 `Editor::clamp_sidebar_w` 再夹一次：
    /// 配置文件是人手可改的，也可能来自旧版本（那时这个字段还不存在），
    /// 不能信任里面的数值。夹在读取侧而不是写入侧，才能保证无论怎么
    /// 坏的配置都不会排版出一个负宽度 / 占满整屏的侧栏。
    #[serde(default = "default_sidebar_w")]
    pub sidebar_w: f32,
    /// 上次关闭时的窗口几何。`None` = 首次运行（或配置里没有），
    /// 交给系统默认摆放。
    #[serde(default)]
    pub window: Option<WindowGeom>,
    /// 开发者模式：显示性能角标 + 逐帧写
    /// `debug.log`。默认关 —— 探针挂在它后面，关着连统计都不做。
    /// `ANTHEIA_PERF=1` 是它的正交入口：给 bench.sh 用，只进 stderr。
    #[serde(default)]
    pub debug: bool,
    /// 把 `\\(…\\)`、`\\[…\\]` 当作公式（默认关）。
    #[serde(default)]
    pub latex_delimiters: bool,
    /// 减少动效。
    #[serde(default)]
    pub reduce_motion: bool,
    /// 打开链接前先问一句。
    #[serde(default = "default_true")]
    pub confirm_links: bool,
    /// PDF 导出的页眉文本。空串 = 不画页眉。
    ///
    /// 支持三个占位符，导出时替换：
    /// - `{title}` → 文档标题（文件名去扩展名）
    /// - `{page}` → 当前页码
    /// - `{pages}` → 总页数
    ///
    /// 默认空 —— 多数写作场景不需要页眉，而默认加上去会让「导出看看」
    /// 的结果与编辑器里看到的不一样。
    #[serde(default)]
    pub pdf_header: String,
    /// PDF 导出的页脚文本。空串 = 只画页码（现有行为）。
    ///
    /// 默认空串而不是 `"{page} / {pages}"`：这样「没配置」与「配置成
    /// 页码」是同一件事，老用户升级后看到的导出结果完全不变。
    #[serde(default)]
    pub pdf_footer: String,
    pub recent: Vec<RecentFile>,
    #[serde(default)]
    pub file_order: std::collections::BTreeMap<PathBuf, Vec<PathBuf>>,
    /// 正文宽度：0.5 经典版心，1.0 铺满。
    #[serde(default = "default_body_width")]
    pub body_width: f32,
    /// 旧版分隔线样式（六种），只在没有 `divider` 时读来换算。
    #[serde(default)]
    pub rule_style: u8,
    /// 分隔线样式：编号见 `antheia_typeset::RULE_STYLES`（0–7 简洁，8–13 华丽）。
    #[serde(default)]
    pub divider: Option<u8>,
    /// 旧版「固定的文件夹」，读入时并入 `folders`，不再写回。
    #[serde(default, skip_serializing)]
    pub pinned_folders: Vec<String>,
    /// 关联的文件夹：打开即关联，重启后仍在侧栏「文件夹」。
    #[serde(default)]
    pub folders: Vec<String>,
    /// 各关联文件夹上次的状态（打开的文件、收起的目录），键是文件夹路径。
    #[serde(default)]
    pub folder_states: std::collections::BTreeMap<String, FolderState>,
    /// 分享卡片上次的选择。
    #[serde(default)]
    pub card: CardPrefs,
    /// 新文件位置：空串为「文档/Antheia」。
    #[serde(default)]
    pub new_file_dir: String,
    /// 上次保存新文件的目录。
    #[serde(default)]
    pub last_save_dir: String,
    /// 导出图片上次的选择。
    #[serde(default)]
    pub image_export: crate::sheet::SheetPrefs,
}

/// 分享卡片的选择（下次打开沿用）。字号 0 为自动。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CardPrefs {
    pub template: usize,
    /// 旧版衬线/宋体/花体选择，打开卡片时迁移。
    pub font: u8,
    /// 空串表示跟随设置中的卡片字体。
    pub chinese_font: String,
    pub english_font: String,
    /// 0 表示跟随对应的卡片字体设置。
    #[serde(default)]
    pub chinese_weight: u16,
    /// 0 表示跟随对应的卡片字体设置。
    #[serde(default)]
    pub english_weight: u16,
    pub size: f32,
    pub align: u8,
    pub ratio: u8,
    pub background: u8,
    pub image: String,
}

impl Settings {
    pub fn highlight(&self) -> antheia_theme::HighlightPreset {
        antheia_theme::HighlightPreset::from_key(&self.highlight_preset)
    }

    /// 卡片默认字体和字重，未单独指定时沿用正文对应语言.
    pub fn card_fonts(&self) -> [(&str, u16); 2] {
        let chinese = if self.card_font.trim().is_empty() {
            (self.font_family.as_str(), self.prose_weight)
        } else {
            (self.card_font.as_str(), self.card_weight)
        };
        let english = if !self.card_english_font.trim().is_empty() {
            (self.card_english_font.as_str(), self.card_english_weight)
        } else if !self.english_font.trim().is_empty() {
            (self.english_font.as_str(), self.english_weight)
        } else {
            (self.font_family.as_str(), self.prose_weight)
        };
        [chinese, english]
    }

    /// 当前的分隔线样式：新字段优先，否则把旧编号换算过来；从没选过时是中性灰的菱点。
    pub fn divider(&self) -> u8 {
        self.divider.unwrap_or(match self.rule_style {
            0 => DEFAULT_DIVIDER,
            old => antheia_engine::typeset::rule_from_legacy(old),
        })
    }
}

/// 默认分隔线：菱点（细线 + 灰色菱形，不带彩色）。
pub const DEFAULT_DIVIDER: u8 = 2;

fn default_body_width() -> f32 {
    0.5
}

fn default_autosave_ms() -> u64 {
    1200
}

fn default_font_weight() -> u16 {
    400
}

/// 侧栏初始宽度：设计语言里的 232（8px 网格的 29 格）。
fn default_sidebar_w() -> f32 {
    232.0
}

fn default_true() -> bool {
    true
}

fn default_highlight_preset() -> String {
    antheia_theme::HighlightPreset::default().key().into()
}

/// 图片默认放在文档同目录的 `assets/` —— 与本功能加入之前的行为一致，
/// 老用户升级后看不到任何变化。
fn default_image_location() -> String {
    crate::image_location::ImageLocation::default()
        .key()
        .to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            autosave: true,
            // 侧栏是文件导航的主入口（打开文件的动线在左侧），
            // 新配置默认展开；用户关过一次后按自己的选择持久化。
            sidebar: true,
            sidebar_tab: "outline".into(),
            view_mode: "edit".into(),
            font_size: 16.0,
            font_family: String::new(),
            ui_font: String::new(),
            mono_font: String::new(),
            english_font: String::new(),
            math_font: String::new(),
            card_font: String::new(),
            card_english_font: String::new(),
            prose_weight: default_font_weight(),
            english_weight: default_font_weight(),
            mono_weight: default_font_weight(),
            math_weight: default_font_weight(),
            ui_weight: default_font_weight(),
            card_weight: default_font_weight(),
            card_english_weight: default_font_weight(),
            keys: Default::default(),
            dark_theme: true,
            highlight_preset: default_highlight_preset(),
            typewriter: false,
            focus_mode: false,
            auto_pair: true,
            smart_punct: true,
            image_location: default_image_location(),
            indent_guides: false,
            backspace_rush: true,
            autosave_ms: default_autosave_ms(),
            line_numbers: false,
            show_file_extensions: false,
            check_updates: true,
            auto_update: true,
            sidebar_w: default_sidebar_w(),
            window: None,
            debug: false,
            latex_delimiters: false,
            reduce_motion: false,
            confirm_links: true,
            pdf_header: String::new(),
            pdf_footer: String::new(),
            recent: Vec::new(),
            file_order: Default::default(),
            pinned_folders: Vec::new(),
            folders: Vec::new(),
            folder_states: Default::default(),
            body_width: default_body_width(),
            rule_style: 0,
            divider: None,
            card: CardPrefs::default(),
            new_file_dir: String::new(),
            last_save_dir: String::new(),
            image_export: Default::default(),
        }
    }
}

pub fn display_file_name(path: &Path, show_extension: bool) -> String {
    let Some(name) = path.file_name() else {
        return path.to_string_lossy().into_owned();
    };
    if show_extension
        || !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                ["md", "markdown", "mdx"]
                    .iter()
                    .any(|supported| ext.eq_ignore_ascii_case(supported))
            })
    {
        return name.to_string_lossy().into_owned();
    }
    path.file_stem()
        .unwrap_or(name)
        .to_string_lossy()
        .into_owned()
}

/// 数据目录（设置、恢复快照、截图都落在这里）。
///
/// ## 测试必须隔离，否则会改坏用户真实配置
///
/// 原来这里无条件返回 `%APPDATA%\Antheia-MD`，而测试里的 `Editor::new()`
/// 会读它、很多操作（缩放字号、切主题、切开关）还会写它。
/// 结果就是：跑一次 `cargo test` 就把开发者/用户真实的字号、主题偏好、
/// 最近文件列表改成了测试里点出来的值。
///
/// 这个 bug 真实伤害过一次验证：`table_smoke::theme_toggle_reaches_target`
/// 因为开发机的 `settings.json` 里是 `dark_theme: false` 而失败 ——
/// 测试结果取决于“这台机器上有没有人用过这个程序”，这完全不可接受。
///
/// 修法：`cfg!(test)` 时用一个测试专属的临时目录，跑完就删。
/// 用进程 id + 当前线程 id + 纳秒时间戳做后缀。
///
/// ## 为什么按线程而不是按进程隔离
///
/// 第一版只按进程 id 分目录，结果测试之间互相污染：`Editor::new`
/// 每次都 `load()` 同一个 `settings.json`，而 `set_view` / `toggle_theme`
/// / `zoom` 都会往里写。于是「A 测试切到源码模式」会把 B 测试的初始
/// 状态改掉 —— 症状是 `tab_walks_cells_forward_and_wraps_to_the_next_row`
/// 只有在整套跑时才失败（`[0,0,0,0,0]`，焦点完全不动），单独跑必过。
///
/// 这种 bug 最坏的一点是看起来像 flaky 其实是确定性的，而且失败
/// 的测试和肇事的测试毫无关系，排查成本极高。所以每个线程一个目录：
/// `cargo test` 默认一个测试一个线程，天然隔离。
pub fn data_dir() -> PathBuf {
    #[cfg(test)]
    {
        thread_local! {
            static TEST_DIR: PathBuf = {
                let dir = std::env::temp_dir().join(format!(
                    "antheia-md-test-{}-{:?}-{}",
                    std::process::id(),
                    std::thread::current().id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_nanos())
                        .unwrap_or(0)
                ));
                let _ = fs::create_dir_all(&dir);
                dir
            };
        }
        TEST_DIR.with(|d| d.clone())
    }
    #[cfg(not(test))]
    {
        #[cfg(target_os = "macos")]
        return migrate_data_dir(
            crate::platform::macos::data_dir(),
            crate::platform::macos::legacy_data_dir(),
        );
        #[cfg(not(target_os = "macos"))]
        {
            if let Some(v) = std::env::var_os("APPDATA") {
                let root = PathBuf::from(v);
                return migrate_data_dir(root.join("Antheia"), root.join("Antheia-MD"));
            }
            if let Some(v) = std::env::var_os("XDG_CONFIG_HOME") {
                let root = PathBuf::from(v);
                return migrate_data_dir(root.join("antheia"), root.join("antheia-md"));
            }
            let root = std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("."))
                .join(".config");
            migrate_data_dir(root.join("antheia"), root.join("antheia-md"))
        }
    }
}

fn migrate_data_dir(current: PathBuf, legacy: PathBuf) -> PathBuf {
    if current.exists() || !legacy.exists() {
        return current;
    }
    if let Some(parent) = current.parent()
        && fs::create_dir_all(parent).is_err()
    {
        return current;
    }
    if fs::rename(&legacy, &current).is_ok() {
        return current;
    }
    let _ = copy_missing(&legacy, &current);
    current
}

fn copy_missing(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let source = entry.path();
        let target = to.join(entry.file_name());
        if source.is_dir() {
            copy_missing(&source, &target)?;
        } else if !target.exists() {
            fs::copy(&source, &target)?;
        }
    }
    Ok(())
}

fn atomic_write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    antheia_io::write_bytes_atomic_buffered(path, data)
}

pub fn load() -> Settings {
    let path = data_dir().join("settings.json");
    fs::read(path)
        .ok()
        .and_then(|b| {
            // 记事本等编辑器可能写出带 BOM 的 UTF-8；不剥掉的话
            // serde_json 解析失败，整套设置被静默重置成默认值
            // （窗口几何、字号、侧栏状态全丢）。
            let b: &[u8] = b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b);
            serde_json::from_slice(b).ok()
        })
        .map(tidy_recent)
        .map(|mut s| {
            migrate_folders(&mut s);
            migrate_image_export_key(&mut s);
            s
        })
        .unwrap_or_default()
}

/// 「复制为图片」并入导出面板后，沿用用户为旧入口设的快捷键。
fn migrate_image_export_key(settings: &mut Settings) {
    if let Some(old) = settings.keys.remove("CopyImage")
        && !old.trim().is_empty()
        && settings
            .keys
            .get("ExportImage")
            .is_none_or(|key| key.trim().is_empty())
    {
        settings.keys.insert("ExportImage".into(), old);
    }
}

#[cfg(test)]
#[test]
fn migrates_image_export_key() {
    let old = "Ctrl+Shift+9";
    for (present, want) in [
        (None, old),
        (Some(""), old),
        (Some("Ctrl+Shift+8"), "Ctrl+Shift+8"),
    ] {
        let mut settings = Settings::default();
        settings.keys.insert("CopyImage".into(), old.into());
        if let Some(key) = present {
            settings.keys.insert("ExportImage".into(), key.into());
        }
        migrate_image_export_key(&mut settings);
        assert_eq!(
            settings.keys.get("ExportImage").map(String::as_str),
            Some(want)
        );
        assert!(!settings.keys.contains_key("CopyImage"));
    }
}

/// 旧版本存下的最近文件可能带 `\\?\` 前缀：去掉并去重。
fn tidy_recent(mut settings: Settings) -> Settings {
    let mut seen = std::collections::HashSet::new();
    for r in &mut settings.recent {
        r.path = antheia_io::plain_path(Path::new(&r.path))
            .to_string_lossy()
            .into_owned();
    }
    settings.recent.retain(|r| seen.insert(r.path.clone()));
    settings
}

pub fn save(settings: &Settings) {
    if let Ok(bytes) = serde_json::to_vec_pretty(settings) {
        let _ = atomic_write(&data_dir().join("settings.json"), &bytes);
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
/// 当前 Unix 毫秒（图片文件名用）。
pub fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

/// 把文件挪到最近列表最前并刷新时间戳，保留已记录的光标/滚动位置。
///
/// 打开文件时用它而不是 `update_recent(.., 0, 0.0)`：后者会把刚读出来
/// 准备恢复的位置抹成 0 —— 用户只是看了一篇文档、没编辑就关掉，
/// 下次打开就回到顶部了。
/// 位置只在真正知道当前值时才写：保存成功、切走标签、关闭窗口。
pub fn touch_recent(settings: &mut Settings, path: &Path, view_mode: u8) {
    let key = antheia_io::plain_path(path).to_string_lossy().to_string();
    let previous = settings.recent.iter().find(|r| r.path == key);
    let (cursor, scroll) = previous.map(|r| (r.cursor, r.scroll)).unwrap_or((0, 0.0));
    settings.recent.retain(|r| r.path != key);
    settings.recent.insert(
        0,
        RecentFile {
            path: key,
            opened_at: now(),
            cursor,
            scroll,
            view_mode: Some(view_mode),
        },
    );
    settings.recent.truncate(20);
}

/// 更新最近文件记录中的显示模式，不额外建立按路径增长的状态表。
pub fn set_recent_view_mode(settings: &mut Settings, path: &Path, view_mode: u8) {
    let key = antheia_io::plain_path(path).to_string_lossy().to_string();
    if let Some(recent) = settings.recent.iter_mut().find(|recent| recent.path == key) {
        recent.view_mode = Some(view_mode);
    }
}
