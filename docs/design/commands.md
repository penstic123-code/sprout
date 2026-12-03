# 命令层

Change 两层、写入流程、撤销、并发冲突。线程模型见 [architecture.md](../architecture.md)。

## 4.1 两层结构

```
命令（可扩展）  清单和参数以 `kb <知识库文件夹>`（不带命令）打印的帮助为准，
               它由各命令自己声明的 schema 生成，这里不抄
      ↓ plan(快照, 参数) → Vec<Change>
Change（封闭、很少）  Note / Instance / Region / Session / Message / Component / Stroke / Review
                     （kb-domain `change.rs`）。每个 Change 同时带"改前"和"改后"（新建、删除就是一边为空），逆操作 = 两边对调
```

- 撤销、审计、崩溃恢复只在 `Change` 这一层实现。每个 `Change` 自带逆操作。
- 命令只负责把意图翻译成一组 `Change`。所以新命令自动拥有撤销、日志、CLI、MCP、AI 工具。
- `batch` 把多个命令的 `Change` 合成一次操作，要么全成要么全不成。步骤参数里的 `"$N"` 只在 schema 标了 ID 的字段里换成第 N 步的 id，标题、正文里写 `$100` 就是 `$100`。

整理的大改动（`merge`、`supersede`、`propose_topic`、`accept`、`decline`）的做法见 [organize.md](organize.md)。`Engine::preview` 只算 plan 不写入。

## 4.2 一次写入的流程

1. 调用方带 `expected_revision`、`actor`（user / ai / cli / mcp / external）、`session_id`；`operation_id` 由命令层生成。
2. 写入线程核对版本。不一致就返回冲突和对象当前概要，不写。命令层的 `exec` 在调用方没钉 rev 时遇到冲突会按新快照重新规划，最多 3 次；钉了 rev 的调用方自己看到冲突。写之前还核对要改的笔记在磁盘上的内容哈希和名字簿记的是否一致：不一致说明外部改动还在等监听，先把它收成一次 external 操作（rev 前进，本次操作按冲突重来），不盖掉它。
3. 在一个 SQLite 事务里写 `op_log`（状态 pending，含完整的正向改动；逆向撤销时现算）和 SQLite 侧的改动。改前改后都空的改动整个操作拒收。
4. 写 Markdown：临时文件（写完 `sync_all`）+ 重命名。
5. 标记操作完成，更新索引，发布新快照。

启动时发现 pending 操作就重做第 4、5 步（重做是幂等的）。每次写入前也先补完还 pending 的操作，补不完就拒收新操作（否则重启重放旧 pending 会盖掉新改动）；第 4、5 步失败时按磁盘和库重读快照，pending 留着下次补。重复的 `operation_id` 直接返回上次结果。关窗口时还没收到 Done 的聊天轮（`ChatPane.ending`），最后的改动已进库和操作日志，但不进界面的撤销历史。

撤销是一次新的操作：应用目标操作的逆向改动。`undo { ops }` / `redo { ops }` 收一组操作 id（一次动作 = 一组，如一整轮 AI、一次导入）：倒着取逆、同一对象折成一条（`kb_domain::fold_all`，和 batch 同一处），写成**一个**操作、一次事务，`Operation.undoes` 是列表（`op_log.undoes` 列存 id 用换行连起来，空 = NULL；旧库单个 id 的行照读）；组里任何一条撤不了（冲突、已撤销、已归档）整组不动，同组的操作互相不算冲突。重做同理，合成一个新操作。如果之后有别的操作改过同一对象，返回冲突，不强撤。`op_log` 里读不懂的行（别的版本写的、坏数据）原样留着：启动补做和列表跳过它；回放要读到它就报错（不知道怎么倒放）。撤销、重做的冲突检查只要求看得出后来的行改了哪些对象（`op_log::conflicts_after`）：状态认不出但改动列读得懂的，碰了同一对象就算冲突、没碰就不挡；改动列本身读不懂（不知道它改过什么）就拒撤，这种行依旧挡住它之前的撤销。绝不按读出的一部分去撤。

