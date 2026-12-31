# CPUI 本地补丁

上游来源、crate 与测试资产记录见 [UPSTREAM.md](UPSTREAM.md)。当前同步版本为 v0.4.3。工作区 manifests 展开了上游 workspace 字段以接入 Antheia 根 workspace。

升级到 v0.4.3 时逐项核对：下列补丁上游均未提供，按原意最小重放；源码中的 `antheia patch` 注释标识适配位置。

- `cpui-render/src/renderer.rs` 提供帧外 `FontSystem::advance` 与 `FontSystem::ink`。编辑器排版与命中测试依赖不创建绘制帧时的字宽和字面范围。
- `cpui-render/src/draw/frame.rs` 提供 `Frame::glyph`，在指定笔位绘制单个字符，并与帧外 advance 共用字体 fallback 和合成字形选择。
- `cpui-render/src/text/font_list.rs`、`font_path.rs`、`font.rs`、`font/face.rs`、`lib.rs` 让 `FontFamily` 带出 `faces` 与可变字重范围（`FontFace`、`FontWeightRange`），macOS 也扫描 CoreText 字体文件。设置页的字体字重选择依赖它。
- `cpui/src/context.rs`、`cpui/src/ui.rs` 提供 `Ui::set_fonts`，字体变更在下一帧 renderer 同步前生效。
- `cpui/src/lib.rs`、`cpui/src/clipboard.rs` 提供帧外 `cpui::clipboard::{text, set_text}`。Linux 提供 `clipboard::html`，读取 X11 或 XWayland 的 `text/html` selection（`platform.rs`、`platform/linux.rs`）。
- `cpui/src/app.rs`、`app/runner.rs`、`platform.rs`、`platform/apple/delegate.rs` 提供 `App::open_files`。macOS Finder 的首次及后续打开事件由 event loop 启动前注册的 delegate 转交应用。
- `cpui/src/context.rs`、`context/damage.rs`、`ui.rs`、`ui/canvas.rs` 提供 `Ui::custom_scrolled`，针对固定编辑器绘制层优化滚动像素搬移。固定内容同时重画原位与搬移后的旧像素位置。仅当缩放、祖先圆角裁切和透明度等条件安全时启用，且拒绝非不透明目标、目标自身圆角、子树变换、子树透明度和重叠节点。条件不满足时走原有 damage 重绘路径。集成测试见 `cpui/tests/integration/custom_scrolled.rs`。
- `cpui/src/ui.rs` 提供 `Ui::rule_styled`：按给定样式的尺寸与底色画线，像分隔线一样落在整物理像素上，应用的各处细线统一为一个物理像素。
- `cpui/src/ui/icon.rs` 提供无交互的 `Ui::glyph`，并让各尺寸内建图标采用 1.5 至 2.0 个逻辑像素的统一笔画，placement cache 把线宽纳入 key。
- `cpui-icons/src/lib.rs` 添加 `TableColumnRemove` 与 `TableRowRemove` 图标，供 Markdown 表格编辑操作使用；添加 `ShareUp`（Lucide「share」：开口的盒子加向上的箭头），用于分享入口。

v0.4.2 引入、v0.4.3 撤回的 DXGI 呈现不再保留：Windows 不透明窗口回到 softbuffer，透明窗口走分层窗口。损伤跟踪、滚动区域移动、整行 shaping、输入法（含 X11 COMPOUND_TEXT 解码）、字形混合与窗口呈现路径均来自上游。
