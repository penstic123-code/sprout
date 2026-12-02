# 聊天和 AI

- 消息是有序内容块：`TextBlock`、`CanvasRef { canvas_id, rev }`、`ComponentRef { component_id, rev, kind }`（旧库里的 `progress_ref` 照样读，当作进度）。新块类型以后加在 `kb-domain/src/block.rs`。已有：Text、CanvasRef、ToolUse、ToolResult、Thinking（模型的思考块要原样回传）、Proposal（整理留下的待确认，不发给模型）、Organized（整理结果小卡，不发给模型）。
- `Context { text }`：用户发话时附在消息最前面的白板概要，只给模型看，界面不画；provider 当作文字块发出去。第一次、换了白板、上次的完整概要已不在请求里时，以「白板（完整）」开头；其余只发变化，以「白板变化」开头，每行 `+ ` 新增、`- ` 去掉；没变化不附。
- `Compact { upto, text }`：长对话的压缩摘要（[tokens.md](tokens.md) 第 2 节），折叠了 seq 不大于 `upto` 的消息，单独存成一条追加的消息（actor ai）。只给模型看，界面不画；provider 当作文字块发出去。
- 会话、消息、内容块存 SQLite，走操作日志（命令 `chat_session`、`chat_append`）。消息整条写入，一条消息一条日志；流式增量只在内存里。AI 的工具表默认排除 undo、redo 和这两个命令，排除表在 settings 里。
- AI 设置：默认值在 `assets/prompts/ai-defaults.toml`，知识库的 `settings.toml` 逐项覆盖（kb-settings）；系统提示 `assets/prompts/system.md`。命令的说明在各命令的 schema 里，`assets/prompts/tools.toml` 只放 embed、board_summary 这类非命令工具的说明。密钥在 Windows 凭据管理器（`kb_ai::secret`），`kb key set|clear` 或界面的设置面板管。
- 没有密钥时界面用假模型（不联网），并在聊天栏角上标出"假模型"。在设置页里选的模型写进知识库 `settings.toml` 的 `[model.claude] model`。
- 每一轮 = 静态系统提示 + 工具表（由命令注册表生成）+ 消息。白板概要不在系统提示里，随用户那句话走（见块清单 `Context`，内容是区域内卡片的 id、标题、关系，以及各组件的 `summary`）。一轮请求带哪些消息只在开头定一次。对话长了在新一轮开始前压缩（`[ai.compact]`）：请求 = 最近一次摘要（并进第一条用户发话）+ 压缩点之后的消息；压缩时留下的旧轮去掉思考块，之后的照常回传。旧消息不删。整理会话只带这次整理的消息。缓存断点：system 最后一块一个显式断点，顶层一个自动断点，TTL 取 `[ai.cache] ttl`。提示里写明优先 `patch` 已有卡片。
- 流式过程中：文字增量追加到当前 `TextBlock`；工具调用以 `actor = ai` 走命令层，结果回给模型；`embed(canvas_id)` 在当前位置插入一个 `CanvasRef`，版本号取当时的最新值。
- 嵌入预览按 `CanvasRef` 的版本在命令线程取 `read_canvas`（b5b9365），取到前只显示卡片底，取到后淡入（`[motion] reveal`）。历史版本的内容不会变，所以预览缓存不会过期。不是最新版时，角上有"当前"小按钮，可以切到最新再切回。
- `update_progress`、`update_relation_board` 成功后（`kb-ai/src/session.rs` 的 `COMPONENT_TOOLS` 一张表，加一种组件加一行），在这条工具调用的位置插入 `ComponentRef { component_id, rev, kind }`（事件 `SessionEvent::Component`）。聊天里画成组件卡（进度卡、关系白板预览），和白板上的组件同一段画法，高度取主题 `[component.<kind>]` 的 size；按版本取：不是最新版就在命令线程取 `read_component`，取到前不画。系统提示写明：讲过最多是 introduced，只有用户自评或答对问题才能到 verified（命令也会拒绝凭 message 推到 verified）。
- 聊天栏的样子（浮动面板、选取、收起）见 [ui-redesign.md](ui-redesign.md)「导航和对话栏」。选取模式的"做成白板""放进收集盒"走命令 `keep`（[commands.md](commands.md) 4.6）：按钮报 `chat::Intent::Keep`，kb-app `intents.rs` 用 `ChatPane::keep_args` 把选中的几轮（一句用户的话 + 到下一句之前的 AI 文字）拼成参数，发 `Request::Keep`，是一次可撤销的操作；完整对话页的入口和样子待主人定，见 restyle-v3.md 第 5 节。
- 版本冲突原样作为工具结果返回，模型重新读再改。