用户在别的编辑器里改、建、删、改名了 `notes/` 下的 Markdown：`notify` 发现，200 ms 没有新事件后扫描，按内容哈希忽略自己写的，其余作为 `actor = external` 的操作走同一条写入路径（进日志，可以撤销）。改名靠 frontmatter 里的 id 认出，文件名成为新标题。启动时只重写戳（路径 + 内容哈希 + 双链解析结果）变了的笔记的索引。派生表带版本号，版本不符就整批重建。没有 id 的 `.md`（新建的，或者 frontmatter 里没写 id）在启动和扫描时补上 id，正文不动，作为 external 操作进日志，撤销即还原原文，并把原文哈希和当时补的 id 记进 `declined` 表（重启后也不再收编），只有同一个 id 重做时才写回原来的文件名，别的新卡不会盖掉原文；复制出来的同 id 文件换一个新 id、标题跟文件名，作为 external 操作进日志，重启时以索引里记的路径为正本；新标题出现时，指向它的悬空双链立刻连上。

## 4.3 命令权限（已定、已施工）

负责人 2026-11-25 定，理由见 [decisions.md](../decisions.md)。

- `deck_delete`、`reject_card` 和 `accept`、`decline`、`review`、`confirm_relation`、`reject_relation`、`undo`、`redo` 只有用户本人能用（`Actor::User` 或 `Actor::Cli`）；聊天 AI、整理 AI、MCP 都不能调，夹在 `batch` 里调也不行。
- 白板上的东西聊天 AI 都能动（主人 2026-11-27 改，[ai-demo.md](ai-demo.md)「AI 权限」）：建、挪、改大小、改样式、重排、连线，也能 `delete`。安全靠撤销不靠拦：一轮 AI 是一次撤销，之后板上出「AI 改了 N 张」能整轮撤回。没人看着的调用方不删：整理的 `tools_exclude` 和 MCP 的名单里有 `delete`。
- 命令的能力只看 `Command::traits()` 这一处，五个标记：
  - `user_only`：上面这些，以各命令的 `Traits` 为准。AI、MCP 的工具表里没有它们（`tool_specs` 直接滤掉），调用时命令层也拒绝。
  - `raw`：`undo`、`redo`、`settle`、`tint_boards`。规划完不再按包含规则修（follow）。
  - `reads_store`：读存储或历史回放、不读工作快照的命令，以各命令的 `Traits` 为准。
  - `compound`：`batch` 自己。
  - `outside`：`organize`（规划时就起软件里的后台整理，[organize.md](organize.md)「聊天里叫起整理」）。
- `batch` 和 `accept` 只收 raw、reads_store、compound、outside 都不是的命令，收进来的命令也要过同一道权限检查。
- 调用方自己的禁用名单放进 `Ctx::deny`：kb-ai 是 `tools_exclude`（执行时再加上要确认的 `hold`），kb-mcp 是两个聊天命令加 `delete`、`organize`（`kb_bridge::MCP_DENY`，由主人按 actor 自己加，管道消息里没有 deny 字段）。名单里不必写只归用户的命令。例外：软件内对话经本机 CLI（Claude Code / Codex）起的 kb-mcp 带着本轮令牌，主人按令牌换成软件内 AI 的身份和名单（actor ai，[chat-ai.md](chat-ai.md)「本机 CLI」）。
- 顶层调用和 `batch` 的每一步都走同一道检查（kb-command `admit`），所以夹在 `batch` 里也绕不过。

## 4.4 样式和移动的字段

- **子白板自己的颜色**：`Engine::plan` 在 `follow` 之后再调 `board_tint::follow`（`kb-command/src/board_tint.rs`，规矩只在这里）：这一趟新嵌进框里的框（新建在框里、拖进框、换父级、收进新框、AI 建的）没有自己的 `tint` 就取一个，写成框实例自己的样式 `tint`（和浮条调色盘写的同一处）。按设置 `[space] tints`（和主题 `[float_bar] colors` 同一份）的顺序取第一个"外面那个框的色、同框里别的子白板的色"都没用过的；都用过了取兄弟里用得最少的，永远不取外面的色。已有自己 `tint` 的不动；根空间的框不取。旧库补色是命令 `tint_boards`（`raw`，同一条规矩，没有要补的不写），kb-app 每个库第一次打开时用 `act` 跑一次（`kb-app/src/ops/once.rs`，标记 `.kb/board-tints`），进撤销栈，一次撤销全还原。

