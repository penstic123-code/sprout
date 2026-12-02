# 数据

知识库文件夹、Markdown、四种关系、SQLite、白板和历史版本。

## 3.1 知识库文件夹

```
<vault>/
  notes/<标题>.md       正文；文件名是标题，身份是 frontmatter 里的 id（ULID）
  files/               附件（图片、PDF、音视频）；只经 Store::import_file 放入
  inbox/               投递口：kb-import 第一次监听时建；放进来的文件导成草稿卡后移走（文本进 notes/，图片、PDF 复制进 files/）
  .kb/kb.sqlite         坐标、实例、区域、笔迹、组件、会话、操作日志、索引
  .kb/theme.toml        用户的外观覆盖（可以没有）
  .kb/settings.toml     模型、每日整理时间等设置
  （备份和恢复见 3.3 末尾「备份和恢复」）
```

## 3.2 Markdown

```yaml
---
id: 01JD...
kind: note
status: draft          # draft | confirmed | merged | superseded | trashed，"发布"只改这一行
title: 语义缩放
aliases: ["语义缩放", "LOD"]   # 可选；同义词，标题自动链接（chat-ai.md）也按它们匹配
relations:             # 语义关系；没写 status 的是 confirmed
  - { type: supports, to: 01JC..., note: "因为……" }   # note 可选：用户写在线上的说明；`connect` 的 `note` 写空字符串就是清掉它
  - { type: example_of, to: 01JB..., status: suggested, by: ai, model: "claude-opus-5-5", confidence: 0.8, version: 3f2a..., evidence: "原文片段" }
children: [01JE..., 01JF...]   # 包含（多父 DAG，写入时查环）
---
正文。引用写成普通双链 [[另一篇的标题]]。
```

`status: merged` 下一行是 `merged_into: <id>`（被并进哪张），`status: superseded` 下一行是 `superseded_by: <id>`（被哪张取代），都由自动整理写（[organize.md](organize.md) 去重、过时），撤销或把 status 改回去即恢复；缺了这一行的读作 confirmed。`status: trashed` 下一行是 `trashed_at: YYYY-MM-DD`：paperdesk（同一个库的另一个版本）扔进废纸篓的卡；主线不扔也不找回，只认得它——`Status::retired()` 为真（视图、整理、导出、标题自动链接不列），`Status::gone()` 为真（检索、AI 列卡和联想不出），写回时原样。不认识的 `status` 值按 draft 用，原文留在属性里（保留键 `status`），状态没被改掉就原样写回（kb-store `md.rs`）。`kind: topic` 是整理提出的主题卡，`children` 是它的成员；主题卡 `status: confirmed` 就是用户锁定，整理不再改它的名字和成员。`kind` 用户也能在白板上改（卡页脚的功能名、浮条「更多 › 类型」），和 AI 的 `patch kind` 同一条路。

其余的顶层字段（如 `due:`、`done:`）是卡片的属性，原样保留，读写和查询见 [properties.md](properties.md)。闪卡和卡包也用属性：`flashcard: true | suggested` 是闪卡标记，`kind: deck` 的笔记是卡包（属性 `color`），卡和子卡包用 `deck: <卡包 id>` 指所在的包；规则在 [recall.md](recall.md)「卡包」，不加表，从 Markdown 重建不丢。闪卡写法见 [recall.md](recall.md)「题型和闪卡写法」。

文件名和 id 两个都要：

