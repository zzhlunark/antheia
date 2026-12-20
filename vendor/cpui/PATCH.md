# CPUI 本地补丁

上游来源、crate 与测试资产记录见 [UPSTREAM.md](UPSTREAM.md)。当前同步版本为 v0.4.1。工作区 manifests 展开了上游 workspace 字段以接入 Antheia 根 workspace。

保留和重基到 v0.4.1 的差异如下，源码中的 `antheia patch` 注释标识适配位置。

- `cpui-render/src/renderer.rs` 提供帧外 `FontSystem::advance` 与 `FontSystem::ink`。编辑器排版与命中测试依赖不创建绘制帧时的字宽和字面范围。
- `cpui-render/src/draw/frame.rs` 提供 `Frame::glyph`，在指定笔位绘制单个字符，并与帧外 advance 共用字体 fallback 和合成字形选择。
- `cpui/src/context.rs`、`cpui/src/ui.rs` 提供 `Ui::set_fonts`，字体变更在下一帧 renderer 同步前生效。
- `cpui/src/lib.rs`、`cpui/src/clipboard.rs` 提供帧外 `cpui::clipboard::{text, set_text}`。Linux 提供 `clipboard::html`，读取 X11 或 XWayland 的 `text/html` selection。
- `cpui/src/app.rs`、`app/runner.rs`、`platform.rs`、`platform/apple/delegate.rs` 提供 `App::open_files`。macOS Finder 的首次及后续打开事件由 event loop 启动前注册的 delegate 转交应用。
- `cpui/src/context.rs`、`context/damage.rs`、`ui.rs` 提供 `Ui::custom_scrolled`，针对固定编辑器绘制层优化滚动像素搬移。固定内容同时重画原位与搬移后的旧像素位置。仅当缩放、祖先圆角裁切和透明度等条件安全时启用，且拒绝非不透明目标、目标自身圆角、子树变换、子树透明度和重叠节点。条件不满足时走原有 damage 重绘路径。
- `cpui/src/ui/icon.rs` 提供无交互的 `Ui::glyph`，并让各尺寸内建图标采用 1.5 至 2.0 个逻辑像素的统一笔画。placement cache 仍由 v0.4.1 上游管理，并把线宽纳入 cache key。
- `cpui-icons/src/lib.rs` 添加 `TableColumnRemove` 与 `TableRowRemove` 图标，供 Markdown 表格编辑操作使用。

CPUI v0.4.1 的损伤跟踪、滚动区域移动、整行 shaping、输入法和窗口呈现路径均来自上游。本地变更保持编辑器所需的逐字定位、文件打开、剪贴板、图标和自绘区域滚动 API。
