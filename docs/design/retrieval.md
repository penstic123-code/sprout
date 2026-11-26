# 检索（RAG，P6b 设计）

施工状态和退出条件见 [roadmap.md](../roadmap.md) 的 P6b。

P4 的 AI 先用已有的检索：FTS5 全文 + 双链 / 关系邻居 + 活跃白板概要，够用。P6b 再加语义检索：
- 包：① 新 crate `kb-retrieval`：`Embedder` trait + 本地模型（candle 跑 bge-small-zh-v1.5，模型首次使用时下载到 `%APPDATA%\knowledge-engine\models\`，数据不出电脑），按块哈希增量（块序号 = 段落内容哈希的前 32 位，插入一段只多算一块）算向量，存 SQLite 表 `embedding`（node_id、block、hash、model、向量），模型一换就整表重建；② 近邻检索（一万节点内直接暴力余弦，超过再换 HNSW）；找一张卡的近邻（`similar`）用这张卡已算好的每一块向量各查一遍（kb-retrieval `nearest.rs` 的 `nearest`：多个查询向量 → 每张卡只留最像的一对 → 排前 k），不现算标题 + 第一段；隐藏联系的概念比对复用同一个函数，正文比对只对过了概念关的候选卡直接算最大点积（索引按卡分组，`vectors_of` 不扫全表；找卡对全程不占索引锁，只在取向量时短拿读锁）；③ 混合检索：全文 + 向量用 RRF 合并 → 沿关系扩展一层（只走 confirmed 和置信度不低于 `suggested_min_confidence`（默认 0.7）的 suggested，rejected 不走） → 按 token 预算截断，带来源 id；被合并（merged）的卡不进结果也不当邻居（正文已并进主卡），被取代的照常出现，`search` 结果带 `status`；④ `search` 命令改用混合检索，AI 和搜索框自动受益；"可能相关"的候选只当建议显示（inferred），不写成关系。
- 附件文字（IN4）：取完字的附件按页、按行攒成不超过 `[retrieval] chunk_chars`（默认 300）字的块进向量，块键仍是内容哈希；全文另走 `fts_file`；正文榜和附件榜轮流占名额，附件命中的 `search` 结果带 `file` 和 `page`（从 0 数；`Hit::page` 是 `FilePage`，一张卡几个附件时页码会撞）。后台线程按卡缓存附件切好的块（每块记着文件、页和文字），只重切附件文字变了的卡（`take_attachment_dirty`）；向量命中附件块时片段直接取那一块。
