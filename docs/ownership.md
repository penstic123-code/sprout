# 归属图

每份共享数据、每个执行时点只有一个主人：只有主人能改，别人经主人的入口提要求。读者：派包的协调者、并行开发的代理。

- 机器能列的（谁写哪张表、谁构造哪种 `Change`、哪里起线程）在 [system-map.md](system-map.md)，脚本生成；这里只写裁决：谁说了算。
- 线程许做什么、不许做什么见 [architecture.md](architecture.md) 第 3 节；写入流程见 [design/commands.md](design/commands.md)。
- 能机械判的唯一写者规则在 `scripts/`：命令层以外不建操作、不直接 apply（check-rules R4）；SQL 写语句只在 kb-store 写连接的几份文件里（R13）；新线程要登记（R14）；kb-app 只在命令线程调 `exec`（check-deps 规则七）；插值只在 kb-motion（check-deps 规则六）；PDFium 只在 kb-reader（check-deps 规则十）。

## 1. 归属表

"时点"指在一帧或一次请求里的哪一步发生。主人一栏写 crate、线程、文件；入口是别人要改时唯一能走的路。

| 数据 | 主人 | 谁能读 | 谁能改（入口） | 时点 | 存在哪 |
|---|---|---|---|---|---|
| 笔记正文、标题、frontmatter 属性 | kb-store 写入线程（`core.rs`；写文件在 `core/write.rs`） | 所有人读快照 `Snapshot` | 命令（`create`、`patch`、`set_property`、`merge`、`supersede`……）→ `Change::Note` → `Engine::exec`；别的编辑器改文件 → `notify` → 写入线程扫描（`core/external.rs`），记成 `actor = external` 的操作；在软件外删文件、删卡包、不要 AI 卡时，笔记连同白板实例一起去掉，规则只在 `Snapshot::removal` | 一次写入的第 4 步（先进 op_log，再临时文件 + 改名） | `notes/*.md` |
| 卡包、闪卡标记 | kb-store 写入线程（同笔记） | 所有人读快照；读法在 kb-domain `deck.rs`（`Decks::read`、`mark`） | `deck_create`、`deck_edit`、`deck_delete`、`deck_move`、`flashcard`、`propose_card`、`accept_card` / `reject_card`（后两个只归用户）→ `Change::Note` | 同笔记 | `notes/*.md` 的 frontmatter（`kind: deck`、`flashcard`、`deck`、`color`） |
| 闪卡里的卡（题型、问题、答案） | 不存，从正文现算 | 所有人读快照，读法只在 kb-domain `card.rs`（`cards`） | 只有 `review` 第一次评一张没 id 的卡时，同一次操作里加 `Change::Note` 给那段补 ` ^id`；读的时候从不写；复习记录的身份是（笔记 id、卡片 id），卡片 id 存在 review json 的 `card` | — | `notes/*.md` 正文 |
| 四种关系里的引用、语义关系、包含 | 同上（frontmatter 读写在 `md_relation.rs`） | 快照 | `connect`、`suggest`、`confirm_relation`、`reject_relation`、`propose_topic` → `Change::Note` | 同上 | 正文的 `[[…]]`、frontmatter `relations`、`children` |
| 隐藏联系的概念 | kb-store 写入线程（`concept.rs`） | 只有 kb-retrieval 经 `VectorStore::concepts` / `concepts_unembedded`；kb-ai 只经 `Store::hidden_pairs` 拿卡对（带概念文字，只放进判断请求，不写进任何别处）；对人隐形，不进快照、Markdown、`search` / `read`、白板概要和聊天工具 | kb-ai 整理开头 `organize_concepts.rs` 经 `Store::put_concepts` 写文字；向量由 `Store::embed_concepts`（整理线程上算）经 `put_concept_vecs` 写；不进操作日志、不可撤销 | 每日整理 | SQLite `concept`（重算要花钱，自己一把版本键 `concept`） |
| 空间父级、坐标、尺寸、样式覆盖（实例、区域） | kb-store 写入线程（`persist.rs`） | 快照 | `place`、`move`、`style`、`merge`、`propose_topic` → `Change::Instance` / `Region`；每次规划后 `nest.rs` 的 `follow` 补齐父级 | 一次写入的第 3 步（同一 SQLite 事务） | SQLite `instance`、`region` 框的几何和往上走只有 kb-layout `space.rs` 一份（`up` / `down` / `chain` / `Spaces::of`）；点落在哪块区域只有 `Snapshot::region_at` 一份。 |
| 拖动中的位置、弯线预览 | 界面线程（`interact.rs` 的手势状态） | 只有界面自己画 | 松手才发一次 `move`（改大小时带 `size`）/ `bend`（经命令线程）；写入的快照回来前按预览画 | 一帧的输入处理 | 内存，不存盘 |
| 编辑页开着哪张、一半与否、滚动 | 界面线程 kb-app `page_view.rs` | 只有界面自己画 | `open`（聚焦看的"展开"、收集盒、关系里点名字）、返回钮 / Esc `close`、`toggle_half` | 每帧 | 内存 |
| 聚焦看开着哪张、飞到哪、卡里滚到哪 | 界面线程 kb-app `focus_view.rs` | 板上空着那张经 `Ui::hidden` 给白板 | 双击卡 / 回车 / 右键"打开" `open`（canvas.rs `open_card`）、点罩子 / Esc `close`（escape.rs `escape`） | 每帧 | 内存 |
| 笔迹 | kb-store 写入线程（`persist.rs`） | 快照 `strokes` | `draw`、`erase` → `Change::Stroke`；框改了父级时 `nest.rs` 跟着改；编辑页笔迹的 `page` 挂点在改块的同一个 `batch` 里跟着改（[design/editor.md](design/editor.md)）；阅读页 PDF 批注走 `PageAnchor::At::Pdf { page }`（[design/reading.md](design/reading.md)） | 写入第 3 步 | SQLite `stroke` |
| 组件数据（进度、关系白板） | kb-store 写入线程（`persist.rs`）；数据结构的规则归 kb-domain（`progress.rs`、`relation_board.rs`） | 快照 `components` | `update_progress`、`update_relation_board` → `Change::Component` | 写入第 3 步 | SQLite `component` |
| 线的手动弯法 bend | kb-store 写入线程（`persist.rs`） | 快照 `bends`；kb-scene `route::bent` 算三点 | `bend` → `Change::Bend` | 写入第 3 步 | SQLite `bend` |
| 闪卡复习记录 | kb-store 写入线程 | 读存储（`recall_state.rs`，只读连接） | `review`（只归用户）→ `Change::Review` | 写入第 3 步 | SQLite `review` |
| 操作日志、撤销所需的逆改动 | kb-store 写入线程（`op_log.rs`） | 命令层读（`undo`、`redo`、`read_canvas` 回放） | 只有写入流程本身；归档在写入线程空闲时（`maintain.rs`） | 写入第 3 步写 pending，第 5 步标完成 | SQLite `op_log`、`op_archive`、`meta.op_floor` |
| 快照发布 | kb-store 写入线程，唯一发布者（`feed.rs`，ArcSwap） | 任何线程不等锁地取 | 不能改，只能经写入产生新的 | 写入第 5 步；界面在命令线程回 `Reply` 或 `Changed::Data` 时换上（有请求没做完时不换） | 内存 |
| 撤销历史（"一次动作"的分组） | kb-app 命令线程（`ops/history.rs` 的 `undo` / `redo` 栈） | 只有命令线程 | 界面的动作、AI 一整轮（`Request::Record`）、定时整理的一整轮各记一组；撤销本身走 `undo` 命令（只归用户，一组 = 一个操作；整组撤不动退成一条条试，撤不动的留在栈里原位）；启动时的 settle 和系统页对齐走 `run`，不进栈 | 每个请求做完 | 内存，关窗口即丢；权威记录是 op_log |
| 聊天会话、消息、内容块 | kb-store 写入线程（`persist.rs`） | 命令线程读（`chat_state.rs`，只读连接）；界面只持有 `ChatPane` 里显示要的那份（含未点的提议）；它归外壳 `window.rs` 的 `App`、经 `Cx::chat` 借给每个页面，聊天类的 `Reply` 由外壳在 `App::reply` 先收进它，不管开着哪一页 | `chat_session`、`chat_append`（AI 一轮在 kb-ai 的轮次线程里调）；`accept`、`decline` 改消息里的提议；`search_chat` 只读扫会话 | 写入第 3 步；流式文字先在轮次线程的通道里，落库后才算数 | SQLite `session`、`message`、`block` |
| 派生表：节点索引、双链索引、全文 | kb-store 写入线程（`index.rs`） | 搜索走只读连接 | 不能直接改；笔记变了由写入流程重建，派生表版本不符整批重建 | 写入第 5 步 | SQLite `node_index`、`edge_index`、`fts`（可重建） |
| 派生表：检索向量 | 算：kb-retrieval 后台线程（`worker.rs`）；写：kb-store 写入线程（`embedding.rs`，经 `Job::Vectors`） | 搜索走只读连接 | `VectorStore::put_vectors`，只有检索线程调 | 快照发布后通知检索线程，合并成一次再算 | SQLite `embedding`（可重建） |
| 主题文件 | 人（开发者改 `assets/theme/`，用户改 `.kb/theme.toml`）；程序不写 | 界面线程持有当前 `Theme` | kb-theme 轮询线程（`watch.rs`）看到修改时间变了 → `Changed::Theme` → 界面线程 `themes.rs` 重新加载、换上（版本号加一） | 一帧开头处理事件时 | `assets/theme/*.toml`、`.kb/theme.toml` |
| 单个实例、区域的外观覆盖 | 同"实例、区域"一行；覆盖文本的改法归 kb-theme（`patch_text.rs`） | 快照 | `style` | 写入第 3 步 | SQLite `instance`、`region` 的样式列 |
| 设置 | 已裁决，包 19：命令线程（kb-app ops/ Worker，经 Ai 持有一份 Arc<Settings>） | （包 19 前）六处各自读盘 | 启动读一次（kb-command 在 vault.rs，kb-ai 与 [link] 在 Ai::reload），改设置（换模型、改整理时间）写完再重读；界面经 Reply::Opened / Reply::Ai 拿同一份，不读盘；写是 settings.toml.tmp + rename，只有 NotFound 才当没有文件 | 不固定 | `.kb/settings.toml`（默认值编进程序） |
| 当前空间（进了哪些框） | kb-app `Camera.path`（camera.rs），白板每帧经 `Board::frame` 收 `here`（包 18） | — | — | 一帧的相机更新 | 内存，不存盘 |
| 视口、相机路径 | 界面线程（kb-app `camera.rs`） | 界面 | 飞到框、飞到全部、飞到卡只有 `camera.rs` 一个入口；飞相机的插值交给 kb-motion；主地图只有一个空间，点区域名、双击区域空地、点位置栏都是镜头飞过去 | 一帧的相机更新 | 内存，不存盘 |
| 后台计算结果（裁剪缓存、聚焦排布、聊天预览、视图出数、媒体探测） | 各自的后台线程（`background.rs`，一处一条） | 界面每帧不等锁地取 | 界面只交"最新的一份输入"，中间被盖掉的丢掉 | 界面交出后若干帧；没好之前画上一份 | 内存（ArcSwap） |
| 位图缓存 | kb-render `images.rs`（渲染器持有，解码线程只解码） | 渲染器 | 每帧查表，缺的按 src 前缀交给像素来源：文件给解码线程，`page:` 给 kb-reader 文档线程（来源由 kb-app 注册） | 一帧的绘制；帧末淘汰 | 内存 |
| 文字排版、字形缓存 | kb-render `text.rs`（渲染器持有；排字线程只排版、取字形，不碰缓存） | 渲染器 | 每帧开画前 `prepare`：这一帧缓存没有的字整批交给排字线程（`crew.rs`，全程序一组）一起排版、拼行，同一个新字形只取一次（`glyphs.rs` `Fresh`），结果交回渲染器放进缓存 | 一帧的绘制开头，这一帧就画全；帧末淘汰 | 内存 |
| 每日整理的上次日期 | kb-ai `organize_due.rs`，命令线程看钟到点时写（起整理线程之前） | 同一线程 | 跑完一次整理写一次 | 定时器到点 | `.kb/organize-last`；整理跑完时 `organize` 自己另写 `.kb/organize-rev`（快照版本号，整理线程） |
| API 密钥 | kb-ai（命令线程上调） | 命令线程 | 存密钥的请求经命令线程 | 请求时 | Windows 凭据管理器，不进文件 |
| 本机 Claude Code 一轮的写入凭据（`crates/kb-command/src/grant.rs`） | kb-ai 轮次线程（开、作废） | 主人的 `kb_bridge::answer` 按令牌查 | `TurnGrant::call` 是带令牌的调用唯一的写法 | 一轮开始开，进程停掉后作废 | 内存 |
| 本机 CLI（Claude Code / Codex）的会话记录 | CLI 自己 | 软件不读不删，只在消息里记是哪个 CLI 和它的 id（`Block::CliSession`） | — | — | `%USERPROFILE%\.claude\projects\`、`%USERPROFILE%\.codex\sessions\` |
| AI 演示板（[design/ai-demo.md](design/ai-demo.md)） | 数据同"笔记"和"实例、区域"两行：`kind: ai_demo` 的枢纽卡 + 根空间一个框实例；"是不是演示板"只在 kb-domain `demo.rs`；不画进主白板只在 kb-scene `space.rs` 一处 | 快照；步骤从会话里的 `Block::DemoStep` 现算（界面）；收集盒里的一条由 kb-command `inbox` 的 `boards` 列出（带 `frame`，界面经 `Opens::Demo` 开） | AI：非命令工具 `demo_step`（kb-ai 会话线程，经命令层 `create` / `place`，actor = AI）；用户：保留、拿掉（kb-app 命令线程，各一次撤销）。聊天 AI 能动、能删任何白板上的东西（design/commands.md 4.3） | 一轮 AI 写入记一次撤销（`Request::Record`），「AI 改了 N 张」的撤回走 `Request::Revert` 整轮撤 | `notes/`、SQLite `instance`；步骤在 `block` |
| 收集盒（P11c，[design/inbox.md](design/inbox.md)） | 没有自己的数据：= 存好的查询 `[views.inbox]`（没摆到白板上的非主题卡），主人是 kb-command `query.rs` | 任何人 `query { view: "inbox" }` | 进盒 = 建一张不摆的卡（`create`、不带位置的 `attach`、导入）或从白板拖回 `unplace`（含子白板整棵子树原子撤回）；出盒 = `place` | 每次查询现算 | 不存 |
| 卡本身的查询键（`created`、`updated`、`boards`、`topics` 等） | kb-command `query.rs`；登记只在 [design/properties.md](design/properties.md)「卡本身的键」 | 查询、视图出数 | 加键改那张表和 `query.rs`，别的设计只链过去 | 查询时现算 | 不存 |
| 附件文件 `files/` | kb-store `files.rs` 的 `Store::import_file`（唯一往 `files/` 放文件的代码；先写 `.import-<pid>-<n>.tmp`，再硬链接占正式名字，已存在就失败，正式名字下永远没有半截文件；同名且内容相同就复用那份，同名不同内容加后缀） | 图片解码、文档线程、导入 | `attach`（命令层）、kb-import、`excerpt` 的截图都调它；撤销不删文件 | 命令执行前先复制，再提交改动 | `<vault>/files/` |
| 文件变卡、文件插进笔记 | kb-command `attach`（唯一的命令；`into` 插进已有笔记，不给 `pos` 就进收集盒） | — | 画布拖入、编辑页 / 记录页插图、导入单张图片和音视频都走它 | 一次写入 | — |
| 导入（批量）、投递口 | kb-import 两条线程：导入（`spawn`，kb-import）和投递口（`watch`，kb-import-drop；监听 `inbox/` 和 `[import] drop_dirs`） | 收集盒页读进度（`Event::Progress`） | 建卡拼成 `batch` 经 `Submit` 交给调用方（kb-app 命令线程 / kb-cli 直接调命令层），自己不调 `exec`；`Report::ops` 交回记成一次撤销；投递口每个文件的操作 id = `drop-<fnv64(文件名+内容)>`，经 `Ctx::op` 去重 | 后台，按批 | 卡进 `notes/`，附件进 `files/` |
| 导出 | kb-import `export` 模块（kb-export 线程）一处写目标文件夹 | 设置页读进度（`Event::Progress`）、`Report::dir` 给"打开文件夹" | 只读快照和 `files/`，不写知识库、不调 `exec`；目标须不存在或为空、且不在库里 | 用户点导出 | 库外的目标文件夹 |
| PDFium、PDF / EPUB 渲染、取字、OCR | kb-reader 文档线程，唯一持有 PDFium（不能并发），一个优先队列：看得见的页 > 预取 > 文字层 > 导入取字和 OCR | 渲染器经像素来源取页图；导入线程收取字结果 | 各拿一个 kb_reader::Client，经 open / want 交活（want 整份换掉自己没做完的），不另开 PDFium | 按需；导入的活随时让路 | 内存（页图走位图缓存） |
| 派生表：附件文字 | 算：kb-reader 文档线程；写：kb-store 写入线程（经存储接口；`attach_index.rs` 由 `Core::put_extract` 和 `index::put` 调用） | 检索、`read`、阅读页文字层（扫描版）；`Store::attachments` / `attachment_hit` / `take_attachment_dirty`（kb-retrieval 后台线程、`read`、`search`） | 只有取字结果写入；派生表版本升级时不清（重算贵） | 取完一份写一次 | SQLite `extract` |
| 派生表：摘录位置 | kb-store 写入线程（`index.rs`，从摘录卡的 `source` 字段解析） | `Store::excerpts` | 不能直接改；摘录卡变了由写入流程重建 | 写入第 5 步 | SQLite `excerpt_index`（可重建） |
| 读到哪 | kb-store 写入线程 | 阅读页 | 阅读页翻页停下时经命令线程交存储接口；不进操作日志 | 节流写 | SQLite `reading` |
| 附件取出的文字、名字→哈希 | kb-store `extract.rs`（写入线程，`Store::put_extract(name, stamp, hash, pages)` 不等落盘） | `Store::extract` / `has_extract` / `extract_stamps`（IN4 检索、阅读页、打开时补取） | kb-reader `extract::Extractor` 的 done 回调（文档线程最低档，文件哈希只在这里算）；排队入口只有 `Vault::on_import`（`import_file` 之后）和打开时的后台扫描（只排 `extract_file` 里没有或大小、修改时间变了的） | 放进文件、打开库 | SQLite `extract`、`extract_file`（重算贵） |
| 短编号 `#n` | kb-store `short_id.rs`（R13 名单）写入线程（AUTOINCREMENT 保证唯一） | 命令层 `model_text.rs`（唯一的换算处） | `render` 第一次给模型看某个 id 时经 `Store::short_ids` 分配；永不改 | 工具调用时 | SQLite `short_id`（不可重建） |
| 摘录位置索引 | kb-store `excerpt_index.rs`（写入线程，随 `index::put` / `del`） | `Store::excerpts`（检索、导出按书查摘录用；阅读页画标记不读它，从快照的 `excerpt_at` 属性和 `excerpt_of` 关系现算，kb-app `read_page/data.rs`） | 笔记写入时由 Markdown 解析 | 每次写笔记 | SQLite `excerpt_index`（可重建） |
| 卡的 `updated` 键 | kb-store `updated_index.rs`（写入线程，`absorb` 里随改动写；派生表重建后从 op_log 重算一次，meta `updated_filled` 记着；启动重建时外部删掉的卡连这一行删） | query 键 `updated`（只排序、比大小），经 `Snapshot::updated` | 不能直接改；撤销是新操作，值前进 | 写入第 5 步 | SQLite `updated_index`（可重建） |
| 读到哪 | kb-store `reading.rs`（写入线程） | `Store::reading`（阅读页） | 翻页停下时经命令线程 `Store::set_reading` | 翻页停下 | SQLite `reading`（不可重建） |
| 地图镜头与排序 | kb-store `map_state.rs`（写入线程） | `Store::map_views` / `map_view`（白板页） | 切换地图时经命令线程 `Store::set_map_view` | 切换地图 | SQLite `map_state`（权威表，不进撤销） |
| 要点、组摘要 | 算：kb-ai `organize_concepts.rs`（每日整理开头那一个请求，和概念一起写）；写：kb-store 写入线程（`gist.rs`） | 只经 `Store::gist(id, 当前 hash)` 读，hash 不符返回空 | `put_gists`（`remove` 顺手删已不是活卡的行），只有整理调 | 每日整理 | SQLite `gist`（重算花钱，不随索引重建清） |
| 模型用量 | kb-store 写入线程 | kb-cli `usage` | kb-ai 轮次线程每次请求结束经 `Store::add_usage` 写；不进操作日志 | 每次请求结束 | SQLite `ai_usage` |
| 每日整理的步骤顺序 | kb-ai `organize.rs` | — | 别的设计要在整理里加步骤，改这一处的顺序：备份（[design/sync.md](design/sync.md)）→ 要点（[design/tokens.md](design/tokens.md)）→ 第一步 → 第二步 | 整理到点 | — |
| 视图、表格组件、自建页面 | 同"组件数据"和"实例、区域"两行（`view`、`sheet` 是组件种类，规则在 kb-domain `view.rs`、`sheet.rs`；自建页面是带 `page` 标记的区域，`region.page` 列，模板和加块的换算只在 `crates/kb-command/src/page_template.rs`；固定系统页和模板对齐只在 `page_sync.rs`，打开库时 kb-app `ops/mod.rs` 开库后发 `update_page { sync }`，不进撤销） | 快照；视图的行由 kb-app 后台出数；页面上拖着的那块、滚到哪是 kb-app `user_page/` 的界面状态（日程页是系统页：模板 `plan`，`Snapshot::pages()` 不列它，点亮的目标、拖着的卡是 kb-app `plan_page/` 的界面状态，点亮筛选盖在 `Views` 里的行上） | `update_view`、`update_sheet`、`update_page`、`move`（也收组件 id 和 `size`；页面松手是一个 batch 的 move） | 写入第 3 步 | SQLite `component`、`region` |
| 导航页面表、亮哪一行 | kb-app `rows()`（page.rs，唯一一张表；胶囊六项 + 右上四枚写在表里，开机页 `START`；自建页面从主页进，不加行）；亮哪一行只由外壳 `route`（window.rs）写，`Nav::mark(Opens)` | 界面 | 加入口 = 表里加一行 + 一个页面文件；页面要去哪只交 `Cx::open`（盖层页交 `Effect::Go`），不碰 `nav.current`（check-rules 管） | 一帧 | 代码 + 快照 |
| 全局状态条（"已…　撤销"、后台失败的一句话） | kb-app `notice.rs` 的 `Notice`，住在 `Nav` 里（外壳 `App` 持有，每页的 `layers::run` 同一处画；时长主题 `[motion] notice_hold`） | 界面 | 只调 `Notice::show(text, undo)`：外壳收到 `Reply::Failed` 时说；页面（打开时的提示、拖入读不了、样式没改）说；点撤销图标 = Ctrl+Z（页面读 `undo_clicked`）。命令线程 `Worker::fail` 记失败，请求本来只回 Done 时换成 `Reply::Failed` | 12 秒或下一句 | 内存 |
| 盖层页的页底 | 外壳 `layers::cover_back`（主题 `[ui.cover_back]`）整窗铺并挡指针；页自己不铺不挡，不 claim | 界面 | 盖层页要底色只交外壳 | 一帧 | 代码 + 快照 |
| 盖在白板上的页开着哪一页 | 界面线程 kb-app `overlays.rs` 的表（`Overlays`，白板页面持有；闪卡、设置、主页、日程、收集盒、阅读，同时只开一个） | 白板页面对表循环：画、事件、egui 输入框、命令线程回答、键盘（只给最上面那页）、Esc（`Overlay::back`） | 去哪一页经 `BoardPage::open`（先全收起再开）；页要外壳做的事交回 `Effect`，`BoardPage::apply` 一处路由 | 每帧 | 内存 |
| 由设置生成的主题覆盖（字体、风格） | kb-app `themes.rs`，插在磁盘 default.toml 和用户 `theme.toml` 之间（风格层已退役）；程序仍不写主题文件 | 界面线程的 `Theme` | 改设置（设置页只写 `settings.toml`）→ 重新合并、版本加一 | 设置变了时 | 不存（由设置算） |
| 音频播放、交给系统播放器 | kb-app `player.rs` 的播放线程（全程序唯一的音频输出，同一时间一条；视频、解不开的录音也由它交给系统默认程序） | 界面每帧取"在放哪条、放到哪" | 双击录音卡放 / 暂停，双击视频卡打开 | 按需 | 内存 |
| 知识库的主人（哪个进程开着库） | `kb-store/src/owner.rs` 的主人锁 `.kb/owner.lock`（系统文件锁）；拿着它的进程开 kb-bridge 管道线程（kb-app 一定开，kb-mcp 自己当主人时开） | kb-cli、kb-mcp 经 `kb_bridge::Link` | 程序 `kb_bridge::claim`（请 kb-mcp 让出、等一次性命令）；别的进程只转发命令调用（`kb_bridge::Call`），不自己开库 | 打开库时；每次转发的调用在主人的命令线程 / 本进程命令层 | `.kb/owner.lock`（空文件，只当锁） |
| 用户正在看什么（`kb_bridge::View`：眼前的白板 / 子白板、选中） | kb-app 命令线程里的一份副本（`ops/mod.rs` `Worker::view`） | 回答转发来的 `board_summary`、`here`（kb-bridge `view.rs`） | 界面 `chat/looking.rs`：变了才发 `Request::Viewing` | 每帧页面画完后比一次 | 不落盘 |
| 备份 | kb-store `backup.rs`（一致点由写入线程的 `Job::Backup` 给；慢的复制在备份线程） | 设置页、单卡找回 | 一键备份、每天整理前一次；恢复先自动备份当前 | 每日整理之前 | `[backup] dir` |
| 同步：中转文件夹、HLC | kb-sync 同步线程（只写本设备的 `devices/<id>/`） | 同一线程 | 远端操作解密排序后作为请求交给命令线程，kb-command `apply_remote` 按字段合并后走写入路径；op_log 的来源设备、HLC 两列仍归写入线程 | 收到新段时 | 同步盘中转文件夹；SQLite `op_log` 两列 |
| 卡面图集、界面材质小样、烘焙队列（〔另一版本 paperdesk 分支，PD2〕[design/paper-desk.md](design/paper-desk.md) 第 3 节） | kb-render `paper/`（渲染器持有） | 渲染器 | 渲染器每帧报缺的卡面键；kb-app `stage.rs` 交 kb-scene `face.rs` 出版面图元（限张数），下一帧带进 `Prim::Paper.face`；别处不建卡面 | 一帧开头烤，限时 `[paper] bake_ms`（`assets/render/defaults.toml`）；帧末淘汰 | 显存 |
| 背景虚化那一级（〔已设计未施工，PD0 / PD4a〕） | kb-render `paper/` | 渲染器 | `Prim::Backdrop.key` 由 kb-app 给，变了才重画、重模糊 | 打开卡、子白板浮起时 | 显存 |
| 弹簧的位置和速度（〔另一版本 paperdesk 分支，PD1〕） | kb-motion `spring.rs` | kb-scene、kb-app 读值和 `velocity` | 只有 kb-motion 走；参数在主题 `[motion.spring.*]` | 每帧 | 内存 |
| 浮起的子白板这一叠（〔另一版本 paperdesk 分支，PD4a〕：取代缩放进框和飞进框） | kb-app `Camera.path`（同"当前空间"一行，只换了意思：path = 浮起的这一叠） | 白板每帧经 `here`；面包屑 | 双击子白板压一层；Esc / 右键 / 点板外 / 点面包屑弹出；搜索、聊天跳转一次摆好；缩放不再改 path | 一帧的相机更新 | 内存 |

