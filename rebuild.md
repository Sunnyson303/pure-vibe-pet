Vibe Pet 重构交接文档
本文给接手重构的 AI 工具或工程师使用，基于当前仓库代码编写（测试基线：50 个通过，1 个 ignored）。读完后应当不依赖任何聊天记录，就能知道：项目做什么、哪些行为不能变、哪里值得重构、改完怎么验收。
文中引用代码时只写文件名和函数名，不写行号，行号会随改动失效。标注「已确认」的结论来自读代码，标注「待验证」的是推测，动手前先验证。
1. 使用前提
默认目标：行为不变，改善结构和可维护性，技术栈不换（Rust + Tauri 2，前端原生 JS，无构建步骤）。
需要使用者决定的事：是否更换技术栈（例如 SwiftUI 原生、Electron）。如果换栈，第 2 到 8 节就是需求规格和数据契约，第 9 节的平台坑同样适用，第 10、11 节的重构建议作废。
基线规模（编写时）：Rust 约 3000 行（含单元测试），前端约 960 行。50 个单元测试，另有 1 个依赖本机真实日志、默认忽略的测试。
工作方式：先建分支并确认工作区干净，先跑第 13 节的基线命令，再按第 11 节的阶段小步提交，每一步都要测试通过、clippy 零警告。
2. 产品与必须保留的行为
Vibe Pet 是 macOS 桌面悬浮宠物，实时显示 Claude Code、Codex、SWork 三个 AI 编码工具的执行状态。只读取本机日志，不上传任何内容。
必须保留的行为：
悬浮窗：透明、无边框、永远置顶、跨所有桌面空间。按住宠物拖动超过 3px 才开始拖窗口，单击和双击不受影响。位置会记住，下次启动若不在任何显示器内则放回主屏右下角。
7 种状态：睡觉、空闲、思考、执行、等你确认、完成、出错。多个会话同时存在时，宠物显示优先级最高的状态。
会话面板：鼠标悬停展开，只列思考、执行、等你确认和刚出错的会话。每行显示执行命令、项目、标题、来源、状态、耗时，有计划时显示进度条。
状态气泡：宠物上方一条气泡，显示当前最高优先级会话的状态徽标和文字。睡觉、空闲时隐藏。
内置形象 6 个：黑猫警长（id cat，也是默认）、卡布达（kabuta）、哆啦A梦（doraemon）、皮卡丘（pikachu）、孙悟空（goku）、胖布欧（buu）。全部是内联 SVG，每个形象 7 种状态各有表情。
自定义宠物：上传 PNG、JPG、WebP、GIF，可选自动去除纯色背景，裁掉透明边，缩放到 256px 以内。每个状态单独选动画（11 种预设）并调速度。GIF 原样保留。
系统通知：进入「等你确认」、出错，或一轮超过 10 秒的任务完成时弹 macOS 通知。点击通知在 Finder 中打开会话所在目录。
菜单栏图标：显示或隐藏宠物、设置、点击穿透、退出。双击宠物或右键打开设置。
设置窗口：宠物、通用（大小、不透明度、显示、通知、点击穿透）、接入（三个来源开关、状态说明、Hook 命令）三个标签页。关闭按钮只是隐藏窗口。
删除宠物：第一次点击按钮变成「再点一次确认删除」，3 秒内再点才删除，切换宠物时取消确认态。
3. 技术栈与环境
项
内容
平台
仅 macOS，最低 11.0
后端
Rust 1.77+，Tauri 2（features: macos-private-api, tray-icon, image-png）
插件
tauri-plugin-notification 2
依赖
serde, serde_json, anyhow, chrono（仅 std 与 rfc3339 解析）, base64, image 0.25（png, jpeg, gif, webp）, zstd 0.13
前端
原生 HTML、JS、CSS，无打包，withGlobalTauri: true，全局对象 window.VP
CSP
default-src 'self'; img-src 'self' data: blob:; style-src 'self' 'unsafe-inline'; script-src 'self'; connect-src ipc: http://ipc.localhost
窗口权限
capabilities/default.json：core:default、allow-start-dragging、allow-show、allow-hide、allow-set-focus
release 配置
opt-level s，lto，codegen-units 1，strip，panic abort
标识
productName Vibe Pet，identifier cn.shein.vibepet，版本 0.1.0
4. 架构总览
Claude/Codex/SWork 日志文件
   |  每 1 秒轮询，每 3 秒重新发现文件
   v
 Watcher (sources/mod.rs) ----+
                              +--> Store (store.rs) --> publish() --+--> emit "snapshot" --> pet.js
 Claude/Codex Hook            |                                     +--> Notifier --> 系统通知
   POST 127.0.0.1:47821/hook -+
   (hook.rs)