## 本机 Claude Code（聊天的另一条路，2026-11-29）

给没有 API 密钥、本机装了 Claude Code 并自己登录过的人（本人自用）。设置页 AI 节"连接"两选一：API 密钥（默认，不自动切换）/ 本机 Claude Code，写进 `[ai] chat_backend`。聊天走它；每日整理没有密钥时也走它（见下「每日整理走本机 Claude Code」）。软件不读、不存、不转发它的任何登录凭据；用原版 CLI 的公开命令行，不用 `--bare`（要密钥），不加任何放开权限的参数。

- **接缝**：CLI 自己跑工具循环，所以不是 `ModelProvider`，而是和 API 工具循环并列的一条（`kb-ai/src/claude_code/`）。写用户消息、附白板概要和选中、当场建议、整轮一次撤销（`SessionEvent::Action`）、事件流、消息怎么存，都是同一份代码；消息形状和 API 那条一样（工具名去掉 `mcp__knowledge__` 前缀），两条路可以在一个会话里换着用。
- **起法**：`claude -p --output-format stream-json --verbose --include-partial-messages --mcp-config <本轮生成> --strict-mcp-config --tools "" --allowedTools mcp__knowledge --setting-sources "" --disable-slash-commands --system-prompt-file <本轮生成> --model <聊天模型> [--resume <id>]`。用户的话走标准输入。工作目录是临时目录下固定的空文件夹 `knowledge-engine-claude\cwd`（CLI 按工作目录归档会话）。它能用的只有知识库工具。
- **系统提示**：整个替换（`--system-prompt-file`），内容 = API 那条路的 `system.md` + `guide.md`，再加 `system-cli.md`。不用追加：CLI 自带的提示讲写代码、读文件，那些工具这里全关了。kb-mcp 带着令牌时不再把指南当 MCP 说明发，所以指南只有一份。
- **写入身份和限制**：软件每轮开一张凭据（`crates/kb-command/src/grant.rs`），令牌经 MCP 配置里的环境变量给 kb-mcp，kb-mcp 随每次调用出示。身份（actor = ai + 聊天会话 id + 模型）、禁用名单（`tools_exclude` + `hold`）、`max_tool_calls` 都在软件这头按令牌定，和软件内 AI 一样；这一轮结束或取消即作废。带令牌的 kb-mcp 从不自己开库。
- **续聊**：回答里存一块 `ClaudeSession { session, since }`（不画，不发给模型接口）。上一轮带着它就 `--resume`，白板概要按 `since` 之后发过的算变化；上一轮走的是 API、或失败得认不出原因，就开新的（CLI 那边看不到更早的话；坏掉的续聊下一句自己好，不重试）。**CLI 在磁盘上存整份对话**（含它读到的卡片内容）：`%USERPROFILE%\.claude\projects\<工作目录名>\<id>.jsonl`，由它自己管理，软件不读不删。
- **停下和出错**：取消、总时限（`[ai.claude_code] timeout_secs`）都是结束整棵进程树（Windows Job：CLI 和它起的 kb-mcp）。状态：没找到 Claude Code、Claude Code 未登录、Claude Code 额度用完、超时、其他失败（原话），不自动重试。用量按每次模型请求记进 `ai_usage`（task = chat）。
- **这条路上没有**：`embed`（对话里嵌白板）、`demo_step`（演示步骤、星芒钮的"演示板"目标；指定了目标白板时 AI 直接用普通命令在那块上做）；长对话压缩由 CLI 自己做。
- 命令行验证入口：`kb <库> chat "话" --model claude-code [--session <id>]`。
- AI 新建的正文默认 `status: draft`。
- 每日整理（P7）：一个没有界面的会话，用同一套工具，列出草稿，决定哪些 `SetStatus → confirmed`、连到哪里。整轮是一个 `batch`，可以一次撤销。触发时间写在 `settings.toml`。已做后端（d0daaed）：`kb_ai::organize(engine, provider, settings)`，系统提示 `assets/prompts/organize.md`；没有草稿就不请模型；整理会话的标题固定为"整理"，摘要是这一轮 AI 说的话，待确认的大改动在最后一条消息里（两步和待确认见 [organize.md](organize.md)）；`[organize] time` 默认关，`due(..)` 判断今天该不该跑，上次运行日期在 `.kb/organize-last`，另有 `.kb/organize-rev` 记上次整理完时的快照版本号，整理只看这之后新建或改过的草稿；手动 `kb <库> organize`（`--model claude` 走真模型，`--model claude-code` 走本机 Claude Code）。界面已接（33a5689）：`kb-app/src/organize_timer.rs` 每 30 秒看一次钟，到点在后台线程跑整理（`organize(.., cancel)` 带取消标志，关窗口时置位，整理在当前一步停下，定时器线程被等到退出，知识库有序关闭）；整轮操作经 `Request::Organized` 记成一次撤销动作；"整理"会话在聊天栏的会话列表里（钟面按钮）；设置面板可选整理时间；定时整理有密钥走接口，没有密钥但本机 Claude Code 可用（找得到 CLI 和 kb-mcp，聊天用的同一个判断）就走它，两样都没有才不跑（也不记今天跑过）：`fake-organize` 会真的转正草稿、合并卡，只给 `--fake`、手动 `kb organize` 和测试用，绝不碰真库的定时整理。建议关系写成 `status: suggested`，用户在白板上点确认或拒绝（见 [organize.md](organize.md) 自动连接）。

