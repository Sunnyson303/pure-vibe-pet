# Vibe Pet

Vibe Pet 是一个 macOS 桌面悬浮宠物。它把 DeepSeek Harness、Claude Code、Codex 和 SWork 的执行状态，变成一个会思考、工作、等你确认、庆祝和出错的 Q 版小伙伴。

只读取本机日志并接收本机 Hook，不上传任何内容。应用没有外部网络请求，也不会修改 Claude Code、Codex 或 SWork 的配置文件。

![内置形象与七种状态](docs/builtin-pets.png)

## 功能

- **悬浮宠物**：透明、无边框、始终置顶、跨桌面空间；按住拖动超过 3px 才会移动窗口。位置会记住，显示器变化后自动回到可见范围。
- **灵动岛简易模式**：在「通用」里一键切换。屏幕顶部显示一枚深色状态胶囊，左侧是当前宠物的迷你形象（随状态换表情）；不展开时只显示当前状态、命令摘要和耗时，悬停后展开查看会话详情，可拖动位置，双击或右键打开设置。关闭后恢复之前的大宠物与位置。
- **七种状态**：睡觉、空闲、思考、执行、等你确认、完成、出错。多个会话同时存在时，按 `等你确认 > 出错 > 执行 > 思考 > 完成 > 空闲 > 睡觉` 聚合。
- **会话面板**：鼠标悬停展开。显示执行命令、项目、标题、来源、状态、耗时和 Todo 进度；命令使用等宽粗体，提示词换行完整展示。
- **状态气泡**：宠物上方显示当前最高优先级会话的状态与命令。
- **六个内置形象**：黑猫警长、卡布达、哆啦A梦、皮卡丘、孙悟空、胖布欧，全部为内联 SVG，每个形象都有七种状态表情。
- **自定义宠物**：上传 PNG、JPG、WebP 或 GIF；可选纯色背景移除、透明边裁剪和 256px 内缩放。每个状态可独立选择 11 种动画之一并调整速度；GIF 原样保留。
- **系统通知**：进入「等你确认」、出错，或超过 10 秒的一轮任务完成时通知；点击通知在 Finder 中打开会话目录。
- **DeepSeek Harness Hook 接入**：随仓库提供的本机 Host 插件监听 Harness 的会话、工具与授权事件，实时同步「思考 / 执行 / 等你确认 / 完成 / 出错」。无需解析 Harness 日志。
- **菜单栏图标**：显示或隐藏宠物、设置、点击穿透、退出。双击宠物或右键打开设置。
- **设置窗口**：宠物、通用、接入三个标签页。关闭设置窗口只是隐藏，应用继续在菜单栏运行。
- **删除保护**：第一次点击「删除宠物」后按钮变为「再点一次确认删除」，3 秒内再点才删除；切换宠物会取消确认状态。

![灵动岛简易模式](docs/island-mode.png)

完整行为规格与数据契约见 [rebuild.md](rebuild.md)，版本变更记录见 [CHANGELOG.md](CHANGELOG.md)。

## 环境

- macOS 11.0 或更高版本
- Rust 1.77+（含 Cargo；当前版本通过 rustup 安装）
- Node.js 与 npm（用于运行 Tauri CLI 和前端语法测试）
- Xcode Command Line Tools

首次安装依赖：

```bash
npm install
rustup default stable
```

## 开发与验收

```bash
# 运行应用
npm run dev

# Rust 静态检查，要求零警告
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings

# Rust 单元测试
cargo test --manifest-path src-tauri/Cargo.toml

# 前端渲染函数测试（Node 内建测试运行器）
npm run test:js

# DeepSeek Harness Hook 插件测试
npm run test:dsh

# 重新生成内置形象总览图
npm run preview:pets

# 重新生成应用图标（使用无头 Chrome，再调用 tauri icon）
npm run icon
```

可选的解析器真实日志检查默认忽略：

```bash
cargo test --manifest-path src-tauri/Cargo.toml --test real_logs -- --ignored --nocapture
```

打包：

```bash
npm run build:app     # .app
npm run build:dmg     # .dmg
```

产物位于 `src-tauri/target/release/bundle/`。应用未签名、未公证；首次打开请右键选择「打开」，或移除隔离属性。

打包会嵌入 `src/` 的前端文件。修改前端或图标后需要重新打包并重新打开应用。

### 发布

DMG 会归档到 `release/`，推送 `v*` 版本标签后由 GitHub Actions 自动创建 GitHub Release 并上传对应架构的 DMG：

```bash
npm run build:dmg
mkdir -p release
cp "src-tauri/target/release/bundle/dmg/Vibe Pet_0.1.1_aarch64.dmg" release/
git tag v0.1.1
git push origin main v0.1.1
```