- `style { target, style?, pad? }`：style 和 pad 合起来是整份覆盖，不填就清除；pad 只对实例有效。
- `delete { instances?, nodes?, pages? }`（命令层唯一的删除规则是 `notes::remove`，delete、deck_delete、reject_card 共用；`Snapshot::removal` 只给 kb-store 的外部删除用，check-rules R18）、`duplicate { instances, offset }`；`place` 带 `style`，输出多 `id`（新实例）。`update_view` 的 `limit` 写 0 = 不限。`draw` 加 `page`（画在笔记编辑页上，见 data.md stroke 表）。`excerpt` 加可选 `board`（读书白板的名字，不写 pos 时放它离已有卡最近的空位，没有就建，见 reading.md）。
- `move { instance, pos, parent?, region?, size? }`：size 不填不改；`move` 也收组件 id（参数名仍是 `instance`）。`region` = 挪到那块白板的根空间（和框一起给时以框为准）。换了区域时一层层往里的子实例、挂在它们上面的组件和笔迹跟着换区域（`move_::relocate`，`unplace` 收子白板也用它）：框里的东西和框在同一块白板上。
- `create` 的 `title` 可省略、可空（空标题 = 卡回到灰的"无标题"）。
- `patch` 的 `title`：不给 = 不改；用户本人（User、Cli）给空串 = 清掉标题（文件名落成"未命名"），AI、MCP 给空串当没给；清掉或从空标题起名时不改双链。
- `connect` 加 `remove`；新命令 `update_view`、`update_page { page?, name?, template?, add?, drop?, sync? }`（自建页面，删页面走 `delete { pages }`，[views.md](views.md)「页面」）。
- `update_sheet`、`update_view` 新建时有 `parent`（放进哪个框）；`place`、`attach`、`excerpt` 不写 region 就放 `[space] default_board`。命令层设置：`[space] default_board = "main"`、`board_size = [4000, 3000]`；`[summary] max_items`（白板概要上限，唯一一份）。
- `reparent { node, to, from? }`：换父，断开旧的目标父级（或只断 `from`）、挂到 `to` 下，一次操作（[views.md](views.md)「目标层级」）。

## 4.4a 白板上的"复合命令"（W3-C，2026-12-01）

界面只发意图，白板的读写规则在命令层，CLI、MCP、AI 和界面用同一份：

- `new_card`（建卡 + 摆上去）、`new_frame`（收选中的进新子白板，不写标题）、`new_sheet`、`new_portal`：落点按 `here` / `into` 换坐标（`Spaces::convert`），根空间里按落点所在区域放，一块区域都没有就放 `[space] default_board`（`spot::at_args`，默认板只从设置读）。
- `gather`（移到另一块白板 / 框）、`place_items`（拖文件、粘贴：媒体、笔记、表格、导入的卡，从落点往右排；只归用户）、`arrange`（力导向排一块空间，数据库重建后摆回笔记也走它）、`lock`、`set_pad`、`to_bottom`、`set_cover`（换封面图：选中里有传送门就只改传送门，否则给实例样式覆盖写 `cover` 键，合并走 `kb_settings::set_key`）、`discard_empty`（新卡还是空就删，"空"的定义只在这里）。
- 它们都是 `compound`：内部展开成一串普通命令一次规划（`batch::run_steps`），一次操作、一次撤销，结果形状同 `batch`（`results[n]`），不能再放进别的 batch。
- 选中集合里"祖先也选中的不单独挪"是 `kb_layout::space::lifted`，拖动预览、松手、`gather` 同一份。
- 谓词在 kb-domain `board`：`is_frame`（有子项或枢纽卡是白板）、`is_map`（独立地图的根框）；收集盒按架子区域 id（`shelf::ID`）认，不看显示名。

## 4.4b 只读的统计（个人页，restyle-v3 S8）

- `note_stats { days? }`：全部卡片数（没合并、没取代的笔记）、本月新建、连续记录天数（今天还没记从昨天数起）、最近 `days` 天每天新建几张（默认 `[stats] days`）、各区域张数。按天用创建时间（ULID），本机日期。
- `usage_days { days? }`：最近几天的模型用量，每天、每种活、每个模型一行，带花费（美元）。价目和倍率在命令层设置 `[usage]`（原来在 ai-defaults.toml，`kb usage` 也改读这一份）。

