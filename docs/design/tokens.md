# 省 token（施工设计）

要做什么、状态见 [roadmap.md](../roadmap.md) 的「省 token 包」。本页只写怎么做。聊天循环本身见 [chat-ai.md](chat-ai.md)，整理见 [organize.md](organize.md)。

官方依据（2026-11-25 查）：
- 提示缓存：<https://platform.claude.com/docs/en/build-with-claude/prompt-caching>。最多 4 个断点（自动缓存也占一个）；渲染顺序 `tools → system → messages`，前面任何一个字节变了，后面的缓存全失效；Opus 5.5、Sonnet 5.5、Haiku 5.5 最短可缓存前缀 512 token，不够长不报错，只是不缓存；TTL 默认 5 分钟，每读一次免费续期，可选 `"ttl": "1h"`；写入价 1.25×（1 小时档 2×），读取 0.1×，Opus 5.5 和 Sonnet 5.5 读取 0.05×；顶层 `cache_control` 是自动断点，跟着对话往后移；每个断点最多往回找 20 个位置（连续的 tool_use 算一个位置，连续的 tool_result 也算一个）；用量字段 `input_tokens`（最后一个断点之后）、`cache_creation_input_tokens`、`cache_read_input_tokens`。
- 保留思考（preserved thinking）：思考块的签名绑定它前面的整段前缀（system、工具表、之前所有消息）。改写或删掉之前的消息、请求之间重建 system，都会让后面的思考块失效，开了强制检查的账号直接 400。只往后追加、删掉全部思考块，这两种做法安全。出处：模型迁移指南 <https://platform.claude.com/docs/en/about-claude/models/migration-guide>（Opus 5.5 / Sonnet 5.5 各节）。
- 模型和价格：<https://platform.claude.com/docs/en/about-claude/models/overview>。每百万 token 输入 / 输出：Opus 5.5 $4 / $20，Sonnet 5.5 $2 / $10，Haiku 5.5 $0.10 / $0.50。Haiku 5.5 没有服务器端备用模型（`fallbacks`）。缓存按模型分开，换模型就不命中。

## 现状里浪费在哪（读代码得出）

1. `claude.rs` 没有任何 `cache_control`，每次请求都按全价重发工具表、系统提示和历史。一轮工具循环要请求好几次。
2. 白板概要放在 `system` 的第二段（`session.rs` 的 `request`），每次请求都重新生成。AI 自己调工具改了白板，下一次请求的 system 就变了：缓存全失效，而且按保留思考的规则，这一轮里已有的思考块也失效（开了强制检查的账号会被 400，是潜在错误）。
3. 历史是滑动窗口（`history_messages = 40`）。超过 40 条以后，每轮开头都往后挪，前缀每轮都变：缓存不命中，思考块失效，同 2。
4. "整理"会话每天都写进同一个会话，窗口会带上前几天的整理记录，这些对今天没用。
5. 工具结果是 `Value::to_string()`：重复的键名、26 字符的长 id（每个十几 token）、坐标浮点、空字段全都发出去。MCP 那边还是缩进的 `to_string_pretty`。
6. 所有活都用一个模型（默认 Opus 5.5），整理这种例行活也一样。
7. 没解析用量，所以没法量。

## 1. 提示缓存

请求固定排成三段，越靠前越稳定：

| 段 | 内容 | 什么时候变 | 断点 |
|---|---|---|---|
| tools | 命令注册表生成的工具表（`tool_specs` 的顺序固定，serde_json 的对象键有序） | 改代码、改排除表 | — |
| system | 只放静态提示（`system.md` 或 `organize.md`），不再放白板概要 | 改提示文件 | 显式断点 A，放在 system 最后一块 |
| messages | 历史；白板概要随用户那句话走（见下） | 每次请求往后追加 | 顶层自动断点 B |