版本标签需与文件名中的版本一致（例如 `v0.1.1` 对应 `Vibe Pet_0.1.1_aarch64.dmg`）。产物发布前请同步更新 `CHANGELOG.md`。

## 数据集与结构

```text
settings.json
pets/<pet-id>.png
pets/<pet-id>.gif
```

设置采用临时文件加 rename 的原子写入。基础数据契约（Snapshot JSON、Tauri 命令与事件）见 `rebuild.md` 第 6 节。DeepSeek Harness 接入在 `sources` 中增加默认开启的 `deepseek`；Hook 载荷增加可选的 `title` 与 `detail` 字段，旧设置和旧 Hook 载荷保持兼容。简易模式增加 `simple_mode`（默认关闭）和 `island_pos`（`[中心 X, 顶边 Y]` 物理像素）字段。

Rust 后端按职责拆分：

| 文件 | 职责 |
| --- | --- |
| `src-tauri/src/lib.rs` | 应用入口、共享状态与加锁约定、窗口事件连接 |
| `src-tauri/src/commands.rs` | 前端 `invoke` 命令 |
| `src-tauri/src/model.rs` | 状态优先级、超时与快照聚合 |
| `src-tauri/src/store.rs` | 日志与 Hook 会话合并 |
| `src-tauri/src/hook.rs` | 本机 Hook 事件映射与请求解析 |
| `src-tauri/src/notify.rs` | 通知判定与目录安全检查 |
| `src-tauri/src/settings.rs` | 设置模型、兼容收敛与原子持久化 |
| `src-tauri/src/pets.rs` | 图片导入、去背景、裁剪、缩放与安全路径 |
| `src-tauri/src/sources/` | Claude Code / Codex / SWork 日志解析与监听 |
| `src-tauri/src/runtime.rs` | 监听、Hook 线程、发布与通知 |
| `src-tauri/src/window.rs`、`tray.rs` | 窗口与菜单栏 |
| `dsh-plugin/` | DeepSeek Harness Host 插件：把 Harness 事件转发到本机 Hook |

前端使用原生 HTML、CSS 和 JavaScript，无构建步骤：

| 文件 | 职责 |
| --- | --- |
| `src/common.js` | 公共 Tauri 封装、状态常量、SVG 绘制、动画与 `buildSprite` |
| `src/pet.js` / `pet.html` / `pet.css` | 宠物窗口、气泡、面板、拖拽与自适应 |
| `src/settings.js` / `settings.html` / `settings.css` | 设置窗口的三个标签页 |
| `src/anim.css` | 11 种动画预设与内置 SVG 细节动画 |

## DeepSeek Harness Hook

Vibe Pet 通过 `dsh-plugin/` 中的 Host 插件接入 DeepSeek Harness（验证版本 `0.3.0-rc.5`）。插件只监听 Harness 的会话事件，并把状态发送到本机 Hook。

在 Vibe Pet 仓库目录执行：

```bash
dsh plugin --profile desktop add ./dsh-plugin
```

也可以在 DeepSeek Harness 的插件页面添加本地的 `dsh-plugin` 目录。安装后插件显示为 **Vibe Pet 状态同步**，并在 Harness 的「插件」页中保持启用。设置窗口的「接入」标签页也提供安装命令与状态来源开关。

插件上报的内容：

- 会话 ID 与工作目录
- 首条用户提示词（最多 120 字，作为会话标题）
- 工具名与简短的参数摘要
- 思考、执行、等你确认、完成、出错之间的状态转换

`ask_user_question` 显示为「等待你回答」，授权询问显示为「等待授权」。它不会上传对话内容、写文件、运行命令或改变 Agent 的决策；Vibe Pet 未运行时，发送失败会被安静忽略。

Hook 服务只监听 `127.0.0.1:47821`，DeepSeek Harness 的端点是 `POST /hook?agent=deepseek`。底层仍兼容 `agent=claude`、`codex`、`swork`，但设置页的 Hook 接入已以 DeepSeek Harness 为主。端口被占用时只打印日志，日志监听仍继续工作。

Hook 端点没有认证，只影响宠物的显示与通知；请不要把它暴露到非本机地址。

## 平台说明

- 透明窗口依赖 macOS 的 `macOSPrivateApi`，因此无法上架 Mac App Store。
- 应用激活策略为 Accessory，不显示 Dock 图标，常驻菜单栏。
- WKWebView 不支持 `-webkit-app-region`，宠物拖动通过 Tauri `startDragging()` 实现；未使用任何 `alert`、`confirm` 或 `prompt`。
- 关闭设置窗口只隐藏；退出请使用菜单栏或设置页右上角的「退出」。
- 通知仅在打包后的 .app 中显示为 Vibe Pet；首次使用需要在系统设置中允许通知。
- 首次启动只记录通知基线，不会为历史日志补发通知。
