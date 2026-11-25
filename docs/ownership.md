# 归属图

每份共享数据、每个执行时点只有一个主人：只有主人能改，别人经主人的入口提要求。读者：派包的协调者、并行开发的代理。

- 机器能列的（谁写哪张表、谁构造哪种 `Change`、哪里起线程）在 [system-map.md](system-map.md)，脚本生成；这里只写裁决：谁说了算。
- 线程许做什么、不许做什么见 [architecture.md](architecture.md) 第 3 节；写入流程见 [design/commands.md](design/commands.md)。
- 能机械判的唯一写者规则在 `scripts/`：命令层以外不建操作、不直接 apply（check-rules R4）；SQL 写语句只在 kb-store 写连接的几份文件里（R13）；新线程要登记（R14，黄）；kb-app 只在命令线程调 `exec`（check-deps 规则七）；插值只在 kb-motion（check-deps 规则六）。

## 1. 归属表

"时点"指在一帧或一次请求里的哪一步发生。主人一栏写 crate、线程、文件；入口是别人要改时唯一能走的路。

| 数据 | 主人 | 谁能读 | 谁能改（入口） | 时点 | 存在哪 |
|---|---|---|---|---|---|
| 笔记正文、标题、frontmatter 属性 | kb-store 写入线程（`core.rs`；写文件在 `core/write.rs`） | 所有人读快照 `Snapshot` | 命令（`create`、`patch`、`set_property`、`merge`、`supersede`……）→ `Change::Note` → `Engine::exec`；别的编辑器改文件 → `notify` → 写入线程扫描（`core/external.rs`），记成 `actor = external` 的操作 | 一次写入的第 4 步（先进 op_log，再临时文件 + 改名） | `notes/*.md` |
| 四种关系里的引用、语义关系、包含 | 同上（frontmatter 读写在 `md_relation.rs`） | 快照 | `connect`、`suggest`、`confirm_relation`、`reject_relation`、`propose_topic` → `Change::Note` | 同上 | 正文的 `[[…]]`、frontmatter `relations`、`children` |
| 空间父级、坐标、尺寸、样式覆盖（实例、区域） | kb-store 写入线程（`persist.rs`） | 快照 | `place`、`move`、`style`、`merge`、`propose_topic` → `Change::Instance` / `Region`；每次规划后 `nest.rs` 的 `follow` 补齐父级 | 一次写入的第 3 步（同一 SQLite 事务） | SQLite `instance`、`region` |
| 拖动中的位置、弯线预览 | 界面线程（`interact.rs` 的手势状态） | 只有界面自己画 | 松手才发一次 `move` / `bend`（经命令线程）；写入的快照回来前按预览画 | 一帧的输入处理 | 内存，不存盘 |
| 笔迹 | kb-store 写入线程（`persist.rs`） | 快照 `strokes` | `draw`、`erase` → `Change::Stroke`；框改了父级时 `nest.rs` 跟着改 | 写入第 3 步 | SQLite `stroke` |
| 组件数据（进度、关系白板） | kb-store 写入线程（`persist.rs`）；数据结构的规则归 kb-domain（`progress.rs`、`relation_board.rs`） | 快照 `components` | `update_progress`、`update_relation_board` → `Change::Component` | 写入第 3 步 | SQLite `component` |
| 线的手动弯法 bend | kb-store 写入线程（`persist.rs`） | 快照 `bends`；kb-scene `route::bent` 算三点 | `bend` → `Change::Bend` | 写入第 3 步 | SQLite `bend` |
| 闪卡复习记录 | kb-store 写入线程 | 读存储（`recall_state.rs`，只读连接） | `review`（只归用户）→ `Change::Review` | 写入第 3 步 | SQLite `review` |
| 操作日志、撤销所需的逆改动 | kb-store 写入线程（`op_log.rs`） | 命令层读（`undo`、`redo`、`read_canvas` 回放） | 只有写入流程本身；归档在写入线程空闲时（`maintain.rs`） | 写入第 3 步写 pending，第 5 步标完成 | SQLite `op_log`、`op_archive`、`meta.op_floor` |
| 快照发布 | kb-store 写入线程，唯一发布者（`feed.rs`，ArcSwap） | 任何线程不等锁地取 | 不能改，只能经写入产生新的 | 写入第 5 步；界面在命令线程回 `Reply` 或 `Changed::Data` 时换上（有请求没做完时不换） | 内存 |
| 撤销历史（"一次动作"的分组） | kb-app 命令线程（`ops.rs` 的 `undo` / `redo` 栈） | 只有命令线程 | 界面的动作、AI 一整轮（`Request::Record`）、定时整理的一整轮各记一组；撤销本身走 `undo` 命令（只归用户） | 每个请求做完 | 内存，关窗口即丢；权威记录是 op_log |
| 聊天会话、消息、内容块 | kb-store 写入线程（`persist.rs`） | 命令线程读（`chat_state.rs`，只读连接）；界面只持有 `ChatPane` 里显示要的那份 | `chat_session`、`chat_append`（AI 一轮在 kb-ai 的轮次线程里调）；`accept`、`decline` 改消息里的提议 | 写入第 3 步；流式文字先在轮次线程的通道里，落库后才算数 | SQLite `session`、`message`、`block` |
| 派生表：节点索引、双链索引、全文 | kb-store 写入线程（`index.rs`） | 搜索走只读连接 | 不能直接改；笔记变了由写入流程重建，派生表版本不符整批重建 | 写入第 5 步 | SQLite `node_index`、`edge_index`、`fts`（可重建） |
| 派生表：检索向量 | 算：kb-retrieval 后台线程（`worker.rs`）；写：kb-store 写入线程（`embedding.rs`，经 `Job::Vectors`） | 搜索走只读连接 | `VectorStore::put_vectors`，只有检索线程调 | 快照发布后通知检索线程，合并成一次再算 | SQLite `embedding`（可重建） |
| 主题文件 | 人（开发者改 `assets/theme/`，用户改 `.kb/theme.toml`）；程序不写 | 界面线程持有当前 `Theme` | kb-theme 轮询线程（`watch.rs`）看到修改时间变了 → `Changed::Theme` → 界面线程 `themes.rs` 重新加载、换上（版本号加一） | 一帧开头处理事件时 | `assets/theme/*.toml`、`.kb/theme.toml` |
| 单个实例、区域的外观覆盖 | 同"实例、区域"一行；覆盖文本的改法归 kb-theme（`patch_text.rs`） | 快照 | `style` | 写入第 3 步 | SQLite `instance`、`region` 的样式列 |
| 设置 | 未裁决，见第 2 节 | 现在六处各自读盘 | 换模型、改整理时间：命令线程 → kb-ai `settings.rs` → `kb_settings::set` | 不固定 | `.kb/settings.toml`（默认值编进程序） |
| 当前空间（进了哪些框） | 未裁决，见第 2 节 | — | — | 一帧的相机更新 | 内存，不存盘 |
| 视口、相机路径 | 界面线程（kb-app `camera.rs`） | 界面 | 进出框只有 `camera.rs` 一个入口；飞相机的插值交给 kb-motion | 一帧的相机更新 | 内存，不存盘 |
| 后台计算结果（裁剪缓存、聚焦排布、聊天预览） | 各自的后台线程（`background.rs`，一处一条） | 界面每帧不等锁地取 | 界面只交"最新的一份输入"，中间被盖掉的丢掉 | 界面交出后若干帧；没好之前画上一份 | 内存（ArcSwap） |
| 位图缓存 | kb-render `images.rs`（渲染器持有，解码线程只解码） | 渲染器 | 每帧查表，缺的交给解码线程 | 一帧的绘制；帧末淘汰 | 内存 |
| 每日整理的上次日期 | kb-ai `organize_due.rs`，在整理定时器线程上 | 同一线程 | 跑完一次整理写一次 | 定时器到点 | `.kb/organize-last` |
| API 密钥 | kb-ai（命令线程上调） | 命令线程 | 存密钥的请求经命令线程 | 请求时 | Windows 凭据管理器，不进文件 |
| 收集盒（规划中，P11c） | 未裁决，设计时定 | — | — | — | — |