- A 保证工具表加系统提示（远超 512 token）总有一个读取点，不管后面的消息怎么变。B 盖住一直在长的对话。一共两个断点，不碰 4 个的上限。整理一轮最多 80 次工具调用，每次请求只追加两个位置，离 20 个的回看上限很远。
- TTL 用默认的 5 分钟：一轮里的工具循环每次请求相隔远小于 5 分钟。用户隔 5 到 60 分钟才回话的，下一轮第一个请求重写一次缓存，代价只是 0.25× 的写入溢价。设置项 `[ai.cache] ttl = "5m"`（可填 `"1h"`，两个断点同一个值，免得违反"长 TTL 在前"的规则）。
- 白板概要变化频繁，切分规则如下：
  - 概要只在用户发话时生成一次，作为一个隐藏块 `Block::Context { text }` 放进这条用户消息、排在用户原话前面，存进会话（`chat_append`，和别的块一样走操作日志）。之后每次请求原样重发这段已存的文字，字节不变，所以缓存和思考块都不受影响。
  - 同一轮工具循环里不再重发概要：AI 自己改了什么，工具结果已经告诉它了。
  - 第一轮、换了白板、压缩之后的第一轮，发完整概要（开头写"白板（完整）"）。其余轮只发变化（开头写"白板变化"，每行 `+ ` 新增、`- ` 去掉）。"上次已知的那份"从这个会话最近一次完整概要起，把之后的变化依次叠上去得到，不另存。没变化就不加这个块。变化的行数超过完整概要的一半，就改发完整的。
  - 所以概要的每一项都要是一行、写法固定（一张卡一行、一条关系一行），叠加和比较都按行做。这条规则在 `summary.rs` 里：`canvas_summary` 出行列表，`summary_delta(已知, 现在)` 出变化。
  - 概要第一行只写是哪块白板（`当前白板：名（id …）`），张数单独一行。
  - 界面不画 `Context`。只有 provider 把它当文字块发出去，和 `Proposal` 正好相反。
- `system.md` 里"先看下面的'当前白板'"改成"用户消息前面附着白板概要；只写了变化时，以之前的为准"。
- 验证：同一会话第二次请求起 `cache_read_input_tokens > 0`。连续两次读取都是 0，说明有东西在悄悄让缓存失效，按"量效果"一节查。

## 2. 长对话自动压缩（取代滑动窗口）

- 删掉 `history_messages`。请求的历史 = 最近一次压缩的摘要 + 压缩点之后的消息。两次压缩之间只往后追加，前缀不变。
- 何时触发：只在用户发话、开始新一轮之前检查，工具循环中途不压（一轮里的思考链保持完整）。条件是这个会话上一次请求的总输入（`input + cache_creation + cache_read`，从用量表取）超过 `[ai.compact] at_tokens`，默认 60000，只设这一个数。假模型也报用量，压缩可以离线测。
- 谁来写摘要：例行活模型（`[ai.task.compact]`，默认 Haiku 5.5）单独请求一次，不带工具表，提示在 `assets/prompts/compact.md`。输入是要折叠的那段消息（去掉思考块，工具调用写成"工具名 + 短参数"，工具结果截短到 `[ai.compact] clip_chars`，默认 300）加上上一次的摘要。输出是中文要点：做了什么决定、动过哪些卡（短编号）、还没回答的问题。长度由提示约定，不设硬上限。
- 保留多少原文：最近 `[ai.compact] keep_turns` 轮（默认 2）原样留下，但删掉其中的思考块。压缩以后前缀变了，这些思考块已经无效，官方允许"删掉全部"。压缩之后新产生的思考块正常回传。
- 摘要存哪：追加一条消息，里面是 `Block::Compact { upto, text }`，`upto` 是被折叠的最后一条消息的 seq。走 `chat_append`（actor ai），进操作日志。旧消息不删，界面照常全部显示，界面不画摘要块。
- 撤销和回放不受影响：聊天消息本来就不进白板撤销组（chat-ai.md），压缩只是一条追加的消息。操作日志回放出来的块和原来逐字相同，请求重建出来的字节也相同。白板历史回放只看白板改动，和它无关。
- 整理会话：`Chat` 加一个起点，`organize` 设成这一轮开始时的 seq（`organize.rs` 已经算了 `start`），只带当天的消息。整理一轮很短，用不着压缩。
- 不用官方服务器端压缩（`compact-2026-09-04`），原因有两个：摘要由当前的贵模型写；会话本来就在我们自己的 SQLite 里，自己存一块摘要最直接。

## 3. 工具结果的统一出口

- 只有一个出口：kb-command/src/model_text.rs，提供两个函数，AI 和 MCP 共用，命令自己不管格式。
  - `render(&Value, &dyn ShortIds, &OutputSettings) -> String`：命令的 JSON 结果变成给模型看的文字。
  - `decode(&mut Value, &dyn ShortIds)`：模型传来的参数里 `#n` 换回长 id。
  - 再包一层 `tool_call(engine, name, args, ctx) -> Result<String, String>`，内容是 decode → exec → render。`kb-ai` 的 `Chat::call` 和 `kb-mcp` 的 `server.rs` 都只调它。`Chat::call` 里组件卡、操作 id 这些要读原始 JSON 的地方，另拿 exec 的原值，不从文字里解析。