- 文件名 = 标题，在文件夹和 Obsidian 里一眼认得出；正文里的双链也写标题，别的编辑器能看懂。标题可以空（新卡），空标题的文件名是"未命名"（`kb_domain::note::file_stem`），双链不按空标题认。
- 身份 = frontmatter 的 `id`。SQLite、关系、操作日志、聊天里的引用只认 id，所以文件改名不影响它们。
- 在软件里改标题 = 一次 `patch`：文件改名，所有指向它的 `[[旧标题]]` 改成 `[[新标题]]`，合成一个操作，可以一次撤销。
- 在软件外改名（或任何外部修改）：`notify` 事件带路径，一次保存只读那一篇，靠 frontmatter 里的 id 认出是同一篇，更新索引；指向旧标题的双链按上一条同样改掉。只在启动和系统丢了事件（缓冲溢出）时全扫 notes/。
- 文件名安全（`kb_domain::note::file_stem`，唯一的一处）：控制字符（制表符、换行）换成空格，首尾空格和结尾的点去掉，主干最多 100 个 UTF-16 单位（NTFS 上限 255，留给 ` 2` 后缀、`.md`、临时文件名），Windows 保留名（CON、PRN、AUX、NUL、COM1–9、LPT1–9，含 `CON.txt`）后补 `_`。附件同样走这条规则，但只作用在主干上，扩展名不截。
- 不覆盖用户的文件：只有"不存在"才算空文件名；读不出来的（GBK 等非 UTF-8、被占用）不当空位，新笔记另取名字。写或删一篇笔记前核对磁盘内容哈希，和名字簿记的不同就先收成外部改动（本次操作按冲突重来）；读不出来的当成已变：这次操作被拒绝，不写不删，问题记进存储层的问题表（`Vault::problems()`，界面只安静提示一句）。重建和扫描读不了的笔记同样记进问题表，不再静默跳过。
- 补不完的写入：第 4 步重做（`settle`）失败时按错误码分两类（kb-store `err.rs` `is_transient`）。永久的（名字或路径非法、目录不在……重试没用）：pending 标成 `failed`，记录和改动留在日志里，不再重做、不参与回放，报进问题表。暂时的（拒绝访问、共享冲突：杀毒、OneDrive、编辑器占着）：留着 pending 不挡后面的写入和打开，之后每次 settle 再试，间隔 2、4…最长 30 秒（只在本次运行里记），试满 5 次才报进问题表，仍继续试。补做时，更晚的操作（任何状态，除 failed）碰过的对象（`Change::key`）从这次补做里去掉，不按旧内容写回，所以补做总是收敛到最新，重启后也一样。不然一个写不进去的操作会让库永远打不开。
- 附件放进 `files/`：先整份写临时文件，再用硬链接占名字；文件系统没有硬链接（exFAT / FAT 的 U 盘）时退到"独占新建占名字、再改名盖在自己占的空文件上"。两种都不覆盖已有的名字。
- 标题重名：文件名自动加后缀（`标题 2.md`），frontmatter 没写 title 时，文件名就是标题。双链按"文件名 → 唯一标题 → 不解析"解析，不自动猜：重名笔记用 `[[标题 2]]` 区分。没解析出的在 edge_index 里记为 pending（目标标题放 ty 列），`edge_index.dst` 一律存解析后的 id。标题出现、消失或改名时，只从 edge_index 反查受影响的笔记（待选的按标题，已解析的按目标），不重新解析全部正文。
- 文件名里不能用的字符（`\ / : * ? " < > |`）替换成全角字符。

四种关系各存一处，不重复：

| 关系 | 存在哪 | 形状 |
|---|---|---|
| 引用（双链） | 正文里的 `[[id]]` | 任意图 |
| 语义关系 | frontmatter `relations` | 带类型的有向边 |
| 包含 | frontmatter `children` | 多父 DAG |
| 空间父级 | SQLite `instance.parent`；`pos` 是父级的局部坐标，空 = 根空间（区域内的世界坐标） | 树 |

语义关系有状态 `status: suggested | confirmed | rejected`（AI 提议 / 已确认 / 被拒绝），不写就是 confirmed，用户手建（`connect`）的也是 confirmed。有来源时接着写 `by`（谁提的）、`model`、`confidence`（0–1）、`version`（提议或拒绝时来源笔记正文的 FNV-1a 哈希）、`evidence`（JSON 引号）。被拒绝的留在文件里当记忆，不画、不进概要。读写在 kb-store `md_relation.rs`。

