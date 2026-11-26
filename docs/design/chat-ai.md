# 聊天和 AI

- 消息是有序内容块：`TextBlock`、`CanvasRef { canvas_id, rev }`、`ComponentRef { component_id, rev, kind }`（旧库里的 `progress_ref` 照样读，当作进度）。新块类型以后加在 `kb-domain/src/block.rs`。已有：Text、CanvasRef、ToolUse、ToolResult、Thinking（模型的思考块要原样回传）、Proposal（整理留下的待确认，不发给模型）。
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
- AI 新建的正文默认 `status: draft`。
- 每日整理（P7）：一个没有界面的会话，用同一套工具，列出草稿，决定哪些 `SetStatus → confirmed`、连到哪里。整轮是一个 `batch`，可以一次撤销。触发时间写在 `settings.toml`。已做后端（d0daaed）：`kb_ai::organize(engine, provider, settings)`，系统提示 `assets/prompts/organize.md`；没有草稿就不请模型；整理会话的标题固定为"整理"，摘要是这一轮 AI 说的话，待确认的大改动在最后一条消息里（两步和待确认见 [organize.md](organize.md)）；`[organize] time` 默认关，`due(..)` 判断今天该不该跑，上次运行日期在 `.kb/organize-last`，另有 `.kb/organize-rev` 记上次整理完时的快照版本号，整理只看这之后新建或改过的草稿；手动 `kb <库> organize`（`--model claude` 走真模型）。界面已接（33a5689）：`kb-app/src/organize_timer.rs` 每 30 秒看一次钟，到点在后台线程跑整理（`organize(.., cancel)` 带取消标志，关窗口时置位，整理在当前一步停下，定时器线程被等到退出，知识库有序关闭）；整轮操作经 `Request::Organized` 记成一次撤销动作；"整理"会话在聊天栏的会话列表里（钟面按钮）；设置面板可选整理时间；没有密钥时用 `fake-organize`。建议关系写成 `status: suggested`，用户在白板上点确认或拒绝（见 [organize.md](organize.md) 自动连接）。

## 标题自动链接（P9 包 ①）

- 聊天栏里 AI 和用户的话，出现已有卡片的标题或 frontmatter `aliases` 同义词，就画成淡淡的链接（文字着色 + 细下划线，主题 `[ui.title_link]`）；点开浮出卡片预览（标题 + 正文开头几行，`[ui.link_preview]`），点预览的标题让白板跳到这张卡（`window.rs` 的 `jump`，不新增命令），点面板外或按 Esc 收起。代码段不链。
- 规则只在 `kb-domain/src/title_link.rs`（纯算法，一个 Aho-Corasick 自动机装下所有标题和别名；`aho-corasick` 钉在根 `Cargo.toml`）：最左最长、不重叠；中文按字匹配，全 ASCII 的标题前后必须不是字母数字，不分大小写；短于 `[link] min_chars`（`assets/link/defaults.toml`，知识库 `settings.toml` 覆盖，默认 2）的不链；已合并 / 取代的卡不链；同一个字符串属于几张卡就不链（同双链"同名不解析"）；`find(文字, skip)` 的 skip 是文字所属的卡，不链自己。
- 一万个标题下匹配一段 435 字节的正文约 0.002 ms（debug 构建的测试里量，退出标准是 ≤ 1 ms）。自动机按快照里（id、标题、别名、是否退役）的指纹重建，拖动卡片、改正文不重建（`kb-app/src/chat/links.rs`）。
- 分工：规则在 kb-domain；kb-ui 只认"文字里哪几段是链接、点了第几个"（`Links`、`Mark::Link`、`link_preview`），不认识卡片；接线在 `kb-app/src/chat/links.rs`。`aliases` 是 `Node` 的字段，frontmatter 写 `aliases: ["甲", "乙"]`（手写 `[甲, 乙]` 也读）。
- 白板上卡片正文里的链接还没做：卡片正文由渲染器整段排版，没有逐段的文字图元，要先在 kb-scene 里自己断行；等白板外观和裁剪两个分支合入后再做。
- 截图：`kb-app <库> --shots chat <目录>`（图在 `chat/link/`）。
- 聊天栏显示（PX3）：头下一行状态行，左边"● N 条待整理"（`ChatPane.inbox_count`，没有数据就不显示）和假模型标记，右边"整理 HH:MM"（`AiInfo.organize`，关了就没有）。换了一天的第一句话前插日期分隔（`Entry::Day`；消息没存时间，所以只对这次打开期间发的话有）。AI 的 `create` 工具调用画成卡片小条（区域色竖条 + 卡名 + 区域名，`[ui.chat_ref]`），其余工具调用不显示。发送钮是墨色实心圆。