- 规则，一共五条，对所有命令一样：
  1. 对象数组的元素键相同时，写成表：第一行列名，下面每行一项，用 ` | ` 分隔。其余对象写成 `键: 值` 一行一个，嵌套的缩两格。
  2. 数字：绝对值不小于 10 的取整数（坐标、尺寸），小于 10 的留两位小数（把握、相似度）。不按键名分别处理。
  3. 空的不写：`null`、`""`、`[]`、`{}`。`false` 照写，它有意义。
  4. 长 id 换成短编号 `#n`。整个字符串是一个 id 时直接换；在文字里出现的 26 位 id 也换。
  5. 长度上限 命令层 `defaults.toml` 的 `[output] max_chars`（默认 8000 字符，只设这一个数）。超出时在行边界截断，末尾写"（另有 N 行，缩小范围再查）"。
- 错误文字原样返回，本来就短。
- 白板概要（第 1 节）和整理的第二步材料（`organize_agenda.rs` 现在发的是 JSON）也走规则 1 到 4，用 `render` 的同一套函数。

`compact` 只做规则 1–4、不截断，整理材料用它；`tool_call` 返回原始 JSON 和文字；`decode` 只换整串恰为 `#n` 的值；表的一格可以是标量数组（逗号连）；`list` 按 id 排序。实测字节数：list 3899→1564、search 1199→583、create 78→25、白板概要 2300→1374。

## 4. 短编号 `#12`

- 全库一张表 `short_id(n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE NOT NULL)`，不按会话分。这样同一张卡在所有会话、整理和 MCP 里都是同一个号，MCP 也能用，换算只有一处。个人知识库的号码不会太大，`#12034` 大约 3 个 token，长 id 要十几个。
- 编号在第一次要给模型看某个 id 时分配（`render` 里），以后永远不变。经存储接口写入：kb-domain 的 `Store` 加 `short_ids(&[Id]) -> Vec<u32>` 和 `long_id(u32) -> Option<Id>`，由写入线程落盘。
- 卡片、区域、组件、关系、操作 id 都用这一套编号，不分种类。
- 不进 Markdown，不进操作日志，不可重建。数据库丢了，会话也一起丢了（data.md 的恢复规则），旧号码不会再出现在任何历史里，从头编就行。
- 已存的工具结果里写的是 `#n`，回放出来字节不变。

## 5. 按任务选模型

把 `[model.claude]` 拆成连接设置加每种任务一段：

```toml
[model.claude]
base_url = "https://api.anthropic.com"
api_version = "2026-10-21"
choices = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]
timeout_secs = 300            # 三个时限照旧
header_wait_secs = 60
cancel_poll_secs = 3

[model.claude.task.chat]      # 聊天
model = "claude-sonnet-5-5"
effort = "medium"
max_output_tokens = 16000
fallbacks = true

[model.claude.task.hard]      # 整理第二步：去重、过时、主题命名，会改结构的判断
model = "claude-opus-5-5"
effort = "medium"
max_output_tokens = 16000
fallbacks = true

[model.claude.task.routine]   # 整理第一步（草稿转正、建议、放置）、压缩摘要、要点
model = "claude-haiku-5-5"
effort = "low"
max_output_tokens = 8000
fallbacks = false             # Haiku 5.5 没有服务器端备用模型
```

- 任务只有三种：`chat`、`hard`、`routine`。代码里每个调用点说自己属于哪一种：聊天是 chat，`organize` 第一步是 routine、第二步是 hard，压缩和要点是 routine。以后有新的活，归进这三种之一，不新加种类。
- `ClaudeSettings` 拆成 `ClaudeConn`（连接）和 `TaskModel`（model、effort、max_output_tokens、fallbacks）。`Claude::new(conn, task)` 每种任务一个实例，`ModelProvider` 接口不变。
- 设置页（[editor.md](editor.md)「设置页」，取代聊天栏里的设置面板）有两个模型选择：聊天改 `task.chat.model`（`save_model` 改键名），例行活改 `task.routine.model`。`hard` 只在 settings.toml 里改，不加控件。
- 缓存按模型分开：同一个会话不在任务之间来回换模型。压缩和要点是单独的请求，本来就不共享缓存。

## 6. 只给 AI 看的数据：要点和组摘要

