# Changelog

本项目的重要变更记录在此文件中。格式参考 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，版本号遵循语义化版本。

## [Unreleased]

## [0.1.1] - 2026-12-29

首个公开版本。

### Added

- macOS 原生 Vibe Pet：透明无边框悬浮窗、始终置顶、跨桌面空间、位置记忆与屏幕外位置回退。
- 七种状态与优先级聚合：睡觉、空闲、思考、执行、等你确认、完成、出错。
- 会话悬停面板、状态气泡、命令摘要、项目与标题、耗时和 Todo 进度显示。
- 六个内置 Q 版宠物形象（黑猫警长、卡布达、哆啦A梦、皮卡丘、孙悟空、胖布欧），每个形象均有七种状态表情与细节动画，采用更圆润的大头、大眼、腮红和高光画法。
- 自定义宠物上传：支持 PNG、JPG、WebP、GIF，可自动去除纯色背景、裁剪透明边并缩放至 256px 内；GIF 原样保留。
- 每个自定义状态可独立选择 11 种动画预设并调整速度，删除宠物带两次点击保护。
- 系统通知：等你确认、出错或任务超过 10 秒完成时通知，点击通知在 Finder 中打开会话目录。
- 菜单栏图标、设置窗口（宠物 / 通用 / 接入）、点击穿透，以及宠物位置和灵动岛位置的独立记忆。
- Claude Code、Codex、SWork 的本机日志解析与增量监听。
- DeepSeek Harness Host Hook 插件 `@local/vibe-pet-hook`，通过本机 Hook 同步思考、执行、等待授权、提问、完成与错误状态；设置页「接入」以 DeepSeek Harness Hook 为主，同时保留其他日志来源及底层 Hook 兼容。
- 灵动岛简易模式：屏幕顶部的状态胶囊、当前宠物的迷你状态头像、悬停展开会话详情、空闲时自动缩小、等待确认时的脉冲提示。
- 前端渲染测试、DSH Hook 插件测试与真实日志可选检查。
- GitHub Actions 发布工作流：推送 `v*` 版本标签后，从本文件的对应版本条目生成 Release 正文并上传 `release/` 下对应的 DMG。
- macOS 应用标识为 `cn.vibepet`，数据目录为 `~/Library/Application Support/cn.vibepet/`。

### Fixed

- 设置页宠物卡片首次点击即选中，无需点击两次。
- 修复启动时因气泡高度变化导致窗口位置反复漂移的问题。
- 设置窗口聚焦与首次点击交互问题。

[Unreleased]: https://github.com/Sunnyson303/pure-vibe-pet/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/Sunnyson303/pure-vibe-pet/releases/tag/v0.1.1