## 4.5 外部程序：命令行、MCP（已施工，2026-11-26）

kb-cli 和 kb-mcp 走和界面、AI 同一套命令。一个库同一时刻只归一个进程（[architecture.md](../architecture.md) 3.1）：程序开着这个库时，它们的调用经本机管道转发进程序的命令线程执行，界面马上看到、能 Ctrl+Z；程序没开时它们自己开库。两种情况结果一样，操作日志里的 actor 都是 cli / mcp。

### 怎么接任何 AI

- **MCP 客户端**（Claude Code、Claude Desktop 及别的支持 stdio MCP 的客户端）：把 `kb-mcp <知识库文件夹>` 配成一个 stdio 服务器。连上时服务器把操作指南 `assets/prompts/guide.md` 发给客户端（和软件里聊天用的是同一份，只改这一处）。
  - Claude Code：`claude mcp add knowledge -- <程序目录>\kb-mcp.exe <知识库文件夹>`。
  - Claude Desktop 等用 JSON 配置的：`{"mcpServers": {"knowledge": {"command": "<程序目录>\kb-mcp.exe", "args": ["<知识库文件夹>"]}}}`。
  - 工具 = 命令注册表里的命令（去掉只归用户的和两个聊天命令）+ 只读的 `board_summary`；结果是排好的文字，id 写成 `#n`。
  - `board_summary` 不填 region：软件开着时给用户正在看的白板或子白板（放大到展开的子白板上就算它）加选中卡片的内容；用户停在别的页时给刚才看的那块、不带选中；软件没开着给最新建的那块。第一行写明是哪一种。
- **让 AI 每次发话都知道你在看什么**（Claude Code 的 UserPromptSubmit 钩子）：`kb <知识库文件夹> here` 打印和上一条同样的内容（总长上限 `[here] max_chars`）。软件没开、还没看过白板、出错、软件超过 `[here] timeout_ms` 没回话时什么都不打印，退出码总是 0；它只问开着的软件，从不自己开库。每次都发整份、不做"只发变化"（命令行是一次性的，记不住对方上次看到了什么），所以靠上限压小。把下面这段合进 Claude Code 的 `settings.json`（程序不会替你装；钩子在 Git Bash 里跑，路径用正斜杠）：

  ```json
  {"hooks": {"UserPromptSubmit": [{"hooks": [{"type": "command", "command": "\"<程序目录>/kb.exe\" \"<知识库文件夹>\" here", "timeout": 5}]}]}}
  ```

- **会跑命令行的 AI 代理**：`kb <库> <命令> 名=值 ...`，例如 `kb D:\笔记 create title=甲 body=第一张`；值能当 JSON 读就当 JSON，整个参数也可以是一个 JSON 对象，id 参数也认 MCP 结果里的 `#n`；`kb <库>` 不写命令列出全部命令和参数。结果是 JSON。


## 4.6 留住聊天、搜对话（2026-11-26）

- `keep { turns: [{ask, answer}], to: inbox|board, name? }`：每轮一张草稿卡（标题 = 问的第一行，最多 `[keep] title_chars` 字；正文 = 问 + 空行 + 答）。`inbox` 只建卡，没摆在任何白板上就在收集盒里（[inbox.md](inbox.md) 第 1 节）；`board` 再新建一块白板（名字 `name`，缺省取第一张卡的标题，重名加序号），卡按网格摆（`[keep]` 的 columns、origin、step）。一次操作，一次撤销。文字由界面带来：聊天条目和库里的消息块不是一一对应。
- `search_chat { query, limit? }`：搜会话标题和消息文字，空白分词、每个词都要出现、不分大小写，每个会话一条（`session`、`title`、`snippet`），新的在前。会话和消息不进全文索引，所以直接扫（个人库毫秒级；慢了再建消息的 fts 表）。
- `similar { card, k? }`：给一张卡找可能相似的卡（只读，细节见 [organize.md](organize.md) 自动连接）；`organize {}`：聊天里叫起后台整理（见 organize.md「聊天里叫起整理」）。
- `search` 的每条结果多 `kind`，摆在白板上的多 `region`（第一个实例所在白板的名字）和 `region_id`（收集盒里没摆的都没有）；还有 `gist`（卡的要点，没有就空，空时 `snippet` 才有内容）。`list` 的行也带 `gist`。