- 一张表 `gist(id TEXT PRIMARY KEY, hash INTEGER NOT NULL, model TEXT NOT NULL, text TEXT NOT NULL)`。id 是卡片，hash 用 `kb_domain::fnv64` 算"标题 + 正文"；不写区域 / 白板要点。属于派生表，丢了可以重算，但重算要花钱，所以不跟着重建索引一起清空。
- 谁生成，什么时候：每日整理里，和概念同一个整理请求里写（开关 `[organize] gist = true`，与隐藏联系的 `[organize.hidden] enabled` 各管各的；概念关着时同一个请求只要要点，两个都关才不发）（`organize_concepts.rs`），不另起一遍，不调工具，不进会话；步骤顺序的主人见 [ownership.md](../ownership.md)。找出 hash 和表里不同、且在整理的出发集合里（上次整理之后新建或改过，见 organize.md）的卡，用 routine 模型批量写，每张一行要点。这样合"只记录、每天整理一次"的规矩，平时改卡不花钱。主题卡（`topic`）本来就有 AI 写的概要正文，它的"组摘要"直接取正文第一段，不进这张表；组摘要都这样取。
- 怎么防止和正文不一致：读要点只有一个入口 `Store::gist(id, 当前 hash) -> Option<String>`，hash 不一致就返回 None，不存在过期要点被拿出来用的情况。没有要点时用确定的替代：正文第一句（search 已有 snippet）。卡改了以后，到下次整理之前用的是第一句。
- 谁用：
  - `search`、`list` 的结果里 `gist` 键总在，没有要点就是空，此时 `snippet` 才有内容；`read` 照旧给全文。
  - 白板概要的卡超过 `[summary] max_items`（kb-command 设置） 时，不再截断成"另有 N 张"，改成每个主题一行（组名、成员数、主题卡正文第一段），组员不再单列；不在任何主题里的卡照常一行一张。AI 要往下看，用 `list` 加白板或主题过滤。
- 界面不显示，不写进 Markdown。

## 7. 怎么量效果

- `claude.rs` 解析用量：`message_start.message.usage` 里有 `input_tokens`、`cache_creation_input_tokens`、`cache_read_input_tokens`，`message_delta.usage.output_tokens` 是输出。每次请求结束发一个 `ModelEvent::Usage`，假模型按字节数估一个数发出来。
- 表 `ai_usage(at TEXT, session TEXT, task TEXT, model TEXT, input INTEGER, cache_write INTEGER, cache_read INTEGER, output INTEGER)`，每次请求一行，经存储接口写入，不进操作日志。不可重建，丢了就丢了。
- `kb <库> usage [--days N]`：按任务、模型汇总，列出总输入、缓存命中率（`cache_read / (input + cache_write + cache_read)`）、等价全价输入（`input + 1.25×write + 读取倍率×read`）和输出。界面不显示。
- 验收数字的量法：
  1. 离线，不调 API：固定一个演示库副本，对 search、list、read、read_canvas、白板概要各跑一次，比较 `render` 前后的字节数。目标是中位数减少 40% 以上。写成一个只看数字的小测试，不追求精确的 token 数。
  2. 实验室，用主人的 Claude 登录，只用副本，限制调用次数：一段固定的 8 轮对话脚本，每轮 2 到 4 次工具调用，加一次整理。改动前跑一遍，留基线（统计包先合入，就是为了先量基线），每合一个包再跑一遍。目标：
     - 第 2 轮起，每轮的缓存命中率不低于 80%；
     - 每轮的等价全价输入比基线少 70% 以上；
     - 整理一次的花费（按单价折成美元）比基线少 80% 以上；
     - 用 search、list 能完成的任务不变成多调一次 read（看工具调用次数）。
  3. 同一段脚本里不能出现 400（保留思考检查），这条比省钱优先。

## 碰到的别的系统

