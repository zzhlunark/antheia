# CPUI 上游记录

来源为 [DEEIX-AI/cpui](https://github.com/DEEIX-AI/cpui)，标签 `v0.4.3`，许可证 Apache-2.0。同步范围为 `cpui`、`cpui-render` 和 `cpui-icons` 三个运行时 crate，连同 `cpui-test` 测试 crate 与其字体、快照资产。各 crate 的上游许可证和 NOTICE 原样保留。

固定 commit 为 `1ae45c625a4f63c00e7c4814a406711393dda7bc`（标签对象 `ae6d2bc`），不含标签之后 dev 分支的提交。manifest 展开 workspace 继承，crate 之间使用相邻路径。LICENSE 和 NOTICE 符号链接展开为文件文本，便于 Windows 检出和许可证扫描。测试字体保留 OFL 许可证，CPUI 集成测试的共享字体位于 `vendor/assets/fonts`。

升级时保留 CPUI 的 workspace 集成测试与字体资产，以便运行上游行为和像素回归。本文配合 [PATCH.md](PATCH.md) 说明 Antheia 维护的差异。
