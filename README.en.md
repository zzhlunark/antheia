<p align="center">
  <img src="https://raw.githubusercontent.com/zzhlunark/antheia/main/crates/antheia-app/assets/logo.png" width="96" alt="Antheia">
</p>

<h1 align="center">Antheia</h1>

<p align="center"><em>Perfection is achieved not when there is nothing more to add,<br>but when there is nothing left to take away.</em></p>

<p align="center">A light Markdown editor where your draft always reads like the finished page.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-blue.svg" alt="License"></a>
</p>

<p align="center"><a href="README.md">中文</a> · English</p>

![Antheia](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/welcome.png)

## What makes it different

**Source where your caret is, and nowhere else.** The block you are editing shows its Markdown marks; the rest of the page stays typeset. No preview pane to keep in sync, no wall of asterisks.

![Source shows only under the caret](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/reveal.png)

**Tables behave like tables.** Type straight into cells, Tab to the next one, right-click to add or remove rows and columns. The pipes and dashes are the editor's job.

![Editing a table](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/table.png)

**Math, diagrams and code on the same page.** Inline and display math, Mermaid flowcharts, and syntax highlighting for common languages, all laid out in place.

![Math and a flowchart](https://raw.githubusercontent.com/zzhlunark/antheia/main/docs/images/rich.png)

**Light.** No browser engine inside. The interface is rasterized and composited on the CPU. Each platform presents the finished frame through its native surface path. Building Antheia requires Rust 1.91 or newer. Windows ships one executable, macOS a universal app bundle, and Linux supports native x86_64 and ARM64 builds.

**Share.** Select a passage you like and turn it into a share card: six templates, an auto-fitted size, and Chinese punctuation that never starts a line. With nothing selected, the toolbar's share button exports the whole document as images or copies it as an image.

**Export as images.** Export the whole document or a selection to PNG, exactly as the reading view draws it: one long image (split into several when very tall), or pages in phone 3:4 or A4 with page numbers, light or dark, at 1x or 2x.

**Your words stay put.** Autosave, atomic writes, and recovery of unsaved text after a crash. A file keeps its original encoding and line endings when you save it.

## Download

Grab a build from [Releases](https://github.com/zzhlunark/antheia/releases):

- `Antheia-setup-<version>.exe` installs the Windows app and can associate `.md` files.
- `antheia.exe` is the Windows portable app you can run from any folder.
- `Antheia-<version>-macos-universal.dmg` is the macOS universal test build. Open it and drag the app into Applications. A ZIP app bundle is also available.
- `Antheia-<version>-linux-x86_64.tar.gz` is the native Linux x86_64 glibc package. AppImage, Debian/Ubuntu `.deb`, and `.rpm` packages for systems with glibc 2.39 or newer are also available.

Linux ARM64 (aarch64) builds provide tar.gz and Debian/Ubuntu `.deb` packages with `linux-aarch64` in their names. They will be included in release assets starting with the next version.

The macOS bundle includes Intel and Apple Silicon architectures. Basic editing has been verified in an Intel macOS virtual machine. Apple Silicon still needs hardware testing. The bundle is unnotarized, so macOS may show a security prompt when opening it for the first time.

Windows checks for stable releases and stages them in the background by default. Choosing Check for Updates downloads with a visible progress bar, then installs and restarts automatically. The portable build replaces its executable and starts the new version. Update macOS by downloading a new bundle. Settings and recovery data live in `%APPDATA%\Antheia` on Windows and `~/Library/Application Support/Antheia` on macOS. The old `Antheia-MD` data directory is migrated on first launch.

Linux packages require system graphics libraries, Fontconfig, fonts and glibc 2.35 or newer. RPM packages require glibc 2.39 or newer. When FUSE is unavailable, run the AppImage with `--appimage-extract-and-run`. Clipboard access works in X11 sessions and through XWayland in Wayland sessions. GitHub Releases do not upload LICENSE, NOTICE or THIRD-PARTY-NOTICES.html as separate assets. The package contents retain these files, and the About page can open the embedded materials offline.

To build from source or contribute, see the [contributing guide](CONTRIBUTING.en.md).

## License

The code is released under the [Apache License 2.0](LICENSE): use it, change it and ship it, closed-source and commercial included. The Antheia name and logo are not part of that grant. Please give a modified version its own name and don't present it as an official release. See [NOTICE](NOTICE).

## Thanks

Antheia's typesetting and syntax highlighting began as a port of [Winc](https://github.com/DEEIX-AI/Winc), and its interface is built on [cpui](https://github.com/DEEIX-AI/cpui), both by DEEIX AI. This project grew up fast because of them.

Thanks as well to
[pulldown-cmark](https://github.com/pulldown-cmark/pulldown-cmark),
[ropey](https://github.com/cessen/ropey),
[resvg](https://github.com/linebender/resvg),
[image](https://github.com/image-rs/image),
[encoding_rs](https://github.com/hsivonen/encoding_rs),
[chardetng](https://github.com/hsivonen/chardetng),
[notify](https://github.com/notify-rs/notify),
[similar](https://github.com/mitsuhiko/similar),
[pinyin](https://github.com/mozillazg/rust-pinyin)
and [Lucide](https://lucide.dev).
