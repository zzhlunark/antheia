<p align="center">
  <img src="https://raw.githubusercontent.com/zzhlunark/antheia/main/crates/antheia-app/assets/logo.png" width="96" alt="Antheia">
</p>

<h1 align="center">Antheia</h1>

<p align="center">一个轻量的 Markdown 编辑器，边写边看排版效果。</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License"></a>
</p>

<p align="center">中文 · <a href="README.en.md">English</a></p>

![Antheia 欢迎页](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/welcome.png)

## 主要功能

**所见即所得。** 光标所在的那一段显示 Markdown 源码，其他地方直接显示排版后的效果，不用另开预览窗口。

![光标所在的段落显示源码](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/reveal.png)

**直接编辑表格。** 在单元格里输入，Tab 跳到下一格，右键可以增删行列，不用手动对齐竖线。

![编辑表格](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/table.png)

**公式、流程图、代码高亮。** 支持 LaTeX 公式（行内和独立成行）、Mermaid 流程图，以及常见编程语言的代码高亮。

![公式与流程图](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/rich.png)

**分享。** 选中一段喜欢的文字，做成一张分享卡片：六个模板，字号自动排好，中文标点不会跑到行首；没有选区时，工具栏的分享按钮可以把整篇导出为图片或复制为图片。

**导出为图片。** 整篇或选中的一段导出成 PNG，样子与阅读视图一致：长图（太长时自动分成几张），或按手机 3:4、A4 分页并带页码，可选浅色、深色和 1x、2x。

**不容易丢内容。** 自动保存，写入时先写临时文件再替换，程序意外退出后可以找回没保存的内容。文件原来的编码和换行符，保存后保持不变。

## 占用

界面在 CPU 上绘制并合成。各平台通过各自的原生窗口表面呈现已绘制帧。Windows 版提供单文件 exe，macOS 版提供通用应用包，Linux 版支持 x86_64 和 ARM64 原生构建。

- 打开一篇上万字的长文档，内存占用约 20～30 MB。

## 说明
完全本地使用，**唯一需要联网的是检查更新**。

## 技术栈

- **Rust 2024** 原生程序，构建 Antheia 需要 Rust 1.91 或更新版本，不使用 WebView。Linux 版使用系统图形库和字体配置。
- **界面**。由 CPU 完成字形光栅化和像素合成。底层使用 cpui。[cpui](https://github.com/DEEIX-AI/cpui)
- **文本**：[ropey](https://github.com/cessen/ropey) 存储正文，编辑时只重新解析、排版改动的那几块，长文档打字也不卡。
- **解析**：[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)，支持 CommonMark 和 GFM，另外补上公式、Mermaid、提示块、pandoc 表格等扩展。
- **排版**：自己写的排版器，公式和流程图都由它直接绘制。

代码结构见 [架构说明](docs/ARCHITECTURE.md)。

## 下载

在 [Releases](https://github.com/zzhlunark/antheia/releases) 页面下载：

- `Antheia-setup-<版本>.exe` 是 Windows 安装版，可以顺便关联 `.md` 文件。
- `antheia.exe` 是 Windows 免安装版，放在任意目录直接运行。
- `Antheia-<版本>-macos-universal.dmg` 是 macOS 通用测试版，打开后将应用拖入 Applications。也提供 ZIP 应用包。
- `Antheia-<版本>-linux-x86_64.tar.gz` 是 Linux x86_64 glibc 原生包。另有 AppImage、Debian/Ubuntu `.deb` 和 glibc 2.39 及更新系统使用的 `.rpm`。

Linux ARM64（aarch64）构建提供 tar.gz 和 Debian/Ubuntu `.deb`，文件名使用 `linux-aarch64`，从下一版本开始加入正式发行附件。

macOS 通用包包含 Intel 与 Apple Silicon 架构，已在 Intel macOS 虚拟机中验证基本编辑流程，Apple Silicon 仍待实机验证。包尚未公证，首次打开可能出现系统安全提示。

Windows 默认会在后台检查并暂存正式版更新。设置页点击“检查更新”后会直接下载并显示进度，完成后自动安装并重启；免安装版会替换当前程序后自动启动新版。macOS 当前通过下载新包手动升级。设置和恢复数据在 Windows 上保存在 `%APPDATA%\Antheia`，macOS 上保存在 `~/Library/Application Support/Antheia`；首次启动会自动迁移旧 `Antheia-MD` 数据目录。

Linux 包需要系统图形库、Fontconfig、字体和 glibc 2.35 或更新版本。RPM 需要 glibc 2.39 或更新版本。AppImage 在没有 FUSE 时可用 `--appimage-extract-and-run`。X11 会话可直接访问系统剪贴板；Wayland 会话通过 XWayland 使用剪贴板。GitHub Release 不再单独上传 LICENSE、NOTICE 和 THIRD-PARTY-NOTICES.html，发行包内仍保留这些文件，程序也可从「关于」页离线打开声明。

想从源码构建或参与开发，请看 [贡献指南](CONTRIBUTING.md)。

## 许可证

本项目使用 [Apache License 2.0](LICENSE)，可以自由使用、修改和分发，包括商用和闭源。「Antheia」这个名字和图标不在授权范围内：如果你发布修改版，请换个名字，也别让人以为是官方版本，详见 [NOTICE](NOTICE)。

## 致谢

Antheia 的排版和语法高亮最早移植自 [Winc](https://github.com/DEEIX-AI/Winc)，界面基于 [cpui](https://github.com/DEEIX-AI/cpui)，两者都来自 DEEIX AI，感谢他们。

也感谢这些开源项目：
[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark)、
[ropey](https://github.com/cessen/ropey)、
[resvg](https://github.com/linebender/resvg)、
[image](https://github.com/image-rs/image)、
[encoding_rs](https://github.com/hsivonen/encoding_rs)、
[chardetng](https://github.com/hsivonen/chardetng)、
[notify](https://github.com/notify-rs/notify)、
[similar](https://github.com/mitsuhiko/similar)、
[pinyin](https://github.com/mozillazg/rust-pinyin)、
[Lucide](https://lucide.dev)。
