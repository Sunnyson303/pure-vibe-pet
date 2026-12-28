# Changelog

本项目的重要变更记录在此文件中。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循语义化版本。

## [Unreleased]

## [0.1.1] - 2026-12-29

### Added

- GitHub Actions 发布工作流：推送 `v*` 版本标签后自动创建 GitHub Release，并上传 `release/` 中对应的 DMG 产物。

### Changed

- macOS 应用标识由 `cn.shein.vibepet` 改为 `cn.vibepet`，设置与自定义宠物数据目录随之迁移到 `~/Library/Application Support/cn.vibepet/`。
- GitHub Release 正文直接展示 `CHANGELOG.md` 中对应版本的变更条目，不再只显示 Full Changelog 链接。

### Removed

- 清理仓库中的重构交接文档和 README 中已过时的数据目录说明。

## [0.1.0] - 2026-12-26

### Added

- 基于 `rebuild.md` 重建 macOS 原生 Vibe Pet：透明无边框悬浮窗、七种状态与优先级聚合、会话悬停面板、状态气泡、Todo 进度和耗时显示。
- 六个内置 Q 版宠物形象（黑猫警长、卡布达、哆啦A梦、皮卡丘、孙悟空、胖布欧），每个形象均有七种状态表情与细节动画。
- 自定义宠物上传：支持 PNG、JPG、WebP、GIF，可自动去除纯色背景、裁剪透明边并缩放至 256px 内；GIF 原样保留。
- 每个自定义状态可独立选择 11 种动画预设并调整速度，删除宠物带两次点击保护。
- 系统通知：等你确认、出错或任务超过 10 秒完成时通知，点击通知在 Finder 中打开会话目录。
- 菜单栏图标、设置窗口（宠物 / 通用 / 接入）、点击穿透、位置记忆与屏幕外位置回退。
- Claude Code、Codex、SWork 的本机日志解析与增量监听，以及本机 Hook 接入。
- DeepSeek Harness Host Hook 插件 `@local/vibe-pet-hook`，通过本机 Hook 同步思考、执行、等待授权、提问、完成与错误状态。
- 灵动岛简易模式：屏幕顶部的状态胶囊、悬停展开会话详情、独立的岛位置记忆。
- 前端渲染测试、DSH Hook 插件测试与真实日志可选检查。

### Changed

- 内置形象统一改为更圆润、更 Q 版的画法：大头、大眼、腮红、高光、迷你身体与柔和配色；应用图标和内置形象预览同步更新。
- 灵动岛左侧头像使用当前宠物的迷你形象，并随状态切换表情和动画。
- 设置页「接入」以 DeepSeek Harness Hook 为主，同时保留 Claude Code、Codex、SWork 日志来源及底层 Hook 兼容。

### Fixed

- 设置页宠物卡片首次点击即选中，无需点击两次。
- 修复启动时因气泡高度变化导致窗口位置反复漂移的问题；宠物位置与灵动岛位置分别记忆。
- 灵动岛在空闲时自动缩成更小的胶囊，等待确认时提供脉冲提示。

[Unreleased]: https://github.com/Sunnyson303/pure-vibe-pet/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Sunnyson303/pure-vibe-pet/releases/tag/v0.1.1
[0.1.0]: https://github.com/Sunnyson303/pure-vibe-pet/releases/tag/v0.1.0