设置窗口 --invoke--> 命令函数(lib.rs) --> Settings (settings.json) --> emit "settings" --> 两个窗口

线程：
主线程：Tauri 事件循环和命令处理。
watcher 线程（spawn_watcher）：每秒一轮，轮询日志、合并进 Store、调用 publish、必要时保存窗口位置。
hook 线程（spawn_hook_server）：阻塞式 accept 循环，每个请求在该线程内串行处理。
共享状态 AppState：settings、store、notifier、last_snapshot、click_through_item 都在 Mutex 里，pos_dirty 和 resync 是 AtomicBool。publish 只在快照与上次不同时才 emit，所以前端不会收到重复事件。
5. 模块清单
文件
行数
职责
src-tauri/src/lib.rs
561
应用入口 run、AppState、8 个 Tauri 命令、托盘、窗口定位、watcher 与 hook 线程、通知点击处理
src-tauri/src/model.rs
255
Agent、PetState、Session、Snapshot，超时规则，多会话聚合
src-tauri/src/store.rs
135
会话仓库，合并日志与 Hook 两路来源，HookUpdate
src-tauri/src/hook.rs
203
本机 HTTP 接收端，Hook 事件映射
src-tauri/src/notify.rs
252
通知判定（纯逻辑，不碰系统接口），目录安全检查
src-tauri/src/settings.rs
264
Settings、CustomPet、校验收敛 sanitize、原子写入
src-tauri/src/pets.rs
278
图片处理：去背景、裁剪、缩放，id 与名称校验
src-tauri/src/sources/mod.rs
513
Tracker 状态机、Watcher、文件发现、增量读取（jsonl 与 zstd）
src-tauri/src/sources/claude.rs
198
Claude Code 日志解析
src-tauri/src/sources/codex.rs
155
Codex rollout 日志解析
src-tauri/src/sources/swork.rs
137
SWork 日志解析
src-tauri/tests/real_logs.rs
39
用本机真实日志验证解析器，默认忽略
src/common.js
378
公共：Tauri 封装、常量、6 个内置形象的 SVG 绘制、buildSprite
src/pet.js
130
宠物窗口：气泡、面板、拖动、窗口自适应
src/settings.js
211
设置窗口：宠物列表、动画编辑、上传、通用与来源设置
src/anim.css
51
11 种动画预设，SVG 内部细节动画
src/pet.css、settings.css
38、48
样式
scripts/icon.html、make_icon.sh

用无头 Chrome 渲染黑猫警长生成应用图标，再调 cargo tauri icon
6. 数据契约
重构时这些接口形状不能变，除非前后端同步改完。
6.1 Tauri 命令（前端 invoke）
命令
参数
返回
说明
get_state
无
{settings, snapshot, hook_port, version}
前端启动时拉一次
update_settings
{new: Settings}
无
整体覆盖；pos 始终保留后端的值；来源关闭时清掉该来源的会话；来源变化时置 resync
import_pet
dataBase64, fileName, name, removeBg
Settings
处理图片、落盘、设为当前宠物
delete_pet
{id}
无
校验 id 安全后删文件和设置项
get_pet_image
{id}
data URL 字符串
gif 返回 image/gif，其余 image/png
resize_pet
{width, height}
无
宽 100 到 600，高 100 到 900；锚定窗口底边中点，宠物不会跳动
open_settings
无
无
显示并聚焦设置窗口
quit_app
无
无
先保存设置再退出
6.2 事件（后端 emit）
snapshot：载荷 Snapshot，仅在与上次不同时发送。
settings：载荷 Settings，设置变化、托盘菜单操作后发送给所有窗口。
6.3 Snapshot 与 Session（JSON）
{
  "state": "working",
  "sessions": [{
    "key": "claude:<id>", "agent": "claude", "id": "<id>",
    "cwd": "/abs/path", "project": "path",
    "title": "会话标题或首条提示词，最多 120 字",
    "state": "working", "effective": "working",
    "detail": "Bash echo hi，最多 200 字",
    "progress": [2, 5],
    "turn_started_at": 1700000000000, "updated_at": 1700000001000
  }]
}

