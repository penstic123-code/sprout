# 聊天和 AI

- 消息是有序内容块：`TextBlock`、`CanvasRef { canvas_id, rev }`、`ComponentRef { component_id, rev, kind }`（旧库里的 `progress_ref` 照样读，当作进度）。新块类型以后加在 `kb-domain/src/block.rs`。已有：Text、CanvasRef、ToolUse、ToolResult、Thinking（模型的思考块要原样回传）、Proposal（整理留下的待确认，不发给模型）、Organized（整理结果小卡，不发给模型）。
- `Context { text }`：用户发话时附在消息最前面的白板概要，只给模型看，界面不画；provider 当作文字块发出去。第一次、换了白板、上次的完整概要已不在请求里时，以「白板（完整）」开头；其余只发变化，以「白板变化」开头，每行 `+ ` 新增、`- ` 去掉；没变化不附。
- `Compact { upto, text }`：长对话的压缩摘要（[tokens.md](tokens.md) 第 2 节），折叠了 seq 不大于 `upto` 的消息，单独存成一条追加的消息（actor ai）。只给模型看，界面不画；provider 当作文字块发出去。
- 会话、消息、内容块存 SQLite，走操作日志（命令 `chat_session`、`chat_append`）。消息整条写入，一条消息一条日志；流式增量只在内存里。AI 的工具表默认排除 undo、redo 和这两个命令，排除表在 settings 里。聊天能用 `similar`、`organize`（[organize.md](organize.md)），不能用 `suggest`；整理会话的排除表另有 `organize`。
- AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库的 `settings.toml` 逐项覆盖（kb-settings）；系统提示 `assets/prompts/system.md`。命令的说明在各命令的 schema 里，`assets/prompts/tools.toml` 只放 embed、board_summary 这类非命令工具的说明。密钥在 Windows 凭据管理器（`kb_ai::secret`），`kb key set|clear` 或界面的设置面板管。
- 本机级的键只认默认值和本机级设置文件（环境变量 `KB_MACHINE_SETTINGS` 指的 TOML，测试用它把 CLI 换成假脚本），知识库的 `settings.toml` 写了也不生效（`kb-settings` 的 `VAULT_FORBIDDEN` 一张表）：两个 CLI 的 `command` / `login` / `args`、`[model.claude] base_url`、`[retrieval.bge] base_url`。别人给的库不该让打开它就去跑一个陌生程序，或把密钥发到陌生主机。
- 没有可用连接时聊天不发：说缺了什么，带"去设置"（见「连接」）；软件里没有假模型，`Fake` 只给 `--fake` 和测试。在设置页里选的模型写进知识库 `settings.toml` 的 `[model.claude] model`。
- 每一轮 = 静态系统提示 + 工具表（由命令注册表生成）+ 消息。白板概要不在系统提示里，随用户那句话走（见块清单 `Context`，内容是区域内卡片的 id、标题、关系，以及各组件的 `summary`）。一轮请求带哪些消息只在开头定一次。对话长了在新一轮开始前压缩（`[ai.compact]`）：请求 = 最近一次摘要（并进第一条用户发话）+ 压缩点之后的消息；压缩时留下的旧轮去掉思考块，之后的照常回传。旧消息不删。整理会话只带这次整理的消息。缓存断点：system 最后一块一个显式断点，顶层一个自动断点，TTL 取 `[ai.cache] ttl`。提示里写明优先 `patch` 已有卡片。
- 流式过程中：文字增量追加到当前 `TextBlock`；工具调用以 `actor = ai` 走命令层，结果回给模型；`embed(canvas_id)` 在当前位置插入一个 `CanvasRef`，版本号取当时的最新值。
- 嵌入预览按 `CanvasRef` 的版本在命令线程取 `read_canvas`（b5b9365），取到前只显示卡片底，取到后淡入（`[motion] reveal`）。历史版本的内容不会变，所以预览缓存不会过期。不是最新版时，角上有"当前"小按钮，可以切到最新再切回。
- `update_progress`、`update_relation_board` 成功后（`kb-ai/src/session.rs` 的 `COMPONENT_TOOLS` 一张表，加一种组件加一行），在这条工具调用的位置插入 `ComponentRef { component_id, rev, kind }`（事件 `SessionEvent::Component`）。聊天里画成组件卡（进度卡、关系白板预览），和白板上的组件同一段画法，高度取主题 `[component.<kind>]` 的 size；按版本取：不是最新版就在命令线程取 `read_component`，取到前不画。系统提示写明：讲过最多是 introduced，只有用户自评或答对问题才能到 verified（命令也会拒绝凭 message 推到 verified）。
- 聊天栏的样子（浮动面板、选取、收起）见 [ui-redesign.md](ui-redesign.md)「导航和对话栏」。选取模式的"做成白板""放进收集盒"走命令 `keep`（[commands.md](commands.md) 4.6）：按钮报 `chat::Intent::Keep`，kb-app `intents.rs` 用 `ChatPane::keep_args` 把选中的几轮（一句用户的话 + 到下一句之前的 AI 文字）拼成参数，发 `Request::Keep`，是一次可撤销的操作；完整对话页的入口和样子待主人定，见 restyle-v3.md 第 5 节。
- 版本冲突原样作为工具结果返回，模型重新读再改。