| 系统 | 数据主人 | 改什么 | 时点 |
|---|---|---|---|
| 内容块 | kb-domain `block.rs`；块的清单在 chat-ai.md | 新加 `Context`、`Compact` 两种块；界面不画 `Context`，`Compact` 画成分隔线 | 用户发话时写 `Context`；开新一轮前写 `Compact` |
| SQLite | kb-store `schema.rs`；表的清单在 data.md 3.3 | 新加 `short_id`、`gist`、`ai_usage` 三张表，schema 版本加一 | 第一次给模型看某个 id 时写 `short_id`；整理时写 `gist`；每次请求结束写 `ai_usage` |
| 存储接口 | kb-domain `store.rs` | 加 `short_ids` / `long_id`、`gist` / `put_gists`、`add_usage`、`last_usage` | — |
| 命令层出口 | kb-command（新文件 model_text.rs；`summary.rs`） | 只有一个出口，AI 和 MCP 共用 | 每次工具调用 |
| MCP | kb-mcp `server.rs` | 不再用 `to_string_pretty`，改调 `tool_call` | — |
| 会话循环 | kb-ai `session.rs` | 白板概要从 system 挪进消息；去掉滑动窗口；读压缩点；整理会话只带当天 | 每次请求 |
| 模型接入 | kb-ai `providers/claude.rs`、`fake.rs` | 两个缓存断点；解析用量；按任务实例化 | 每次请求 |
| AI 设置 | `assets/prompts/ai-defaults.toml`、kb-ai `settings.rs`、kb-app 设置面板 | 按任务分段；新加 `[ai.cache]`、`[ai.compact]`、`[ai.output]`；删掉 `history_messages` | 启动时读；面板改 `task.chat.model` |
| 整理 | kb-ai `organize.rs`、`organize_agenda.rs` | 第一步用 routine，第二步用 hard；开头先写要点；材料走 `render` | 每日整理 |
| 检索结果 | kb-command `search.rs`、`list.rs` | 有要点就给要点 | — |
| 提示 | `assets/prompts/system.md`、新文件 `compact.md` | 白板概要怎么读；压缩摘要怎么写 | — |

文档归属：做到哪个包，就在同一次提交里改那个事实所在的文档：块的清单改 chat-ai.md，表的清单改 data.md，整理的步骤改 organize.md。本页只留"怎么做"。

## 拆包建议

按先后：

1. **T1 用量统计**（小，必须最先，用来量基线）。文件：`claude.rs`、`fake.rs`、`provider.rs`（加 `ModelEvent::Usage`）、`session.rs`（收到用量就写）、kb-domain `store.rs`、kb-store `schema.rs` 加写入、kb-cli 加 `usage` 子命令、data.md。合入后在实验室跑一遍基线。
2. **T2 缓存和白板概要挪位**。文件：`claude.rs`（断点）、`session.rs`（`request`，加整理起点）、`summary.rs`（出行列表和 `summary_delta`）、kb-domain `block.rs`（`Context`）、kb-app 聊天绘制跳过 `Context`、`organize.rs`（起点）、`system.md`、`ai-defaults.toml`（`[ai.cache]`）、chat-ai.md。顺带修掉"重建 system 会让思考块失效"的潜在 400。
3. **T3 统一出口和短编号**（在 T2 之后，两个包都改 `summary.rs`）。文件：新文件 kb-command/src/model_text.rs、`lib.rs` 导出、kb-domain `store.rs`、kb-store（`short_id` 表）、`session.rs` 的 `call`、kb-mcp `server.rs`、`organize_agenda.rs`、`summary.rs`、`ai-defaults.toml`（`[ai.output]`）、data.md。
4. **T4 按任务选模型**（可以和 T3 并行，只碰 `claude.rs`：T2 合入以后再开）。文件：`settings.rs`、`ai-defaults.toml`、`claude.rs`（拆出 `TaskModel`）、`providers/mod.rs`、`organize.rs`（两步分用两个实例）、kb-app 设置面板和 `save_model`、kb-cli 的 `--model`。设置面板要被 editor.md 的 E7 搬进设置页：T4 先合就改旧面板、E7 搬过去；E7 先合就直接改设置页，两包不并行。
5. **T5 压缩**（要 T1 的用量和 T4 的 routine）。文件：`session.rs`（触发、组装请求）、新文件 kb-ai/src/compact.rs、`block.rs`（`Compact`）、`compact.md`、`ai-defaults.toml`（`[ai.compact]`，删 `history_messages`）、kb-app 聊天绘制分隔线、fake 支持、chat-ai.md。测试只加一条：压缩以后再开一轮，请求的字节和回放出来的一致。
6. **T6 要点和组摘要**（已做；要 T3、T4）。文件：kb-store（`gist` 表）、kb-domain `store.rs`、`organize.rs` 开头一步、`search.rs`、`list.rs`、`summary.rs`（超出上限时按组列）、organize.md、data.md。

每个包合入后用第 7 节第 2 条的脚本跑一遍，记下数字。T2、T4、T5 合入后各跑一次第 3 条（不能出现 400）。