state 是日志里的原始状态，effective 是按超时折算后的展示状态。sessions 按 effective 优先级降序、再按 updated_at 降序，最多 6 条。所有时间戳是毫秒。状态和 agent 的取值都是小写字符串。
6.4 settings.json
位置：~/Library/Application Support/cn.shein.vibepet/settings.json，宠物图片在同目录 pets/<id>.<ext>。写入走「临时文件加 rename」的原子写入。
{
  "sources": {"claude": true, "codex": true, "swork": true},
  "active_pet": "cat",
  "pets": [{"id": "pet-19b2c3d4e5f", "name": "我的宠物", "ext": "png", "speed": 1.0,
            "anims": {"sleeping": "sleepy", "idle": "breathe", "thinking": "wobble",
                      "working": "bounce", "waiting": "jump", "done": "pulse", "error": "shake"}}],
  "pet_size": 120, "opacity": 1.0, "click_through": false,
  "visible": true, "notify": true, "pos": [1200, 700]
}

Settings::sanitize 负责向后兼容，加载旧文件和接收前端数据都会经过它：
pet_size 限制在 64 到 320，opacity 在 0.3 到 1.0，speed 在 0.25 到 3.0。
ext 只允许 png 或 gif；动画名不在 11 种预设里就回退到默认；状态键只保留已知的 7 个。
宠物 id 去重，空 id 丢弃。
active_pet 既不是内置 id 也不在自定义列表里时，回退到 cat。这就是旧内置形象下线后老用户自动回到黑猫的机制。
pos 是物理像素坐标，只由窗口移动事件更新。
6.5 Hook 协议
请求：POST http://127.0.0.1:47821/hook?agent=claude（或 codex），Content-Type: application/json，正文是 Claude Code 或 Codex 原生的 Hook JSON。
用到的字段：hook_event_name、session_id、cwd、tool_name、notification_type、message。
响应：始终 204。正文上限 64KB，读超时 2 秒。只绑定 127.0.0.1，没有任何认证。
事件映射见第 7.3 节。端口被占用时只打印日志，Hook 服务不启动，日志监听不受影响。
7. 状态与规则（行为规格）
7.1 状态与聚合优先级
PetState 的枚举顺序就是优先级，越靠后越优先，聚合时直接取 max：
Sleeping < Idle < Done < Thinking < Working < Error < Waiting
注意 Done 的优先级低于 Thinking。这与 README 里「等你确认 > 出错 > 执行 > 思考 > 完成 > 空闲 > 睡觉」一致。
聚合规则（build_snapshot）：
只保留 now - updated_at <= 30 分钟 的会话，每个会话算出 effective 状态。
宠物整体状态 = 其中 updated_at 在 10 分钟内的会话的 effective 最大值；没有则为 Sleeping。所以一个 10 到 30 分钟前的会话仍在列表里，但不会唤醒宠物。
列表按 effective 降序、updated_at 降序排序，最多 6 条。
7.2 时间常量与超时折算
均在 model.rs，不要改数值：
常量
值
含义
STALE_ACTIVE_MS
5 分钟
思考或执行状态超过它没有新事件，折算为空闲
STALE_WAITING_MS
10 分钟
等你确认状态的保留时间
DONE_SHOW_MS
20 秒
完成或出错只展示这么久，之后折算为空闲
SLEEP_AFTER_MS
10 分钟
没有任何活动则宠物睡觉
LIVE_MS
30 分钟
会话在列表中保留的窗口，也是监听器愿意跟踪新文件的窗口
PRUNE_MS
2 小时
内存中彻底删除会话，监听器停止跟踪文件
MAX_VISIBLE
6
快照里最多带几条会话
7.3 Hook 事件映射（hook::map_event）
事件
状态
detail
新一轮
SessionStart、SessionEnd
空闲
无
否
UserPromptSubmit
思考
无
是
PreToolUse
执行
工具名
否
PostToolUse
思考
无
否
PermissionRequest
等你确认
「等待授权」
否
Notification
仅当 notification_type 是 permission_prompt 或 elicitation_dialog 时为等你确认；没有该字段时，消息文本含 permission（不分大小写）才算
「等待授权」
否
Stop
完成
无
否
其他
忽略