## 连接（2026-12-02）

AI 走哪条路只有一个选择，聊天和每日整理共用：settings.toml `[ai] chat_backend` = `api`（Claude 密钥）/ `claude_code`（本机 Claude Code）/ `codex`（本机 Codex）。

- **设置页**：AI 一节小字"连接"下三行，行名是连接，右边一颗钮写它此刻的样子：有密钥 / 没有密钥、已登录 / 未登录；选中的那颗平纸浮起、前面一个勾（主题 `[ui.settings_conn]`）。点了就选它（`Request::SetBackend`），写进 settings.toml，不用重启，下一句起生效。本机 CLI 没装时那颗换成"去安装"，点了在浏览器里打开官方安装页（`[ai.claude_code] install`、`[ai.codex] install`）。没有说明文字。
- **检测**（`crates/kb-ai/src/connect.rs`，只在本机，不联网、不花额度）：密钥看凭据管理器里有没有（有效与否要等第一轮请求才知道，出错时聊天栏的状态点说"密钥无效"）；CLI 看找不找得到（设置里的路径 → PATH → 官方安装位置：Claude Code 的 `~/.local/bin`、npm 全局的 `%APPDATA%
pm`）以及配套的 kb-mcp；登没登录问 CLI 自己（`claude auth status`、`codex login status`，退出码 0 = 登录了，子命令在设置里 `login`）。问一次要三四秒，所以在后台线程查（启动时、每次点选连接时），回来前当没登录（不确定就不用，不会在查完之前就拿库里的内容发出去）；查完变了就重挑（`Request::Logins` → `Ai::set_logins`）。
- **挑哪条**（`Conns::using`）：只用选的那条，能用才用，绝不退到别的连接（没选过的连接不该收到库里的内容；没选过的用户默认是 api，没密钥就是没有连接，要用本机 CLI 得自己在设置 → AI → 连接里点选）；选的那条用不了时不造聊天（`Ai::say` 回 `Reply::NoModel`，一句话说缺了什么，尾巴是设置图标，不写库、不建会话），定时整理不跑（也不记今天跑过），"现在整理"同样当场说（设置读不了也说原因，不吞掉）。缺的是什么（`Conns::problem`：没有密钥 / 没找到 X / X 未登录 / 正在检查连接 / 本机管道没开）；本机 CLI 的装没装、登没登录、kb-mcp 在不在全在后台查（`kb_ai::logins`），回来前是"正在检查连接"：不当作能用，也不当作没登录，发话只说这一句。本机管道没开成（`kb_bridge::serve` 失败）时两条本机连接都显示问题。聊天（`kb-app/src/ai.rs` `rebuild`）和整理（`ai.info().conns`）读同一个 `Conns`。

## 本机 CLI：Claude Code 和 Codex（2026-11-29 / 2026-12-02）