### 每日整理走本机 Claude Code（2026-12-01）

入口只有一个：`kb_ai::organize_with(engine, Models, ..)`（`organize(.., routine, hard, ..)` 是 `Models::Api` 的简写）。`Models::ClaudeCode` 时整理里的两类请求这样走，其余逻辑（出发集合、两步顺序、工具排除、调用上限、待确认 hold、整轮一次撤销、只改草稿和建议）一行没变，只换谁来答：

- 带工具的两步（连接、去重/过时/主题）：`Chat::claude_code_with`，就是聊天那条 CLI 工具循环（kb-mcp 回到本进程，凭据由命令层按整理的 `tools_exclude`、`max_tool_calls`、`confirm` 定），系统提示是 `organize.md`；模型按设置里 routine / hard 两种任务。每一轮都新开 CLI 会话，不续昨天或上一步的（`ClaudeCode.resumable = false`），所以提示体量和 API 路一样。
- 不带工具的问答（写概念、判断隐藏联系）：`claude_code::Text`，一个普通 `ModelProvider`，同一套找 CLI / 起进程 / 读流的代码，只是不连 kb-mcp、不给任何工具；一条材料进、一段回复出，用量照记。

整理要求本进程开着本机管道（kb-bridge）：软件里跑的定时整理满足；`kb organize --model claude-code` 自己开管道，和 `kb chat` 一样。

## 标题自动链接（P9 包 ①）