### 自动链接和反链（派生，不存）

卡的标题和 `aliases` 就是关键词：别的卡正文里（含书的摘录卡）写到了，就算"提到"，不用写 `[[ ]]`、不画线（主人 2026-12-01，对照 MarginNote 的 Title Link 和 Heptabase 的反链）。不写进 Markdown、不进 SQLite，是快照的派生数据：每份快照跟白板的后台缓存一起重算（kb-scene `cull.rs` → `basis.rs` 的 `mentions`），标题集合没变就沿用上一份的自动机，删了随时能从正文重建。规则只在 kb-domain：匹配在 `crates/kb-domain/src/title_link.rs`，块和反链在 `crates/kb-domain/src/mention.rs`。

规则（门槛在 `[link]`，`assets/link/defaults.toml`，知识库 `settings.toml` 覆盖）：

- 太短的不认：含中文等非 ASCII 字的短于 `min_chars`（2）个字，纯 ASCII 的短于 `min_latin`（3）个字符；空标题永远不是关键词；已合并 / 取代 / 扔掉的卡不认。
- 最左最长、互不重叠（「知识图谱」不被「图谱」抢）；ASCII 不分大小写，前后必须是词边界；同一个字符串属于几张卡就不认；不链自己。
- 只在正文字里找：代码块、行内代码、公式、已有的双链和网址、HTML、表格和图片都跳过。
- 太常见的不认：被多于 `common`（30）张卡提到的关键词当普通词，卡面不画、反链不列。

在哪看到：卡面近看的正文、编辑页和聚焦看的正文里，认出的词字不变、下面一道很淡的墨（这段字自己的字色乘主题 `[global] mention`；无色、无框、无说明字）；正在打字的那块不画。点它走已有的跳转：白板上是卡面正文链接那条路（`hits.link_at`），聚焦看是 `navigate`（进返回栈），编辑页是打开那张卡。反链并进关系里的「被提到」一行（编辑页纸底、聚焦看背面）：先双链，再只在正文里写到它标题的卡，按标题排，点名字跳过去；不另起一块。聊天栏的标题链接用同一份匹配规则（chat-ai.md「标题自动链接」）。

## 3.3 SQLite

