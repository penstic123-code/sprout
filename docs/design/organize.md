# 自动整理（P7b 设计）：连接、涌现、去重、过时

施工状态见 [roadmap.md](../roadmap.md) 的 P7b。

原则：原始记录永远保留；AI 的整理都是一次 `batch`，可以一次撤销；用户确认过的东西 AI 不会自动推翻。

- **自动连接**：卡片新建或修改后，取向量近邻 top-20 加上全文命中，作为候选。AI 只对候选判断关系类型和理由，写成 `status: suggested` 的关系（带证据片段、模型、置信度）。白板上画成淡虚线，用户点一下就确认（confirmed）或拒绝（rejected）。被拒绝的不再提议，除非来源笔记的正文变了（比 `version`）。不做全库两两比较。每张卡同时挂着的"建议"最多 5 条（`settings.toml` 的 `[relations] suggest_cap`；建议存在来源笔记里，按来源笔记数）：只留 `confidence` 最高的，新的更强才替换最弱的。命令：`suggest`（整理会话用）、`confirm_relation`、`reject_relation`（用户用，可撤销）；聊天里 AI 不能 `suggest`（工具表排除），用户要连线时用 `connect` 直接建 confirmed，碰到同一条边的建议就把它转成 confirmed。确认过的关系不设上限，显示时靠连线预算和聚焦控制。
  **聊天里新建卡当场建议**：AI 一轮说完后（`kb-ai/instant_suggest.rs`，不调模型），给这一轮 `create` 出的每张卡取向量近邻（`Store::similar`，向量没准备好就不提，留给每日整理），相似度不低于 `[ai] instant_suggest_min`（默认 0.7，也就是关系的把握）的最多写 `[ai] instant_suggest` 条（默认 3，0 = 关）`related` 建议，证据写 `from: chat`；排除自己、已合并的、和它已有任何关系的（含被拒绝的）；用 `suggest`（actor ai），上限和拒绝记忆照旧；写入并进这一轮的撤销组，一键撤销连建议一起撤。每日整理会话自己不再叠这一层。只认直接调的 `create`（`batch` 里的不算）。测试 `kb-cli/tests/instant_suggest.rs`。
- **涌现主题**：每日整理时算一遍多层枢纽（算法和亲近的算法见 [space.md](space.md) 枢纽怎么来，设置在 `[pivot]`）。社区发现在 `kb-graph`（自己写的：Louvain 的局部移动和聚合，最后把每个社区拆成连通块，这是 Leiden 相对 Louvain 的关键保证；不做 Leiden 的随机细化，换来同一张图永远分出同一组社区）。新长出的主题枢纽由 AI 命名、写一段概要，用 `propose_topic` 提成 `topic` 卡（draft），包含它的成员；新主题放在成员最多的白板上、成员上方。和旧的草稿主题按重叠（Jaccard）匹配，名字和 id 不变；迟滞：重叠不低于 `keep` 算同一个主题，低于 `rewrite` 才改成员。用户锁定 = 把主题发布成 confirmed（和卡片发布同一行）：分组时它的成员固定，整理不再动它。中心卡枢纽用同一个 `propose_topic`（`topic` 写那张卡），确认后那张卡包含其余成员。
- **去重**：候选只看每张新卡（这轮开始时的草稿）的近邻：向量近邻（`Store::similar`）加标题的全文命中，每张取 `[organize.pairs] per_card` 张，不做全库两两比较；标题（字的二元组 Dice）和向量都过线的标成"很像"，向量没准备好时只看标题。AI 判断是同一件事就 `merge`：保留一张为主，另一张独有的段落接在主卡后面，另一张变成 `status: merged` + `merged_into`，指向它的语义关系、包含、双链和白板实例都改指主卡（同一块白板已有主卡的实例就拿掉）。文件保留，撤销即恢复。
- **过时**：同一份候选里，AI 判断新卡和旧卡矛盾、或者明显替代旧卡时，用 `supersede` 把旧卡标 `status: superseded` + `superseded_by`。白板上淡化显示（主题 `[status.superseded]`；被合并的是 `[status.merged]`），不删除。
- **结构变化**：整理产出的只是一组命令。整理会话分两步，顺序固定：① 连接（草稿转正、`suggest`、`place`，有草稿才做）；② 去重 → 过时 → 主题（代码挑候选，作为第二条开场白发给 AI）。`[organize] confirm` 里的命令（merge、supersede、propose_topic）不执行（夹在 `batch` 里的也退回，要单独调用），先 plan 一遍校验，记成"待确认"，整轮最后作为一条消息（`Block::Proposal`）写进"整理"会话；聊天栏里每条一句话加一个确认按钮，点了由 `accept` 照当前状态执行，并在同一次操作里把那一块记成已确认（撤销两样一起还原）。其余低风险的立即执行，整轮一次撤销。还没点的待确认，下次整理不重复提。布局只做增量：新主题放在成员附近，旧卡片不动。
- **稳定**：同一批数据连续整理两次（中间确认了待确认），第二次没有改动；被拒绝的建议不再出现；整理一轮一次撤销。测试 `kb-cli/tests/organize_stable.rs`。

