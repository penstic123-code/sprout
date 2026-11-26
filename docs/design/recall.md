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

- `review { node, grade: again|hard|good|easy, progress? }`：记一次自评，返回下次到期时间。分数只能来自用户本人（schema 里写明）。命令仍收四档；闪卡页只给三颗钮（忘了 / 模糊 / 记得），对成 again / hard / good，不给 easy（技术取舍，restyle-v3.md 第 5 节）。
- `review_queue { limit? }`（只读）：到期的卡（按到期先后）和还没复习过的新卡（按建卡先后），只给 id 和标题——闪卡页先只露标题，揭开时用 `read` 取正文。算闪卡的笔记：有正文、不是主题卡、没被合并或取代。

## 卡包

闪卡页有卡包、子卡包、"做成闪卡"、AI 出的待收卡（[ui-redesign.md](ui-redesign.md)「闪卡规矩」），这里还没有数据设计，由 P12a 补；补之前不要在别处另写。

## 写回进度

`review` 带了 `progress`（学习进度组件 id），就在**同一次操作**里调 `update_progress` 的 plan 追加一条证据，一次撤销两样都回去。证据种类是 `self_report`（用户自评），状态按 `recall::progress_state`：忘了 → questioning；稳定度达到 `verified_days` → verified；其余 → practicing。

## 复习时 AI 只提示

从闪卡页打开对话时，系统提示里加一段：只给提示和反问，不直接说答案，不替用户评分。这一段放 `assets/prompts/`，和闪卡页的界面包一起接。