| 表 | 内容 | 可重建 |
|---|---|---|
| `instance` | 视觉实例：节点 id、所在区域、空间父级、坐标、尺寸、样式覆盖、`pad`（留白档，是 `[space] pads` 的下标，空 = 标准，只对框有用） | 否 |
| `region` | 区域（一块白板就是一个区域）：边界、样式覆盖、`page`（自建页面的标记：照哪个模板建的，空串 = 空白页，空 = 白板；design/views.md「页面」） | 否 |
| `stroke` | 手绘笔迹 | 否 |
| `component` | 组件数据：`kind` + JSON（进度、关系白板都在这） | 否 |
| `session` / `message` / `block` | 会话、消息、有序内容块 | 否 |
| `review` | 闪卡复习记录：一次一行，含复习后的记忆状态（[recall.md](recall.md)） | 否 |
| `ai_usage` | 模型用量：`ai_usage(at TEXT, session TEXT, task TEXT, model TEXT, input INTEGER, cache_write INTEGER, cache_read INTEGER, output INTEGER)`，一次请求一行，写入线程落盘（kb-store `usage.rs`，`Store::add_usage`），task 取值 chat / hard / routine；at 是写入时的 UTC；不进操作日志，不可重建，版本键 `ai_usage` | 否 |
| `short_id` | 短编号 `#n` ↔ 长 id：`short_id(n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE NOT NULL)`，全库一张，权威表，不进 `VERSIONS`，写入线程落盘（kb-store `short_id.rs`，`Store::short_ids` / `long_id`），不进操作日志，不可重建，需要备份 | 否 |
| `excerpt_index` | 摘录位置：`excerpt_index(node PK, book, page, cfi, rects)`，派生表，从笔记的 `excerpt_at` 字段（单行 JSON，类型 `kb_domain::Excerpt`）和 `excerpt_of` 关系解析（kb-store `excerpt_index.rs`，`index::put` / `del` 调用，`Store::excerpts`），随 `derived` 版本键一起重建 | 是 |
| `updated_index` | 卡的 `updated` 键：`updated_index(node PK, rev)`，卡 → 最后一次改它的操作版本号（撤销也是一条新操作，会让值前进）；派生表，写入线程在 `absorb` 里随改动写，派生表重建后从 op_log 重算一次、重算过记在 meta 的 `updated_filled`（派生表整组丢掉时连标记一起清），外部删掉的卡在启动重建时连这一行一起删（kb-store `updated_index.rs`；快照字段 `Snapshot::updated`），随 `derived` 版本键（现为 10）一起重建；已归档的操作认不出改过哪张卡，这些卡没有值 | 是 |
| `reading` | 读到哪：`reading(book PK, position TEXT, at TEXT)`，页码或 CFI 文本，权威表，不进 `VERSIONS`，写入线程落盘（kb-store `reading.rs`，`Store::set_reading` / `reading`），不进操作日志、不可撤销，丢了只是回到第一页 | 否 |
| `extract` | 附件取出的文字：`extract(hash INTEGER, page INTEGER, text TEXT, lines TEXT, engine TEXT, PRIMARY KEY(hash,page))`；hash 是文件内容 fnv64，page 从 0 数，text 一行一个换行，lines 是每行框的 JSON（第 i 个框对应第 i 行，原点左下 y 向上，PDF 用点、图片用原图像素），engine 是 `pdfium` / `ocr:<语言>`；权威表，不进 `VERSIONS`（重算要 OCR，贵）；库重建后由 kb-app 打开时补取（kb-store `extract.rs`，写入线程）；取完字（`Core::put_extract`）会重写引用它的卡的 `fts_file` 并通知检索线程 | 否 |
| `extract_file` | 取过字的 `files/` 文件：`extract_file(name PK, size, mtime, hash)`，名字（如 `files/书.pdf`）→ 内容哈希，连同取字时的大小和修改时间；由取字结果写（`Store::put_extract(name, stamp, hash, pages)`，同一份内容早取过时只记名字），权威表、不进 `VERSIONS`；kb-app 打开时在后台线程比对 `files/` 的大小和修改时间，只把不在表里或变了的文件一次排给取文字（kb-store `extract.rs`） | 否 |
| `attach_index` | 卡引用的 `files/` 名字：`attach_index(node, file)`，只记名字、文件在不在都记（附件后到时按名字找回卡）；派生表，`index::put` 随笔记写（kb-store `attach_index.rs`，写入线程，不读附件内容），随 `derived` 版本键重建 | 是 |
| `fts_file` | 附件文字的全文索引：FTS5 `fts_file(id, file, page, text)`，一页一行，分词同 `fts`；取完字或卡被索引时重写（`attach_index.rs`） | 是 |
| `op_log` | 操作日志：operation_id、谁、哪个会话、正向改动、逆向改动、状态。只保留最近 `[store] keep_ops` 条（默认 10000）完整记录，更早的 done / undone 行归档成检查点（`meta.op_floor`），`op_archive` 只留 id 和版本号；pending、failed 和认不出状态的行原样留在表里、不挡归档；撤销、重做、回放碰到检查点之前报"太久以前的操作，已归档" | 否 |
| `node_index` / `edge_index` / `fts` | 从 Markdown 解析出的索引。fts 把连续汉字切成单字加相邻双字一起索引，长查询只用双字（英文数字紧挨汉字时先隔开再分词；派生表的版本键见下表后） | 是 |
| `embedding` | 每块的向量（node_id、块、内容哈希、模型、维度、向量），模型一换整表重建 | 是 |
| `gist` | 卡的要点：`gist(id PK, hash, model, text)`，hash 是写时"标题 + 正文"的 fnv64，text 一句话；只给 AI 看；自己一把版本键 `gist`，不跟 `derived` 丢（重写要花钱）；读只经 `Store::gist(id, 当前 hash)`（[tokens.md](tokens.md) 第 6 节） | 否 |
| `concept` | 隐藏联系的概念（node、slot 0–2、文字、写时那张卡"标题 + 正文"的 fnv64、写它的模型、向量模型、向量），对人隐形；自己一把版本键 `concept`，不跟 `derived` 重建（重写要花钱），换向量模型只清向量；见 organize.md「隐藏联系」 | 是 |

