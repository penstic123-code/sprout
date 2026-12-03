自动生成，勿手改（scripts/gen-code-map.ps1）。

# 代码地图

## kb-ai

AI 后端（chat-ai.md、extending.md）：模型接入注册表、会话循环、由命令注册表生成的工具定义、`embed`、密钥存取。

内部依赖：kb-domain、kb-command、kb-graph、kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/board_context.rs` | 48 | 白板概要随用户发话走（design/tokens.md 第 1 节）：用户每说一句，在这条消息最前面附一个隐藏块 `Block::Context`。 |
| `src/claude_code/mod.rs` | 41 | 本机 Claude Code 的命令行和输出格式（design/chat-ai.md「本机 CLI」）。起进程、读流、落库都在 local/，两种 CLI 共用。 |
| `src/claude_code/stream.rs` | 113 | `claude -p --output-format stream-json --include-partial-messages` 一行一个 JSON，读成会话循环要的几种事件。只读不做事。 |
| `src/claude_code/tests.rs` | 37 | 流的解析：对着真跑录下的样本（内容换过）。起进程、落库、撤销在 kb-cli 的 claude_code 测试里用假 CLI 走。 |
| `src/codex/mod.rs` | 50 | 本机 Codex 的命令行和输出格式（design/chat-ai.md「本机 CLI」）。起进程、读流、落库都在 local/，两种 CLI 共用。 |
| `src/codex/stream.rs` | 90 | `codex exec --json` 一行一个 JSON，读成会话循环要的几种事件（local/stream.rs）。只读不做事。 |
| `src/codex/tests.rs` | 38 | 流的解析：对着真跑录下的样本（codex-cli 0.169.0，实验库的假卡片）。起进程、落库在 local/ 和 kb-cli 的测试里走。 |
| `src/compact.rs` | 86 | 长对话自动压缩（design/tokens.md 第 2 节），取代滑动窗口。 |
| `src/connect.rs` | 125 | AI 连接（design/chat-ai.md「连接」）：三条路（Claude 密钥、本机 Claude Code、本机 Codex）各自现在能不能用，和该用哪一条。 |
| `src/demo_step.rs` | 107 | 非命令工具 `demo_step`（design/ai-demo.md「做法」「目标白板」）：在这一条的目标白板上摆出这一步讲到的卡，返回消息里插的步骤块。 |
| `src/event.rs` | 70 | 会话事件：界面和命令行都只读这个流。出错、取消、超时、断网、密钥错误也是事件（状态），不 panic、不卡住调用方。 |
| `src/instant_suggest.rs` | 48 | 聊天里新建卡当场建议（space.md 枢纽怎么来、organize.md 自动连接）： |
| `src/lib.rs` | 46 | AI 后端（chat-ai.md、extending.md）：模型接入注册表、会话循环、由命令注册表生成的工具定义、`embed`、密钥存取。 |
| `src/local/kind.rs` | 108 | 两种本机 CLI 各自不同的那几样，集中在一张分派表里：叫什么、程序文件名和官方安装位置、设置在哪一节、用哪个模型、 |
| `src/local/mod.rs` | 338 | 聊天走用户本机装的 CLI（design/chat-ai.md「本机 CLI」）：Claude Code 或 Codex，用它们自己的登录，软件不碰任何密钥。 |
| `src/local/process.rs` | 112 | 找到用户装的本机 CLI（Claude Code、Codex），起它、读它、停它；两种共用这一份。只用它们公开的命令行； |
| `src/local/process/group.rs` | 76 | 类 Unix（macOS）：CLI 单独放进一个新进程组，结束时对整组发 SIGKILL，连它起的 kb-mcp 一起收掉。 |
| `src/local/process/job.rs` | 70 | Windows：把 CLI 和它起的 kb-mcp 装进一个 Job，丢掉 Job 句柄系统就杀光里面的进程（软件崩了也一样）；不弹黑窗口。 |
| `src/local/stream.rs` | 49 | 两种本机 CLI 读出来的同一种事件：各自的解析器（claude_code/stream.rs、codex/stream.rs）把自己的一行 JSON 变成这些， |
| `src/local/tests.rs` | 26 | 本机 CLI 公共循环的测试：用一个只往标准错误说话就退出的小命令代替真 CLI（不碰任何登录）。 |
| `src/local/text.rs` | 77 | 本机 CLI（Claude Code / Codex）当"不带工具的一次问答"用（整理里写概念、判断隐藏联系，organize_ask.rs）：和聊天走同一个找 CLI、 |
| `src/organize.rs` | 186 | 每日整理（chat-ai.md、design/organize.md）：没有界面的会话，同一个 provider、同一套工具，换一份系统提示。 |
| `src/organize_agenda.rs` | 158 | 整理第二步的材料（design/organize.md：连接之后是去重、过时、主题）：代码挑候选，AI 只做判断。 |
| `src/organize_ask.rs` | 22 | 整理里不带工具的一次 routine 请求：发一段材料、收整段回复、记用量。写概念（organize_concepts.rs）和判断隐藏联系（organize_hidden.rs）共用。 |
| `src/organize_concepts.rs` | 122 | 隐藏联系的第一步：给新卡和改过的卡写概念和要点（design/organize.md「每日整理里的位置」、tokens.md 第 6 节）。 |
| `src/organize_due.rs` | 51 | 今天该不该整理：纯函数 + 上次整理的日期记在库里（`.kb/organize-last`，一个整数：从 1970-01-01 起的第几天）。 |
| `src/organize_hidden.rs` | 71 | 隐藏联系的第二步：把这轮写了概念的卡拿去找"概念近、正文远"的卡对（检索那边，`Store::hidden_pairs`）， |
| `src/organize_progress.rs` | 57 | 每日整理的实时进度（界面状态行的整理钮读它）：整理自己不知道谁在看，只在做到哪一步、做了哪一类事时调一下回调。 |
| `src/organize_waiting.rs` | 36 | 整理留在"整理"会话里、还没点的提议（确认、拒绝都没做过）：白板的虚线框和聊天栏的按钮读的就是这一份。 |
| `src/picks.rs` | 61 | 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」「目标白板」）：选中的卡 / 框的内容，和星芒钮选的目标白板。 |
| `src/pivot_map.rs` | 70 | 从快照搭多层枢纽（design/space.md 枢纽怎么来）：哪些卡参加、边怎么算亲近、哪些是旧枢纽，都在这里定， |
| `src/provider.rs` | 95 | 模型接入的形状（extending.md `ModelProvider`）：一轮请求进，事件流出。 |
| `src/providers/claude.rs` | 268 | Claude Messages API：reqwest 直接调，SSE 流式 + 工具调用，不用第三方 SDK。 |
| `src/providers/claude_tests.rs` | 178 | 流式时限的测试：本地起一个慢吞吞的假服务器（std TcpListener），经设置里的 base_url 注入，不碰真接口。 |
| `src/providers/fake.rs` | 95 | 脚本化的假模型：按预先写好的步骤吐出文字和工具调用。只给 `--fake` 和测试用（不联网）；软件里没有可用连接时不造它，更不拿它改用户的库。 |
| `src/providers/fake_organize.rs` | 131 | 整理用的假模型：没有密钥、测试时跑整理会话。不靠固定脚本，而是看这一步的开场白和走到哪： |
| `src/providers/mod.rs` | 47 | 模型接入注册表：加一个模型 = 在 `providers/` 新建一个文件 + 在 `make` 里加一行（extending.md）。 |
| `src/providers/sse.rs` | 47 | Server-Sent Events 的最小解析：只取 `data:` 行，空行结束一个事件。Messages API 的事件类型写在 data 的 JSON 里，不需要 `event:` 行。 |
| `src/secret.rs` | 30 | API 密钥：存在 Windows 凭据管理器里，不写进任何文件和日志。 |
| `src/session.rs` | 402 | 会话循环：每一轮 = 系统提示 + 工具定义 + 消息（chat-ai.md）；活跃白板概要随用户那句话存进消息（board_context.rs）。 |
| `src/session/turns.rs` | 62 | 在跑的聊天轮：后台线程、取消标记、退出时的收尾（`Chat::start` 起线程后交给这里登记）。 |
| `src/session/window.rs` | 98 | 一轮请求带哪些消息：开头定一次（`Window`），对话长了在新一轮开始前压缩（compact.rs）。会话循环（session.rs）只调这里。 |
| `src/settings.rs` | 342 | AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库文件夹里的 `settings.toml` 逐项覆盖。 |
| `src/tools.rs` | 57 | AI 的工具定义：命令注册表生成的那一套（kb_command::tool_specs，和 MCP 共用）加两个不是命令的 `embed`、`demo_step`。 |

## kb-app

Sprout 程序入口（名字在 brand.rs）。

内部依赖：kb-domain、kb-theme、kb-motion、kb-scene、kb-render、kb-text、kb-reader、kb-ui、kb-layout、kb-settings、kb-ai、kb-store、kb-retrieval、kb-command、kb-bridge、kb-import、kb-tutorial

| 文件 | 行数 | 说明 |
|---|---|---|
| `build.rs` | 11 | 构建脚本：Windows 上把程序图标（assets/icon/sprout.ico，scripts/make-icon.py 生成）写进 kb-app.exe。 |
| `src/ai.rs` | 306 | AI 接在命令线程上（ops.rs 调用）：读设置、取密钥、造模型接入和会话循环；读最近的会话； |
| `src/ai_board.rs` | 121 | 白板这边的 AI 演示（design/ai-demo.md「镜头跟随」「指点」「目标白板」）：只管镜头的状态和规则，画在 ai_board_view.rs。 |
| `src/ai_board_view.rs` | 114 | 画白板这边的 AI 演示（规则在 ai_board.rs）：正在讲的卡外一圈很淡的紫光（`[ai_demo] ring`、`ring_width`，不加光点）、 |
| `src/ai_motion.rs` | 121 | AI 落卡、挪卡的动画（design/ai-demo.md「指点」：新卡从上方快速落下；「AI 权限」：挪动有动画）。省动效设置下只出现、直接到位。 |
| `src/aidemo_board_shots.rs` | 97 | AI 演示白板这边的整窗截图（chat_shots.rs 最后调用，进 `--shots chat`，放 aidemo/；design/ai-demo.md）： |
| `src/aidemo_shots.rs` | 112 | AI 演示的聊天栏截图（chat_shots.rs 调用，进 `--shots chat`；design/ai-demo.md）：选中的小片、星芒片（安静 / 点亮）、星芒菜单、 |
| `src/attach_files.rs` | 299 | 文件放上白板在命令线程上的那一半（界面那一半是 drop_in.rs）：每个文件认成一样东西，拼成一个 batch（一次撤销）。 |
| `src/background.rs` | 150 | 后台算、界面取：和数据量成正比的活（裁剪缓存重建、聚焦排布）不许落在界面线程上（architecture.md 第 3 节）。 |
| `src/bench.rs` | 408 | 离屏基准（`kb-app --fake --bench --nodes 10000`）：不开窗口，按一段写好的使用过程一帧一帧量界面线程。 |
| `src/bench_map.rs` | 347 | "一张大地图"的基准（design/map.md 第 10 节）：`kb-app <库> --bench --map [--map-shots <目录>]`，离屏、不开窗口。 |
| `src/bench_pages.rs` | 50 | 基准的"盖页"一段：盖在白板上的页（主页、日程、收集盒、目录 + 卡片流、闪卡）各装一份大数据，来回滚 `shots::PAN_FRAMES` 帧， |
| `src/bend_shots.rs` | 76 | bend 包的离屏截图（`kb-app --bend-shots <目录>`，design/line-bend.md）：一条线弯之前（鼠标在中点出把手）、 |
| `src/board_act.rs` | 165 | 白板上对选中物的操作（浮条"⋯"和右键菜单的清单和这一处执行）。右键 = "⋯" 的常用项加上不常用的（主人 2026-12-01 改：两处都有删除）： |
| `src/board_after.rs` | 136 | 白板一帧的收尾：kb-ui 和输入框都跑完之后，把这一帧收集到的东西落成动作（见 `BoardPage::finish`）。 |
| `src/board_bar.rs` | 73 | 白板右上角，聚焦时有一行：返回、层数、关系筛选（新建便签在底部工具条，toolbar.rs）。状态句不在这里，是全局的（notice.rs）。 |
| `src/board_create.rs` | 68 | 白板上新建东西：卡、自由文字、子白板、表格、传送门。落脚（落进哪个框、远看时镜头飞近）只有 `land` 一处，几种新建共用。 |
| `src/board_frame.rs` | 410 | 白板一帧的三步（`BoardPage::frame` 的主体）：画（kb-ui 从下往上摆好）、收结果（各层的事件落成状态改动和写入）、egui（输入框）。 |
| `src/board_input.rs` | 274 | 白板的输入路由：键盘（盖层页、播放、编辑页、白板快捷键各管各的一段）、鼠标、滚轮、触笔、拖入文件；返回要不要再画一帧。 |
| `src/board_list/data.rs` | 173 | 目录视图右边列什么（纯函数，不画东西）：左边选中的那一格和它下面各层各一节，节和左边那棵树一一对应、同一个顺序。 |
| `src/board_list/imports.rs` | 225 | "导入的资料"那一枝（纯函数，不画东西；design/space.md「第三种视图」）：带来源记录的卡 → 一棵文件夹树。 |
| `src/board_list/mod.rs` | 358 | 白板页的"目录"档（design/space.md「第三种视图：目录 + 卡片流」）：左边白板树（下面接"导入的资料"那一枝）， |
| `src/board_list/place.rs` | 100 | 目录视图的摆放（只算矩形，不画）：右上"白板 \| 目录"（和白板档同一个位置）、它左边放批量操作的那一行、 |
| `src/board_list/view.rs` | 289 | 目录视图怎么画：树的行用弹层那同一种（kb-ui tree_row），卡用收集盒那张纸（card_face.rs 托盘的小卡），节头也是树行。 |
| `src/board_menu.rs` | 47 | 白板上的右键菜单（kb-ui 画，ui-redesign.md「更多 / 右键」）：在指针处出一张浮起的小纸，只放操作（图标 + 名字）： |
| `src/board_page.rs` | 380 | 白板页面：白板专属的状态（手势、编辑、拖动预览、工具条、位置栏、线按钮、提议、调色盘、手绘）和它的 `Page` 实现： |
| `src/board_picker.rs` | 344 | 选白板的弹层（阅读页、演示白板弹窗、目录视图的"移到…"共用，只有这一份）：这里只管"有哪些白板、怎么成树、预览哪一块"， |
| `src/board_reply.rs` | 158 | 白板收到的两种回信：盖层页交回的事（`Effect`）、命令线程的回复（`Reply`）。 |
| `src/board_scene.rs` | 267 | 白板每一帧画之前的准备和画白板本身：头一件事（地图、跳转、聊天栏、沉浸收放）、各后台缓存推一步、拖动预览、组装 `kb_scene::Ui` 画出白板， |
| `src/board_shots.rs` | 132 | 白板本体的离屏截图（`--shots board` 的 board、style 两个场景）：几个缩放级别 × 两种窗口、级别过渡的中间帧、悬停、选中拖动框选、 |
| `src/board_status.rs` | 41 | 白板上的一行安静的字（kb-ui 画）：右上缩放百分比。离开 100% 才淡入，点一下回到 100%（board_input.rs `reset_zoom`）。 |
| `src/board_steps.rs` | 89 | 白板操作的步骤拼装：界面动作 → 命令层 `batch` 的 steps（纯函数，不碰库、不碰线程）。命令线程（ops.rs）发请求时拼。 |
| `src/board_tint_shots.rs` | 58 | 子白板自己的颜色的离屏截图（`kb-app <库> --shots board <目录>` 里的 board-tint，design/ui-redesign.md「区域色」）： |
| `src/books.rs` | 198 | 书页位图的来源（design/reading.md 第 1、7 节）：kb-render 的位图缓存遇到 `page:` 开头的 src 就交给这里， |
| `src/brand.rs` | 16 | 程序的名字：窗口标题和左上角的字标只从这里取（安装包、Mac 的 Info.plist 各自写同一个名字）。 |
| `src/brush_shots.rs` | 132 | 手绘的离屏截图（`kb-app <库> --brush-shots <目录>`，design/ink.md）：每种画笔一笔、形状辅助前后、贴纸和胶带、 |
| `src/camera.rs` | 411 | 相机（design/map.md「镜头和导航」）：主地图只有一个空间，镜头只会飞。不在地图上的板（演示板、收集盒里的板，kb-domain board.rs `on_map`） |
| `src/canvas.rs` | 479 | 白板上的点按：左键按下 / 松开交给手势、拖线连卡、拖进框、拖线弯把手、手柄改大小、落脚规矩。建东西在 board_create.rs，编辑的开始与保存在 edit_flow.rs。 |
| `src/card_face.rs` | 576 | 卡面（收集盒页、托盘、白板目录共用）：一张卡的版面和画法（ui-redesign.md「收集盒规矩」卡、角注行、去处色签、语音 / 照片 / 附件、便签、白板几行）。 |
| `src/card_looks.rs` | 52 | 卡面的样式覆盖缓存（收集盒页、白板托盘、白板列表三处画 `card_face` 共用）：一张卡画哪份实例样式（架子上的优先）， |
| `src/chat/derived.rs` | 81 | 聊天列表里从快照派生的几张表（AI 建的卡的小条、整理结果展开的行、待收卡的当前样子）：只在快照版本、条目、主题、展开状态变了才重算， |
| `src/chat/input.rs` | 38 | egui 输入框：聊天栏的消息草稿（密钥框在设置页，settings_page/）。框由 kb-ui 按主题 [ui.input] 画好了， |
| `src/chat/links.rs` | 64 | 标题自动链接在聊天栏的接线：匹配规则不自己建，用白板后台缓存那一份（`Mentions::titles`，mention.rs 说好的单一来源； |
| `src/chat/looking.rs` | 20 | 把"用户正在看什么"告诉命令线程：外部工具（`board_summary`、`kb here`）问的时候主人答得出。只在变了时说一次。 |
| `src/chat/mod.rs` | 595 | 聊天栏的状态和一帧的流程：取流式事件（不阻塞）→ kb-ui 画（view.rs）→ egui 输入框（input.rs）→ 点了什么变成请求。 |
| `src/chat/model.rs` | 192 | 聊天栏显示什么：存着的消息和流式事件都变成同一种条目（用户的话、AI 的文字、工具调用、嵌入的白板、状态一行、日期分隔）。 |
| `src/chat/organize.rs` | 126 | 状态行整理钮（view.rs `status_line`）此刻的状态：空闲（星芒）→ 在跑（星芒慢慢明暗，点了开小面板看到哪一步、做了什么、可停止） |
| `src/chat/preview.rs` | 302 | 消息里嵌的白板预览：同一个 kb-scene 换一个视口，把那块区域画进预览卡的大小里。 |
| `src/chat/target.rs` | 48 | 目标白板（星芒片，design/ai-demo.md「目标白板」）：输入框上方那一排最前面。点它打开演示白板弹窗（或跳到主白板）； |
| `src/chat/view.rs` | 304 | 聊天面板怎么摆（用 kb-ui 画）：浮在导航条下面、贴窗口左边的一块面板（layers.rs `chat_panel`）。顶上一行：会话名就是标题， |
| `src/chat_import_shots.rs` | 74 | 导入的对话的离屏截图（`kb-app <库> --shots import <目录>`，design/inbox.md 5.3）：要一个真知识库（导入过对话、摘过几轮）。 |
| `src/chat_shots.rs` | 224 | 聊天栏的离屏截图（`--shots chat`）：真的跑一轮假模型（走 kb-ai 的会话循环、命令层、写库）， |
| `src/cli.rs` | 93 | 命令行参数：一张表（`OPTS`）列出每个开关带几个值，解析、认文件夹都按这张表走。 |
| `src/co2_shots.rs` | 87 | 画布对象的离屏截图（`kb-app <库> --shots board <目录>` 的 co2 场景，design/canvas-objects.md「三种新对象的样子」）： |
| `src/comps.rs` | 46 | 页面上的组件解析（design/views.md「性能」，同 views.rs 的后台出数）：快照换了才在后台线程上把页面里的组件解析一遍 |
| `src/crash.rs` | 100 | 全局崩溃日志：在程序入口注册 panic hook，崩溃时将时间、版本、线程、panic 信息、源码位置与完整调用栈 |
| `src/crumbs.rs` | 286 | 位置栏（kb-ui 画，白板露出来那块的左上角：导航条下面、聊天面板右边）：第一格显示当前地图名（"主地图 ▾" 或独立地图名 + " ▾"）， |
| `src/cursor.rs` | 38 | 窗口指针的唯一出口：kb-ui 这一帧报的样子和 egui 输入框要的样子在这里合成一个，交给 egui_winit 去设（它记着上次设过什么， |
| `src/dates.rs` | 42 | 日期的说法和算法：页面里写"几月几日、周几、今天/昨天"都问这一处，用词和写法只有一种。 |
| `src/demo.rs` | 169 | 第一次打开空知识库时写进一套演示笔记（assets/demo/notes.txt，格式见文件开头）。 |
| `src/demo_steps.rs` | 50 | 演示板上用户的两颗钮各是哪一批命令（design/ai-demo.md「保留」「撤销」）：只算步骤，执行和记撤销在 ops.rs。 |
| `src/drop_in.rs` | 63 | 文件放上白板（界面这一半；认文件、拼命令在命令线程上，attach_files.rs）：工具条「附件」钮选来的、从资源管理器拖进来的 |
| `src/drop_overlay.rs` | 42 | 拖文件进窗时的蒙层（ui-redesign.md「导入导出规矩」拖进来）：整窗盖一层桌面色，正中一块托盘，里面一块柔和下沉的浅槽， |
| `src/edge_bar.rs` | 153 | 建议关系线上的悬停按钮（kb-ui 画）：鼠标停在一条建议线上，线的中点出一块小底，里面确认、拒绝两个图标； |
| `src/edge_note_shots.rs` | 86 | P10 ⑥乙的离屏截图（`kb-app --edge-note-shots <目录>`）：悬停的卡出四个连接点、从连接点拖线（淡墨预览）、 |
| `src/edge_tags.rs` | 126 | 屏幕边缘去处签（design/map.md R7）：选中或激活悬停对象的屏外关系在视口边缘画成纸签（[ui.edge_tag]）。 |
| `src/edit.rs` | 222 | 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。 |
| `src/edit_flow.rs` | 42 | 白板上编辑的开始与保存：卡片、区域名改名开始，保存并结束。输入框本身在 edit.rs，这里只管"开哪一个、存哪一个"。 |
| `src/edit_shots.rs` | 132 | 白板编辑记号的离屏截图（`--shots edit`，ui-redesign.md「白板编辑规矩」）：选中一张（选中框 + 八个手柄）、 |
| `src/egui_layer.rs` | 248 | egui 只做文字输入（architecture.md 第 1 节第 2 条决定）：这里管 egui-winit 的状态（键盘、输入法）、 |
| `src/escape.rs` | 122 | Esc：一次按键只有一个消费者，顺序固定（design/ui-redesign.md「Esc 与返回」）： |
| `src/fake.rs` | 426 | 假数据，只给性能测试用（`kb-app --fake`）：平时画的是知识库里的真实数据。默认 2000 个节点（`--nodes N` 改数量）分在六个区域（六种色板）。 |
| `src/float_bar/enter.rs` | 15 | 角上的圆钮（钮 30px，离角 10px）：聚焦看的卡右上角的"展开"（focus_view.rs）。 |
| `src/float_bar/mod.rs` | 608 | 两级浮条（kb-ui 画，ui-redesign.md「白板编辑规矩」浮条、预览）：选中物上方的一排图标钮，钮上画着当前值。 |
| `src/float_bar/options.rs` | 187 | 浮条每颗钮对应的一组选项（数据）：一级钮有哪几颗、点开后列哪些选项、每个选项写什么（`PatchEdit`）和胶囊长什么样（一张样卡的样式）。 |
| `src/float_bar/panel.rs` | 54 | 卡面 / 子白板风格面板的摆法：上面一组选项格（卡面按列数换行，风格单行排），下面按需放一行颜色（调色板 + 可选自选色入口）。 |
| `src/float_bar/select.rs` | 120 | 浮条要知道的选区：是卡、是区域，还是混选；要改的是哪几个实例；它们此刻的颜色、卡面、边框……（都一样就是那个值，不一样就是 None）。 |
| `src/float_shots.rs` | 173 | 浮条和右键菜单的离屏截图（`kb-app <库> --shots float <目录>`）：选中一张卡（一级）、展开颜色调色板、展开卡面（指着便利贴 = 预览）、 |
| `src/float_window/body_board.rs` | 130 | 浮窗里的白板：一块独立 `Stage`（`here = Some(frame)` 只画该框内容；老库 Region 读书白板按区域过滤快照，不画整张根空间）。 |
| `src/float_window/body_card.rs` | 48 | 浮窗里的单张卡片对照看：后台取文档（`DocFetch`），用纸面排版（`page::paint`，`Mode::Focus`）排进窗内容区，滚轮翻页。 |
| `src/float_window/body_memo.rs` | 40 | 浮窗里的「记一笔」：一块空白，egui 打字区盖在内容区上；关窗时有字就建一张卡落进收集盒，没字什么都不建。 |
| `src/float_window/chrome.rs` | 205 | 浮窗的外壳：标题栏（左边白板名或切换器，右边按钮）、纸面、分隔线、右下角抓手、演示蒙层与点格底纹。 |
| `src/float_window/mod.rs` | 643 | 浮窗（主人起的名字，design/map.md 第 7 节）：对照看卡片/区域、收集盒单张白板、阅读页读书白板、AI 演示窗共用这一个部件。 |
| `src/float_window/place.rs` | 155 | 浮窗摆在哪、多大：默认尺寸、标题栏拖动与右下角改大小、目标矩形、窗口动效。只算矩形，不画。 |
| `src/float_window/win.rs` | 204 | 单个浮窗的状态：装什么内容（`Content`）、位置尺寸、拖动状态、上一帧的命中矩形。只存数据和"这个窗现在叫什么、画哪块白板"的判断，不画、不排版。 |
| `src/focus.rs` | 35 | 视口一开始对准哪里：规则，不画东西。 |
| `src/focus_shots.rs` | 166 | 聚焦看的离屏截图（`kb-app <库> --shots focus <目录>`，restyle-v3.md B4c）：两种窗口各一套—— |
| `src/focus_view.rs` | 713 | 聚焦看（ui-redesign.md「白板编辑规矩」聚焦看、restyle-v3.md B4c）：打开卡的第二级——单击选中 → 双击 / 回车 / 右键"打开" = 聚焦看 → |
| `src/frame_look_shots.rs` | 73 | 框的样式和背景的离屏截图（`kb-app --frame-look-shots <目录>`，design/canvas-objects.md「框的样式和背景」）： |
| `src/full_shots.rs` | 245 | 整窗截图（chat_shots.rs 调用，进 `--shots` 那一组，放 full/）：聊天栏、白板、右上角工具条、左上位置栏画在同一张图里。 |
| `src/image_pick.rs` | 143 | 系统的选文件 / 文件夹框（rfd）：对话框会一直等到用户选完，所以在自己的线程上开，界面线程每帧用 `take` 收结果、不等它。 |
| `src/import_face_shots.rs` | 118 | 真实导入以后卡面摘要在各处长什么样（`kb-app <库> --shots import <目录>`，库先用 `kb <库> import` 导好）： |
| `src/import_shots.rs` | 75 | 导入导出界面的离屏截图（`kb-app --fake --shots import <目录>`，ui-redesign.md「导入导出规矩」，对照样张 `?s=inbox&v=j&m=drop`、`&m=importing`、`?s=settings&v=j&m=exporting`）： |
| `src/inbox_page/cards.rs` | 96 | 收集盒页一张卡的摆、点、画：命中块（卡、去处色签、悬停的「放到…」钮）、飞走过渡、右键、画卡。 |
| `src/inbox_page/data.rs` | 450 | 收集盒页的数据：只从命令的回答里读（`inbox`、`last_organize`，kb-command commands/inbox.rs、last_organize.rs），页面不碰存储。 |
| `src/inbox_page/mod.rs` | 693 | 收集盒页（restyle-v3.md 1.14 同法，ui-redesign.md「收集盒规矩」）：盖住白板露出来的那块（和闪卡页一样在白板页面里，聊天面板留着）。 |
| `src/inbox_page/place.rs` | 281 | 收集盒页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题和要摆几样东西，输出每一块的矩形（物理像素，没滚动时的位置）。 |
| `src/inbox_page/view.rs` | 115 | 收集盒页的几块静态画法：时间线节点名、抽屉 / 小格的面、昨晚整理一行。只管画，不管状态和点击（点击在 mod.rs 的 `handle`）。 |
| `src/inbox_shots.rs` | 251 | 收集盒页的离屏截图（`kb-app --fake --shots inbox <目录>`，ui-redesign.md「收集盒规矩」，对照样张 `?s=inbox&v=j`）： |
| `src/ink_pop.rs` | 285 | 白板工具条上方弹出的小纸（kb-ui 画，design/ink.md「工具条」）：已选中的画笔、贴纸、橡皮擦再点一次弹出。 |
| `src/intents.rs` | 331 | 白板页面各层画完后的意图分发（含托盘落卡、选白板弹层的结果）：浮条、右键菜单、底部工具条、建议线按钮、提议按钮、位置栏、搜索浮层、右上角工具条（聚焦、树状图）、聊天栏。 |
| `src/interact.rs` | 536 | 画布上的鼠标手势（ui-redesign.md「白板编辑规矩」）：单击选中、Shift 加减选、先选中才能拖（拖选中的卡移动整组，吸网格、只拖一张时吸别的卡的边 / 中线； |
| `src/layer_shots.rs` | 48 | 层次的离屏截图（`kb-app <库> --shots layer <目录>`，design/map.md R5）：两张卡压在一起，乙在甲上面； |
| `src/layers.rs` | 230 | 叠在页面上的 kb-ui 层：一帧只有一个 kb-ui `Ui`，`run` 是画这一帧的唯一入口（动效开关、建 Ui、画页面、画导航、收尾）； |
| `src/library.rs` | 317 | 用哪个知识库（design/library.md）：第一次打开用教程库，之后记住上一次开的；新建自己的库、打开别处的库、切换最近的库。 |
| `src/library_move.rs` | 195 | 把整个知识库挪到别的文件夹里（design/library.md「移动知识库」）。库在关着的时候才动： |
| `src/link_shots.rs` | 34 | 标题自动链接的离屏截图（`kb-app --link-shots <目录>`）：聊天里 AI 和用户的话提到了库里卡片的标题（有的是别名）， |
| `src/list_shots.rs` | 304 | 白板目录档的离屏截图（`kb-app <空文件夹> --shots list <目录>`）：固定的假白板树（三层子白板、一块空的、另一个区域）， |
| `src/main.rs` | 303 | Sprout 程序入口（名字在 brand.rs）。 |
| `src/materials_shots.rs` | 195 | 框的材质和卡面的样张（`kb-app --shots board <目录>` 里的 materials）：五种框材质（白板、黑板、方格纸、横线纸、软木）各一个框， |
| `src/me_data.rs` | 121 | 个人页的数（design/ui-redesign.md「个人页规矩」）：把 `note_stats`、`usage_days` 两个命令的回答读成页面要的样子。 |
| `src/me_layout.rs` | 95 | 个人页的摆放（design/ui-redesign.md「个人页规矩」）：唯一的摆放函数 `place`，输入窗口里能用的那块、主题、区域数，输出各块的矩形。 |
| `src/me_page.rs` | 295 | 个人页"我"（design/ui-redesign.md「个人页规矩」，restyle-v3 S8）：右上圆钮"我"进。只摆状态，两张卡： |
| `src/me_shots.rs` | 100 | 个人页的离屏截图（`--shots me`）：`me/<尺寸>-me.png`（另有 `-me-notice`、`-me-notice-undo`：全局状态条两种），两种窗口，左边是（空的）聊天面板。 |
| `src/measure.rs` | 3 | kb-app 里各页量字用的就是 kb-text 的 `Measurer`（量的和画的是同一套排版、同一批字体；用户字体由 kb_text::fonts::install |
| `src/media_probe.rs` | 175 | 录音的波形和时长（design/canvas-objects.md「性能」）：后台线程探测（background.rs `Keyed`，按快照版本和点数），界面每帧只查表，探完叫窗口重画一帧。 |
| `src/modal.rs` | 24 | 模态框骨架（闪卡页的起名弹窗、选卡弹窗共用）：底纱 + 居中偏上的一张纸；点纸外面 = 取消（发调用方指定的那个 Clicked）。 |
| `src/name_edit.rs` | 40 | 区域名就地改名：双击名字签，egui 输入框盖在名字块上（衬一张签纸色挡住底下那份字），写完走 `Request::Retitle`（和卡片改标题同一条命令）。 |
| `src/nav.rs` | 558 | 白板上的镜头和跳转：搜索跳到一张卡、飞到区域和位置栏（camera.rs 管飞和单独打开的板）、聚焦开关、 |
| `src/note_edit.rs` | 40 | 线上的批注输入框：egui 输入框盖在线的中点上（衬底由白板铺），跟着平移缩放走，照卡片编辑（edit.rs）的做法。 |
| `src/notice.rs` | 104 | 全局状态条：整个窗口唯一的一句安静的话，右上角、导航下面，哪一页都看得见（画在每页那个 Ui 里，layers.rs `run`）。 |
| `src/open_folder.rs` | 14 | 在资源管理器（macOS 是访达）里打开一个文件夹：设置页的导出、知识库两处用。 |
| `src/ops/backup_job.rs` | 67 | 手动备份和从备份恢复的后台线程（design/data.md「备份和恢复」）。界面不阻塞：线程做完把一句话（或要打开的文件夹）排回自己的队列， |
| `src/ops/board.rs` | 100 | 白板上写入的几步：新卡、丢掉空卡、排版、编辑页写回（正文、标题、高度）；一步一个命令，记进撤销栈。 |
| `src/ops/history.rs` | 131 | 撤销 / 重做栈（`History`）和它在命令线程上的动作：撤销、重做、整轮撤回、AI 一轮记账；栈里每一项是一次动作的操作 id。 |
| `src/ops/mod.rs` | 387 | 界面发出的写入：一个命令线程执行（UI 线程不写盘、不等写入，architecture.md 第 3 节）。 |
| `src/ops/once.rs` | 21 | 每个库只跑一次的整理（旧库补新规矩）：跑完在 `.kb/` 里留个标记，之后打开不再跑。 |
| `src/ops/read.rs` | 64 | 只读和转发：kb-bridge 转来的调用，历史版本的白板和组件（预览、截图用）。 |
| `src/ops/request.rs` | 259 | 界面和命令线程之间的两种信：`Request`（界面发来的写入、读取、聊天与导入导出请求）和 `Reply`（每个请求做完回的一句）。 |
| `src/ops/search.rs` | 21 | 搜索：找笔记和找对话（聊天的读写在 ai.rs，这里只放搜索的命令调用）。 |
| `src/ops/tests.rs` | 402 | 命令线程的测试：撤销分组、建卡、拖动落点、AI 一轮的撤回。 |
| `src/ops/transfer.rs` | 122 | 导入、导出的线程：清点、起、停、把进度排回自己的队列（`Jobs` 记着正在跑的那几个）。 |
| `src/organize_event.rs` | 47 | 每日整理推给界面的进度和结果（`Reply::Organize`，聊天栏状态行的整理钮读它，chat/organize.rs）。 |
| `src/organize_gate.rs` | 40 | 聊天 AI 的 `organize` 命令在软件里的入口（挂在 `Engine::set_organizer` 上）。 |
| `src/organize_timer.rs` | 142 | 每日整理的定时检查（chat-ai.md「每日整理」）。检查由命令线程（ops.rs）做：按截止时刻每隔 `TICK` 看一眼钟， |
| `src/os_motion.rs` | 38 | 系统"减少动态效果"开关：Windows 的"显示动画"设置（设置 > 辅助功能 > 视觉效果 > 动画效果）。 |
| `src/overlays.rs` | 179 | 盖在白板上的几页（闪卡、设置、主页、日程、收集盒、目录、阅读）：同一个小接口 `Overlay`，白板页面经 `Overlays` 这张表一处循环 |
| `src/page.rs` | 257 | 页面接口：窗口外壳（window.rs）把事件和每一帧交给当前页面；`rows` 是那张页面表：顶部导航的入口只从这张表来， |
| `src/page_doc.rs` | 75 | 页上那份东西（kb-scene `page::Doc`：解析好的正文、照片比例、路径）在后台取，界面线程不读盘。 |
| `src/page_edit.rs` | 913 | 编辑页上的一次编辑（design/editor.md「所见即所得的编辑」）：光标模型、改过的块写回、快捷写法、`[[` 补全的数据。 |
| `src/page_head.rs` | 33 | 页首的返回钮：每一页同一个画法（圆钮 [ui.round_button]，名字悬停才出）。 |
| `src/page_ink.rs` | 267 | 在编辑页上画（design/editor.md「在页上画」）：画笔、橡皮擦的手势，抬笔时定挂点（字上 / 页边 / 页顶，kb_domain::page_anchor）， |
| `src/page_keys.rs` | 186 | 编辑页的键盘和输入法：egui 只交来事件（全程序一条输入法路径，architecture.md 第 1 节），这里把它们换成 page_edit.rs 的操作。 |
| `src/page_pen.rs` | 144 | 卡片聚焦看与沉浸编辑页的工具条：默认直接作为 Markdown 卡片编辑（不设多余的「打字」钮）， |
| `src/page_shell.rs` | 95 | 沉浸编辑页纸外的外壳（design/ui-redesign.md「编辑页规矩」）：左上返回 + 路径、纸底一行状态（已保存、字数； |
| `src/page_shots.rs` | 505 | 编辑页的离屏截图（`kb-app <库> --shots page <目录>`，design/editor.md「编辑页」）：白板上关系最多的那张卡换上一篇样文 |
| `src/page_text.rs` | 45 | 编辑页的排版器：建它要注册字体、扫系统字体，一次要一会儿，所以程序起来时就在后台建好，界面线程第一次要用时取走 |
| `src/page_typing.rs` | 886 | 编辑页上打字的接线（design/editor.md「所见即所得的编辑」）：点字（大标题也能点）、拖选、双击选词交给 page_edit.rs 的 Session， |
| `src/page_view.rs` | 452 | 编辑页的开关、滚动（design/editor.md「打开、关上、占多大」）：沉浸——打开时导航、对话栏、白板都退下（board_page.rs 按 `zen` 收起它们）， |
| `src/paint.rs` | 126 | 页面的画法小件，各页都用这一份：按部件 + 色板合样式（`style`）、一块面（`sheet`）、一圈细边（`outline`）、一段字（`text`）、 |
| `src/panel_rows.rs` | 61 | “闪卡待复习”“最近在读”两种面板的原料：卡包到期数（`decks` 命令的回答）和读到哪（`Request::Reading` 的回答）都不在快照里， |
| `src/paper_shots.rs` | 137 | 样张 j 那块白板的离屏截图（`--shots board` 的 paper 场景，对照 lab/out/v3/*-j-board.png）：几块区域（浅槽 + 区域名小签）、 |
| `src/paste.rs` | 37 | 粘贴（Ctrl+V）读剪贴板：在命令线程上调（读剪贴板、编 PNG、复制文件都可能慢，不卡界面）。 |
| `src/peek_shots.rs` | 80 | 框收起 / 摊开的离屏截图（`kb-app --fake --shots space <目录>` 里的 peek，design/space.md 规则 7）： |
| `src/pen.rs` | 115 | 画笔小纸里用户调过的东西（设置 `[pen]`，design/editor.md「画笔种类和颜色」）：每种画笔的粗细、透明度，橡皮擦大小， |
| `src/plan_page/edit.rs` | 94 | 日程页就地写一项（design/views.md「日程页」）：新写的（点块里的空处、点块右上的＋）和点字改的，都是一张浮着的小纸里一行字，像在纸上直接打。 |
| `src/plan_page/mod.rs` | 374 | 日程页（导航的"日程"，design/views.md「目标层级」、restyle-v3.md 第 5 节主人定的摆法）：上面两栏长期目标 \| 中期目标， |
| `src/plan_shots.rs` | 374 | 日程页的离屏截图（`kb-app --fake --shots plan <目录>`，design/views.md「目标层级」，restyle-v3.md 第 5 节主人定的摆法）： |
| `src/play_order.rs` | 40 | 播放的顺序（规则，不画东西；画在 play_view.rs）：一块白板或一个框里直接放着的东西，按读的顺序排—— |
| `src/play_shots.rs` | 180 | 播放的离屏截图（`kb-app <临时库> --shots play <目录>`，play_view.rs）：两种窗口各一套—— |
| `src/play_view.rs` | 478 | 播放（主人 2026-11-27 定，ui-redesign.md「白板编辑规矩」播放）：一块白板或一个框里的卡按读的顺序（play_order.rs）一张张放映。 |
| `src/player.rs` | 213 | 放声音、开视频（design/canvas-objects.md「交互」播放）：全程序唯一的音频输出，自己一条线程（第一次用时才起，architecture.md 第 3 节）。 |
| `src/pop_menu.rs` | 229 | 浮起的菜单（白板右键 / 页脚 ⋯、块 ⋯、工具条 ⋯ 共用）：状态、放的规则、画行、点了哪一行。 |
| `src/portal_shots.rs` | 57 | 传送门四枚模切贴纸的离屏截图（`kb-app <临时库> --shots portal <目录>`，design/map.md 第 6 节）： |
| `src/press.rs` | 28 | 按下之后挪了多远才算拖：卡、文件夹、块、树里的白板都问这一处，阈值只有 `[edit] slop` 一个。 |
| `src/progress_row.rs` | 153 | 导入、导出的进度行（ui-redesign.md「导入导出规矩」）：顶行下面一行。清点中、跑着（"导入 n / 总数"、细进度条、×）、 |
| `src/proposal_bar.rs` | 57 | 白板上提议虚线框的两个小字按钮（kb-ui 画）：框的右上角、压在边线上，"确认""拒绝"两个字，没有底色块。 |
| `src/proposal_shots.rs` | 71 | 提议虚线框的离屏截图（`kb-app --proposal-shots <目录>`）：演示库里没有整理提议，这里在内存里挑画面中间看得见的几张卡当两条提议 |
| `src/read_page/book/dock.rs` | 85 | 正下方 5 颗悬浮工具（框选截图 · T 文字标注 · 荧光笔 · 画笔 · 橡皮擦）和荧光笔 / 画笔的样式面板（色点 + 粗细三档）。 |
| `src/read_page/book/dots.rs` | 28 | 一排色板色点（选区动作条和样式面板共用）：每点是一个"color_dot"热区，选中的画一圈外环。 |
| `src/read_page/book/excerpt.rs` | 103 | 摘录：命令参数（含目标白板和标注色）、触发摘录、书页上摘录标注的画法（高亮条 / 框）。 |
| `src/read_page/book/field.rs` | 83 | 阅读页里的 egui 输入框：书内搜索、书页上的 T 文字标注（提交笔迹也在这）。 |
| `src/read_page/book/input.rs` | 156 | 阅读页怎么响应：点击事件、Esc 之外的落点判断、搜索翻页、橡皮擦命中。 |
| `src/read_page/book/mod.rs` | 152 | 阅读页（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）： |
| `src/read_page/book/pages.rs` | 169 | 书页怎么画：纸、摘录标注、已存笔迹（手绘 / 荧光笔 / T 文字标注）、搜索命中、拖选预览。 |
| `src/read_page/book/place.rs` | 69 | 书页的几何：书占的那块、每页没滚动时的屏幕矩形、页面坐标和屏幕坐标互转（纯函数，不碰状态）。 |
| `src/read_page/book/search_bar.rs` | 55 | 书内搜索浮条（点放大镜呼出）：输入框（egui，field.rs）· 命中数 · 上一处 / 下一处 / 关。 |
| `src/read_page/book/sel_bar.rs` | 58 | 选区正上方浮出的 MarginNote 动作条：[●黄 ●绿 ●蓝 ●粉 ●紫] [摘] [注]。 |
| `src/read_page/book/state.rs` | 314 | 阅读页的状态：工具、笔迹、选区、搜索、读到哪，以及 `Reading` 本身（只存数据；怎么摆在 place.rs、怎么画在 view.rs、怎么响应在 input.rs）。 |
| `src/read_page/book/toc.rs` | 55 | 阅读目录抽屉：PDF 内嵌的目录树；没有书签就列摘录所在的页。 |
| `src/read_page/book/top_bar.rs` | 66 | 阅读页顶栏：返回 · 书名路径 · 页码 · 选中即摘 · 本书白板 · 目录 · 搜索（全是图标钮，名字悬停才出）。 |
| `src/read_page/book/touch.rs` | 170 | 书页上的指针：按下起笔 / 起拖 / 开 T 标注框，拖动里长笔迹、擦、框选、拖选字，松手收笔、擦、点摘录框，回车或选中即摘就摘。 |
| `src/read_page/book/view.rs` | 158 | 阅读页一帧（PAGE 层）：分屏缝拖动、书区几何和滚动、回到上次那页 / 回跳，然后按层把各块画出来： |
| `src/read_page/cache.rs` | 46 | 从快照里读出的书和摘录标记的缓存：快照没换版（`rev`）就不重扫（data.rs 的函数每次要走完全部节点和关系）。 |
| `src/read_page/data.rs` | 110 | 阅读页从快照里读的东西（design/reading.md 第 3、5 节）：库里有哪些书、一本书上的摘录标记、它的读书白板。 |
| `src/read_page/mod.rs` | 481 | 阅读（design/reading.md 第 2、4 节，ui-redesign.md「阅读规矩」）：导航的"阅读"打开书架（shelf.rs），悬停转成封面朝前、 |
| `src/read_page/pick.rs` | 37 | 「选中即摘」的那一次摘录：发出去时带一个标签，回信按标签认；认过（或失败的回信）就丢。 |
| `src/read_page/shelf.rs` | 215 | 书架（ui-redesign.md「阅读规矩」书架、书脊、转身、打开的那本）：书脊立成一排站在一道软影上，最近读的在最左； |
| `src/read_page/side_switch.rs` | 55 | 分屏读书时右侧白板左上角的「切换工作白板」钮和它弹出的选白板弹层（读书的摘录落到哪块白板）。 |
| `src/read_shots.rs` | 309 | 书架和阅读页的离屏截图（`kb-app --fake --shots read <目录>`，ui-redesign.md「阅读规矩」，对照样张 `?s=read&v=j`、`&m=book`、`&m=excerpt`）： |
| `src/recall_page/data.rs` | 163 | 闪卡页的数据：只从命令的回答里读（`decks`、`deck_cards`，design/recall.md「卡包命令」），页面不碰存储。 |
| `src/recall_page/dialogs.rs` | 250 | 闪卡页的两个原生弹窗： |
| `src/recall_page/drag.rs` | 120 | 首页的两种拖：从右栏把一张闪卡拖向左侧卡包，和把一个文件夹拖到另一个上（放进去）。 |
| `src/recall_page/floats.rs` | 151 | 首页右栏：当前那一包（默认「未分类」，悬停左侧卡包时切过去）的标题，下面它的卡散开浮着、各歪一点。 |
| `src/recall_page/folder.rs` | 116 | 一包画成文件夹（ui-redesign.md「闪卡规矩」文件夹，主人 2026-11-26 选定）：后片卡包色带页签，夹口露出一两张白纸， |
| `src/recall_page/grid.rs` | 191 | 卡包里：顶上返回钮 + 卡包名（普通包点名字可改名）+ 右侧「⋯」、「＋」、「开始复习」； |
| `src/recall_page/home.rs` | 200 | 闪卡首页（ui-redesign.md「闪卡规矩」）：顶行（标题、今日复习、＋）、左栏卡包文件夹、右栏锁定预览当前包。 |
| `src/recall_page/menus.rs` | 215 | 闪卡页的两个弹出菜单：「＋」新建菜单、卡包「⋯」/ 右键菜单（卡包操作 + 一行颜色点、筛选、排序、闪卡操作）。 |
| `src/recall_page/mod.rs` | 652 | 闪卡页（restyle-v3.md P12b，ui-redesign.md「闪卡规矩」）：盖住白板露出来的那块（聊天面板留着）。 |
| `src/recall_page/mover.rs` | 180 | 「移到…」弹层（卡包和单张闪卡共用，tree_popup.rs 的浏览式）：左边只列下面还有卡包可看的层级，点它只是打开看； |
| `src/recall_page/mover_tiles.rs` | 124 | 「移到…」弹层右边那一片：小文件夹一块一块从左到右、从上到下铺开，放不下就滚动。第一块可以不是文件夹（"放在这里"）。 |
| `src/recall_page/place.rs` | 114 | 闪卡页的摆放：唯一的函数 `places`，输入白板露出来的那块、主题、文件夹个数，输出每一块的矩形（物理像素）。 |
| `src/recall_page/study.rs` | 749 | 闪卡复习页（restyle-v3.md P12c，ui-redesign.md「闪卡规矩」复习那几行）：沉浸（导航、聊天退下，同编辑页外壳），左上返回 + 路径、右上进度点， |
| `src/recall_page/study_card.rs` | 306 | 复习卡的画法：后面露两张卡底，卡本身（卡包签、问题、图、答案区：问答的答案、选择的选项、作答的两栏、填空的框）， |
| `src/recall_page/study_data.rs` | 115 | 复习页的数据：只从命令的回答里读（`review_queue`、`card`、`review`，design/recall.md「命令」），回答的字段名只在这个文件里出现。 |
| `src/recall_page/study_end.rs` | 69 | 复习页的小件和结束页：右上进度字（3 / 6）、右下已做堆、结束页三堆（厚度跟张数走，落下时错开）+ 张数 / 分钟一行。 |
| `src/recall_page/study_place.rs` | 125 | 复习页的摆放：唯一的函数 `places`，输入整窗、主题、这张卡要几块（选项、空），输出每一块的矩形（物理像素）。 |
| `src/recall_page/study_related.rs` | 66 | 复习页的「相关」一行：揭开答案后，卡下方一排小片，列出和这张卡连着的卡（它指向的、指向它的、有关系线相连的），点一枚在右边开一扇单卡小窗。 |
| `src/recall_page/suggest.rs` | 89 | 闪卡页的待收卡入口（design/recall.md「AI 出的卡」）：顶行「今日复习」左边一枚小钮（星芒 + 待收张数，悬停出名）， |
| `src/recall_page/transition.rs` | 53 | 首页右栏换卡包 / 换时间档的过渡：旧卡原地淡出，新卡从右侧滑入并淡入。 |
| `src/recall_shots.rs` | 372 | 闪卡首页的离屏截图（`kb-app --fake --shots cards <目录>`，ui-redesign.md「闪卡规矩」，对照样张 `?s=cards&v=j`）： |
| `src/region_color.rs` | 13 | 区域色的唯一入口：按区域 id 查样式、再走 `Theme::region_solid` / `region_tint`。页、搜索、聊天、视图色签都问这里，不各自拼 `snap.regions.get(..)?.style`。 |
| `src/region_crop.rs` | 39 | 只画一块区域时的快照裁剪：浮窗读书白板、聊天预览共用这一份（一处实现）。 |
| `src/restore.rs` | 34 | 数据库重建之后的白板：笔记回来了，位置没有。 |
| `src/room_button.rs` | 92 | "让开"钮（design/map.md 第 8 节）：用户改大小、拖动、放卡后，一块区域压着同一空间的兄弟，区域旁出一颗图标钮（指着出名字）； |
| `src/room_shots.rs` | 60 | "让开"钮的离屏截图（`kb-app <库> --shots room <目录>`，design/map.md 第 8 节）：两块区域，把乙拖到压着甲（松手后区域旁出钮）、 |
| `src/search.rs` | 350 | 搜索浮层的状态（roadmap P6 包 ④、S4）：开没开、打的字、发出去的那次、回来的结果、当前选中第几条。 |
| `src/search_overlay.rs` | 214 | 搜索浮层（design/ui-redesign.md「搜索规矩」、restyle-v3 S4）：整窗盖一层桌面色蒙层，正中偏上一块面板—— |
| `src/selection.rs` | 85 | 白板上的选择：选中的卡（或区域）集合，或者选中的一条线，两者互斥；套索还能连笔迹一起圈（笔迹只跟着卡选、不单独留：换了选择就清）。 |
| `src/settings.rs` | 177 | kb-app 的设置：命令线程（ops.rs 的 Worker，经 `Ai`）读一次、持有一份，改了再读一次； |
| `src/settings_page/conn.rs` | 56 | AI 连接的一张表：选择条上的三档（名字、状态点、悬停名）和选中那条还缺的那一步。选择条、下面那颗按钮、点击都从这里取，页上不为哪条连接单写。 |
| `src/settings_page/export.rs` | 111 | 设置页"导出"一节（design/export.md、ui-redesign.md「导入导出规矩」导出）：导什么（分段：全部 / 笔记 / 白板）、导到哪（选文件夹，rfd）、 |
| `src/settings_page/library.rs` | 162 | 设置页"知识库"一节（design/library.md）：一行 —— 当前库的名字（悬停是路径）和一颗 ⋯。库上的事全在 ⋯ 的菜单里 |
| `src/settings_page/mod.rs` | 348 | 设置页（restyle-v3.md S5，ui-redesign.md「设置规矩」，editor.md「设置页」）：导航右上的设置进来，盖住白板露出来的那块（同闪卡页，聊天面板留着）。 |
| `src/settings_page/place.rs` | 111 | 设置页的摆放（唯一的函数）：一列居中、不随窗口变宽；左边小节名，右边一块块往下排（小字、一排样张块、一行"名字 …… 值"）。 |
| `src/settings_page/view.rs` | 187 | 设置页的画法：按小节表（mod.rs `sections`）和摆好的矩形（place.rs）一块块画。只画、不认事件（事件在 mod.rs `handle`）。 |
| `src/settings_shots.rs` | 95 | 设置页的离屏截图（`kb-app --fake --shots settings <目录>`，ui-redesign.md「设置规矩」，对照样张 `?s=settings&v=j`）： |
| `src/sheet_edit.rs` | 60 | 表格格子上的编辑：egui 单行输入框盖在那一格上，字号颜色跟着格子里的字（照 note_edit.rs 的做法）。 |
| `src/sheet_shots.rs` | 55 | 表格组件在白板上的离屏截图（`kb-app --fake --shots board <目录>` 的 sheet 场景，design/views.md「表格组件」）： |
| `src/shot_seed.rs` | 20 | 截图往知识库里造素材的命令：以用户身份走命令层（和用户、AI 用的是同一条路）。只给 `--shots chat` 用； |
| `src/shots.rs` | 300 | 离屏截图的唯一入口：`kb-app --shots <组> <目录>`，不开窗口，各组各场景画成 PNG（检查外观用，不进正式流程）。 |
| `src/sketch.rs` | 302 | 白板上的手绘手势（design/ink.md）：画笔、贴纸、橡皮擦、套索。拖动过程只在这里（ui::Sketch），每帧不写库； |
| `src/spotlight.rs` | 155 | 聚焦（roadmap P6 包 ⑤）：选中一张卡按聚焦，相关的卡（一层或两层，可按关系类型筛选）临时排到它周围， |
| `src/stage.rs` | 84 | 白板这一块的每帧步骤：白板、相机、视口、后台重建的裁剪缓存和正在画的那份；窗口、整窗截图、各组截图、bench 共用这一份。 |
| `src/stroke_bar.rs` | 50 | 套索圈中笔迹后，笔迹上方（顶上放不下放下面）的一条小浮条：目前只有一颗「存为图片」钮（design/ink.md「存为图片」）。 |
| `src/stroke_bar_shots.rs` | 57 | 套索圈中笔迹后的「存为图片」条的离屏截图（`kb-app <库> --shots float <目录>`，图在 `float/` 下的 `*-stroke-bar`）： |
| `src/stroke_save.rs` | 58 | 圈中的笔迹存为 PNG（design/ink.md「存为图片」）：系统存文件框和画图都在一条后台线程上（`image_pick::Pick`，选框一直等用户，画图要起设备）， |
| `src/study_shots.rs` | 207 | 闪卡复习页的离屏截图（`kb-app --fake --shots cards <目录>` 里的 study 那一份，ui-redesign.md「闪卡规矩」复习那几行， |
| `src/surface.rs` | 120 | 窗口的画布：一个 wgpu 设备、一个 surface。vello 画到中间纹理，再拷到 surface 上屏 |
| `src/terminal.rs` | 28 | 在新开的终端窗口里跑一条命令（设置页"去登录"：CLI 的登录要在终端里走，网页授权也由它拉起）。 |
| `src/themes.rs` | 126 | 主题文件在哪、怎么重新加载。层：内置默认 → 磁盘上的 default.toml（开发时改它也立即生效）→ 桌面风格（设置 `[look] style`， |
| `src/toolbar.rs` | 568 | 白板底部居中的工具条（kb-ui 画，ui-redesign.md「白板」、design/ink.md「工具条」）：一条浮起的纸， |
| `src/toolbar_set.rs` | 136 | 工具条上有哪些工具、按什么顺序：工具名单只在这里一份（条、"⋯"菜单、自定义的备选架都从它出）， |
| `src/toolbar_shots.rs` | 140 | 白板底部工具条的离屏截图（`kb-app <库> --shots toolbar <目录>`，design/ink.md「工具条」）： |
| `src/tools.rs` | 57 | 开发工具的入口（只在 `--features shots` 的构建里有，正式程序不编进去）：假数据窗口、离屏基准、离屏截图。 |
| `src/transfer.rs` | 113 | 导入、导出两件后台活在界面上的样子（design/inbox.md 第 5 节、design/export.md、ui-redesign.md「导入导出规矩」）。 |
| `src/tray.rs` | 485 | 白板托盘（restyle-v3.md 4.3 S2b、ui-redesign.md「白板托盘规矩」）：按 I 或点底部工具条的收集盒钮，从白板露出来那块的底下升起一块纸。 |
| `src/tray_shots.rs` | 110 | 白板托盘的离屏截图（`kb-app <库> --shots tray <目录>`，ui-redesign.md「白板托盘规矩」，对照样张 `?s=board&v=j&tray=1`）： |
| `src/tree_popup.rs` | 374 | 居中的树形选择弹层：顶上搜索框，左边缩进的树，右边画什么由调用方给。两种用法： |
| `src/tree_rows.rs` | 132 | 树形选择弹层的数据（纯函数，不画东西）：一棵通用的树 → 屏上要列的行；搜索时是带路径的平铺命中； |
| `src/turn_changes.rs` | 60 | 一轮 AI 改了几张卡（design/ai-demo.md「AI 权限」：一轮之后那块板上出「AI 改了 N 张」）。 |
| `src/tutorial_shots.rs` | 32 | 教程库的离屏截图（`kb-app <教程库的副本> --shots pile <目录>` 里的 tutorial 场景，design/tutorial.md）： |
| `src/ui_input.rs` | 67 | winit 的窗口事件 → kb-ui 的一帧输入。按下 / 松开 / 滚轮 / 按键在两帧之间累积，画一帧时取走。 |
| `src/user_page/arrange.rs` | 73 | 页面上拖一块、拉角改大小的规则（design/views.md「排版」）：纯函数，只看页面坐标的矩形。 |
| `src/user_page/menu.rs` | 60 | 块的 ⋯ 菜单：指着一块时右上的 ⋯ 点开一张小纸：切换内容…（开选面板弹窗，picker.rs）、拿掉。 |
| `src/user_page/mod.rs` | 722 | 自建页面（design/views.md「页面」，restyle-v3.md 第 5 节主人定）：主页就是第一张；盖住白板露出来的那块（同闪卡页，聊天面板留着）。 |
| `src/user_page/picker.rs` | 203 | 选面板的弹窗（design/views.md「主页面板」）：“加一块”和块菜单“切换内容”是同一个。居中一张纸，左边一列面板种类 |
| `src/user_page/place.rs` | 68 | 自建页面的摆放：唯一的函数 `places`，输入白板露出来的那块、主题、页面的格子设置、内容多高、滚到哪，输出页底、顶行、 |
| `src/user_page/touch.rs` | 72 | 固定页（日程）里点了什么：UserPages 只认"点在哪"，交给页面自己的规则（日程的就地增删改在 plan_page/）。 |
| `src/user_page_shots.rs` | 294 | 自建页面的离屏截图（`kb-app --fake --shots home <目录>`，design/views.md「页面」，对照样张 `?s=home&v=j`）： |
| `src/vault.rs` | 111 | 打开知识库（开哪个由 library.rs 定）：开发工具（截图、测速）可以让空库写进演示笔记。库里已有的东西从不清掉。 |
| `src/views.rs` | 173 | 视图出数（design/views.md「性能」）：视图组件的查询在后台线程上跑（background.rs `Keyed`），界面每帧只取一张算好的表。 |
| `src/views_shots.rs` | 102 | 视图组件的离屏截图（`kb-app --fake --shots board <目录>` 的 views 场景，design/views.md）：一块平铺的假白板， |
| `src/wall.rs` | 82 | "功能 × 皮肤"矩阵的假数据：行 = 功能，列 = 皮肤，每格一张卡，实例覆盖换成这一列的皮肤。 |
| `src/window.rs` | 479 | 窗口外壳：winit 回调和事件路由。窗口自己的事（建窗口、改大小、缩放比、修饰键、鼠标离开、关窗、主题变了重读、换快照）在这里做， |

## kb-bridge

一个库一个主人（docs/architecture.md 3.1）：同一时刻只有一个进程拥有一个知识库（锁在 kb-store `owner.rs`），

内部依赖：kb-domain、kb-command、kb-store

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/call.rs` | 94 | 管道上说的话，和主人怎么回答一次转发来的调用。直接开库的路（自己就是主人）也走这里的 `answer`， |
| `src/lib.rs` | 13 | 一个库一个主人（docs/architecture.md 3.1）：同一时刻只有一个进程拥有一个知识库（锁在 kb-store `owner.rs`）， |
| `src/link.rs` | 218 | 谁拥有这个库，别人怎么够到它（docs/architecture.md 3.1「一个库一个主人」）： |
| `src/pipe.rs` | 134 | 本机管道：一条连接只问一句（一帧 JSON 进、一帧 JSON 出），问完就断。 |
| `src/pipe/unix.rs` | 104 | Unix 域套接字（macOS 和别的类 Unix）：套接字文件放在当前用户自己的临时目录里（macOS 的 TMPDIR 是每用户一份）， |
| `src/pipe/windows.rs` | 163 | Windows 命名管道：只收本机（PIPE_REJECT_REMOTE_CLIENTS），只许当前用户（DACL 里只有当前用户的 SID）； |
| `src/view.rs` | 52 | 用户此刻在看什么（哪块白板 / 子白板、选中了什么），和由它排出的文字。只有开着的软件知道，所以由主人带给 `answer`； |
| `tests/bridge.rs` | 220 | 一个库一个主人（architecture.md 3.1）： |

## kb-cli

命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。

内部依赖：kb-domain、kb-store、kb-retrieval、kb-command、kb-bridge、kb-ai、kb-graph、kb-import、kb-tutorial

| 文件 | 行数 | 说明 |
|---|---|---|
| `examples/synth.rs` | 355 | `cargo run --example synth -- <空文件夹> [cards=10000] [dry=true] [layout=nested levels=5]`：写一个假知识库给多层枢纽量性能、给实验室看样（design/space.md）。 |
| `src/backup.rs` | 20 | `kb <知识库> backup <备份.zip>` 做一份备份；`kb restore <备份.zip> <新文件夹>` 恢复成新文件夹（不碰任何现有库）。 |
| `src/chat.rs` | 67 | `kb <知识库> chat "一句话" [--model claude]`：不开界面跑一轮 AI 对话，在终端打印文字、工具调用和结束状态。 |
| `src/export.rs` | 46 | `kb <知识库> export <目录> [--notes] [--boards]`：把知识库导出成库外的 Markdown 文件夹和 JSON Canvas（design/export.md）。 |
| `src/help.rs` | 29 | 不写命令时的帮助：从各命令自己声明的 JSON Schema 生成，每个命令一行用途，每个参数一行"名（类型，必填）说明"。 |
| `src/here.rs` | 29 | `kb <知识库文件夹> here`：打印用户在软件里正看着的白板和选中的卡，给 AI 客户端的"用户发话"钩子用。 |
| `src/import.rs` | 23 | `kb <知识库> import <路径> [<路径> ...]`：把库外的文件、文件夹、Obsidian 库导入成收集盒里的卡（design/inbox.md 第 5 节）。 |
| `src/key.rs` | 32 | `kb key set [密钥]`：存 API 密钥（不写在命令后面时从标准输入读一行，免得进命令历史）；`kb key clear`：删掉。 |
| `src/main.rs` | 115 | 命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。 |
| `src/organize.rs` | 27 | `kb <知识库> organize [--model claude]`：立刻跑一次每日整理，打印摘要和统计。 |
| `src/pivots.rs` | 78 | `kb <知识库> pivots [--json]`：算一遍多层枢纽（kb-ai 的 pivot_map，和整理用的同一份）， |
| `src/usage.rs` | 26 | `kb <知识库> usage [--days N]`：按任务、模型汇总模型用量（design/tokens.md 第 7 节），默认最近 7 天。 |
| `tests/all/batch.rs` | 28 | batch 的 `$N` 只替换 ID 字段：标题、正文正好写 `$100` 的卡是它自己的意思（回归）。 |
| `tests/all/bend.rs` | 84 | 手动弯线（design/line-bend.md）：bend 写进 SQLite 的布局表，重开知识库还在（往返），不写进 Markdown；撤销回到自动走线。 |
| `tests/all/board_tint.rs` | 95 | 子白板自己的颜色（board_tint.rs）：嵌进框里的框取一个外面和兄弟没用过的色，主人挑的色不动，旧库补一遍只补一次。 |
| `tests/all/chat.rs` | 180 | AI 后端集成测试：假模型跑一轮“建两张卡、放到白板、连一条线、embed”。 |
| `tests/all/chat_import.rs` | 99 | 别的 AI 的对话导入（design/inbox.md 5.3）：ChatGPT 和 Claude.ai 的导出各一份（内容是编的）→ 每段对话一张草稿卡、原文件留在 files/； |
| `tests/all/claude_code.rs` | 77 | 本机 Claude Code 那条路，用假 CLI（一个批处理或 sh 脚本：记下参数、吐出录好的流）走一遍：回答和工具调用按软件内 AI 同样的样子落库， |
| `tests/all/common/mod.rs` | 18 | 测试共用：每个测试一个临时知识库文件夹，用完必须删掉。 |
| `tests/all/concurrent.rs` | 80 | 并发写（plan.md 第 10 节）：8 个线程同时发带 expected_revision 的命令， |
| `tests/all/delete_duplicate.rs` | 103 | 删除和复制（浮条"⋯"、右键菜单、Delete 键）：删卡连线一起删、删区域卡留下、复制区域连里面的卡、都能一次撤销。 |
| `tests/all/instant_suggest.rs` | 100 | 聊天里新建卡当场建议（design/space.md 枢纽怎么来）：假模型一轮建两张卡， |
| `tests/all/main.rs` | 30 | kb-cli 的全部集成测试合成一个二进制（只链接一次）。只留往返、撤销、并发、崩溃恢复，外加修 bug 真需要的几条（docs/review E19）。 |
| `tests/all/make_room.rs` | 55 | 让开（design/map.md 第 8 节）：区域压着兄弟，`make_room` 把兄弟往外推开，一次撤销全回去； |
| `tests/all/nest.rs` | 456 | 嵌套空间的数据规则（design/space-build.md 一条不变式）：接受主题后成员换了父级、位置在框里不重叠，撤销一次全回去； |
| `tests/all/nest_board.rs` | 79 | 收集盒里的白板拖到地图上（design/inbox.md 第 4 节，map.md 第 9 节）：「做成白板」留下的是架子上的一个框， |
| `tests/all/note_clear.rs` | 35 | connect 的 note 写空字符串 = 清掉线上的说明；撤销后说明回来。 |
| `tests/all/organize.rs` | 92 | 每日整理：假模型跑一轮，草稿转正、建议关系写进库、整轮倒着撤销回到原样、摘要写进固定的"整理"会话。 |
| `tests/all/organize_hidden.rs` | 79 | 隐藏联系 HC2（design/organize.md）：整理给新卡写概念，找出"概念近、正文远"的一对，判断后写成 `parallels` 建议，理由进证据； |
| `tests/all/page_ink.rs` | 52 | 编辑页上的笔迹（design/editor.md「在页上画」）往返：存下重开还在；改正文时挂点跟着块走、和改字同一次撤销；挂的块删了就认不出（画淡）。 |
| `tests/all/progress_ink.rs` | 69 | 进度更新、笔迹可撤销（roadmap P5 包 ②③ 的退出条件）。放在 kb-cli 里是因为只有这里同时接着命令层和存储。 |
| `tests/all/properties.rs` | 96 | 属性（design/properties.md）：set_property 写进文件、重开读回、别的改动不丢属性、撤销还原；"今天"查询。 |
| `tests/all/recall.rs` | 201 | 闪卡复习（roadmap P12）：记一次复习能读回来，连着的进度一起撤销；卡包树从 Markdown 重建不丢，删卡包往上一层走、撤销全回来。 |
| `tests/all/relation_board.rs` | 46 | 关系白板组件：命令更新可撤销。 |
| `tests/all/sheet.rs` | 40 | 表格组件（design/views.md「表格组件」）：update_sheet 建 / 填 / 加减行列、重开库读回、一次调用一次撤销。 |
| `tests/all/short_id.rs` | 50 | 工具出口的短编号（design/tokens.md 第 3、4 节）：结果里是 `#n`，传 `#n` 回去能找到同一张卡； |
| `tests/all/similar.rs` | 82 | similar 和 organize 两个聊天命令（design/commands.md、chat-ai.md）。 |
| `tests/all/suggest.rs` | 74 | 建议关系（design/organize.md 自动连接）：建议 → 确认 → 撤销；建议 → 拒绝 → 正文没变不再提 → 改正文后可以再提； |
| `tests/all/tutorial.rs` | 29 | 教程库（design/tutorial.md）：`kb <空文件夹> tutorial` 能建成，区域、卡、收集盒里的卡都在；非空文件夹拒绝。 |
| `tests/all/undo.rs` | 230 | 撤销（architecture.md 第 5 节）：随机命令序列逐条执行再逐条撤销，最终状态等于初始状态； |
| `tests/all/views.rs` | 85 | 视图的数据层（design/views.md 包 VW1）：update_view 建 / 改 / 撤销、组件的 size 随 move 存进库并读回、 |

## kb-command

命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。

内部依赖：kb-domain、kb-layout、kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/board_tint.rs` | 157 | 子白板自己的颜色（design/ui-redesign.md「区域色」）：嵌在别的框里的框，没有自己的色板时不跟着外面一个色。 |
| `src/clock.rs` | 12 | 现在的 Unix 秒（复习排期）和本机日期（"今天"）。命令层只有这一处读时钟。 |
| `src/command.rs` | 84 | 命令的形状（plan.md 4.1、6）：意图进，一组 Change 出，不写入。 |
| `src/commands/accept.rs` | 58 | accept：用户确认整理留下的一条"待确认"（消息里的 `Block::Proposal`，design/organize.md 结构变化）。 |
| `src/commands/accept_card.rs` | 47 | accept_card：收下 AI 出的卡——`flashcard: suggested` 改成 `true`，别的不动（design/recall.md「AI 出的卡」）。只有用户本人能用。 |
| `src/commands/arrange.rs` | 55 | 命令 arrange（Ctrl+L）：力导向排一块空间里的东西（坐标都是这个空间的局部坐标）。边：两头都在这里的关系，权重 1 |
| `src/commands/attach.rs` | 120 | 命令 attach：文件变卡、文件插进笔记，全程序唯一的入口（design/canvas-objects.md「交互」）。 |
| `src/commands/batch.rs` | 112 | batch：几个命令合成一次操作，全成或全不成。 |
| `src/commands/bend.rs` | 50 | 命令 bend：给一条关系的线写或清掉手动弯法（design/line-bend.md）。只是布局，和 move 一样 AI 也能调。 |
| `src/commands/card.rs` | 39 | card（只读）：揭开一张闪卡时要的全部内容——题型、问题、答案、选项（带对错）、填空的空（design/recall.md「题型和闪卡写法」）。 |
| `src/commands/chat_append.rs` | 54 | 命令 chat_append：往对话里追加消息（会话和消息也走操作日志）。 |
| `src/commands/chat_session.rs` | 32 | 命令 chat_session：新建一个对话。 |
| `src/commands/component.rs` | 47 | 组件命令（update_sheet / update_view / update_progress / update_relation_board）共用的"取或建"： |
| `src/commands/confirm_relation.rs` | 26 | confirm_relation：用户确认一条建议关系（suggested → confirmed），来源记录留着。走操作日志，可撤销。 |
| `src/commands/connect.rs` | 114 | 命令 connect：在两张卡之间连一条关系，或删掉一条（child = 包含，其余是语义关系）。 |
| `src/commands/create.rs` | 74 | 命令 create：新建一张卡片（默认草稿），返回新卡的 id。 |
| `src/commands/deck_cards.rs` | 92 | deck_cards（只读）：打开一个卡包时的网格（design/recall.md「卡包命令」）。卡包和它下面各层的卡（一篇笔记可以有几张，kb-domain card.rs），各带所在的包， |
| `src/commands/deck_create.rs` | 55 | deck_create：建一个卡包（design/recall.md「卡包」）。卡包是一篇 `kind: deck` 的笔记，颜色、上一层都是它的属性。 |
| `src/commands/deck_delete.rs` | 61 | deck_delete：删一个卡包，里面的东西往上一层走（design/recall.md「卡包」）： |
| `src/commands/deck_edit.rs` | 46 | deck_edit：卡包改名、换色（design/recall.md「卡包」）。改名就是 `patch` 改标题（文件改名、双链跟着改），不另写一套。 |
| `src/commands/deck_move.rs` | 63 | deck_move：搬进一个卡包（design/recall.md「卡包」）。搬闪卡（`cards`，不写目标是回未分类）或搬一个卡包 |
| `src/commands/decks.rs` | 105 | decks（只读）：闪卡首页和卡包一叠要的数（design/recall.md「卡包命令」）。 |
| `src/commands/decline.rs` | 36 | decline：用户拒绝整理留下的一条"待确认"（照 accept 的写法）：不执行那条命令，只在同一次操作里把这块记成已拒绝， |
| `src/commands/delete.rs` | 60 | delete：删白板上的卡或区域、自建页面（浮条"⋯"、右键菜单、页面的关闭钮）。一次操作，撤销一下全回来。 |
| `src/commands/discard_empty.rs` | 43 | 命令 discard_empty：新卡结束编辑时还是空的就删掉（"空新卡"规则）；不空什么也不做。删的就是 `delete` 那一步，所以撤销、日志照常。 |
| `src/commands/draw.rs` | 366 | draw：在白板上画一条笔迹（design/ink.md「AI 画画」）。手画抬笔后落库走它（直接给 points），AI 用高层的 shape： |
| `src/commands/duplicate.rs` | 81 | duplicate：复制白板上的卡或区域（浮条"⋯"和右键菜单的"复制"）。一次操作，撤销一下全回来。 |
| `src/commands/erase.rs` | 33 | erase：橡皮擦抹掉的笔迹。一次抬笔抹掉的合成一个操作，一次撤销全回来。 |
| `src/commands/excerpt.rs` | 152 | 命令 excerpt：摘一段书里的字或一块区域，建成一张草稿卡（design/reading.md 第 3 节）。 |
| `src/commands/flashcard.rs` | 53 | flashcard：做成闪卡 / 取消（design/recall.md「卡包」）。做成 = `flashcard: true`，可同时放进卡包； |
| `src/commands/gather.rs` | 82 | 命令 gather（目录视图"移到…"、拖到树上另一块白板）：ids（实例）各一步 `move` 到白板 region / parent 上直接摆着， |
| `src/commands/inbox.rs` | 158 | inbox：收集盒页要的一份（只读，design/inbox.md 第 1、2 节，ui-redesign.md「收集盒规矩」）。 |
| `src/commands/keep.rs` | 110 | 命令 keep：把聊天里选中的几轮问答各留成一张草稿卡（聊天选取模式的"做成白板""放进收集盒"，design/chat-ai.md）。 |
| `src/commands/last_organize.rs` | 55 | last_organize：最近一轮每日整理摆上白板的卡（只读，收集盒页的"昨晚整理"一行，ui-redesign.md「收集盒规矩」）。 |
| `src/commands/list.rs` | 49 | list：按状态列出卡片（每日整理用它找草稿）。只读；每张卡带上它放在哪些白板上，方便决定还要不要 place。 |
| `src/commands/lock.rs` | 36 | 命令 lock：锁定 / 解锁一批卡。锁定写属性 locked: true，解锁是删掉这个属性（不留 locked: false）。一次操作。 |
| `src/commands/make_room.rs` | 37 | 命令 make_room（"让开"钮，design/map.md 第 8 节）：一块区域压到了同一空间的兄弟，把兄弟沿压过来的方向往外推， |
| `src/commands/map.rs` | 175 | 命令 map（design/map.md 第 9 节）：把区域移成单独的地图（带 M4 传送门）、把独立地图收回当区域，或新建一张空白独立地图。 |
| `src/commands/merge.rs` | 86 | merge：两张卡写的是同一件事时合并（design/organize.md 去重）。留 `keep`，把 `drop` 独有的段落接在 keep 正文后面； |
| `src/commands/mod.rs` | 185 | 命令注册表：加一个命令 = 新建一个文件 + 在这张表里加一行（design/extending.md）。 |
| `src/commands/move_.rs` | 151 | 命令 move：移动白板上的一个实例或组件（拖动松手、整理布局、四角缩放、页面上改组件大小、收集盒白板里拖出单张卡都走它）。 |
| `src/commands/nest_board.rs` | 59 | 命令 nest_board：把一整块白板（区域）放进另一块白板，成为那里的一块子白板（收集盒托盘拖出整块白板，design/inbox.md）。 |
| `src/commands/new_card.rs` | 49 | 命令 new_card：在白板上落点新建一张卡（建卡 + 摆上去，一次操作）。界面的 N 键、工具条"卡片"、双击空白处和 AI 共用这一处规则。 |
| `src/commands/new_frame.rs` | 54 | 命令 new_frame（工具条"白板"）：建子白板（kind = group，空着也是框，不写标题）、放在 ids 的正中、ids 各自挪进去，一次操作。 |
| `src/commands/new_portal.rs` | 39 | 命令 new_portal（工具条"传送门"）：在落点放下指向 `to` 的传送门组件，落在展开的框里就进那个框，一次撤销。落点规则同 new_card。 |
| `src/commands/new_sheet.rs` | 46 | 命令 new_sheet（工具条"表格"）：在落点新建一个可编辑表格组件（3 列 × 2 行空表，点格子即改、点 + 加行列）， |
| `src/commands/note_stats.rs` | 62 | note_stats：记了多少（只读，个人页的记录卡，design/ui-redesign.md「个人页规矩」）。 |
| `src/commands/organize.rs` | 29 | 命令 organize：聊天 AI 让软件现在开一轮每日整理（和聊天栏的「现在整理」钮同一条路，design/organize.md）。 |
| `src/commands/patch.rs` | 91 | 命令 patch：改已有卡片的标题、正文、类型或状态；改标题时顺带改别处指向它的双链。 |
| `src/commands/place.rs` | 91 | 命令 place：把一张卡放到白板某个区域的某个位置（区域不存在就新建），返回实例 id。 |
| `src/commands/place_items.rs` | 123 | 命令 place_items（拖文件 / 粘贴进白板）：把读好的一批条目（图片音视频、笔记、表格、过了导入管线的卡）摆上白板。 |
| `src/commands/propose_card.rs` | 52 | propose_card：AI 出一张闪卡，等用户收下（design/recall.md「AI 出的卡」）。 |
| `src/commands/propose_topic.rs` | 129 | propose_topic：整理发现的一个稳定集群写成 `topic` 卡（草稿），用包含关系连到成员（design/organize.md 涌现主题）。 |
| `src/commands/query.rs` | 71 | 命令 query：按属性筛选、排序、分组一组卡（design/properties.md）。只读。 |
| `src/commands/read.rs` | 134 | 命令 read：读一张或几张卡的完整内容和关系（只读）；卡引用的附件带上取出的文字，可以按页读（design/inbox.md 5.6）。 |
| `src/commands/read_canvas.rs` | 33 | 命令 read_canvas：读一块白板在某个历史版本时的样子（只读，回放走 replay_cache.rs）。 |
| `src/commands/read_component.rs` | 33 | read_component：读一个组件在某个历史版本时的数据（聊天里的 ProgressRef 按版本画进度卡）。只读，走回放缓存。 |
| `src/commands/redo.rs` | 55 | 命令 redo：把一批被撤销操作的改动合成一次新操作再执行一遍。 |
| `src/commands/reject_card.rs` | 32 | reject_card：不要 AI 出的卡——删掉这篇笔记（design/recall.md「AI 出的卡」）。它是 AI 专为这张卡写的，留着只会进收集盒占地方； |
| `src/commands/reject_relation.rs` | 26 | reject_relation：用户拒绝一条建议关系（suggested → rejected）。留在 frontmatter 里不画，正文没变就不再提议。可撤销。 |
| `src/commands/reparent.rs` | 80 | 命令 reparent：把一张卡换到另一张卡下面（design/views.md「目标层级」）。目标树、规划页里拖卡挂到别的目标上就是它。 |
| `src/commands/review.rs` | 87 | review：记一次闪卡自评，按 FSRS 排下次复习（roadmap P12，design/recall.md）。 |
| `src/commands/review_queue.rs` | 66 | review_queue：现在该复习哪些卡（只读，roadmap P12，design/recall.md）。一篇笔记可以有几张卡（kb-domain card.rs），每张给笔记、卡键、题型和问题；揭开时用 `card` 取答案。 |
| `src/commands/search.rs` | 63 | 命令 search：搜索卡片（全文或混合检索），结果带状态，按相关度排。 |
| `src/commands/search_chat.rs` | 99 | 命令 search_chat：搜对话（会话标题和消息里的文字）。 |
| `src/commands/set_cover.rs` | 62 | 命令 set_cover：给一批选中的对象换封面图（库内 `files/<名>`）。选中里有传送门就只改传送门的封面（update_portal）； |
| `src/commands/set_pad.rs` | 37 | 命令 set_pad：给一批实例换留白档。`style` 写的是整份覆盖（样式文本 + 留白档）：样式原样带上，只换档；档没变的实例不写。一次操作。 |
| `src/commands/set_property.rs` | 55 | 命令 set_property：改一张卡的一个 frontmatter 属性（design/properties.md）。 |
| `src/commands/settle.rs` | 26 | settle：全库收拾一遍，让包含关系和空间父级对上（design/space-build.md 一条不变式）。 |
| `src/commands/similar.rs` | 58 | 命令 similar：给一张卡找可能相似的卡（只读）。本地向量近邻在前（带余弦分数），再补卡的标题（没标题取正文第一行）的全文命中（没有分数）。 |
| `src/commands/style.rs` | 51 | 命令 style：给实例或区域写样式覆盖。 |
| `src/commands/suggest.rs` | 85 | suggest：提议一条语义关系，写成 `status: suggested`，带来源（谁、模型、把握、证据、正文版本）。 |
| `src/commands/supersede.rs` | 39 | supersede：新卡和旧卡矛盾、或明显取代了旧卡时，旧卡标 `status: superseded` + `superseded_by`（design/organize.md 过时）。 |
| `src/commands/tint_boards.rs` | 27 | tint_boards：给旧库里嵌着、没有自己色的子白板各补一个色（规矩在 board_tint.rs）。 |
| `src/commands/to_bottom.rs` | 36 | 命令 to_bottom：把一批实例放到最底层。从上往下一张张放：一起选的几张彼此的上下顺序不变；位置原样，只写 z。一次操作。 |
| `src/commands/undo.rs` | 57 | 命令 undo：撤销一批操作（写入它们合起来的逆改动，一个操作、一次事务）。 |
| `src/commands/unplace.rs` | 94 | 命令 unplace：把白板上的卡片或子白板收回收集盒（笔记和正文都留着；一次操作、一次撤销）。 |
| `src/commands/update_page.rs` | 107 | update_page：建、改名一张自建页面（删页面是 `delete`，只归用户），往上加块、拿掉块（design/views.md「页面」）。 |
| `src/commands/update_portal.rs` | 104 | update_portal：建一个传送门组件，或修改它的目的地、贴纸样式与封面图（design/map.md 第 6 节）。 |
| `src/commands/update_progress.rs` | 72 | update_progress：建一个进度组件，或更新它的状态和分子分母（roadmap P5 包 ②）。每次都带一条证据。 |
| `src/commands/update_relation_board.rs` | 117 | update_relation_board：建一块关系白板组件，或在已有的上面加节点、加关系、删除、换布局（roadmap P6 包 ②）。 |
| `src/commands/update_sheet.rs` | 61 | update_sheet：建一个表格组件，或填 / 改它的格子、加减行列（design/views.md「表格组件」）。格子是组件自己的数据，不是卡； |
| `src/commands/update_view.rs` | 96 | update_view：建一个视图组件，或改它查什么、怎么画（design/views.md）。视图只存"一条查询 × 一种画法"， |
| `src/commands/usage_days.rs` | 55 | usage_days：最近几天的模型用量（只读，个人页的 AI 卡，design/tokens.md 第 7 节）。 |
| `src/flashcards.rs` | 103 | 卡包命令共用的小查找（design/recall.md「卡包」）：认卡包、认闪卡、改属性成一条 Change，以及读命令共用的"每张卡现在怎样"。 |
| `src/goals.rs` | 87 | 目标层级的读法（design/views.md「目标层级」）：哪一级看属性 `horizon`，谁收谁只看包含关系。 |
| `src/grant.rs` | 126 | 软件里一轮对话借给外部进程的写入身份（本机 CLI（Claude Code / Codex）经 kb-mcp 写库，design/chat-ai.md「本机 CLI」）。 |
| `src/ids.rs` | 38 | 新对象的 id：ULID，按时间有序。 |
| `src/lib.rs` | 253 | 命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。 |
| `src/model_text.rs` | 345 | 工具结果的统一出口（design/tokens.md 第 3、4 节）：给模型看的文字只在这里排。AI（kb-ai）和 MCP（kb-mcp）共用，命令自己不管格式。 |
| `src/nest.rs` | 647 | 空间父级和包含关系保持一致（design/space-build.md「一条不变式」）：`Engine::plan` 规划完调 `follow`， |
| `src/notes.rs` | 112 | 命令共用的小查找：按 id 或标题找节点，取出整篇笔记，往笔记里加关系、改关系状态。 |
| `src/page_sync.rs` | 38 | 固定系统页（`SYSTEM_PAGES`，日程）和它的模板对齐：模板是这种页上块的唯一来源（design/views.md「页面」）。 |
| `src/page_template.rs` | 116 | 自建页面的模板和"加一块"的几种（design/views.md「页面」）：都是数据（`assets/pages/`），这里只读、只换算。 |
| `src/props.rs` | 6 | 卡片属性的读出（design/properties.md）：值的认法在 kb-domain prop.rs；这里只把一张卡的属性认好类型给命令的输出。 |
| `src/query.rs` | 245 | 属性查询（design/properties.md）：一组卡 → 筛选 → 排序 → 可选分组。纯函数，只读快照。 |
| `src/replay_cache.rs` | 67 | 历史回放：按（区域，版本）算出那块白板当时的样子，结果放在内存 LRU 里。 |
| `src/schema.rs` | 146 | 命令参数的 JSON Schema：写法的小助手和执行前的校验。 |
| `src/settings.rs` | 239 | 命令层设置：默认值在 `assets/commands/defaults.toml`，`[import]` 在取文字、导入共用的 `assets/import/defaults.toml`， |
| `src/spot.rs` | 67 | 找落点（design/map.md 第 8 节）：kb-layout `room` 加上"哪些算占着"。收集盒照建议放过去的落点、AI 往白板上摆东西（`place` 不给坐标）、 |
| `src/summary.rs` | 150 | 活跃白板概要：区域内卡片的 id、标题、状态，以及它们之间的关系，跟着当时的快照走。 |
| `src/tool_schema.rs` | 58 | 工具定义：从命令注册表自动生成，AI（kb-ai）和 MCP（kb-mcp）共用这一个入口。 |
| `src/view_rows.rs` | 196 | 视图出行（design/views.md）：视图的查询跑一遍，每张卡出一行。纯函数，只读快照；后台出数（kb-app views.rs）和概要都读它。 |
| `src/view_window.rs` | 78 | 日期窗口（design/views.md VW5）：日历、时间线看的是哪几天。`offset` 是界面上翻了几页（上一页 -1、下一页 +1、今天 0；界面状态，不存）， |

## kb-domain

类型和纯规则。不依赖任何内部 crate，不碰 GPU、数据库、异步（plan.md 2.1、2.2）。

内部依赖：无

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/bend.rs` | 70 | 手动弯线（design/line-bend.md）：一条关系的线被拖过的那一点。是布局（存 SQLite），不是关系内容（不进 Markdown）。 |
| `src/block.rs` | 159 | 消息内容块（plan.md 7）。新块类型加在这里。 |
| `src/block_edit.rs` | 362 | 编辑页上块结构的规则：缩进、回车切块、退格并块、表格合成、待办勾选、删块。 |
| `src/board.rs` | 201 | "一块白板"认哪几种 id（design/ai-demo.md「目标白板」）：根空间里的区域（白板）、框实例（子白板）、 |
| `src/card.rs` | 403 | 闪卡写法：一篇闪卡笔记的正文 → 一张张卡（design/recall.md「题型和闪卡写法」）。纯函数，不碰存储。 |
| `src/change.rs` | 98 | Change：原子改动，封闭、很少（plan.md 4.1）。撤销、审计、崩溃恢复只在这一层。 |
| `src/chat.rs` | 31 | 会话和消息（chat-ai.md）。消息是有序内容块；会话、消息和命令改的卡片一样走 Change 和操作日志。 |
| `src/component.rs` | 37 | 组件：白板上不是笔记的东西（进度、关系白板）。数据放通用 `component` 表：kind + JSON（design/data.md 3.3）， |
| `src/deck.rs` | 166 | 卡包和闪卡标记的键与读法（design/recall.md「卡包」）。全在笔记属性里，不加表： |
| `src/demo.rs` | 30 | AI 演示板（design/ai-demo.md）：一张 `kind: ai_demo` 的枢纽卡，它的实例是一个框（实例覆盖 `frame = "ai_demo"` 选紫点描图纸）。 |
| `src/excerpt.rs` | 80 | 摘录的出处（design/reading.md 第 3 节）：frontmatter 字段 `excerpt_at`，单行 JSON，只记**位置**； |
| `src/extract.rs` | 83 | 从附件里取出的文字（design/inbox.md 5.5）：一页一份，按文件内容哈希（`fnv64_bytes`）存进 `extract` 表。 |
| `src/free_title.rs` | 20 | 自由文字（功能 text）的标题规则：卡上只有正文，标题（文件名、链接用）取正文第一个非空行的前这么多个字。 |
| `src/frontmatter.rs` | 72 | frontmatter 的唯一读法（design/data.md 3.2、properties.md）：切出开头、字段、别名。 |
| `src/hash.rs` | 21 | 存下来的哈希：FNV-1a 64 位，全程序只此一份（结果不许变，值写在文件和数据库里）。 |
| `src/id.rs` | 64 | 身份：ULID（128 位）。节点、实例、区域都用它；文本形式是 26 位 Crockford base32， |
| `src/instance.rs` | 40 | 视觉实例：一个节点在白板上的一次出现（plan.md 3.3 `instance` 表）。 |
| `src/lib.rs` | 72 | 类型和纯规则。不依赖任何内部 crate，不碰 GPU、数据库、异步（plan.md 2.1、2.2）。 |
| `src/link.rs` | 50 | 正文里的双链 `[[标题]]`（plan.md 3.2）：找出来、改名时改写。 |
| `src/markdown.rs` | 558 | Markdown 的唯一读法：正文 → 块列表，块里是行内片段。检索切块、卡片内容槽、聊天、双链都从这里取， |
| `src/markdown_reveal.rs` | 383 | 编辑页光标所在的块露出 Markdown 符号（design/editor.md「所见即所得的编辑」，实时预览的做法）。 |
| `src/markdown_write.rs` | 647 | 编辑页的一块 → Markdown（design/editor.md「所见即所得的编辑」）。markdown.rs 只读；往回写只有这里。 |
| `src/media.rs` | 187 | 笔记里的媒体文件写在哪、是什么（design/canvas-objects.md「数据」）：Markdown 图片行的目标 ↔ 知识库里的相对路径， |
| `src/mention.rs` | 174 | 自动链接和反链（design/data.md「自动链接和反链」）：卡片的标题和别名就是关键词，别的卡正文里写到了就算"提到"， |
| `src/node.rs` | 102 | 节点：一篇 Markdown 笔记在内存里的样子（plan.md 3.2）。 |
| `src/note.rs` | 57 | 笔记：一个 Markdown 文件的完整内容（plan.md 3.2）。 |
| `src/origin.rs` | 87 | 导入来源：一张卡是哪一次导入、从哪来的（design/properties.md「导入来源」）。 |
| `src/page_anchor.rs` | 184 | 编辑页上的笔迹挂在哪（design/editor.md「在页上画」）：挂在一块的某个字上、挂在一块的左右页边，或挂在页顶（标题那一带、空纸）。 |
| `src/paths.rs` | 21 | 软件的数据根目录（默认知识库、本地模型、崩溃日志都放在它下面的 `knowledge-engine/`）。 |
| `src/portal.rs` | 77 | 传送门组件的数据和纯规则（design/map.md 第 6 节）：指向卡、区域、地图或主地图的贴纸传送门。 |
| `src/progress.rs` | 150 | 进度组件的数据和纯规则（roadmap P5 包 ②）：学习或任务的状态、可选的明确分母、每次更新的证据。 |
| `src/prop.rs` | 238 | 卡片属性的值和查询的写法（design/properties.md）。属性原文存在 `Note::props`，类型不存，读的时候按值的样子认； |
| `src/recall.rs` | 130 | 闪卡复习的数据和记忆曲线（roadmap P12，design/recall.md）。 |
| `src/region.rs` | 20 | 区域：全局空间里的一块，一块白板就是一个区域（design/data.md）。 |
| `src/relation.rs` | 123 | 四种关系（design/data.md 3.2）。各存一处：引用在正文，语义和包含在 frontmatter，空间父级在 SQLite。 |
| `src/relation_board.rs` | 60 | 关系白板组件的数据和纯规则（roadmap P6 包 ②）：AI 讲几个概念之间的联系时用的一小块结构化白板。 |
| `src/replay.rs` | 49 | 历史回放的纯规则：从当前快照出发，沿操作日志倒着应用逆向改动，得到旧版本的快照； |
| `src/retrieval.rs` | 131 | 检索的接口（design/retrieval.md）：命令层只认 `Hit` 和 `SearchMode`， |
| `src/rewrite.rs` | 142 | 编辑页写回的落点（design/editor.md「写回对不上时」）：编辑中正文可能在别处被改（AI 整理、改名改链接、别的编辑器）， |
| `src/shape.rs` | 23 | 标准形状的控制点（design/ink.md「好画」）：直线、矩形、椭圆。形状几何准确，手绘感只来自画笔的笔触。 |
| `src/sheet.rs` | 154 | 表格组件的数据和纯规则（design/views.md「表格组件」）：格子是组件自己的数据，不是卡。存在 Component::data 里（kind = "sheet"）。 |
| `src/shelf.rs` | 20 | 架子（design/map.md 第 9 节、design/inbox.md 第 4 节）：放所有不在主地图上的整块（独立地图 `kind: map`、收集盒单张与读书白板 `kind: group`）以及收回收集盒的单张卡，原样留着。 |
| `src/snapshot.rs` | 199 | 快照：某个版本的完整只读状态，画面只读它（architecture.md 第 4 节）。 |
| `src/store.rs` | 166 | 存储接口（plan.md 2.2）：命令层只认这个 trait，由 kb-app / kb-cli 在启动时接上 kb-store。 |
| `src/stroke.rs` | 73 | 手绘笔迹（design/ink.md，design/data.md `stroke` 表）。点已经在 kb-scene 采样、平滑过，这里只存结果。 |
| `src/title_link.rs` | 201 | 标题自动链接的匹配规则（design/chat-ai.md「标题自动链接」）：一段文字里出现已有卡片的标题 |
| `src/usage.rs` | 36 | 模型用量（design/tokens.md 第 7 节）：每次请求结束记一行，用来量省 token 的效果。 |
| `src/view.rs` | 326 | 视图组件的数据和纯规则（design/views.md）：一条查询 × 一种画法。存在 Component::data 里（kind = "view"）。 |

## kb-graph

图算法（design/organize.md 涌现主题、design/space.md 枢纽怎么来）：纯函数，id 和带权边进，分组出。不碰快照、不写库；

内部依赖：kb-domain

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/community.rs` | 116 | 社区发现：Louvain 的局部移动 + 聚合，最后把每个社区拆成连通块。 |
| `src/lib.rs` | 10 | 图算法（design/organize.md 涌现主题、design/space.md 枢纽怎么来）：纯函数，id 和带权边进，分组出。不碰快照、不写库； |
| `src/pivot_level.rs` | 130 | 多层枢纽的一层（design/space.md 枢纽怎么来）：在当前最上层的"东西"（卡或下一层的枢纽）上分组。 |
| `src/pivots.rs` | 279 | 多层枢纽（design/space.md 枢纽怎么来）：一个动作重复——在当前最上层上分组（pivot_level.rs）， |
| `src/topics.rs` | 91 | 新集群和旧主题对上号（design/organize.md 涌现主题）：按重叠（Jaccard）匹配，名字和 id 尽量不变。 |

## kb-import

导入（design/inbox.md 第 5 节）：库外的文件、文件夹、Obsidian 库、别的 AI 的对话导出 → 收集盒里的卡；投递口监听。

内部依赖：kb-domain、kb-settings、kb-layout

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/chat.rs` | 133 | 别的 AI 的对话导出 → 一段段对话（design/inbox.md 5.3）：按内容认格式，不看文件名。 |
| `src/drop_box.rs` | 147 | 投递口（design/inbox.md 5.1、sync.md 第 3 节）：知识库里的 `inbox/` 加 `[import] drop_dirs`，出现的文件导入成草稿卡后移走 |
| `src/export/canvas.rs` | 62 | 一块白板 → JSON Canvas 1.0（jsoncanvas.org/spec/1.0，design/export.md 第 4 节）。 |
| `src/export/layout.rs` | 101 | 一块白板摊平到 JSON Canvas 的一个坐标系里（design/export.md 第 4 节「坐标」）。 |
| `src/export/mod.rs` | 162 | 导出（design/export.md）：知识库 → 库外一个干净的文件夹：`notes/` 的 Markdown、`files/` 的附件、`boards/` 每块白板一份 JSON Canvas。 |
| `src/export/names.rs` | 66 | 导出后每张卡的文件名，和按它改写双链（design/export.md 第 3 节）。 |
| `src/export/notes.rs` | 64 | 一张卡 → `notes/<文件名>.md`，它引用的附件 → `files/`（design/export.md 第 3 节）。 |
| `src/export/settings.rs` | 42 | 导出的设置：默认值在 `assets/import/defaults.toml` 的 `[export]`（和 `[import]` 同一个文件），知识库 `settings.toml` 逐项覆盖。 |
| `src/lib.rs` | 47 | 导入（design/inbox.md 第 5 节）：库外的文件、文件夹、Obsidian 库、别的 AI 的对话导出 → 收集盒里的卡；投递口监听。 |
| `src/links.rs` | 99 | 别处笔记里的链接 → 本库的写法（design/inbox.md 5.4）。分两步：`find` 先把每个链接解析到来源里的某个文件 |
| `src/note.rs` | 69 | 别处的 Markdown 文件 → 一张卡的字段（design/inbox.md 5.3、5.4）：标题是文件名，frontmatter 照收。 |
| `src/pipeline.rs` | 437 | 一个来源 → 一串"单元"，每个单元是一张卡（或一张文件夹的主题卡）要交的几步命令（design/inbox.md 5.3、5.4）。 |
| `src/provenance.rs` | 61 | 这次导入的来源记录怎么填（design/inbox.md 5.3「记住来源」）。记录的样子和读法在 `kb_domain::origin`，这里只管填： |
| `src/run.rs` | 211 | 一次导入（design/inbox.md 5.7）：先数出总数，再每 `chunk` 个单元拼成一个 batch 交出去；每批之后报一次进度、看一眼取消标志。 |
| `src/scan.rs` | 55 | 导入之前先数一遍：按种类有多少，给确认那一行（design/inbox.md 5.1）。只读库外的文件，不碰知识库。 |
| `src/settings.rs` | 25 | 导入的设置：默认值在 `assets/import/defaults.toml` 的 `[import]`（和取文字、read 同一张表），知识库 `settings.toml` 逐项覆盖（kb-settings）。 |
| `src/tree.rs` | 173 | 一个来源（文件或文件夹）里有什么：走一遍文件夹，按扩展名分类，再按 Obsidian 的规则把链接目标找到文件（design/inbox.md 5.4）。 |
| `src/twin.rs` | 94 | "同一篇已经在库里"怎么认（design/inbox.md 5.4「重复导入」）。跳过等于不把来源里这一份收进来，所以认得要严： |
| `tests/export.rs` | 125 | 往返：临时文件夹里造一个小库（双链、附件、属性、一块带框和连线的白板）→ 导出 → 用 kb-import 导进一个新库 |
| `tests/obsidian.rs` | 166 | 往返：在临时文件夹里造一个小 Obsidian 库 → 导入 → 笔记、双链、附件、主题卡都在；再导一次不翻倍； |
| `tests/provenance.rs` | 167 | 来源记录和"一点都不能丢"：记录跟着 Markdown 走（删库重建不丢）、重复导入给旧卡补记录且一次撤销撤干净、 |

## kb-layout

布局（docs/design/extending.md）：纯函数，节点和边进，坐标出。不碰快照、不写库；

内部依赖：kb-domain

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/force.rs` | 70 | 力导向（Fruchterman–Reingold 的增量版）：节点互相排斥、边把两头拉近， |
| `src/lib.rs` | 48 | 布局（docs/design/extending.md）：纯函数，节点和边进，坐标出。不碰快照、不写库； |
| `src/place.rs` | 150 | 放卡和往下推：纯函数，只看矩形。 |
| `src/radial.rs` | 81 | 放射：聚焦用。钉住的节点是中心，不动；和中心直接相连的排第一圈，再隔一层的排第二圈， |
| `src/room.rs` | 306 | 让地方（design/map.md 第 8 节）：纯函数，只看矩形。往一个空间里放东西、或一块区域长大压到了兄弟时， |
| `src/space.rs` | 327 | 空间几何（design/space-build.md「框的几何」）：从里往外算每个框的外框，和"子 → 父"的坐标变换。 |
| `src/tree.rs` | 93 | 树状图排布（design/space.md 规则 5）：从左往右长，一层一列，同层上下排开，父节点在它的子节点中间。 |

## kb-mcp

MCP 服务器：工具层在 `server`，`main.rs` 只管接 stdio。

内部依赖：kb-domain、kb-command、kb-bridge、kb-retrieval

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/lib.rs` | 5 | MCP 服务器：工具层在 `server`，`main.rs` 只管接 stdio。 |
| `src/main.rs` | 35 | `kb-mcp <知识库文件夹>`：stdio 上的 MCP 服务器，给 Claude Code 等客户端用和 AI 完全相同的工具。 |
| `src/server.rs` | 93 | MCP 工具层：工具 = 命令注册表里的命令（和 AI 同一个生成入口 `kb_command::tool_specs`）加一个只读的 `board_summary`。 |
| `tests/tools.rs` | 64 | MCP 集成测试：服务器和客户端在同一进程里用内存管道对话（和 stdio 同一套协议；不起子进程，免得依赖构建产物的位置），调 create、connect、board_summary（place 先把两张卡放上白板）。 |

## kb-motion

动效：任何样式数值变化都按主题里的时长和缓动过渡（plan.md 5.7）。

内部依赖：kb-theme

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/ease.rs` | 66 | 缓动曲线：进度 0–1 → 0–1。 |
| `src/lib.rs` | 9 | 动效：任何样式数值变化都按主题里的时长和缓动过渡（plan.md 5.7）。 |
| `src/spring.rs` | 76 | 带速度的弹簧：按 key 记位置和速度，中途改目标不断速度（桌面上拖、抬起、倾斜、打开、浮起、缩放、远看各一根）。 |
| `src/table.rs` | 80 | 小状态表：每个可见元素一个稳定 key，记着它正从哪个值走向哪个值。 |

## kb-reader

读书（design/reading.md）：打开 PDF、取页尺寸、按档渲染页面位图、取逐字的文字层、选字；附件取文字（`extract`，design/inbox.md 5.5）。

内部依赖：kb-domain、kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/extract/feed.rs` | 209 | 取文字的排队和收结果（design/inbox.md 5.5、5.7）：一个 `Client`，只交 `Tier::Import` 的活，所以随时给阅读页让路。 |
| `src/extract/mod.rs` | 75 | 附件取文字（design/inbox.md 5.5）：文件 → 每页的文字和行框（页面坐标，见 `kb_domain::extract::Page`）。 |
| `src/extract/ocr.rs` | 121 | 图片和扫描页的 OCR：Windows 自带的 Windows.Media.Ocr（design/inbox.md 5.5），本地、不联网。 |
| `src/extract/ocr_none.rs` | 28 | 没有 OCR 的平台（目前是 macOS）：引擎永远建不出来，和"这台电脑没有识别语言"同一条路——扫描页和图片取不到字，其余照常。 |
| `src/extract/pdf.rs` | 67 | PDF 取字：PDFium 的文字层按行切开；字太少（扫描页）就把这页画成位图交给 OCR，字框换回页面坐标（点）。 |
| `src/extract/settings.rs` | 26 | 取文字的设置：默认值在 `assets/import/defaults.toml`，知识库 `settings.toml` 的 `[import]` 逐项覆盖（kb-settings）。 |
| `src/lib.rs` | 54 | 读书（design/reading.md）：打开 PDF、取页尺寸、按档渲染页面位图、取逐字的文字层、选字；附件取文字（`extract`，design/inbox.md 5.5）。 |
| `src/pdf.rs` | 212 | 对 PDFium 的全部调用（只在文档线程上跑）：绑定 dll、开书、页尺寸、渲染、文字层。 |
| `src/queue.rs` | 81 | 文档线程的优先队列（design/reading.md 第 7 节）：打开书最先（要页尺寸才能排版），其余按 `Tier` 取最急的一件。 |
| `src/select.rs` | 92 | 选字：纯函数，字框表 + 指针位置进，字的下标区间、行矩形、文字出（design/reading.md 第 7 节）。 |
| `src/text.rs` | 15 | 一页的文字层：按阅读顺序排的逐字框。原生 PDF 由文档线程现取；扫描版没有字（chars 为空）， |
| `src/thread.rs` | 243 | 文档线程（全程序一条，唯一持有 PDFium；docs/architecture.md 第 3 节）：从信箱收活，进优先队列（queue.rs）， |

## kb-render

DrawList → vello → wgpu 纹理（plan.md 5.4）。不认识节点、关系、主题。

内部依赖：kb-scene、kb-text

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/capture.rs` | 45 | 一份绘制清单画成 PNG（发布版也用，不依赖 shots 特性）：自己起一个无窗口设备和渲染器，画完读回存盘。 |
| `src/crew.rs` | 41 | 帮忙排字的一组线程（全程序一组，线程名 kb-type-N）：一帧里一下冒出很多段新字（跳到新位置、放大进框的第一帧，一两百段）， |
| `src/device.rs` | 41 | wgpu 实例和无窗口设备。只开 Vulkan 和 DX12（plan.md 第 1 节、实验 8.1）： |
| `src/encode.rs` | 321 | 图元 → vello 场景，一种图元一段。 |
| `src/glyphs.rs` | 226 | 字形轮廓缓存：一个字形（字体、字形号、加粗外扩、斜体）编成一小段 vello 场景（一条填充路径），文字（text.rs）按行拼起来。 |
| `src/images.rs` | 302 | 位图（`Prim::Image`）：缓存 + 按 src 前缀分发的像素来源（source.rs）。 |
| `src/lib.rs` | 18 | DrawList → vello → wgpu 纹理（plan.md 5.4）。不认识节点、关系、主题。 |
| `src/readback.rs` | 73 | 离屏截图：建一张可读回的纹理，画完后拷回内存存成 PNG。 |
| `src/renderer.rs` | 402 | 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。 |
| `src/source.rs` | 151 | 像素来源：`Images`（images.rs）不管像素从哪来，只按 src 的前缀把"还缺的"交给对应的来源，做好的经 `Sink` 送回。 |
| `src/text.rs` | 252 | 文字：kb-text 排版（parley），排好的字形按行拼成 vello 路径（字形轮廓在 glyphs.rs）。排版结果和拼好的行按（文字、字体、字号……、行内样式）缓存， |
| `src/tiles.rs` | 142 | 平铺图案：铅笔颗粒、桌面底纹（方格、点阵）、纸卡的扫描纸纹。算法和实验室一样（lab/archive/old-canvas/pencil.js、lab/archive/old-canvas/paper.js）， |
| `src/urgent.rs` | 14 | 每帧要准时出画的线程（界面线程、帮它排字的 crew.rs）调一下，调度优先级提到"最高"（普通优先级类里的 +2）。 |

## kb-retrieval

检索（P6b，design/retrieval.md）：本地向量 + 全文，RRF 合并。

内部依赖：kb-domain、kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/blocks.rs` | 77 | 把一张卡切成块：标题一块，正文按 Markdown 块（kb_domain::markdown）切，中间没隔空行的相邻块并成一段 |
| `src/concepts.rs` | 61 | 隐藏联系的找卡对（design/organize.md「找卡对」）：只从这轮写了概念的卡出发，找"概念近、正文远"的跨区域卡。 |
| `src/download.rs` | 44 | 把模型文件从官方地址下到本机：`%APPDATA%\knowledge-engine\models\<model>\`。已有的不再下。 |
| `src/embedder.rs` | 21 | 向量模型的接口。一个实现一个文件，在 embedders/ 里；登记在 registry.rs。 |
| `src/embedders/bge.rs` | 67 | 本地 bge-small-zh：candle 跑 BERT，取 CLS 向量再归一。数据不出电脑。 |
| `src/embedders/fake.rs` | 27 | 测试用：按字符哈希进 64 维再归一，不用下载模型。共用字越多越近，没有语义。 |
| `src/embedders/mod.rs` | 4 | 向量模型的实现：bge（真模型）和 fake（测试用）。 |
| `src/flat.rs` | 66 | 暴力余弦：逐块算点积，rayon 并行，部分排序取前 k。 |
| `src/fusion.rs` | 23 | RRF（倒数排名融合）：每个榜单里排第 r 的得 1/(k + r)，各榜相加。不用比较不同榜单的分数。 |
| `src/hybrid.rs` | 179 | 混合检索：全文和向量各取 top-k，RRF 合并，沿关系扩展一层，按 token 预算截断。 |
| `src/lib.rs` | 23 | 检索（P6b，design/retrieval.md）：本地向量 + 全文，RRF 合并。 |
| `src/nearest.rs` | 55 | 近邻检索的接口。现在是暴力余弦（flat.rs，一万节点以内够用）；以后换 HNSW 只加一个实现。 |
| `src/registry.rs` | 17 | 向量模型的登记处：设置里的名字 -> 实现。加一个实现 = 加一个文件和这里一行。 |
| `src/settings.rs` | 50 | 检索设置：默认值在 `assets/retrieval/defaults.toml`，知识库文件夹里的 `settings.toml` 的 `[retrieval]` 逐项覆盖。 |
| `src/sync.rs` | 105 | 增量：快照里的块和表里的块比哈希，只给变了的块算向量。 |
| `src/tokens.rs` | 19 | token 数的粗估：中日韩等非 ASCII 字母数字一字一个，英文数字按"词"（连续的 ASCII 字母数字）算，系数在设置里。 |
| `src/worker.rs` | 118 | 后台线程：收"快照变了"的通知，合并成一次，只给变了的块算向量。 |

## kb-scene

快照 + 视口 + 主题 → 绘制清单（architecture.md 第 4 节）。这里不出现颜色、尺寸、时长的字面量，

内部依赖：kb-domain、kb-theme、kb-motion、kb-layout

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/anchor.rs` | 92 | 连接点：悬停的卡四边中点（route.rs 的走线就从这四个点出发）里，只出指针靠近的那一边的一个小墨点；从点上按下、拖到另一张卡上就连线。 |
| `src/basis.rs` | 151 | 只随（主题版本、快照版本）变的派生数据：区域和实例的样式覆盖、每个节点的内容槽、层级树、树的配色。 |
| `src/board.rs` | 774 | 白板这一帧：快照 + 视口 + 主题 → 绘制清单。 |
| `src/board/cards.rs` | 511 | 框和卡这一遍：先画展开的框（框底 / 目录卡的纸交叉淡入淡出、框的名字），再画挑出来的每一项，三条路： |
| `src/board/comps.rs` | 60 | 组件这一遍（进度、视图、关系白板……）：样子来自主题 [component.<kind>]。 |
| `src/board/drawn.rs` | 38 | 这一帧画出来的实例（按 `SpaceView::items` 下标）：连线端点、跟卡笔迹、提议框、连接点都查它。 |
| `src/board/edges.rs` | 388 | 连线这一遍：当前空间和每个展开的框里的线，两头都是这一帧画出来的矩形。 |
| `src/board/hits.rs` | 162 | 上一帧画出来、点得到的东西：卡的命中表、卡页脚的功能名和"⋯"、悬停那张卡的连接点、组件里的落点、连线、提议框。 |
| `src/board/pick.rs` | 132 | 聚焦拉出：聚焦的这一圈都拉到当前空间里画（位置是当前空间的坐标），不管它原来收在哪一层；walk.rs 跳过它们。 |
| `src/budget.rs` | 63 | 连线预算（roadmap P6 包 ⑥）：屏幕上同时画的连线有上限（主题 [edge] budget），关系线和合并线算在一起： |
| `src/card_columns.rs` | 48 | 卡列（瀑布流）的纯排法：给出左边、可用宽、列宽、列距、卡距、最多几列和每张卡的高，算出每张卡的矩形和总高。 |
| `src/card_ink.rs` | 193 | 白板卡上的页上笔迹（design/editor.md「在页上画」）：卡露出的是编辑页的开头（标题 + 正文摘录）， |
| `src/channel.rs` | 406 | 关系线、合并线在同一空间的兄弟之间怎么绕开别的纸（规则，不画；design/space.md 规则 4、design/recursive-expand.md 第 4 节）。 |
| `src/components/mod.rs` | 151 | 组件注册表（design/extending.md）：加一种组件 = 新建 `components/<名>.rs`（一个 `parse` 加画法）+ 在 ALL 里加一行 + 主题加 `[component.<名>]`。 |
| `src/components/portal.rs` | 270 | 传送门组件怎么画（design/map.md 第 6 节）：一枚纸质模切贴纸 + 目的地名 + 去处小字。 |
| `src/components/progress.rs` | 64 | 进度组件怎么画（roadmap P5 包 ②）：一张小卡，标题一行；有明确分母时右上角写"2 / 5"、下面一条进度条， |
| `src/components/relation_board.rs` | 187 | 关系白板组件怎么画（roadmap P6 包 ②）：一组节点（胶囊，复用卡片皮肤 pill）和带类型的连线， |
| `src/components/sheet.rs` | 63 | 表格组件（design/views.md「表格组件」）：格子是组件自己的数据（kb-domain sheet.rs）。画法不另写：数据转成 `Feed`， |
| `src/components/view/bars.rs` | 91 | 进度条画法（ui-redesign.md「主页规矩」进度）：一行 = 色签 + 名字，数在右，下面一根细条。配 `progress` 来源（主页的"学习进度"）、 |
| `src/components/view/board.rs` | 200 | 看板画法（design/views.md）：按查询的 `group` 那个属性分列，列的先后 = 值在结果里第一次出现的先后； |
| `src/components/view/calendar.rs` | 321 | 周历、日历画法（design/views.md VW5、ui-redesign.md「日程规矩」周历）：一屏一周（或一天），整点横线，今天那一列垫亮一点的桌面， |
| `src/components/view/card.rs` | 208 | 视图里的小卡（看板一列里的卡、四象限的卡、目标树的一个节点；ui-redesign.md「日程规矩」短期卡）：白面 + 目标色细条 + 标题， |
| `src/components/view/gallery.rs` | 97 | 画廊画法（design/views.md、ui-redesign.md「主页规矩」最近）：按查询的排序一格一张小卡，从左到右、从上到下。 |
| `src/components/view/heat.rs` | 92 | 热力图（一列一周、周一在上，最后一列排到今天；每月 1 号所在的列顶上标月份）。 |
| `src/components/view/list.rs` | 50 | 列表画法（design/views.md）：按查询的排序一行一张卡。左边一个方框（勾 → done），标题，右边截止日期。 |
| `src/components/view/matrix.rs` | 157 | 四象限画法（design/views.md、ui-redesign.md「日程规矩」坐标面）：一张纸（和页上别的块同一张：样子全走 [component.view]），两根轴在中间相交——横轴紧急（左不急 → 右急）， |
| `src/components/view/mod.rs` | 137 | 视图组件（design/views.md）：一条查询 × 一种画法。这里是骨架：一张纸、标题一行、按 `show` 分派给画法。 |
| `src/components/view/month.rs` | 145 | 月历画法（design/views.md VW5）：整周铺满的日子格（周一到周日七列、5–6 行，前后补邻月的日子，数字淡一点）， |
| `src/components/view/nav.rs` | 86 | 日历、时间线的翻页（design/views.md VW5「日期窗口」）：按住画面空处左右拖翻一个窗口，标题行右边的窗口名（"2026年11月"、"11月23日 – 29日"）点了回到今天。 |
| `src/components/view/parts.rs` | 141 | 画法共用的小块：一行多高、放得下几行、方框、格子里的字。只有版面和几何，颜色字号都取视图的样式。 |
| `src/components/view/proposals.rs` | 97 | 待确认画法（ui-redesign.md「主页规矩」提议；主页的"待确认"，配 `waiting` 来源）：一行 = 提议那句话 + 右边两颗圆钮（确认、不要）。 |
| `src/components/view/rows.rs` | 73 | 列表、待办共用的一行：左边一个记号（方框或圆圈，点它写 done）、标题、做完的划线；"还有 N 张"那一行。 |
| `src/components/view/table.rs` | 133 | 表格画法（design/views.md）：一行一张卡，第一列标题，其余列是属性（视图的 `columns`，不写就是行里出现过的全部）。 |
| `src/components/view/timeline.rs` | 154 | 时间线画法（design/views.md VW5）：横轴是窗口里的日子（日期行，挤了就隔几天写一个），今天那一列垫亮、现在一条竖线； |
| `src/components/view/todo.rs` | 81 | 待办画法（ui-redesign.md「主页规矩」待办；主页的"今天"）：一行 = 圈 + 标题 + 时间 + 区域色签。 |
| `src/components/view/tree.rs` | 103 | 目标树画法（design/views.md「目标层级」）：行由出数沿包含关系展开好（`Row::parent`，先根后子），这里只摆和画。 |
| `src/content.rs` | 274 | 一个节点能拿出来的内容槽（design/visual.md 5.2a）：标题、副标题、正文、清单、图片、来源、公式、数量。 |
| `src/cull.rs` | 50 | 白板的后台缓存（roadmap P8 包 ①、design/space-build.md「递归裁剪」）：嵌套空间（space.rs）和只随快照、主题变的派生数据（basis.rs）。 |
| `src/decor.rs` | 29 | 标题装饰的几何（荧光笔、下划线、页签，主题 [heading.*]）：卡片标题（slots.rs、node.rs）和浮条的选项胶囊（kb-ui capsule.rs） |
| `src/doodle.rs` | 45 | 线描小图标（主题 [doodle.*]）怎么画：单色墨线，圆头圆角（restyle-v3.md 2.6，ui-redesign.md「图标」）。 |
| `src/draw.rs` | 192 | 绘制清单：渲染器唯一认识的东西。坐标全是屏幕物理像素，颜色是算好的 sRGB 0–1。 |
| `src/edge.rs` | 136 | 连线：压在节点下面，走带圆角的横平竖直折线（怎么走在 channel.rs、route.rs，这里只画）。 |
| `src/edge_hit.rs` | 114 | 连线的命中：上一帧画出来的、能用 connect 改的线（语义关系，屏幕坐标），鼠标离哪条最近、又在容差内。 |
| `src/fit.rs` | 27 | 放进画布的对象该多大（design/canvas-objects.md「数据」实例尺寸）：自由文字定了宽、高由文字算； |
| `src/frame.rs` | 270 | 框的两个样子（design/map.md「唯一的判断」；样子全在主题 [frame]）：打开（底板 `open` + 名字 `tab`）和收起（封面 `closed`）。 |
| `src/glance.rs` | 252 | 远看时的一张卡（restyle-v3.md 2.8，ui-redesign.md「远看规矩」细节档）：中间档、地图档的卡还是它自己—— |
| `src/highlight.rs` | 16 | 马克笔一笔：压在一行字下面的一道色块，略斜、两头不齐（手划过去的）。 |
| `src/hit.rs` | 121 | 命中检测：屏幕点、屏幕框落在哪些节点上。按上一帧画出来的矩形查，重叠时后画的在上面（排在后面的赢）。 |
| `src/ink/export.rs` | 140 | 笔迹存为图片（design/ink.md「存为图片」）：只把选中的几条笔迹画成一份透明底的绘制清单，大小贴着笔迹的外框。 |
| `src/ink/fit.rs` | 79 | 笔迹的采样、平滑、曲线拟合（规则，不画）。拖动时 `push` 按间距取点；抬笔时 `finish` 平滑再简化（Ramer–Douglas–Peucker）， |
| `src/ink/follow.rs` | 97 | 语义笔迹（规则，不画）：笔迹首尾够近就是一个圈，圈里的卡记成成员；之后卡移动，圈按成员当前位置重建。 |
| `src/ink/index.rs` | 50 | 笔迹的空间索引：每条笔迹切成线段放进 R 树（世界坐标）。橡皮擦问"这附近有哪几条"， |
| `src/ink/mod.rs` | 235 | 手绘（design/ink.md）：快照里的笔迹 + 界面里正在画的那一笔 → 图元。规则在 fit.rs（采样、平滑、拟合）、 |
| `src/ink/paint.rs` | 188 | 一条笔迹 → 图元（design/ink.md）。控制点先换成屏幕坐标，再用 Catmull-Rom 按屏幕长度细分（放大不出折角）， |
| `src/ink/snap.rs` | 99 | 形状辅助（规则，不画；design/ink.md「好画」）：抬笔后认形状，认出来就换成 kb-domain shape.rs 的标准形状。 |
| `src/lib.rs` | 57 | 快照 + 视口 + 主题 → 绘制清单（architecture.md 第 4 节）。这里不出现颜色、尺寸、时长的字面量， |
| `src/lift.rs` | 266 | 换代表（design/recursive-expand.md 第 4 节）：一条关系画在两头各自"往上找到的第一个这一帧摊开可见的东西"之间。 |
| `src/lod.rs` | 73 | 语义缩放的级别规则（design/visual.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。 |
| `src/looks.rs` | 127 | 目标样式的缓存：一万个实例只有几十种（类型、覆盖、树配色、状态、界面状态）组合，合并只做几十次 |
| `src/marks.rs` | 171 | 白板编辑的记号（ui-redesign.md「白板编辑规矩」）：选中光晕、手柄、框选框、对齐细线、改大小时指针旁的"宽 × 高"小签。 |
| `src/measure.rs` | 211 | 折行：按字号估宽度、折行、超出最大行数时末尾加省略号。规则同实验室 lab/archive/old-canvas/text.js |
| `src/memo.rs` | 36 | 跨帧记住纯函数的结果：键是调用方算好的 64 位摘要（撞上的概率可以忽略，同 kb-render text.rs 的缓存键），值是算好的结果。 |
| `src/node.rs` | 287 | 一个节点：当前样式（已经过渡好的）+ 皮肤 + 内容 → 图元。点、标签、卡片都走这同一段代码， |
| `src/noise.rs` | 42 | 一维平滑噪声：整数格点上取随机值，中间用平滑曲线连接。同一个种子永远给出同一条曲线， |
| `src/order.rs` | 20 | 谁压在谁上面：卡画在哪一层，同一条规则管"画"和"点"。 |
| `src/page/blocks.rs` | 286 | 块的排法：每种 `Kind` 一种（design/editor.md「排版块」表）。块的正文走 mod.rs `body`：加粗、斜体、双链下划线，都交 kb-text 真排。 |
| `src/page/doc.rs` | 241 | 编辑页上写什么（规则，不画）：一篇笔记从快照里取出标题、路径、元信息、块列表、照片的画面比例、关系的几行，和它的纸。 |
| `src/page/head.rs` | 55 | 页头：大标题（一半时字号 title_half）→ 元信息一行（聚焦看只有标题，空 meta_gap 就接正文）（日期、功能名，行末区域色签；几项之间空 meta_space）→ 空 body_gap 接正文。 |
| `src/page/ink.rs` | 43 | 编辑页上的笔迹（design/editor.md「在页上画」）：挂点在屏幕哪儿由调用方按块的排版算好（kb-app page_ink.rs）， |
| `src/page/layout.rs` | 33 | 编辑页的几何（规则，不画）：纸放在屏幕哪儿（`paper`——整个程序只有这一处知道页在屏幕上的位置，换版面只改它）， |
| `src/page/mod.rs` | 698 | 编辑页（design/editor.md「编辑页」）：一篇笔记（doc.rs）+ 纸的屏幕矩形 → 图元。只读；块模型是 kb-domain markdown.rs 的 `Block` 列表，不再解析。 |
| `src/page/photo.rs` | 165 | 页上的照片（design/editor.md「插入图片」、restyle-v3.md 2.4 满版照片）：图比版心左右各宽出 bleed， |
| `src/page/relations.rs` | 49 | 关系：几行小字，前面一道细线（纸的 sep）。每行是类别词（小字）+ 名字（可点，之间写 rel_sep）；放不下折到下一行、和第一个名字对齐。 |
| `src/painter.rs` | 261 | 画笔：皮肤、装饰、内容槽通过它画东西，它把结果记成图元。和实验室 lab/archive/old-canvas/painter.js 一一对应： |
| `src/paper.rs` | 26 | 纸面：底色 + 底纹（[global] texture），同实验室 lab/archive/old-canvas/paper.js。 |
| `src/path.rs` | 252 | 标准几何：轮廓 = 一串首尾相接的直线段和圆弧。填充和铅笔描边都从同一份轮廓来， |
| `src/pencil.rs` | 268 | 铅笔笔触：把一条标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色， |
| `src/proposal.rs` | 31 | 待确认的新主题在白板上的样子：成员外面一圈淡虚线（主题 [frame.proposal]）。 |
| `src/route.rs` | 185 | 连线怎么走（规则，不画）：横平竖直的折线，圆角在画的时候加（edge.rs）。只认矩形，不认节点、关系，嵌套布局、组件里的连线都能用。 |
| `src/sheet.rs` | 142 | 一个凸起或凹下的面（ui-redesign.md「材质系统」、restyle-v3.md 第 2 节）：从下到上环境影、接触影、面、棱； |
| `src/skins/backs.rs` | 27 | 叠放卡组（皮肤 stack）：后面压着两张同样的纸，每张都是整张纸（sheet::paint：影子、面、棱、纸外缘，纸色 fill2）， |
| `src/skins/band.rs` | 64 | 色带页眉：顶部一条 band 高的实心带（fill2，跟着上边圆角），标题反白写在带里（字色取卡片底色）——编辑排版里的栏目条。 |
| `src/skins/gutter.rs` | 52 | 代码卡：左边一条 band 宽的行号栏（fill2 桌面色：纸上挖了个洞看见桌面），分隔线 + 行号，行距和正文一样。 |
| `src/skins/mark.rs` | 18 | 功能记号（[skin.*] mark，kb_theme::Mark）：纸角上一枚贴纸，中间档满屏的卡里一眼认出是问题、想法还是来源。 |
| `src/skins/mod.rs` | 77 | 皮肤的装饰图元（design/visual.md 5.2a）：一种装饰一个文件（实验室 lab/archive/old-canvas/skins/ 不再对齐，见 slots.rs）。 |
| `src/skins/numeral.rs` | 13 | 角标装饰标记：右上角勾选徽章由 `[skin.todo] mark`（`[deco.check]` 贴纸，与灯泡同尺同位）绘制， |
| `src/skins/quote_mark.rs` | 48 | 引号装饰：左上角画一枚大引号（字号 = band，accent 色），把内容区往下让开引号高度； |
| `src/skins/wave.rs` | 203 | 录音卡的波形（design/canvas-objects.md「三种新对象的样子」）：内容区下面一条画的线（[pencil.brush]）描出波形，高 band； |
| `src/slots.rs` | 658 | 内容槽怎么画（design/visual.md 5.2a）：按皮肤的 slots 顺序从上往下排，放不下就截断——先少画几行，再丢掉后面的槽，不报错。 |
| `src/snap.rs` | 114 | 吸附规则（ui-redesign.md「白板编辑规矩」移动、改大小）：吸网格、只拖一张时吸别的卡的边 / 中线、改大小时动的那条边吸网格。 |
| `src/space.rs` | 545 | 嵌套空间（design/space-build.md、design/recursive-expand.md）：快照 → 每个空间的子项、局部 R 树、框的几何、合并连线和纸形。 |
| `src/surface.rs` | 216 | 面的材质纹样（主题 SurfaceStyle：框皮肤 [frame.look.*] 和卡面 [face.*] 共用这一份）：白板的笔槽、黑板和软木的木框、 |
| `src/tree.rs` | 83 | 层级和分支（design/space.md 规则 7）：按实例的空间父级（`instance.parent`）算，不看包含关系—— |
| `src/ui.rs` | 152 | 界面传给白板的临时状态（选中、拖动中的偏移、框选框、正在编辑谁），以及白板回给界面的编辑框位置。 |
| `src/viewport.rs` | 42 | 视口：平移 + 缩放。世界单位 = 100% 缩放下的逻辑像素；屏幕是物理像素。 |
| `src/walk.rs` | 244 | 这一帧画什么（design/recursive-expand.md 第 1 节）：从当前空间出发一次遍历，框里的东西读得出就摊开、一层层往里， |
| `tests/surface.rs` | 29 | 材质纹样在略缩图缩放档的回归测试：验证多尺度八度倍增保留格线纹路且有界。 |

## kb-settings

分层设置：编进程序的默认值在最下面，知识库文件夹里的 `settings.toml` 逐项盖上去。

内部依赖：无

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/atomic.rs` | 19 | 原子写文件：先写同目录的临时文件并落盘，再改名盖上去。读的人看到的要么是旧的、要么是新的； |
| `src/lib.rs` | 148 | 分层设置：编进程序的默认值在最下面，知识库文件夹里的 `settings.toml` 逐项盖上去。 |
| `tests/set.rs` | 29 | 设置的写：原子写后读回来一致；文件不存在才当没有，读不了是错（B-S23）。 |

## kb-store

Markdown 读写、SQLite、单一写入线程、操作日志、重建索引（plan.md 2.1）。

内部依赖：kb-domain、kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `examples/bench.rs` | 68 | 十万节点基准（不是测试）：生成十万张卡、二十万条关系，量批量写入、打开（含增量索引）、全文搜索、库文件大小。 |
| `examples/kill_drill.rs` | 210 | 强杀演练（P8 包 ②）：反复让子进程对同一个库连续写（建、改、移、连、删、撤销）， |
| `src/attach_index.rs` | 115 | 附件文字进检索（design/inbox.md 5.6）：卡引用的 `files/` 名字 → `extract_file` 里那个名字现在的内容哈希 → `extract` 表的文字 → `fts_file`（一页一行）。 |
| `src/backup.rs` | 133 | 手动备份和从备份恢复（docs/design/data.md「备份和恢复」）。一个 zip 装下恢复整个库要的一切： |
| `src/board_state.rs` | 32 | 从 SQLite 读组件、笔迹和线的弯法（写在 persist.rs；design/data.md 3.3 `component`、`stroke` 表）。 |
| `src/chat_state.rs` | 53 | 从 SQLite 读会话、消息、内容块（chat-ai.md；写在 persist.rs）。和笔记不同，它们只存在库里，没有 Markdown。 |
| `src/concept.rs` | 65 | 概念表 concept（隐藏联系，design/organize.md「数据和主人」）：一条概念一行，slot 从 0 数。 |
| `src/core.rs` | 670 | 写入核心（design/commands.md）：独占 SQLite 写连接和 Markdown 写入，单线程使用。 |
| `src/core/external.rs` | 195 | 外部修改（commands.md 4.2 末段）：用户在别的编辑器里改、建、删、改名了 notes/ 下的文件。 |
| `src/core/write.rs` | 61 | 把一次操作里改后的笔记写成 Markdown 文件（core.rs 第 4 步的写文件部分）。 |
| `src/embedding.rs` | 48 | 向量表 embedding：每个块一行，向量存成小端 f32 的 blob。派生表：丢了从笔记重算。 |
| `src/err.rs` | 38 | 把底层错误（SQLite、文件）统一成 kb_domain::StoreError。 |
| `src/excerpt_index.rs` | 30 | 摘录索引 excerpt_index（design/reading.md 第 3 节）：书上画标记时按书查"这本书摘过哪些位置"。 |
| `src/extract.rs` | 47 | 取出的文字 extract（design/inbox.md 5.5）：一份文件（内容哈希）一页一行，lines 是每行框的 JSON； |
| `src/feed.rs` | 41 | 快照的发布处（plan.md 4.3）：最新快照放在 ArcSwap 里，读的人不等锁； |
| `src/filename.rs` | 66 | 笔记文件名 = 标题（plan.md 3.2）：字符换法归 `kb_domain::note::file_stem`，这里管重名加后缀。 |
| `src/files.rs` | 84 | 往 `files/` 放文件（`Store::import_file` 的实现，design/canvas-objects.md「数据」、inbox.md 5.2）： |
| `src/gist.rs` | 23 | 要点表 gist（design/tokens.md 第 6 节）：每张卡一行一句话，只给 AI 看。 |
| `src/index.rs` | 137 | 从笔记解析出的索引：node_index、edge_index、fts（附件文字的 attach_index、fts_file 在 attach_index.rs）。可清空重建。 |
| `src/lib.rs` | 49 | Markdown 读写、SQLite、单一写入线程、操作日志、重建索引（plan.md 2.1）。 |
| `src/maintain.rs` | 41 | 定期维护：操作日志归档、WAL checkpoint、关库前的 VACUUM。都由写入线程在空闲时调用， |
| `src/map_state.rs` | 72 | 每张地图的镜头、最后到访、排序（design/map.md 第 9、11 节）。 |
| `src/md.rs` | 234 | Markdown 文件和 `Note` 互转（design/data.md 3.2）。格式固定，写出再读入、再写出，字节不变。 |
| `src/md_props.rs` | 13 | frontmatter 里的属性（design/properties.md）：字段怎么切归 `kb_domain::frontmatter::fields`（导入也用它）， |
| `src/md_relation.rs` | 125 | frontmatter `relations` 里的一行（design/data.md 3.2）和 `Relation` 互转。 |
| `src/members.rs` | 34 | "哪些文件属于一个库"的唯一定义：备份和挪库都问这里。 |
| `src/names.rs` | 84 | 笔记的名字簿：id、文件路径、标题互相查，以及双链 `[[x]]` 指向谁。 |
| `src/op_log.rs` | 183 | `op_log` 表的读写：操作日志（plan.md 3.3、4.2）。 |
| `src/owner.rs` | 25 | 库的主人锁：同一时刻只有一个进程拥有一个知识库（docs/decisions.md 2026-11-26「一个库一个主人」）。 |
| `src/persist.rs` | 114 | 一条 Change 写进 SQLite（core.rs 第 3 步）：所有权威表的写入只在这一处。 |
| `src/problems.rs` | 24 | 存储层碰到、但不该挡住使用的问题（读不了的笔记文件、被隔离的写入）：写入线程记下，界面安静地读出来显示。 |
| `src/reading.rs` | 18 | 读到哪 reading（design/reading.md 第 3 节）：一本书一行，position 是页码或 CFI 的文本。 |
| `src/recall_state.rs` | 23 | 从 SQLite 读复习记录（design/recall.md；写在 persist.rs）。一次复习一行，整条存成 JSON；和会话一样只在库里，没有 Markdown。 |
| `src/recover.rs` | 123 | 打开数据库：文件坏了或丢了就从 Markdown 重建（design/data.md「损坏和丢失」）。 |
| `src/schema.rs` | 146 | SQLite 表（design/data.md）。新表只是一句 CREATE。 |
| `src/settings.rs` | 29 | 存储层设置：默认值在 `assets/store/defaults.toml`，知识库文件夹里的 `settings.toml` 的 `[store]` 逐项覆盖（kb-settings）。 |
| `src/short_id.rs` | 26 | 短编号表 short_id（design/tokens.md 第 4 节）：全库一张，同一个 id 永远是同一个号。 |
| `src/sql_state.rs` | 39 | 从 SQLite 读实例和区域（plan.md 3.3；写在 persist.rs）。笔记不在这里：它们的唯一存放处是 Markdown 文件。 |
| `src/txn.rs` | 18 | 事务包装（Core 和定期维护共用）：在一个事务里做 `f`；出错回滚。IMMEDIATE：一开始就拿写锁， |
| `src/updated_index.rs` | 56 | 卡的 `updated` 键（design/properties.md「卡本身的键」）：卡 → 最后一次改它的操作的版本号。 |
| `src/usage.rs` | 55 | 模型用量表 ai_usage（design/tokens.md 第 7 节）：写在写入线程上（`Core::add_usage`），读走只读连接（`Vault::usage`）。 |
| `src/vault.rs` | 433 | 对外的存储：一个写入线程 + 一条只读连接 + 快照（architecture.md 第 3 节）。 |
| `src/watch.rs` | 18 | 监听 notes/：把动静报给 `on_change`。只管报，合并突发事件、认出哪些是自己写的，都在写入线程那边做。 |
| `tests/archive.rs` | 124 | 操作日志归档和中文全文检索。 |
| `tests/attach.rs` | 93 | attach（design/canvas-objects.md「交互」）：复制文件 → 建笔记 → 摆实例是一次撤销；撤销不删 files/ 里的文件； |
| `tests/attach_text.rs` | 67 | 附件文字进检索（design/inbox.md 5.6）：取完字后引用它的卡搜得到、带文件和页；附件比卡后到、被原地替换也接得上； |
| `tests/backup.rs` | 115 | 备份往返：库里有一张卡、一条复习记录、一个阅读位置 → 备份 → 恢复到别的文件夹 → 打开 → 笔记、复习状态、阅读位置都一样； |
| `tests/case_rename.rs` | 45 | 只改大小写的改名：大小写不敏感的磁盘上新旧路径是同一个文件，不能当成两个文件处理（删旧或当副本）。 |
| `tests/common/mod.rs` | 58 | 两个存储测试共用的小工具。 |
| `tests/crash.rs` | 66 | 崩溃恢复（plan.md 第 10 节）：在写入流程的每一步之间中断，重启后 pending 操作被重做， |
| `tests/excerpt.rs` | 89 | 摘录（design/reading.md 第 3 节）：Markdown ↔ 索引重建结果一致；`excerpt` 一次撤销；旧库升级后表补齐、索引重新填好。 |
| `tests/external.rs` | 107 | 外部修改（commands.md 4.2）：别的编辑器改、改名、删文件，软件跟上，进操作日志，自己的写入被忽略。 |
| `tests/extract.rs` | 43 | 取出的文字 extract（design/inbox.md 5.5）：写进去重开还在、派生表升级不丢；往 files/ 放文件时通知取文字排队。 |
| `tests/layer.rs` | 88 | 层次 z（design/map.md R5、第 11 节）：老库打开 z 为空、move 的 top / bottom 和撤销、重开库还在。 |
| `tests/map.rs` | 151 | M9 多张地图（design/map.md 第 9 节）：`map` 命令移出（带 M4 传送门）/收回/新建/撤销、`map_state` 持久化、`keep` 与 `excerpt` 上架子框。 |
| `tests/recover.rs` | 87 | 数据库损坏或丢失：打开时识别、坏文件改名留着、从 Markdown 重建，并告诉调用方丢了什么。 |
| `tests/replay.rs` | 172 | 历史回放（design/data.md 3.4）：倒放后的白板必须和当时记下的逐项相等；100 条操作、2000 节点半秒内算出。 |
| `tests/roundtrip.rs` | 206 | 数据往返（plan.md 第 10 节）：写入 → 清空索引 → 重建 → 逐项相等；Markdown 写出再读入，字节不变。 |
| `tests/safe_names.rs` | 139 | 文件名安全与写入保护：非法标题不会把库锁死；读不了的文件不会被盖掉或删掉；补不完的 pending 被隔离而不是挡住打开。 |
| `tests/short_id.rs` | 29 | 短编号：同一个 id 永远同一个号；重开库号码不变；号码不复用；换算来回一致（design/tokens.md 第 4 节）。 |
| `tests/updated.rs` | 83 | 卡的 `updated` 键：改动让它前进、按它排序；派生表丢了重开后值一样；撤销是一条新操作，所以撤销也让它前进。 |

## kb-text

排版和编辑状态（architecture.md 第 6 节）：parley 只在这里。kb-render 用 `Typesetter` 排好字形再画，

内部依赖：无

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/field.rs` | 135 | 编辑中的一段字：光标、选区、输入法组字的范围，和它此刻的排版（parley 的 Selection 直接在排版上走）。 |
| `src/fonts.rs` | 38 | 程序自带的字体：编进程序，注册到 parley 的字体库里，主题里按名字（"PB Kai"）就能用。 |
| `src/lib.rs` | 11 | 排版和编辑状态（architecture.md 第 6 节）：parley 只在这里。kb-render 用 `Typesetter` 排好字形再画， |
| `src/typeset.rs` | 249 | 一段字怎么排：字体、字号、字重、行高、折行宽、对齐，加上几段行内样式（加粗、斜体、下划线）。 |

## kb-theme

主题：读主题文件，分层合并，算出最终样式（design/visual.md 5.1、5.2）。

内部依赖：kb-settings

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/ai_demo.rs` | 20 | [ai_demo]：AI 演示板画面上的数（design/ai-demo.md「镜头跟随」「指点」，样张 lab/ai-demo.html 的 --ai-*）。 |
| `src/chat.rs` | 22 | [ui.chat_width]：聊天面板能拖到多宽（逻辑像素）和内边缘那条能抓的缝有多粗。 |
| `src/color.rs` | 175 | 颜色的写法（restyle-v3.md 1.1、1.6）： |
| `src/doodle.rs` | 88 | 线描小图标（主题 [doodle.<名>]）：24 网格的 SVG 路径，分五层—— |
| `src/edit.rs` | 70 | [edit]：白板编辑手势的数（ui-redesign.md「白板编辑规矩」；样张 v3-edit.js 的 ED）。 |
| `src/field.rs` | 83 | 样式字段的两个通用操作，所有样式结构都靠它们，字段只在 style.rs 里列一次： |
| `src/ink.rs` | 219 | [stroke]、[brush.<名>]、[deco.<名>]：手绘的样子和手感（design/ink.md）。笔迹粗细是世界单位，跟着白板缩放（矢量）； |
| `src/lib.rs` | 51 | 主题：读主题文件，分层合并，算出最终样式（design/visual.md 5.1、5.2）。 |
| `src/load.rs` | 303 | 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。 |
| `src/matrix.rs` | 12 | 四象限的字：轴两头的四个词和它们比普通小字大几成（kb-scene components/view/matrix.rs）。 |
| `src/me.rs` | 49 | [ui.me]：个人页的版面数（design/ui-redesign.md「个人页规矩」，样张 v3-me.js 的 ME）。 |
| `src/oklab.rs` | 110 | sRGB ↔ OKLab / OKLCH 的换算，公式照 CSS Color 4（Björn Ottosson 的矩阵）。 |
| `src/page.rs` | 210 | [ui.page]、[ui.page_text]、[ui.page_print]、[ui.page_edit]：编辑页的版面、字、照片、编辑（design/editor.md「编辑页」「主题段」）； |
| `src/patch_text.rs` | 59 | 浮条对样式覆盖文本的改法（区域、实例的 `style`，主题 NodePatch 的 TOML）：只动自己的键，别的键原样留下。 |
| `src/read.rs` | 110 | [ui.read]：书架和阅读页的版面数、书上标记（design/ui-redesign.md「阅读规矩」，样张 v3-read.js 的 SH / RD）。 |
| `src/recall.rs` | 122 | [recall.*]：闪卡复习页的版面和动作的数（design/ui-redesign.md「闪卡规矩」复习那几行，样张 v3-cards.js 的 FC）。 |
| `src/region.rs` | 92 | 区域色：一个色源，一个推导函数（restyle-v3.md 1.6、ui-redesign.md「材质系统」）。 |
| `src/search.rs` | 11 | [ui.search_at]：搜索面板摆在哪。面板、输入行、行的样子是普通部件（[ui.search*]）；离窗口顶是窗口高的几分之几， |
| `src/style.rs` | 458 | 节点样式的字段表。加一个外观字段只改这里（design/visual.md 5.6）： |
| `src/theme.rs` | 322 | 主题的结构和"算出最终样式"（design/visual.md）。 |
| `src/theme/edge.rs` | 150 | 关系线（[edge]）、树的版面和树角色。 |
| `src/theme/frame.rs` | 188 | 区域框（[frame]）的结构：线、阴影、页签、封面、照片。 |
| `src/theme/motion.rs` | 79 | [motion]：弹簧、过渡和缓动。 |
| `src/theme/pencil.rs` | 63 | [pencil]：手绘笔触。 |
| `src/theme/rules.rs` | 171 | 各小块规则：波形、浮条、工具条名、镜头、地图、全局、视图、LOD。 |
| `src/theme/skin.rs` | 165 | 卡片皮肤（[skin.*]）、功能（[kind.*]）和零件名、细节级别。 |
| `src/theme/ui.rs` | 43 | [ui.*]：控件样式表，和按名取出的 `Look`。 |
| `src/type_rule.rs` | 27 | 字的规矩（restyle-v3.md 1.4）：字距按字号取档。汉字小字要松、大字要紧。 |
| `src/untitled.rs` | 24 | 标题显示的唯一规则（主人 2026-11-26）：标题是空的（新建的卡没写标题），哪里显示标题都写 `[global.untitled]` 的字、 |
| `src/watch.rs` | 24 | 热重载的"看文件"：后台线程定时比较修改时间，变了就回调（plan.md 5.5）。 |
| `src/week.rs` | 30 | [week]：周历（连带月、日视图和时间线）的数（ui-redesign.md「日程规矩」周历、拖事件；样张 v3-plan.js 的 PL）。 |
| `src/window.rs` | 44 | [ui.window]：浮动小窗（design/map.md 第 7 节，kb-app float_window.rs）的尺寸、比例、留白、抓手和蒙层。 |
| `tests/merge.rs` | 57 | 主题合并：用户层盖内置层、token 替换；token 成环报错不崩。 |

## kb-tutorial

教程库生成器（design/tutorial.md），`kb <空文件夹> tutorial` 和程序第一次打开都调它这一份。内容全在 assets/tutorial/tutorial.toml，

内部依赖：kb-domain、kb-command

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/lib.rs` | 224 | 教程库生成器（design/tutorial.md），`kb <空文件夹> tutorial` 和程序第一次打开都调它这一份。内容全在 assets/tutorial/tutorial.toml， |

## kb-ui

自绘控件（architecture.md 第 2、4 节）：taffy 排版 + 命中检测 + 状态 → DrawList。

内部依赖：kb-theme、kb-motion、kb-scene、kb-text

| 文件 | 行数 | 说明 |
|---|---|---|
| `examples/gallery.rs` | 146 | 离屏示例：把所有控件的所有状态画成一张 PNG（shots/ui/），不开窗口。检查控件的样子用。 |
| `src/breath.rs` | 16 | 慢慢明暗：在跑的东西（整理钮的星芒）用，全程序只有这一份。靠 kb-motion 的过渡来回走：每过半个周期把目标在 0 和 1 之间翻一下， |
| `src/cursor.rs` | 36 | 鼠标指针该是什么样：控件命中时顺手报一个，整帧只留一个交给调用方（`Output::cursor`），窗口里只在一处设指针（kb-app cursor.rs）。 |
| `src/event.rs` | 17 | 控件告诉调用方"发生了什么"。控件的值（开关开没开、滑块在哪、选中哪一行）由调用方持有， |
| `src/flow.rs` | 79 | 自己断行：一串带记号的文字（普通 / 粗体 / 代码）按宽度排成几行，每行几段同记号的文字。 |
| `src/geom.rs` | 58 | 矩形的几个小运算。矩形是 [x0, y0, x1, y1]，屏幕物理像素。 |
| `src/hits.rs` | 51 | 命中表：一帧里各层登记自己盖住的矩形；指针落在哪里，就归登记了那一点的最上面一层（`top`），只有那一层的控件响应指针。 |
| `src/icon.rs` | 194 | 图标：每个图标是主题 [doodle.<名>] 里的一枚线描小图标，和卡片同一个画法（kb-scene doodle：干净墨线，圆头圆角）；颜色跟着文字走，大小和线宽取主题 [ui.icon]（线宽是屏上像素，不随图标大小变）。 |
| `src/id.rs` | 22 | 控件的稳定标识：同时是命中、焦点、过渡状态表的 key（design/visual.md）。 |
| `src/input.rs` | 38 | kb-ui 自己的输入事件。kb-ui 不碰 winit，由 kb-app 每帧转换后传进来。坐标是屏幕物理像素。 |
| `src/layout.rs` | 66 | 排版：一行或一列，每项固定长度或按比例分剩余空间。用 taffy 的 flexbox 算， |
| `src/lib.rs` | 48 | 自绘控件（architecture.md 第 2、4 节）：taffy 排版 + 命中检测 + 状态 → DrawList。 |
| `src/markdown.rs` | 124 | 聊天里的 Markdown：把块模型（kb_domain::markdown，经 kb_scene 转出）映射成聊天能排的段落。 |
| `src/measure.rs` | 14 | 量字的取整规则（唯一一份）：控件按字宽定自己的宽，字宽 × dpr 向上取整再多 1 个像素。 |
| `src/paint.rs` | 148 | 画法：一块样式 → 两层落影、面（棱、凹槽）、边框、键盘焦点圈；文字和图标。主题里的尺寸是逻辑像素，这里统一乘 dpr。 |
| `src/parts.rs` | 73 | 部件名登记：界面里每个 `[ui.<部件>]` 段的名字，一个都不能多、不能少。部件名在代码里是字符串（有的是拼出来的： |
| `src/pop.rs` | 99 | 弹层的出现和消失，全程序只有这一份：打开时淡入、从略小放到原大；关掉时调用方什么都不用留， |
| `src/state.rs` | 79 | 跨帧要记住的东西：谁按着、谁有焦点、弹出的菜单、滚动位置、面板收起、过渡状态表、命中表、合好的部件样式。 |
| `src/ui.rs` | 273 | 一帧的界面：立即模式。调用方每帧一个 Ui：Ui::new → 按层从下往上摆控件（`layer`）→ finish，拿到 DrawList 和事件。 |
| `src/widgets/button.rs` | 68 | 按钮：可带图标；有图标时图标 + 文字成一组整体居中，没有图标文字居中。外观默认取部件 button（胶囊钮），也可以换成别的部件： |
| `src/widgets/capsule.rs` | 208 | 选项胶囊（浮条第二级的卡面、边框、标题装饰、字号、区域样式，ui-redesign.md「白板编辑规矩」浮条）：一枚写着样字的小胶囊， |
| `src/widgets/chat_list.rs` | 573 | 聊天消息列表：用户的话是靠右的气泡，AI 的文字直接排（Markdown：段落、列表、粗体、行内代码）， |
| `src/widgets/check.rs` | 18 | 勾选：淡墨细框的小方块（部件 check），勾上变成墨块（check_selected），中间一个勾（颜色取 title， |
| `src/widgets/chips.rs` | 153 | 小片：选中的卡 / 框在聊天里的样子（design/ai-demo.md「AI 读选中」）。一枚小片 = 缩影 + 标题（+ ×）；一排小片自动换行， |
| `src/widgets/demo_strip.rs` | 104 | 聊天里的演示条（design/ai-demo.md「步骤片」）：一轮里一块板一条。上一行星芒 + 板名（点它 = 重新打开这块板）， |
| `src/widgets/divider.rs` | 15 | 分隔线：宽大于高画横线，否则画竖线，穿过矩形正中。 |
| `src/widgets/drop_trigger.rs` | 43 | 下拉触发器，全程序只有这一份，两种皮： |
| `src/widgets/glyph.rs` | 36 | 手绘工具条的弹出块用的几种按钮：画笔样条（调用方按配方画好的图元）、色点（一个实心圆）。 |
| `src/widgets/grip.rs` | 39 | 抓手：一条看不见的缝，在上面按下往左右拖（改面板宽），双击回默认。不画东西（记号由调用方画）；调用方按 `Grip` 改自己的宽（指针的左右箭头这里报）。 |
| `src/widgets/hit.rs` | 24 | 画面归调用方的点按块（抽屉面、卡、色点、白板托盘的把手）：命中、点击、指针、悬停过渡和别的控件同一套， |
| `src/widgets/icon_button.rs` | 36 | 图标按钮：只有图标。外观默认取部件 icon_button（平放的导航、工具钮），也可以换成别的部件： |
| `src/widgets/link_preview.rs` | 71 | 标题自动链接点开后浮出的卡片预览：一块小面板，标题一行（可点：去白板上找这张卡），下面是正文开头几行。 |
| `src/widgets/list.rs` | 38 | 列表：可滚动，虚拟化——只为看得见的行出图元，几万行也一样快。选中行由调用方持有，点行发 Picked。 |
| `src/widgets/menu.rs` | 53 | 菜单：触发器（显示当前项，`drop_trigger`）+ 弹出列表。弹出的是一个弹出层（`popup`，淡入）：只有菜单自己响应指针； |
| `src/widgets/mod.rs` | 34 | 控件，每种一个文件；都是 Ui 的方法（立即模式：每帧调用一次，事件进 Ui 的输出）。 |
| `src/widgets/navbar.rs` | 96 | 顶部导航（design/ui-redesign.md「导航和对话栏」）：一条浮着的胶囊居中，里面一排页面（图标 + 名字，当前项浅底平放、图标带色）； |
| `src/widgets/palette.rs` | 185 | 调色板：一格格色块排成网格（调用方给颜色和列数），下面一排最近用过的颜色，再下面一块自选色： |
| `src/widgets/panel.rs` | 24 | 贴在窗口左边、可以收起的浮动面板（聊天栏）：收起 / 展开时宽度走 kb-motion，内容按展开时的位置摆， |
| `src/widgets/path.rs` | 39 | 路径（沉浸页纸外左上，design/ui-redesign.md「编辑页规矩」）：几段名字从左往右，段间一枚小箭头，最后一段字深一档； |
| `src/widgets/rail.rs` | 106 | 页的滚动位置条（编辑页、聚焦看）：纸右沿里一条细槽，槽上一块滑块（定长的位置记号，位置 = 滚动量）， |
| `src/widgets/scroll.rs` | 69 | 竖着滚的一块：内容比框高时，指针在框里滚轮就上下走，滚到哪记在 UiState（按 id），画出来的裁到框里， |
| `src/widgets/search_row.rs` | 62 | 搜索结果的一条：行首内嵌色小块（里面一枚种类图标）+ 标题 + 一行摘要。命中的字只加重（标题），摘要里再加下划线； |
| `src/widgets/segmented.rs` | 41 | 分段：一条凹下去的槽（部件 segmented：托盘色 + well）等分成几档，当前档凸起（segmented_item 平放， |
| `src/widgets/slider.rs` | 30 | 滑杆：一条横着的浅槽（部件 slider，size[1] 是槽高，槽在 rect 里竖着居中），槽里左边一段墨色（slider_fill）， |
| `src/widgets/star_chip.rs` | 56 | 星芒片（design/ai-demo.md「目标白板」）：输入框上方那一排最前面的一枚，星芒 + 目标白板的短名。没选目标时安静（`[ui.chat_target]`）， |
| `src/widgets/status_pop.rs` | 60 | 状态小面板：一块贴着触发钮的小纸条（菜单的纸和行：主题 [ui.menu]、[ui.menu_item]），上面是一行淡字头、几行字、可选一颗底部按钮。 |
| `src/widgets/suggest_strip.rs` | 111 | AI 出的待收闪卡：一组小纸条（`chat_ref`），每条左边卡图标 + 问题，右边两枚图标钮（✕ 不要、✓ 收下，悬停出名）； |
| `src/widgets/surface.rs` | 56 | 不可点的静态块：一块底（某个部件的样子），或一行字（某个部件的 title 样式）。 |
| `src/widgets/tag.rs` | 71 | 两种小签：悬停名字签（不可点；指针停在一颗钮上一会儿，钮上方出它的名字；按下就收）和角上的数字签（一枚小胶囊，可点）。 |
| `src/widgets/tile.rs` | 29 | 样张块（设置页的字体、桌面、画笔，ui-redesign.md「设置规矩」）：平放时一块淡底，当前那块拿起来（部件 `<part>_selected`：卡面 + e1 + 上浮）。 |
| `src/widgets/toggle.rs` | 28 | 拨钮：凹下去的槽（部件 toggle，开时 toggle_selected 换成墨色）里一颗凸起的纸头（toggle_knob）。 |
| `src/widgets/tree_row.rs` | 70 | 树形选择弹层的行，和"点开选一项"的钮。行左对齐：缩进、折叠箭头位（没有子项也留着，名字才对得齐）、 |
| `tests/interact.rs` | 50 | 点击的状态机：按下和松开都在同一个控件上才算点击；菜单收起的那一帧也挡住下面的控件（命中表，#21）。 |
| `tests/place.rs` | 17 | 浮层摆位 `geom::place`：先放锚点右下，放不下翻到另一侧，再夹进区域；下拉菜单的锚点写法。 |