缺少 session_id 或为空的载荷一律忽略。agent 参数只接受 claude、codex、swork。
7.4 各 Agent 日志解析
三个解析器都是「逐行喂给 Tracker」的状态机。解析错误的行直接跳过，不报错。Tracker.set 会把 detail 压成单行并截断到 200 字，标题截断到 120 字。
Claude Code（~/.claude/projects/<项目>/<会话>.jsonl，会话 id 为文件名）
ai-title 行：设置标题。
user 行：isMeta 为真只刷新时间；字符串内容以 <local-command 或 <command-name> 开头只刷新时间；其他字符串内容开始新一轮；数组内容含 tool_result 则回到思考；文本以 [Request interrupted by user 开头则空闲；有文本则开始新一轮。
assistant 行：取最后一个 tool_use。工具名是 AskUserQuestion 则等你确认（detail「等待你回答」）；否则执行，detail 为「工具名 + 参数摘要」。TodoWrite 同时更新进度。没有 tool_use 时看 stop_reason：end_turn、stop_sequence、max_tokens 为完成，其余为思考。
参数摘要取 file_path、command、pattern、url、description 中第一个存在的；Read、Edit、Write 只取文件名。
cwd 取日志里第一个出现的值。
Claude Code 日志里没有出错状态，也看不到「等待授权」，后者靠 Hook。
Codex（~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl，会话 id 为文件名末尾 36 位 uuid，以便与 Hook 的 session_id 对齐）
session_meta：取 cwd。turn_context：cwd 为空时补取。
event_msg：task_started 开始新一轮；task_complete 完成；turn_aborted 空闲；error 与 stream_error 出错；user_message 设置标题（仅当标题为空）；agent_message 与 agent_reasoning 在非空闲非完成时保持思考。
response_item：function_call 与 custom_tool_call 为执行，detail 是 shell <命令>（工具名为 exec_command 或 shell）、apply_patch 或工具名；工具名 update_plan 同时更新进度；*_output 在执行状态时回到思考。
SWork（~/.swork/users/<uid>/sessions/<工作区>/session-*/session.v4.jsonl.zstd，会话 id 为 session-* 目录名）
session：取 cwd、createdAt。其余行用 time 字段（毫秒）。
turn/start 新一轮；tool/call 执行（工具名 ask_user_question 为等你确认）；tool/result 在执行或等待时回到思考；approval/asked 为等你确认（detail「等待授权 <工具>」）；approval/decided 回到思考；turn/end 按 reason.kind 分 completed（完成）、error（出错）、其他（空闲）；todo/write 更新进度；session/title 设置标题。
进度 [已完成数, 总数]：数 status == "completed" 的条目，总数为 0 时为 None。新一轮开始时清空。
7.5 会话合并（Store）
upsert（日志来源）：整体覆盖同 key 的会话，除非库里的 updated_at 比传入的更新（即 Hook 更新）。
apply_hook：key 不存在则新建，已有则改状态、detail（Hook 没带 detail 时会清空）、updated_at。cwd 只在原来为空时补。new_turn 时重置 turn_started_at 和进度。Hook 不设置标题。
会话 key 是 <agent>:<id>。
drop_agent：关闭某个来源时清掉它的会话。prune：删除超过 2 小时的会话。
日志里随后出现更新的时间戳时会整体覆盖 Hook 写入的会话，这是有意的「谁新听谁」。
7.6 日志监听器（Watcher）
每秒 poll 一次；每 3 秒重新扫描目录发现新文件。只跟踪修改时间在 30 分钟内的文件，文件消失或超过 2 小时未修改则停止跟踪。
只有文件的 mtime 或 size 变化才重读。JSONL 靠字节偏移 cursor 增量读取，只消费到最后一个换行，半行留给下一次。文件变短视为被重写，重置状态机后从头读。
首次遇到超过 2MB 的 JSONL 只读末尾 2MB，并丢弃第一行（可能是半行）。Codex 的 cwd 只在首行，所以此时会单独先读首行。
SWork 日志整体 zstd 压缩，每次变化整体解压，cursor 是已处理的行数；解压中途出错（写入未完成的尾帧）就用已解压部分。
来源被关闭时，其文件保留在表中但不再读取。重新打开时靠 resync 标志把所有已跟踪会话重新送入 Store。
7.7 通知规则（notify::Notifier）
通知标题是「来源 · 项目」。第一次 observe 只记录现状，不弹通知，避免启动时刷屏。
等你确认：状态与上次不同就通知。正文是 detail，没有则「等你确认」。
出错：上次状态必须存在（第一次见到的出错会话视为历史事件，不通知），正文「任务出错了」。
完成：上次必须是思考、执行或等你确认，且本轮用时不少于 10 秒（用时未知时也通知）。正文「任务完成，用时 X」，有标题时追加一行标题（截断到 40 字）。
同一状态持续不重复通知。通知开关关闭时 observe 仍然运行，这样重新打开时不会一次弹出积压的通知。
点击通知（actionId == "tap"）在 Finder 中打开会话目录。路径来自日志，属于外部输入：必须是绝对路径且是目录才会执行 /usr/bin/open -- <目录>，防止把文件交给 open 而启动应用。
8. 前端行为
8.1 宠物窗口（pet.html、pet.js、pet.css）
结构：#content 里从上到下是 #panel（会话面板）、#bubble（状态气泡）、#stage（宠物）。窗口底部对齐，内容变高时向上长。
窗口尺寸：fitWindow 取 max(size + 24, content.offsetHeight + 14) 作高度，max(360, size + 60) 作宽度，调用 resize_pet。后端锚定底边中点，所以展开面板时宠物不会跳。360 这个宽度同时写在 tauri.conf.json 里，改的时候两处一起改。
拖动：mousedown 记起点，mousemove 超过 3px 且左键按下时调用 startDragging()。不能用 CSS 的 -webkit-app-region，WKWebView 不支持。
悬停：body 的 mouseenter 展开面板，mouseleave 延迟 250ms 收起，避免在元素之间移动时闪烁。
双击宠物或右键打开设置窗口。右键的默认菜单被屏蔽。
面板只列 thinking、working、waiting、error 的会话。每行的内容顺序：执行命令（detail，等宽粗体，最多 6 行）、「项目 · 标题」（最多 2 行）、来源名、进度条；右侧是状态和耗时。耗时优先用 turn_started_at，没有则显示「N 分钟前」。每秒刷新一次耗时。
气泡：命令优先，其次项目，格式「命令 进度 · 项目」，最多 6 行。waiting 状态有脉冲动画。
用户的明确要求：命令必须醒目，提示词尽量完整展示，多行换行，不做单行省略。重构布局时保持。
样式要点：[hidden] 必须 display: none !important，否则会被 #panel、#bubble 上的 display 覆盖；网格列用 minmax(0, 1fr) 并给祖先加 min-width: 0，否则长命令会把窗口撑宽。
8.2 宠物渲染（common.js）
buildSprite(settings, petId, state, size) 返回一个带动画 class 的 div。内置形象直接塞 SVG 字符串，自定义宠物异步拉 data URL 放进 img。
每个内置形象是一个 xxxSvg(state) 函数，返回 viewBox="-3 -3 126 126" 的 SVG 字符串，脚下带一层投影。公共零件：eyesSvg（7 种状态的眼睛）、extrasSvg（睡觉的 Zzz、思考的省略号、执行的键盘和爪子、等你确认的红色感叹号、完成的星星、出错的汗滴）、feetSvg、mouthSvg、starSvg。
状态附属物的 CSS 动画类（blink、zzz、sweat、spark、paw、dot）写在 anim.css，作用域是 .cat 这个 SVG 根类。
内置形象的渐变 id 带前缀（如 vp-cat-fur），同一页面里多个 SVG 共存时不能冲突。
视觉风格要求：Q 版。头约占形象七成，大眼睛，短手脚，不做写实风格。
自定义宠物的动画：每个状态一个预设名，animFor 取不到就用 DEFAULT_ANIMS。内置形象不使用这套配置，动画固定为默认值。
8.3 设置窗口（settings.js）
保存：前端持有一份完整的 settings 对象，改动后 120ms 防抖，整体调用 update_settings。
同步：收到 settings 事件时整体替换本地对象，但用户正在拖滑块时忽略，避免打断。
宠物卡片：内置形象和自定义宠物混排，点击设为当前宠物。选中自定义宠物时展开动画编辑区。
上传：校验类型（PNG、JPG、WebP、GIF）与大小（10MB），转 base64 调用 import_pet。窗口里拖入图片也触发。
删除：两次点击确认，见第 2 节。
不能使用 alert、confirm、prompt。WKWebView 不实现它们，confirm() 会直接返回 false，之前的删除按钮就因此静默失效。需要确认时用页面内的二次点击或自绘对话框。
9. 平台与工具链的坑（别重新踩）
这些都是实际遇到过的问题，换技术栈也同样适用。
WKWebView 没有 alert、confirm、prompt。调用直接返回 false 或无反应，不会报错。删除宠物按钮就曾因此静默失效。
拖动窗口：Tauri 在 WKWebView 里不支持 -webkit-app-region，必须在 mousedown 后调用 getCurrentWindow().startDragging()，并加 3px 的阈值，否则单击和双击会被吞掉。
透明窗口依赖 macOSPrivateApi: true，这是 macOS 私有 API，无法上架 Mac App Store。
应用激活策略设为 Accessory，所以没有 Dock 图标，只有菜单栏图标。设置窗口的关闭事件被拦截为隐藏，退出只能走托盘或设置里的按钮。
[hidden] 属性会被 CSS 里的 display: flex 等覆盖，需要 [hidden] { display: none !important; }。
窗口自适应：前端量内容高度，调用 resize_pet。后端按底边中点锚定位置。改成别的方案时必须保证面板展开时宠物不会跳。
打包产物里的前端是构建时嵌入的（frontendDist: ../src）。改了前端或图标后，必须重新打包，已打开的旧 App 不会变。cargo tauri build 前先退出旧进程。
cargo tauri icon 会生成 android、ios 目录，桌面应用用不到，scripts/make_icon.sh 会把它们删掉。
dmg：cargo tauri build --bundles dmg，产物只含当前机器架构（aarch64），未签名未公证，别人首次打开需要右键打开，或执行 xattr -dr com.apple.quarantine。
沙箱环境构建：如果在限制写入 ~/.cargo 的沙箱里构建，需要把 CARGO_HOME 指到可写目录，否则下载依赖会失败。
通知：cargo tauri dev 运行时通知显示为「终端」，只有打包后的 .app 才显示 Vibe Pet。首次运行需要用户手动允许通知权限。
无头 Chrome 截图用于预览形象和生成图标时，在受限沙箱里需要 --no-sandbox，只能用于本地受信页面。
10. 重构候选（按价值排序）
每一条都注明依据。「已确认」表示读过代码，「待验证」表示需要先写复现用例。
10.1 后端
lib.rs 过大（561 行）并混合了多种职责（已确认）。同一文件里有命令、托盘、窗口定位、两个后台线程、通知点击。建议拆成 commands.rs、tray.rs、window.rs、runtime.rs（线程），lib.rs 只保留 run 与 AppState。
Agent 到「是否启用」的映射重复出现 3 处（已确认）：sources/mod.rs 的 Enabled::has、lib.rs 的 spawn_watcher 与 spawn_hook_server 里的两个 match。建议给 SourceFlags 加 is_enabled(agent)，并去掉 Enabled 这个镜像类型。
三个解析器里各有一份一样的进度计算（已确认）：claude.rs、codex.rs、swork.rs 都在数 status == "completed"。建议提取一个共用函数 progress_from_todos(&Value)。
多把 Mutex 靠约定避免死锁，且锁中毒会连锁 panic（已确认读过两处嵌套，当前没有死锁路径）。实际存在的嵌套只有两处：update_settings 先取 settings 再取 store（settings → store）；publish 先取 store 再取 notifier（store → notifier），之后取 settings 时 store 已释放。两处没有反向嵌套，所以现在是安全的。问题是这个顺序只存在于代码走向里，没有任何注释或类型约束，新增一处同时取 settings 和 store 的代码就可能写反。另外 lib.rs 有 19 处 lock().unwrap()，任一线程 panic 后锁中毒，其余线程取锁时都会 panic。建议：把加锁顺序（settings → store → notifier → last_snapshot）写进 AppState 的文档注释；评估换成 parking_lot::Mutex（无中毒），或改成「先克隆需要的数据、释放锁、再做第二步」，让任何时刻最多持有一把锁。
轮询线程每秒整体重解压 SWork 日志（已确认，README「已知限制」里也写了）。会话很长时 CPU 开销明显。可选方案：记录已解压字节数，用 zstd 的流式解码只处理新增帧；或降低对没有变化文件的检查频率。
spawn_watcher 的 sleep(1000) 不可中断（已确认）。应用退出时不会优雅停止线程。目前靠进程退出，影响小。
Hook 服务器是单线程串行处理（已确认）。一个慢连接最多阻塞 2 秒（读超时）。Hook 请求量很小，暂不需要改，但改成线程池或 async 时要保持对 127.0.0.1 的绑定。
Hook 没有认证（已确认）。任何本机进程都能伪造状态。风险很低（只影响宠物显示和通知文案），但文档里要说明。如果要加，用启动时生成的随机 token 写进设置页展示的命令里。
没有日志框架（已确认）。错误都是 eprintln!。打包后的 .app 看不到。可以接入 log 加 tauri-plugin-log，写到应用数据目录。
保存窗口位置依赖 watcher 线程的轮询（已确认）：pos_dirty 置位后最多 1 秒才落盘。这是有意为之的节流，不要改成每次移动都写盘。
10.2 前端
common.js 378 行，6 个内置形象的 SVG 全在一个文件（已确认）。建议每个形象一个文件，放进 src/pets/，用 <script> 逐个引入，或迁移到原生 ES Module（Tauri 的 tauri:// 协议支持 type="module"）。迁移到 ES Module 时需要同步检查 CSP 的 script-src 'self'。
两处声明必须手工同步（已确认，注释里已标明）：
内置形象 id：common.js 的 BUILTINS 与 settings.rs 的 BUILTIN_PETS。
动画预设：common.js 的 ANIMS、anim.css 的类、settings.rs 的 ANIM_PRESETS。建议由后端在 get_state 里下发这两份列表，前端不再硬编码。
全局变量 window.VP（已确认）。ES Module 改造后可以去掉。
前端完全没有自动化测试（已确认）。至少给 eyesSvg、builtinSvg 做「每个形象每个状态都能产出合法 SVG」的快照测试，给 pet.js 的渲染逻辑做 DOM 测试。可以引入 Vitest 加 jsdom，但这会引入 node 工具链，需要使用者确认是否接受。
SVG 渐变 id 在页面内全局共享（待验证）。设置页同时渲染多个形象、多个状态，同一个形象的不同状态会输出同名的渐变定义。目前这些定义内容完全一致，所以没有显示问题；如果以后让某个渐变随状态变化，同名 id 会互相覆盖。拆分模块时可以给 id 加状态后缀。
pet.js 的 renderSprite 用字符串拼接 key 判断是否重绘（已确认）。key 里含整个自定义宠物对象的 JSON，宠物多时有额外开销，可以换成版本号。
10.3 构建与工程
package.json 只是命令别名，没有依赖。可以改成 justfile 或 Makefile，去掉 npm 这一层。
没有 CI。建议加一条流水线跑 cargo clippy -- -D warnings 和 cargo test。
图标生成脚本依赖本机 Google Chrome 路径，可通过环境变量 CHROME 覆盖。
版本号只在 Cargo.toml 和 tauri.conf.json 两处，且当前都是 0.1.0，没有发布流程。
11. 建议的重构阶段
每个阶段单独提交，通过第 13 节的全部检查后才进入下一阶段。不要把行为改动和结构改动混在同一个提交里。
阶段
内容
风险
0
建分支，跑基线（第 13 节），记录通过的测试数
无
1
去重：SourceFlags::is_enabled，共用进度计算
低
2
拆分 lib.rs 为多个模块，纯移动，不改逻辑
低
3
锁：写明加锁顺序，尽量让任何时刻最多持有一把锁，评估是否换 parking_lot。改动前先写并发压力测试（多线程反复调用 publish、apply_hook、update_settings）
中
4
前端模块化：拆 common.js，加快照测试
中
5
内置形象与动画预设由后端下发，去掉手工同步
中，同时改前后端
6
SWork 日志增量解压（需要先实测 CPU 占用，没有明显问题就不做）
中
7
日志框架、CI
低
12. 明确不要做的事
不要改第 7.2 节的时间常量，也不要改状态优先级顺序。
不要改 settings.json 的字段名和 sanitize 的收敛规则，否则老用户的设置会失效。
不要改命令名、事件名、Snapshot 字段名，除非前后端同时迁移，并保留一版兼容。
不要让应用修改用户的 Claude Code、Codex、SWork 配置。应用只读日志，Hook 由用户自己配置。
不要把端口 47821 改成监听 0.0.0.0。
不要引入网络请求或遥测。产品承诺是只读本机日志，不上传任何内容。
不要使用 alert、confirm、prompt。
不要给内置形象增加未被要求的状态样式或选项。
不要在文档或界面里加版本变更记录类内容，按最终方案描述。
形象保持 Q 版比例，面板保持「命令优先、提示词完整换行」。
13. 验收清单
13.1 自动检查（每个提交都要过）
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings   # 零 warning
cargo test --manifest-path src-tauri/Cargo.toml                                   # 编写时：50 个通过，1 个 ignored
cargo test --manifest-path src-tauri/Cargo.toml --test real_logs -- --ignored --nocapture   # 可选：用本机真实日志检查解析器

测试数量只能增加，不能减少。重构后如果删除了某个测试，需要在提交说明里写明理由。
13.2 打包检查
npm run build:app      # 或 cargo tauri build --bundles app
npm run build:dmg      # 或 cargo tauri build --bundles dmg

打包后先退出旧进程，再打开新构建的 .app，旧的窗口不会更新。
13.3 手动验收（需要在真实窗口里做）
自动测试覆盖不到窗口和渲染，下面每一项都要实际看一遍：
启动后宠物窗口出现在屏幕右下角，透明无边框，永远置顶，切换桌面空间时跟随。
拖动宠物移动，松手后退出再启动，位置被记住。拖到外接屏再拔掉屏幕后重启，宠物回到主屏。
单击不触发拖动，双击打开设置，右键打开设置。
用 Claude Code 跑一个会调用工具的任务：宠物依次出现思考、执行、完成。悬停时面板显示执行命令（长命令完整换行）、项目、标题、耗时。
同时开两个会话：宠物显示优先级更高的那个状态。
触发一个需要授权的操作（未配置 Hook 时不应出现「等你确认」，配置 Hook 后应立刻出现并弹通知）。
设置里依次切换 6 个内置形象，每个形象的 7 种状态表情都正确（可以参考 docs/builtin-pets.png）。
上传一张纯色背景的 PNG，勾选去除背景，生成宠物；给每个状态选不同动画，调速度；上传一张 GIF，动画保留。
删除自定义宠物：第一次点击按钮文字变化，3 秒内再点才删除，换选其他宠物时确认态消失。
通用设置：改大小、不透明度、关闭显示、打开点击穿透（鼠标能点到桌面，菜单栏图标可恢复）、关闭通知。
接入设置：关闭某个来源后，该来源的会话立刻从面板消失；重新打开后恢复。
通知：跑一个超过 10 秒的任务，完成时弹通知，点击通知在 Finder 里打开项目目录。
菜单栏图标：显示或隐藏、设置、点击穿透、退出，均可用。
关闭设置窗口后应用不退出，可再次打开。
应用图标在 Dock（打开设置时短暂出现）、Finder、dmg 里显示为 Q 版黑猫警长。
14. 术语
会话：一个 Agent 的一次对话，对应一个日志文件，由 <agent>:<id> 唯一标识。
一轮（turn）：用户一次提问到 Agent 完成回答的过程。完成通知的用时就是一轮的耗时。
Hook：Claude Code 或 Codex 在特定事件发生时执行的用户自定义命令。这里用来补充日志里看不到的「等待授权」。
effective 状态：会话的原始状态按超时规则折算后的展示状态。
宠物（形象）：内置 6 个 SVG 形象，或用户上传的图片。
Document content generated by AI.
