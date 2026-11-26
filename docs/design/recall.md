# 闪卡复习

roadmap P12（P9 包 ② 回忆模式、包 ④ 复习时 AI 只提示并进这里）。这里只写后端；闪卡页的样子和交互以 [ui-redesign.md](ui-redesign.md)「闪卡规矩」为准。

## 怎么排下次复习

用 **FSRS-5**（Free Spaced Repetition Scheduler，open-spaced-repetition，MIT；Anki 23.10 起的默认调度）。公式照 [fsrs4anki wiki「The Algorithm」](https://github.com/open-spaced-repetition/fsrs4anki/wiki/The-Algorithm)，实现在 `kb-domain/src/recall.rs` 的 `schedule`，约 40 行。

- 为什么不用 SM-2：SM-2 只有一个"难度系数"，间隔按固定倍数涨，忘了就从头来；FSRS 用稳定度、难度、记忆率三样描述一张卡，同样的记忆率下复习次数少两到三成（FSRS benchmark）。
- 为什么不用现成 crate：`fsrs`（fsrs-rs）带训练，拖进 burn；`rs-fsrs` 只排期，但要用它的 chrono 时间类型和参数结构。核心公式就几十行，自己写，参数照样是数据。
- 状态：每张卡两样数——稳定度 S（天，记忆率掉到 90% 要多久）、难度 D（1–10）。新卡按自评取初值；以后每次按距上次的天数算出当时的记忆率 R，再按自评更新 S、D；同一天里再复习走短期公式。
- 下次复习：记忆率正好掉到目标值那天，按整天排，至少一天。忘了的卡第二天再来；同一轮里要不要再露一次是闪卡页的事。
- 参数全在命令层设置 `[recall]`（`assets/commands/defaults.toml`，知识库 `settings.toml` 可覆盖）：19 个权重（官方默认，以后可以换成按自己复习记录拟合的）、目标记忆率、最长间隔、队列大小、算"已验证"的稳定度。

## 存什么

`review` 表（`kb-store/src/schema.rs`，读写在 `recall_state.rs`）：一次复习一行，`json` 是 `kb_domain::recall::Review`——卡片 id、时间、自评、**复习后的** S、D 和下次到期时间。

- 卡现在的状态 = 它最新的那一行，不另存一张"卡片状态"表，所以只有一份真相。
- 改动是 `Change::Review`，走操作日志，撤销就是删掉那一行，上一行自然成为当前。它的身份是**卡片** id：一张卡后来又复习过，前一次就不能单独撤销（后一次是从它算出来的），先撤后一次。
- 和会话一样只在库里、不进快照：存储接口 `Store::last_reviews` 按需读每张卡最新一条。数据库损坏从 Markdown 重建时复习记录会丢（同会话）。

## 命令

都在 `kb-command/src/commands/`，自带 JSON Schema，所以自动成为 AI 工具、MCP 工具和 `kb <库> <命令>`。

- `review { node, grade: again|hard|good, progress? }`：记一次自评，返回下次到期时间。分数只能来自用户本人（schema 里写明）。三档对应闪卡页的三颗钮（忘了 / 模糊 / 记得），不给 easy（技术取舍，restyle-v3.md 第 5 节）。
- `review_queue { limit? }`（只读）：到期的卡（按到期先后）和还没复习过的新卡（按建卡先后），只给 id 和标题——闪卡页先只露标题，揭开时用 `read` 取正文。算闪卡的笔记：`flashcard: true`、没被合并或取代（见下一节）。

## 卡包

闪卡页的卡包、子卡包、"做成闪卡"、AI 出的待收卡（样子见 [ui-redesign.md](ui-redesign.md)「闪卡规矩」）。全部写在 Markdown 的属性里（[properties.md](properties.md)），不加 SQLite 表，所以从 Markdown 重建时一样不丢（复习记录照旧会丢，见上一节）。键名和读法只在 `kb-domain/src/deck.rs`。

| 东西 | 存法 |
|---|---|
| 是不是闪卡 | 属性 `flashcard: true`。`flashcard: suggested` 是 AI 出的、等用户收下的卡。没有这个属性（或别的值）就不是闪卡 |
| 卡包 | 一篇 `kind: deck` 的笔记：标题 = 卡包名，正文空，`status: confirmed`（用户自己建的，每日整理不看它），属性 `color: <色名>` |
| 在哪个卡包 | 属性 `deck: <卡包 id>`。闪卡和子卡包都用这一个键：卡的 `deck` 是它所在的包，卡包的 `deck` 是它的上一层 |
| 收集盒这一包 | 不是笔记：是"没有 `deck`（或指向的不是卡包）的闪卡"。固定颜色 `[recall] inbox_color`（`sun`），有卡或待收卡才出现 |

- **为什么不用包含关系（`children`）**：包含关系和白板的框是绑着的（[space-build.md](space-build.md)「一条不变式」：拖出框会删掉它所有已确认容器的包含边，枢纽的亲近也看它）。卡包是闪卡页的分类，不该牵动白板。一个属性天然只有一个值，所以一张卡只在一个卡包里，不用另外查重；存的是 id，卡包改名不碰卡。代价是搬 n 张卡改 n 个文件，仍是一次操作、一次撤销。
- **为什么卡包是笔记、不是表**：要有名字、颜色、上一层，还要能空着存在（刚建的包没有卡）。做成笔记就全在 Markdown 里；改名直接用 `patch` 的改名（文件改名、指向它的双链跟着改）；搜索自然搜得到卡包名。卡包笔记不摆上白板；收集盒的存好查询（`[views.inbox]`）排除 `kind: deck`、有 `deck` 的卡和待收卡。
- **颜色**：可选的在 `[recall] deck_colors`（`violet sky coral lime teal`，区域色名），`sun` 留给收集盒。子卡包建时不写颜色，显示用最近一层写了颜色的上层（一般就是顶层卡包）。
- **树**：顶层卡包 = 没有 `deck` 的卡包。层数不限（页面目前只画两层）。命令只在建包时定上一层，不能把卡包搬来搬去，所以命令造不出环；手改文件造成的环、指向不存在或不是卡包的 `deck`，读的时候一律当顶层（卡就当在收集盒）。
- **删卡包**：一次操作——卡包笔记删掉；`deck` 指向它的卡和子卡包改成指向它的上一层（"往上一层走"）。顶层卡包删掉时，卡回收集盒（删掉 `deck`），子卡包成了顶层，没写颜色的继承被删包的颜色。撤销一次全回来。
- **做成闪卡 / 取消**：做成 = 写 `flashcard: true`（可同时放进一个卡包）；取消 = 删掉 `flashcard` 和 `deck`。复习记录不删，再做成闪卡时接着原来的记忆状态排。

### 状态和评分

- 状态由最新一条复习来（`recall::state`）：没复习过 = 新；稳定度 ≥ `verified_days` = 记住了（和"学习进度推到 verified"是同一个数，意思都是"记牢了"）；其余 = 学习中。"到期"是另一维：复习过、`due` 不晚于现在。新卡不算到期。
- 三档评分：忘了 / 模糊 / 记得 = FSRS 的 again / hard / good（G = 1 / 2 / 3）。`review` 命令只收这三档；kb-domain 的 `Grade` 仍留 `easy`，只为读得懂老记录和公式完整，不再有入口。只有 `flashcard: true` 的卡能评。

### AI 出的卡

- `propose_card`（AI 能调）建一篇新笔记：标题 = 问题，正文 = 答案，`status: confirmed`（AI 写的，"AI 还没看过"的草稿不适用，也免得每日整理把它摆上白板），`flashcard: suggested`，可带 `deck`，有来源时加一条语义关系 `card_of` → 来源笔记（"来源笔记"就读它）。
- 收下 `accept_card`：只把 `flashcard` 改成 `true`。不要 `reject_card`：删掉这篇笔记（白板上若有实例一起去掉，规则同在软件外删文件，`Snapshot::removal`）。两个都只有用户本人能用（同 `review`，decisions.md 2026-11-25 命令权限）。
- 不记"拒绝过"：AI 下次可能再出同样的卡。要记时再按 `declined` 的做法加。

### 卡包命令

都在 `kb-command/src/commands/`，改用户数据的都是一次操作，`undo { op }` 撤销。

| 命令 | 做什么 |
|---|---|
| `deck_create { title, color?, parent? }` | 建卡包；顶层不写颜色就取 `deck_colors` 里第一个没被顶层卡包用掉的；写了 `parent` 是子卡包 |
| `deck_edit { deck, title?, color? }` | 改名（复用 `patch`）、换色 |
| `deck_delete { deck }` | 删卡包，卡和子卡包往上一层 |
| `deck_move { cards, deck? }` | 把闪卡搬进卡包；不写 `deck` 是搬回收集盒 |
| `flashcard { nodes, on, deck? }` | 做成闪卡 / 取消 |
| `propose_card` / `accept_card` / `reject_card` | 见上 |
| `decks {}`（只读） | 卡包列表（id、名字、生效颜色、上一层）和收集盒；每包张数、到期、新 / 学习中 / 记住了、待收，**含子卡包**；另给到期总数。闪卡首页、一叠、分段条都读它 |
| `deck_cards { deck?, sort? }`（只读） | 一包（含子卡包）的卡：id、问题、所在包、状态、下次时间；`sort` = `due`（到期先后，新卡最后）或 `created`（新建在前）；另给待收卡（问题 + 来源笔记）。不写 `deck` 是收集盒 |
| `review_queue { limit?, deck? }`（只读） | 只出 `flashcard: true` 的卡；写了 `deck` 只出这一包（含子卡包） |

## 写回进度

`review` 带了 `progress`（学习进度组件 id），就在**同一次操作**里调 `update_progress` 的 plan 追加一条证据，一次撤销两样都回去。证据种类是 `self_report`（用户自评），状态按 `recall::progress_state`：忘了 → questioning；稳定度达到 `verified_days` → verified；其余 → practicing。

## 复习时 AI 只提示

从闪卡页打开对话时，系统提示里加一段：只给提示和反问，不直接说答案，不替用户评分。这一段放 `assets/prompts/`，和闪卡页的界面包一起接。

## 题型和闪卡写法（主人 2026-11-26 提，待设计，包 P12d）

- 题型要有：问答、选择题、填空题、作答题（自己写答案再对照）。闪卡可以带图片（问题或答案里都行）。
- 要一套闪卡写法：主人举例"`==` 隔开问题和答案，`[]` 是选项"。要求：尽量简单，不和 Markdown / Obsidian 已有写法冲突，在别的编辑器里打开也读得懂。
- 设计时注意：一行只有 `==` 或 `===` 在 Markdown 里会把上一行变成标题；`==字==` 在 Obsidian 是荧光笔；`- [ ]` 是待办。P12d 先出方案给主人看再动代码。