## 2. 未裁决 / 欠账

还有两个主人、或主人不清楚的。修好一条就把它挪进第 1 节的表。

1. **当前空间**：kb-app 的 `Camera.path` 和 kb-scene 的 `Board.space`（经 `set_space` 同步）各存一份，界面有的地方读这个、有的读那个；`Bar.space` 又是一份。裁决：`Camera.path` 是唯一来源，白板每帧收 `here`。施工在 [roadmap.md](roadmap.md) 包 18。
2. **设置**：kb-app 里六处各自读 `settings.toml`（有的在界面线程上），整理定时器每次检查也重读；写是 `fs::write` 直接覆盖，读失败一律当没有文件。裁决：命令线程持有唯一一份，改了发 `Reply::Settings`，界面和定时器只读这一份；写改成原子写。施工在 [roadmap.md](roadmap.md) 包 19。
3. **整理定时器是第二条会写库的 kb-app 线程**：它在自己线程上跑整理，经命令层写入，跑完再把操作交给命令线程记撤销。写入本身仍由写入线程串行，不会错乱，但"谁在什么时候发起写入"有两处。裁决：并进命令线程的 `recv_timeout`，和包 19 一起做。
4. **一帧里有好几个 kb-ui `Ui`**：各层各自 `Ui::new`，命中靠各层的 `over` 和避让名单拼。裁决：一帧一个 `Ui`，命中表归 kb-ui。施工在 [roadmap.md](roadmap.md) 包 17。
5. **主题重新加载在界面线程上读盘**：`Changed::Theme` 到了以后，界面线程自己读文件、合并。主人是清楚的（界面线程持有 `Theme`），但读盘违反不卡顿规则。未排包；修法是在轮询线程里加载好，界面只换指针。
6. **双链索引 `edge_index` 只写不读**：写入线程每次都维护它，程序里没有读它的语句（[system-map.md](system-map.md) 第 4 段）。要么有人用它，要么删掉；未排包，交给下一次存储相关的包核实。
7. **收集盒**（P11c，[roadmap.md](roadmap.md)）：还没设计。设计时先在这里定主人：按"用户只记录、整理每天一次"的规矩，记下的东西应当和笔记走同一条写入路径（命令层 → 写入线程），不另起一个写者。

## 3. 并行开发撞车判据

派包前对照第 1 节和 [system-map.md](system-map.md)。两个包满足下面任一条就不并行，排成先后：

1. **同一行数据**：两个包都要改第 1 节同一行的主人、入口或存法（例如都改"设置"，都改"当前空间"）。
2. **同一文件**：两个包的文件范围有交集。共享的大文件（`window.rs`、主题 `default.toml`、`roadmap.md`）算同一文件，哪怕改的是不同段落。
3. **同一执行时点**：两个包都在同一条线程的同一步上加活或改顺序（例如都在写入第 5 步加东西、都在一帧开头的事件处理里换状态、都改命令线程的请求循环）。
4. **同一张注册表或同一个封闭集合**：都往 `Change` 加变体、都改 `Command::traits`、都改同一个 `ALL` 表的结构。只是各加一行条目的不算。

都不满足的可以并行，各自在自己的工作树里做。拿不准的按撞车处理。