- 聊天栏里 AI 和用户的话，出现已有卡片的标题或 frontmatter `aliases` 同义词，就画成淡淡的链接（文字着色 + 细下划线，主题 `[ui.title_link]`）；点开浮出卡片预览（标题 + 正文开头几行，`[ui.link_preview]`），点预览的标题让白板跳到这张卡（`window.rs` 的 `jump`，不新增命令），点面板外或按 Esc 收起。代码段不链。
- 规则只在 `kb-domain/src/title_link.rs`（纯算法，一个 Aho-Corasick 自动机装下所有标题和别名；`aho-corasick` 钉在根 `Cargo.toml`）：最左最长、不重叠；中文按字匹配，全 ASCII 的标题前后必须不是字母数字，不分大小写；太短的不链（中文短于 `[link] min_chars`、纯 ASCII 短于 `min_latin`，`assets/link/defaults.toml`，知识库 `settings.toml` 覆盖；卡面和编辑页的自动链接、反链用同一份规则，见 data.md「自动链接和反链」）；已合并 / 取代的卡不链；同一个字符串属于几张卡就不链（同双链"同名不解析"）；`find(文字, skip)` 的 skip 是文字所属的卡，不链自己。
- 一万个标题下匹配一段 435 字节的正文约 0.002 ms（debug 构建的测试里量，退出标准是 ≤ 1 ms）。自动机按快照里（id、标题、别名、是否退役）的指纹重建，拖动卡片、改正文不重建（`TitleLinks::refresh`，白板缓存 `Mentions::build` 和 `kb-app/src/chat/links.rs` 共用这一处）。
- 分工：规则在 kb-domain；kb-ui 只认"文字里哪几段是链接、点了第几个"（`Links`、`Mark::Link`、`link_preview`），不认识卡片；接线在 `kb-app/src/chat/links.rs`。`aliases` 是 `Node` 的字段，frontmatter 写 `aliases: ["甲", "乙"]`（手写 `[甲, 乙]` 也读）。
- 整理结果小卡（W8-A）：每日整理有改动时，在最后一条消息里随待确认写一块 `Block::Organized { ops, added, linked, cards }`：整轮立即执行的操作 id、新增几张（草稿转正）、关联几条（新提议的关系）、动过的卡（节点 id）。"整理"会话里显示成一条小纸条（`[ui.chat_ref]`）"新增 N · 关联 M"，右边一枚撤销图标（悬停名「撤销」）：点图标把 `ops` 交给 `Request::Revert` 整轮撤回，图标变灰；点条展开，下面一行一张动过的卡，点某行跳到那张卡（`Intent::Jump`）。整理跑完时若正开着"整理"会话，聊天栏自己重开它（`ChatPane::reload`），小卡就出来。撤没撤以操作日志为准：打开会话时命令线程查小卡的操作是否都不再是 Done（`Ai::undone`，随 `Reply::Opened` 的 `undone` 送来），是就图标灰着；点撤销后聊天栏重开会话读回。展开的行只列还在的卡，已删的不列（数字仍是那一轮的记录）。截图 `--shots chat`：`chat-organize-result-*`。
- AI 的 `propose_card` 调用画成待收卡小纸条组（W9-D，`Entry::Suggest`）：每张两枚图标钮收下 / 不要，多于一张有「全部收下」；状态从快照现算，点钮走 `batch` 命令可撤销。样子和闪卡页的待收清单同一份，详见 [recall.md](recall.md)「AI 出的卡」。
- 白板上卡片正文里的链接还没做：卡片正文由渲染器整段排版，没有逐段的文字图元，要先在 kb-scene 里自己断行；等白板外观和裁剪两个分支合入后再做。
- 截图：`kb-app <库> --shots chat <目录>`（图在 `chat/link/`）。
- 聊天栏显示（PX3）：头下一行状态行，左边假模型标记，右边一颗钮：钟 + "HH:MM"（`AiInfo.organize`，关了就没有），点了现在整理（`Request::OrganizeNow`，不等到点，没有在跑的才起；没密钥也没装 Claude Code 就不起，全局状态条出一句「没有密钥，也没装 Claude Code」，尾巴一枚设置图标（`Tail::Settings`，悬停名「去设置」），点了打开设置页，不静默；`Reply::NoModel`，判断同一处 `organize_timer::backend`）。头里的两枚钮（收起、选取）和状态点悬停才出名字（主题 `[toolbar] tags` 里 `chat_*` 键）；上一轮出了问题（没有密钥、密钥无效、离线……）头里多一枚状态点，名字就是问题本身，点了打开设置页。换了一天的第一句话前插日期分隔（`Entry::Day`；消息没存时间，所以只对这次打开期间发的话有）。AI 的 `create` 工具调用画成卡片小条（区域色竖条 + 卡名 + 区域名，`[ui.chat_ref]`），其余工具调用不显示。发送钮是墨色实心圆。卡片小条前面是卡图标，白板名前面是白板图标；根区域在屏上一律写"主地图"（`board_picker::shown`，库里的内部名 main 不外露）。嵌入的白板没有"第 N 版"字样，角上的刷新钮悬停出"看最新"。会话列表只列用户自己的对话，每日整理的系统会话在列表底下单独一颗钮。整理会话里给 AI 的开场提示和卡片表（`ORGANIZE_KICKOFF`、`AGENDA_HEAD` 开头的用户消息）不显示，只显示 AI 的结果。