## 2. 未裁决 / 欠账

还有两个主人、或主人不清楚的。修好一条就把它挪进第 1 节的表。

1. **当前空间**：已裁决（包 18）。唯一来源是 `Camera.path`；`Board::frame(snap, view, here, theme, ui, now)` 每帧收 here，白板、工具条都不存；聚焦、搜索挂在白板页面（board_page.rs）上，按 `camera.here()` 取结果；settle 并进 Interact（旧树状图视图已于 2026-11-28 移除）。
2. **整理定时器**：已裁决（性能包）：检查归命令线程（按截止时刻），整理在整理线程上跑，句柄和取消标志归命令线程，撤销分组由命令线程在 `Request::Organized` 时记；整理期间请求照常处理。
3. **一帧里有好几个 kb-ui `Ui`**：已裁决，已做（包 17）：一帧一个 Ui，命中表归 kb-ui（hits.rs）；kb-app 只定层序（layers.rs 的 Layer 常量）。
5. **主题重新加载在界面线程上读盘**：已裁决，已做（themeslim）：主题重载和设置页三张小桌面在后台线程算，好了才换上；部件名登记在 kb-ui `parts.rs`，主题加载后核对。
6. **双链索引 `edge_index`**：已核实，有人读：`index.rs` 的 `linkers` 读它（标题变了、要重写哪些笔记的链接），`core.rs` 的 `relink` 用它。保留，不删。

## 3. 并行开发撞车判据

派包前对照第 1 节和 [system-map.md](system-map.md)。两个包满足下面任一条就不并行，排成先后：

1. **同一行数据**：两个包都要改第 1 节同一行的主人、入口或存法（例如都改"设置"，都改"当前空间"）。
2. **同一文件**：两个包的文件范围有交集。共享的大文件（`window.rs`、主题 `default.toml`、`roadmap.md`）算同一文件，哪怕改的是不同段落。
3. **同一执行时点**：两个包都在同一条线程的同一步上加活或改顺序（例如都在写入第 5 步加东西、都在一帧开头的事件处理里换状态、都改命令线程的请求循环）。
4. **同一张注册表或同一个封闭集合**：都往 `Change` 加变体、都改 `Command::traits`、都改同一个 `ALL` 表的结构。只是各加一行条目的不算。

都不满足的可以并行，各自在自己的工作树里做。拿不准的按撞车处理。