给没有 API 密钥、本机装了 Claude Code 或 Codex 并自己登录过的人。软件不读、不存、不转发它们的任何登录凭据；只用原版 CLI 的公开命令行，不加任何放开权限的参数。

- **接缝**：CLI 自己跑工具循环，所以不是 `ModelProvider`，而是和 API 工具循环并列的一条（`kb-ai/src/local/`）。两种 CLI 共用这里的一切：找程序、起进程（Windows Job）、读流、取消和总时限、落库、用量、续聊记号；各自只管命令行怎么拼、输出怎么读（`claude_code/`、`codex/`，由 `local::Local` 一张分派表选），输出都先读成同一种 `local::Event`。写用户消息、附白板概要和选中、当场建议、整轮一次撤销（`SessionEvent::Action`）、事件流、消息怎么存，和 API 那条是同一份代码；消息形状和 API 那条一样（工具名去掉服务器前缀），几条路可以在一个会话里换着用。 一轮的进程循环（起进程、读行、取消和时限、没说完就退出时按标准错误最后的话归类）只有 `LocalCli::run` 一处，聊天一轮和不带工具的问答（`text.rs`）都调它。
- **Claude Code 起法**：`claude -p --output-format stream-json --verbose --include-partial-messages --mcp-config <本轮生成> --strict-mcp-config --tools "" --allowedTools mcp__knowledge --setting-sources "" --disable-slash-commands --system-prompt-file <本轮生成> --model <任务的模型> [--resume <id>]`。不用 `--bare`（要密钥）。工作目录是临时目录下固定的空文件夹 `knowledge-engine-claude\cwd`（CLI 按工作目录归档会话）。不续聊的（整理、不带工具的问答）加 `--no-session-persistence`（`claude --help` 有，只在 `-p` 下生效），不在 CLI 的目录里留档，和 Codex 的 `--ephemeral` 同一个意思。
- **Codex 起法**：`codex exec --json --skip-git-repo-check --ignore-user-config --ignore-rules -s read-only -C <空文件夹> -c model_instructions_file='<本轮生成>' [-m <模型>] <[ai.codex] args> -c mcp_servers.knowledge.command=… -c mcp_servers.knowledge.args=[…] -c mcp_servers.knowledge.env={…} -c mcp_servers.knowledge.default_tools_approval_mode='approve' [--ephemeral] [resume <id>] -`。知识库工具和系统提示都是这一次命令行上的覆盖，`--ignore-user-config` 不读也不改用户自己的 `~/.codex/config.toml`（登录照旧用它自己的）。内置能力（终端、联网、插件、记忆……）由 `[ai.codex] args` 一张表关掉，沙箱只读；exec 模式没人点"允许"，所以知识库工具预先放行。模型 `[ai.codex] model`，空 = 随它登录的账号的默认，三种任务共用。值用 TOML 单引号写法：npm 装的 `codex.cmd` 会过一道 cmd。工作目录 `knowledge-engine-codex\cwd`。exec 的 JSON 不分段吐字，一段话说完才整段出来。
- 两种都是：用户的话走标准输入；它能用的只有知识库工具。
- **系统提示**：整个替换，内容 = API 那条路的 `system.md` + `guide.md`，再加 `system-cli.md`。不用追加：CLI 自带的提示讲写代码、读文件，那些工具这里全关了。kb-mcp 带着令牌时不再把指南当 MCP 说明发，所以指南只有一份。
- **写入身份和限制**：软件每轮开一张凭据（`crates/kb-command/src/grant.rs`），令牌经 MCP 配置里的环境变量给 kb-mcp，kb-mcp 随每次调用出示。身份（actor = ai + 聊天会话 id + 模型）、禁用名单（`tools_exclude` + `hold`）、`max_tool_calls` 都在软件这头按令牌定，和软件内 AI 一样；这一轮结束或取消即作废。带令牌的 kb-mcp 从不自己开库。
- **续聊**：回答里存一块 `CliSession { cli, session, since }`（不画，不发给模型接口；旧库的 `claude_session` 照读，当作 Claude Code）。上一轮是同一个 CLI 带着它就续（Claude Code `--resume`，Codex `exec resume`），白板概要按 `since` 之后发过的算变化；上一轮走的是 API 或另一个 CLI、或失败得认不出原因，就开新的（CLI 那边看不到更早的话；坏掉的续聊下一句自己好，不重试）。**CLI 在磁盘上存整份对话**（含它读到的卡片内容）：Claude Code 在 `%USERPROFILE%\.claude\projects\<工作目录名>\<id>.jsonl`，Codex 在 `%USERPROFILE%\.codex\sessions\` 下，由它们自己管理，软件不读不删。Codex 的调用 id 每轮从 item_0 数起，存进消息时每轮加一个不同的前缀，免得续聊后和历史里的重名。
- **停下和出错**：取消、总时限（`[ai.claude_code]` / `[ai.codex] timeout_secs`）都是结束整棵进程树（Windows Job：CLI、它起的 kb-mcp，npm 装的 Codex 还有 cmd、node 两层）。状态：没找到 X、X 未登录、X 额度用完、超时、其他失败（原话），不自动重试；两种 CLI 的说法在 `crates/kb-ai/src/local/stream.rs` 一张词表里归类。用量按 CLI 报的记进 `ai_usage`（Claude Code 每次模型请求一条；Codex 每轮一条合计，输入里命中缓存的部分拆到 cache_read；模型没写时记 CLI 的名字）。
- **这条路上没有**：`embed`（对话里嵌白板）、`demo_step`（演示步骤、星芒钮的"演示板"目标；指定了目标白板时 AI 直接用普通命令在那块上做）；长对话压缩由 CLI 自己做。向量检索、当场建议用的是本机向量，不经任何一条连接，照常可用。
- 命令行验证入口：`kb <库> chat "话" --model claude-code|codex [--session <id>]`。
- AI 新建的正文默认 `status: draft`。
- 每日整理（P7）：一个没有界面的会话，用同一套工具，列出草稿，决定哪些 `SetStatus → confirmed`、连到哪里。整轮是一个 `batch`，可以一次撤销。触发时间写在 `settings.toml`。已做后端（d0daaed）：`kb_ai::organize(engine, provider, settings)`，系统提示 `assets/prompts/organize.md`；没有草稿就不请模型；整理会话的标题固定为"整理"，摘要是这一轮 AI 说的话，待确认的大改动在最后一条消息里（两步和待确认见 [organize.md](organize.md)）；`[organize] time` 默认关，`due(..)` 判断今天该不该跑，上次运行日期在 `.kb/organize-last`，另有 `.kb/organize-rev` 记上次整理完时的快照版本号，整理只看这之后新建或改过的草稿；手动 `kb <库> organize`（`--model claude` 走真模型，`--model claude-code` 走本机 Claude Code）。界面已接（33a5689）：`kb-app/src/organize_timer.rs` 每 30 秒看一次钟，到点在后台线程跑整理（`organize(.., cancel)` 带取消标志，关窗口时置位，整理在当前一步停下，定时器线程被等到退出，知识库有序关闭）；整轮操作经 `Request::Organized` 记成一次撤销动作；"整理"会话在聊天栏的会话列表里（钟面按钮）；设置面板可选整理时间；定时整理按「连接」挑出的那条走（和聊天同一个判断），选的连接用不了才不跑（也不记今天跑过）：`fake-organize` 会真的转正草稿、合并卡，只给 `--fake`、手动 `kb organize` 和测试用，绝不碰真库的定时整理。建议关系写成 `status: suggested`，用户在白板上点确认或拒绝（见 [organize.md](organize.md) 自动连接）。

### 每日整理走本机 CLI（2026-12-01，Codex 2026-12-02）

整理按「连接」里挑出的那条走。入口只有一个：`kb_ai::organize_with(engine, Models, ..)`（`organize(.., routine, hard, ..)` 是 `Models::Api` 的简写）。`Models::Local(Claude Code / Codex)` 时整理里的两类请求这样走，其余逻辑（出发集合、两步顺序、工具排除、调用上限、待确认 hold、整轮一次撤销、只改草稿和建议）一行没变，只换谁来答：

- 带工具的两步（连接、去重/过时/主题）：`Chat::local_with`，就是聊天那条 CLI 工具循环（kb-mcp 回到本进程，凭据由命令层按整理的 `tools_exclude`、`max_tool_calls`、`confirm` 定），系统提示是 `organize.md`；模型按设置里 routine / hard 两种任务。每一轮都新开 CLI 会话，不续昨天或上一步的（`LocalCli.resumable = false`；Codex 还加 `--ephemeral` 不留档），所以提示体量和 API 路一样。
- 不带工具的问答（写概念、判断隐藏联系）：`local::Text`，一个普通 `ModelProvider`，同一套找 CLI / 起进程 / 读流的代码，只是不连 kb-mcp、不给任何工具；一条材料进、一段回复出，用量照记。

整理要求本进程开着本机管道（kb-bridge）：软件里跑的定时整理满足；`kb organize --model claude-code|codex` 自己开管道，和 `kb chat` 一样。

## 标题自动链接（P9 包 ①）

- 聊天栏里 AI 和用户的话，出现已有卡片的标题或 frontmatter `aliases` 同义词，就画成淡淡的链接（文字着色 + 细下划线，主题 `[ui.title_link]`）；点开浮出卡片预览（标题 + 正文开头几行，`[ui.link_preview]`），点预览的标题让白板跳到这张卡（`window.rs` 的 `jump`，不新增命令），点面板外或按 Esc 收起。代码段不链。
- 规则只在 `kb-domain/src/title_link.rs`（纯算法，一个 Aho-Corasick 自动机装下所有标题和别名；`aho-corasick` 钉在根 `Cargo.toml`）：最左最长、不重叠；中文按字匹配，全 ASCII 的标题前后必须不是字母数字，不分大小写；太短的不链（中文短于 `[link] min_chars`、纯 ASCII 短于 `min_latin`，`assets/link/defaults.toml`，知识库 `settings.toml` 覆盖；卡面和编辑页的自动链接、反链用同一份规则，见 data.md「自动链接和反链」）；已合并 / 取代的卡不链；同一个字符串属于几张卡就不链（同双链"同名不解析"）；`find(文字, skip)` 的 skip 是文字所属的卡，不链自己。
- 一万个标题下匹配一段 435 字节的正文约 0.002 ms（debug 构建的测试里量，退出标准是 ≤ 1 ms）。自动机按快照里（id、标题、别名、是否退役）的指纹重建，拖动卡片、改正文不重建（`TitleLinks::refresh`，白板缓存 `Mentions::build` 和 `kb-app/src/chat/links.rs` 共用这一处）。
- 分工：规则在 kb-domain；kb-ui 只认"文字里哪几段是链接、点了第几个"（`Links`、`Mark::Link`、`link_preview`），不认识卡片；接线在 `kb-app/src/chat/links.rs`。`aliases` 是 `Node` 的字段，frontmatter 写 `aliases: ["甲", "乙"]`（手写 `[甲, 乙]` 也读）。
- 整理结果小卡（W8-A）：每日整理有改动时，在最后一条消息里随待确认写一块 `Block::Organized { ops, added, linked, cards }`：整轮立即执行的操作 id、新增几张（草稿转正）、关联几条（新提议的关系）、动过的卡（节点 id）。"整理"会话里显示成一条小纸条（`[ui.chat_ref]`）"新增 N · 关联 M"，右边一枚撤销图标（悬停名「撤销」）：点图标把 `ops` 交给 `Request::Revert` 整轮撤回，图标变灰；点条展开，下面一行一张动过的卡，点某行跳到那张卡（`Intent::Jump`）。整理跑完时若正开着"整理"会话，聊天栏自己重开它（`ChatPane::reload`），小卡就出来。撤没撤以操作日志为准：打开会话时命令线程查小卡的操作是否都不再是 Done（`Ai::undone`，随 `Reply::Opened` 的 `undone` 送来），是就图标灰着；点撤销后聊天栏重开会话读回。展开的行只列还在的卡，已删的不列（数字仍是那一轮的记录）。截图 `--shots chat`：`chat-organize-result-*`。
- AI 的 `propose_card` 调用画成待收卡小纸条组（W9-D，`Entry::Suggest`）：每张两枚图标钮收下 / 不要，多于一张有「全部收下」；状态从快照现算，点钮走 `batch` 命令可撤销。样子和闪卡页的待收清单同一份，详见 [recall.md](recall.md)「AI 出的卡」。
- 白板上卡片正文里的链接还没做：卡片正文由渲染器整段排版，没有逐段的文字图元，要先在 kb-scene 里自己断行；等白板外观和裁剪两个分支合入后再做。
- 截图：`kb-app <库> --shots chat <目录>`（图在 `chat/link/`）。
- 聊天栏显示（PX3）：头下一行状态行，右边一颗整理钮，一直在：星芒（`Icon::Spark`），设置里定了每日整理的时刻（`AiInfo.organize`）就在星芒旁写 "HH:MM"；悬停名「现在整理」。点了现在整理（`Request::OrganizeNow`，唯一入口，没有在跑的才起；命令线程每处理完一个请求都看一次钟，`Timer::now` 把截止时刻拨到此刻，所以点了当圈就起，不用叫醒谁；一条能用的连接都没有就不起，全局状态条说选的那条缺了什么（如「没有密钥」「没找到 Codex」），尾巴一枚设置图标（`Tail::Settings`，悬停名「去设置」），点了打开设置页，不静默；`Reply::NoModel`，判断同一份 `ai.info().conns`，见「连接」）。整理钮的四种样子（状态在 `kb-app/src/chat/organize.rs`，进度由 `kb_ai::organize_with` 的 `progress` 回调经 `Request::Push(Reply::Organize)` 推来，不另造事件流）：空闲 = 星芒；在跑 = 星芒慢慢明暗（`Ui::breath`，半程时长 `[motion] breath`、最暗透明度 `[ui.breath]`），点了开小面板（`Ui::status_pop`，菜单的纸和行）：头一行是第几步（① 连接 / ② 去重·过时·主题），下面每类事做了几次（连了 N 条、转正 N 张草稿、摘了 N 张、提了 N 项待确认；数的是整理里带工具的调用，成败以最后的结果为准），底下一颗「停止」（`Request::OrganizeStop`，只置取消标志，当前一步停下，已做的照常记成一次撤销动作；停止也算今天跑过，不会马上又起）；跑完 = 对勾，点了在同一块小面板看结果（转正 N 张草稿 / 连了 N 条 / 待确认 N 项，没改动写「无改动」；前两行点了跳到那张卡（`Intent::Jump`），待确认行点了打开「整理」会话）；失败 = 叉，点开头一行写原因（没有密钥、离线……）。小面板自己从不弹出；收起（点外面、按 Esc、点钮、点了某行）后对勾 / 叉回到星芒。截图 `--shots chat`：`chat-organize-btn-*`。头里的两枚钮（收起、选取）和状态点悬停才出名字（主题 `[toolbar] tags` 里 `chat_*` 键）；上一轮出了问题（没有密钥、密钥无效、离线……）头里多一枚状态点，名字就是问题本身，点了打开设置页。换了一天的第一句话前插日期分隔（`Entry::Day`；消息没存时间，所以只对这次打开期间发的话有）。AI 的 `create` 工具调用画成卡片小条（区域色竖条 + 卡名 + 区域名，`[ui.chat_ref]`），其余工具调用不显示。发送钮是墨色实心圆。卡片小条前面是卡图标，白板名前面是白板图标；根区域在屏上一律写"主地图"（`board_picker::shown`，库里的内部名 main 不外露）。嵌入的白板没有"第 N 版"字样，角上的刷新钮悬停出"看最新"。会话列表只列用户自己的对话，每日整理的系统会话在列表底下单独一颗钮。整理会话里给 AI 的开场提示和卡片表（`ORGANIZE_KICKOFF`、`AGENDA_HEAD` 开头的用户消息）不显示，只显示 AI 的结果。