派生表每组有一把版本键（`derived`、`embedding`、`declined`）。向量表单独版本：换索引结构不丢向量，只在换模型时删旧模型的行。`declined`（被拒绝的建议）的哈希改用 kb_domain `fnv64`，升级时旧行清掉，不回填。

`component` 用通用表，新加组件不改表结构。

- `component(id, kind, region, json)`：json 是整个 kb-domain `Component`（kind、所在区域、中心位置、`data`）。`data` 是那种组件自己的 JSON：进度（kind `progress`，规则在 kb-domain `progress.rs`）是 `{ title, track: learning|task, state, done?, total?, evidence: [{ kind: self_report|quiz|message, note, message?, state }] }`。学习的状态 not_started、introduced、questioning、practicing、verified；任务的 todo、doing、blocked、done、cancelled。只有 done、total 都有、total 大于 0 才算比例；verified 必须凭 self_report 或 quiz。改动是 `Change::Component`，命令 `update_progress`。关系白板（kind `relation_board`，规则在 `relation_board.rs`）是 `{ title, layout: force|radial, nodes: [{ key, label, card? }], links: [{ from, to, kind }] }`：节点引用已有的卡（`card`）或只有标签，`label` 写入时就存好（画的时候不查快照，卡之后改名不跟）；`from` / `to` 是节点的 `key`；位置不存，画的时候由 kb-layout 按布局名算。命令 `update_relation_board`（加节点、加关系、删除、换布局，节点和关系写 `key` 或标签都认）。
- `stroke(id, region, json)`：json 是整个 kb-domain `Stroke`：`tool`（pen | highlighter）、`points`（拟合后的控制点 [x, y, 压力]，所在空间的局部坐标）、`parent`（画在哪个框的实例里，空 = 根空间）、`members`（圈住的实例 id，空就是空间笔迹）、`anchor`（画下时成员中心的外接框）。`json` 可带 `page`（编辑页上的笔迹，kb-domain `page_anchor.rs`），这时 `region` 列是 Id(0)。改动是 `Change::Stroke`，命令 `draw`、`erase`。
- 组件和笔迹也在快照里（`Snapshot::components`、`strokes`，按 id 排），所以历史回放、`read_canvas` 一并倒回；`read_component { component_id, rev }` 取一个组件当时的数据。

`instance` 的版本键现在是 2（新加 `pad`），`region` 的也是 2（新加 `page`）。权威表不丢表，只按 `schema.rs` 的 `COLUMNS` 加列，新库也走同一步。

### 损坏和丢失

打开时 `kb-store recover.rs` 检查 `.kb/kb.sqlite`：上次正常关闭（关库时在 meta 记 `clean = 1`、打开时清掉，且没有 `-wal` 文件）只核对文件头（魔数、文件不比头里记的页数短）；否则（崩溃、强杀、另一个进程还开着）做 `quick_check`，它要扫整个库（十万卡 225 MB 约 1.7 秒）。只核对文件头时，页内的乱字节由 SQLite 读到时报 Corrupt。文件被截断、写进乱字节、结构坏了，就把它连同 `-wal`、`-shm` 改名成 `kb.sqlite.broken-<秒>`（不删），开一个新库，笔记、关系、索引从 Markdown 重建。文件被删而 notes 里有笔记，同样算。被锁、没权限这类错不算损坏，不挪文件。`Vault::recovery()` 返回 `Some` = 这次丢过东西：白板位置（区域、实例）、笔迹、组件、会话、复习记录和操作日志回不来，撤销历史清零。kb-app 打开后把全部笔记放进一个叫「恢复的笔记」的区域（kb-layout 力导向摆初始布局），右上角工具条下面安静显示一句「白板位置和聊天记录已丢失」十二秒，不弹窗。

- `bend(id, json)`：线的手动弯法（[line-bend.md](line-bend.md)），权威表；id 由关系两头和类型算出，`at` 记在两头中心的弦上（沿弦、离弦），每项限在 4 个弦长内。

### 备份和恢复

SQLite 里有一批不能从 Markdown 重建的东西（上表"可重建 = 否"的行：白板位置、笔迹、组件、会话、闪卡复习记忆 `review`、阅读位置 `reading`、操作日志、短编号、用量……），所以光复制 `notes/` 不算备份。手动备份把恢复整个库要的一切打成一个 zip：

- 库文件夹里除了下面几样之外的全部文件：`notes/`、`files/`、`inbox/`、`settings.toml`、`.kb/` 下的小文件（`theme.toml`、整理标记等）。不进包的：`.kb/kb.sqlite` 和它的 `-wal`、`-shm`（换成下一条的副本）、`owner.lock`、`.kb/logs/`、`.kb/cache/`、损坏时挪走的 `*.broken-*`。
- `.kb/kb.sqlite`：一致的副本，经写入线程跑 `VACUUM INTO`（`Store::backup_db`），活着的 WAL 库不直接复制文件，库开着、有人在写也不会拷到写一半。副本和打包文件夹在写入线程上连着做（`Store::backup_db` 的 `then`），期间写入排队，所以整个包是同一个时间点。备份目标不能在库文件夹里（`backup` 开头拒绝，否则会把自己的半成品和旧备份也打进去）；先写 `*.zip.partial`、做完才改名，程序退出和换库重启前先等进行中的备份做完（kb-app `ops::wait_backups`）。
- `kb-backup.txt`：格式标记。

恢复永远写进一个新文件夹（备份旁边的 `<备份名> 恢复`，被占就加序号），先写在 `.partial` 里、数据库过一遍 `quick_check`、通了才改名；坏包、路径越界的条目、目标已存在都报错，不留半成品，也从不碰当前库。恢复出来的库第一次打开按"上次没正常关"处理（`quick_check` 一遍），之后和别的库一样。实现只有 kb-store 的 `backup.rs` 一份，界面（设置页"知识库"一节的"备份""从备份恢复"两行图标钮，`library.rs`，后台线程 `backup_job.rs`，进展和结果走全局状态条）和命令行（`kb <库> backup <zip>`、`kb restore <zip> <新文件夹>`）共用。界面恢复完走换库的唯一一条路 `library::switch`（记成最近 / 上次的库，关窗口后自动重启进它）；文件名里的产品名取 `brand::NAME`。

## 3.4 白板、会话、历史版本

- 白板 = 全局空间里的一个区域，`canvas_id` 就是区域 id。每个会话记一个活跃白板。
- 每次操作让全局序号加一，同时记下被改对象的新版本号。
- 聊天里的 `CanvasRef` 只存 `{ canvas_id, rev }`。要看历史时，从当前状态沿操作日志倒着应用逆向改动，直到 `rev`，结果放内存缓存。不存整张快照。回放规则在 kb-domain `replay.rs`（`rewind` 倒放整张快照，因为双链要看全部节点才倒得对；`region_view` 再取区域内容），LRU 缓存和 `canvas_at` 在 kb-command `replay_cache.rs`，只读命令 `read_canvas { canvas_id, rev }`。删掉的节点，其他笔记指向它的双链关系回放后不会恢复。
- 侧边栏始终画最新版。
