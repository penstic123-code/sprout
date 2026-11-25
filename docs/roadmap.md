# 路线图和状态（唯一的施工入口）

每个阶段拆成几个包，一个包一个代理，包与包之间只通过 [architecture.md](architecture.md) 第 2 节的 crate 边界打交道。P1–P4 是最小可用闭环。
设计细节在 [design/](design/)，这里只写做什么、做到哪；包状态：未开始 / 进行中 / 已合（带提交号）。

| 阶段 | 状态 |
|---|---|
| P0 实验 | 已合 ba786ce |
| P1 骨架和画布 | 已合 ba786ce |
| P2 存储和命令 | 已合 ba786ce、184549a、65f9a7b |
| P3 画布上动手 | 进行中 |
| P3b 地图层级和地名 | 已合 c203c42，待负责人确认 |
| P4 聊天和模型 | 已合 1735ec5、1cc747b、2d6d401（合并 71d70df），待负责人确认 |
| P5 历史回放、进度、手绘 | 包 ① 已合 b73223d，包 ②③ 已合 960f366，待负责人看进度卡和笔迹的样子 |
| P6 关系白板 | 包 ①③④⑤⑥ 已合 cacd81a，包 ② 已合 e54f6b6 |
| P6b 检索 | 后端已合 e7a652f、cf6a65f、859ea73，稳健性 c9b3ad4 |
| P7 草稿、每日整理、MCP | 包 ① 已合 cacd81a，包 ② 已合 d0daaed、33a5689，包 ③ 已合 c7700a5 |
| P7b 自动整理 | 包 ① 已合 e24806d，包 ②③④ 已合 062db16（合并 6afd6d8） |
| P9 借鉴 MarginNote | 包 ① 聊天栏部分已合 758b96c（白板卡片里的链接待做），其余未开始 |
| P10 嵌套空间和枢纽 | ① 网页样张已合（含看图后的 5 项修改），多层枢纽算法已合，中心卡枢纽和最上层数量已调（见 review/2026-11-24-pivot-tune.md）；进软件的施工方案已定（design/space-build.md），② 框内坐标已合，③ 两层裁剪和框已合 86d272b（perf-gate 待空闲机器），④ 进出框和面包屑已合 c6aa06d，⑨ 已合，⑧ 已做待合，⑤–⑦ 未开始 |
| P11 侧边导航和编辑页 | ① 网页样张已合，待负责人看样 |
| 视觉语言改版 | 已合（分支 vis2，规则见 [design/visual-language.md](design/visual-language.md)）：全线描、白纸墨线淡彩、四种形式、标题字体 PB Hand；旧皮肤和 chalk / kraft / riso 风格已退役留档（`assets/theme/retired/`）。线描手账已是默认（已合 sketchrs）：收笔变细、手画弧线连线、线描小图标、荧光笔、胶带、便签微歪；旧默认留作 `retired/styles/plain.toml` |
| P11b 目录 + 卡片流页 | 设计已定 |
| P12 闪卡页 | 后端已合（b3ff35c，design/recall.md）：FSRS-5 排期、`review` / `review_queue`（分数只认用户本人）、复习记录存 SQLite 并写回进度；闪卡页界面和复习时的 AI 提示未开始 |
| P13 主页看板 | 未开始 |
| P14 日常管理 | 数据层已合（2eaa570，design/properties.md）：待办 = 带 `due` 的卡，`set_property` 勾掉，"今天" = `query { view: "today" }`；"今天"页面和主页待办界面未开始 |
| P15 表格组件 | 未开始 |
| P16 数据库视图 | 查询层已合（2eaa570）：`query` 筛选、排序、分组、枢纽成员；视图页面和视图怎么存未开始 |
| 其余 | 未开始 |

## 下一步（2026-11-25 交接）

1. 视觉统一（负责人 2026-11-25：要质感，不要光滑低幼的卡通感；全应用用同一套视觉语言）：
   - 已合：
     - 聊天栏和控件（`shots/chrome2/`、`shots/chrome3/`）；
     - 卡片和纸（`shots/paper2/`）；
     - 卡片上的真实位图（`shots/image/`）；
     - 远近统一：所有纸都从 `kb-scene/src/sheet.rs` 画，标签级就是同一张纸，远看是写着淡墨条的纸，连线只用墨色（`shots/far/`）。
     - 规范在 `design/visual-language.md`。
   - 还没做：聊天里嵌入的白板预览在截图里是空的，原因没查。
2. P10 嵌套空间正式进软件（最大的一块）：方案在 [design/space-build.md](design/space-build.md)，包和顺序在下面 P10 一节。全景的卡顿（第六批审查条 1、2）由两层裁剪一起解决，做完在空闲机器上跑 `scripts/perf-gate.ps1`。
3. P10 合完后先做一次全库自上而下审查，再开 P11。
   - 按 crate 分组，多个审查者并行，只读。
   - 查 bug、是否系统化（重复入口、散落的规则、同一件事两套实现）、耦合和依赖方向、死代码、过度设计、逐帧开销、字面量。
   - 每条发现都要核实。机械能判的规则写进 `scripts/`，不写成文字提醒。
   - 结论写进 `docs/review/2026-11-25-topdown.md`；要修的拆成包，写在本节下面。
   - 修完跑一次全套测试，并在空闲的机器上跑 `scripts/perf-gate.ps1`。
4. 然后 P11 编辑页、P11b 目录 + 卡片流、卡片样式自动认和"换样子"按钮，再往后 P12–P16。

## P0 实验

- 状态：已合 ba786ce（`spikes/`）。三个实验和结果见 [design/spikes.md](design/spikes.md)。

## P1 骨架和画布

- 包：① workspace + `kb-domain` 类型；② `kb-theme` 读取、合并、热重载 + `kb-motion`；③ `kb-scene` 的 LOD 和节点绘制清单；④ `kb-render` + `kb-app` 窗口、平移缩放。
- 交付：打开窗口，看到 2000 个假节点；滚轮缩放、拖动平移；点 ↔ 标签 ↔ 卡片原地过渡；悬停卡片有状态变化。
- 退出：改 `theme.toml` 的颜色、渐变、圆角、阈值、动画时长、状态样子，一秒内生效；依赖方向检查通过；「负责人确认」三级缩放的样子和手感。
- 结果（2026-11-24）：做完，待负责人确认。双击 `bin\kb-app.exe`；改旁边的 `bin\theme.toml`（或 `assets\theme\default.toml`）保存后约 0.2 秒生效，写错继续用旧的。截图 `shots\p1\`（`kb-app --shots <目录>` 重新生成：两种窗口 × 六个缩放、两段级别过渡的中间帧、悬停、铅笔/干净线条对照）。依赖检查 `scripts\check-deps.ps1` 通过。渐变填充没做（P4 和毛玻璃一起）；系统"减少动态效果"的读取没接（`Motion::reduced` 已留好）。启动慢的问题已在 P2 集成时解决（Vulkan 优先，见第 1 节）。
- 状态：包 ①②③④ 已合 ba786ce。

## P2 存储和命令

- 包：① Markdown 读写 + 索引重建；② SQLite 表 + 写入线程 + 操作日志；③ `Change` 及逆操作 + 快照发布；④ 命令 `create / patch / place / move / connect / read / search / batch / undo` + `kb-cli`。
- 交付：命令行能建卡、改卡、放到白板、连关系、撤销；画布显示真实数据。
- 退出：第 10 节的四个测试通过；删掉索引表后能从 Markdown 重建出一样的结果。
- 结果（2026-11-24）：四个测试通过（数据往返、崩溃恢复在 `kb-store/tests`；撤销、并发写在 `kb-cli/tests`，因为 kb-command 不能依赖 kb-store，只有 kb-cli 同时接着两边）。与方案的出入：① `expected_revision` 是全局序号（不是单个对象的版本），命令不指定时用 plan 时看到的版本；② 双链按标题解析，标题重名的不解析（不自动猜），同名笔记晚于链接建立时要等重建才连上；③ 双链扫描在 `kb-domain/src/link.rs`（手写，不引 pulldown-cmark），改名要用它；④ `notify` 文件监听没做（不在 P2 的包里），启动时总是整库重扫重建索引；⑤ `place` 在区域不存在时顺带建区域；⑥ 同一次操作（`batch`）里不要两次改同一个对象。
- 集成（2026-11-24，审查见 `docs/review/2026-11-24-p1p2.md`）：画布显示真实数据。`kb-app [知识库文件夹]`，不写就用 `%APPDATA%\knowledge-engine\demo-vault`；空库第一次打开时经命令层写入 127 张中文学习笔记（`assets/demo/notes.txt`，四个区域、包含关系、双链、语义关系）。快照经 `kb_store::Feed` 发布，界面订阅后重画；写入线程空闲时每秒核对 meta 表的全局序号，kb-cli 等别的进程写入后画布约一秒内跟上。假数据只留给性能测试（`kb-app --fake`）。新增 `style` 命令（给实例或区域写样式覆盖）。存储：外键（推迟到提交时检查）、`busy_timeout`、`BEGIN IMMEDIATE`、`instance` 按区域索引、预编译语句、fts 按 rowid 删除；同一次操作里互相链接的笔记不论先后都能连上。截图 `shots\integration\`。
- 状态：包 ①②③④ 已合 ba786ce；审查修订和集成见 184549a、65f9a7b。

## P3 画布上动手

- 包：① 选中、拖动、框选（命中检测 + rstar）；② 双击建卡、卡片上的 egui 输入框编辑；③ 撤销 / 重做快捷键；④ `kb-ui` 基础控件：按钮、图标按钮、菜单、列表、面板、滚动。
- 交付：不用命令行也能建卡、写字、移动、撤销。
- 退出：界面上的每个动作在 `op_log` 里都有一条记录；拖动 500 张卡片不掉帧；中文输入通过 8.2 的全部条件。
- 结果（包 ①②③，fdffe52）：手势定为左键拖空白处 = 框选，右键或中键拖 = 平移，滚轮 = 缩放；双击建卡和编辑只在卡片级别生效。redo 是命令：重做 = 把被撤销操作的改动作为一次新操作再执行，同一次撤销不能重做两遍，batch 里不能 redo。建卡 = create + place 两个操作，按"一次动作"成组撤销。真窗口里的输入法和编辑框位置还没实测。
- 批审（[review/2026-11-24-p3.md](review/2026-11-24-p3.md)）：写入移出 UI 线程（kb-app 的命令线程发给写入线程，拖动松手后卡片按预览位置画到快照回来）；建卡改成一个 batch（batch 按顺序规划，`"$N"` 引用前面的结果）；AI 一轮对话发 `SessionEvent::Action`，作为一次动作撤销；边框只剩 `Pen::border` 一个入口；DrawList 有了裁剪，列表半行、面板展开过渡用上；kb-store 派生表带版本号，旧库自动重建。拖动 500 张的帧时间见审查第 19 条。
- 状态：包 ①②③ 已合（fdffe52），包 ④ kb-ui 已合（447aefa，截图 `shots/ui/gallery.png`；还没接进 kb-app，P4 包 ① 接）；批审修订见审查文档。待负责人试：拖动、建卡、编辑、撤销（真窗口里的输入法还没实测）。
- 白板外观大修（分支 ui）：卡片不再相互压住（演示库格子步长取主题 `[layout] tree`）；连线从四个连接点出发走圆角折线（`route.rs`）；每个分支一种柔和色（`[tree]`）；底部工具条居中、加新建卡片按钮，双击空白处在任何缩放都能建卡（不在卡片级时镜头先拉近）。截图 `shots/ui/before/`、`shots/ui/after/`。包含关系改画成嵌套框是下一个包。

## P3b 地图层级和地名

- 包：① 层级计算（包含关系 + 区域 → 上层 / 下一层，迟滞）；② 地名：位置、避让、字号来自主题；③ 换层淡入淡出（kb-motion）。
- 设计见 [design/visual.md](design/visual.md)「按层级显示和地图文字」。
- 交付：任何缩放下最多两层带文字；放大进入主题时子层淡入，地名按优先级避让。
- 状态：已合 c203c42，待负责人确认。截图 `shots\map\`（`kb-app --map-shots <目录>`）：两种窗口 × 四种缩放、两次换层的中间帧、七种风格各两张。实验室同一个算法（`lab/map.js`），假数据改成每簇一个区域、树边都是包含关系。

## P4 聊天和模型（闭环完成）

- 包：① 聊天侧栏，用 `kb-ui` 自绘（内容块、流式显示、Markdown 渲染、背景模糊）；② `ModelProvider` + Claude 接入 + 密钥存取；③ 会话循环、工具定义生成、活跃白板概要；④ `embed` + 聊天内白板预览纹理。
- 交付：和 AI 说话，AI 建卡、改卡、连线，白板实时变化；消息里嵌着白板；AI 的每一步可以撤销。
- 退出：连续 20 轮对话中 AI 优先改已有卡片而不是重复新建；AI 的操作全部带 `actor = ai` 和会话 id；断网、密钥错误时界面给出状态而不卡死；「负责人确认」整体观感。
- 状态：包 ②③ 后端已合（1735ec5、1cc747b）：kb-ai（Claude provider + 假模型、会话循环、工具定义由命令注册表生成、embed）、会话表、`kb <库> chat`；假模型测试通过，真 API 未实测。包 ①④ 已合（2d6d401，合并 71d70df；第三批审查见 [review/2026-11-24-batch3.md](review/2026-11-24-batch3.md)）：kb-ui 接进 kb-app（winit 事件 → `Input`，`animating` 进重绘判断），左边聊天栏（会话标题、新对话、虚拟化消息列表、用户气泡、Markdown 段落 / 粗体 / 列表 / 行内代码、流式逐步出现、工具调用一行淡字、egui 输入框 + 发送 / 停止、可收起），AI 一轮 = 一次撤销，消息里嵌的白板预览（同一个 kb-scene，按区域 / 版本 / 主题版本 / 尺寸缓存，角上标版本号，点一下右边白板聚焦到那块区域；历史版本先画当前状态），设置面板填密钥、选模型，`kb key set` / `kb key clear`。没有密钥时用假模型，角上显示"假模型"。截图 `shots/chat/`、`shots/batch3/`（`kb-app --shots <目录>`，聊天部分在系统临时目录新开的演示库里真跑一轮假模型，不碰打开的库）。没做：背景模糊（DrawList 还没有模糊图元）；预览没画成纹理，是把绘制清单裁进卡片（见 chat/preview.rs 文件头）；活跃区域只记在内存里。真窗口、真 API 未实测。

## P5 历史回放、进度、手绘

- 包：① 操作日志倒放 + 缓存，聊天里的旧白板显示当时的样子；② `progress` 组件 + `update_progress` + `ProgressRef`；③ `draw` 命令 + 笔迹绘制。
- 退出：翻到 100 条操作之前的嵌入白板，半秒内显示且内容正确；笔迹可撤销（已满足：`kb-cli/tests/progress_ink.rs`）。
- 状态：包 ① 后端已合（b73223d）：只读命令 `read_canvas { canvas_id, rev }`，2000 节点的库里回放 100 条约 30 ms，命中缓存约 3 ms；缓存大小是知识库设置 `[replay] cache_size`（默认在 `assets/commands/defaults.toml`）。界面已接：预览卡画嵌入时那个版本（命令线程取 `read_canvas`，取到前安静的底、取到后淡入），不是最新版时角上有"当前"小按钮切到最新版（再点切回）；截图在 `shots/p5/`。已知局限：删掉的节点，其他笔记指向它的双链关系回放后不会恢复。包 ②③ 已合（960f366）：`progress` 组件（Component trait 的第一个实现，kb-scene `components/`）+ 命令 `update_progress`（verified 只凭用户自评或问答）+ 聊天里的 `ProgressRef` 进度卡（按版本取 `read_component`）；手绘工具条（画笔、荧光笔、橡皮擦、套索）、命令 `draw` / `erase`、语义笔迹跟着成员走，设计在 [design/visual.md](design/visual.md)「组件和手绘」、[design/data.md](design/data.md) 3.3；截图在 `shots/p5b/`，第五批总览在 `shots/batch5/`。待负责人看进度卡和笔迹的样子；触笔压感没有真机试过（winit Touch 的 force）。
- 包 ④ 画笔和 AI 画画（分支 brush）：画笔是主题数据 `[brush.*]`、贴纸 `[deco.*]`（按视觉语言：墨线、淡彩只在平涂里），形状辅助（`kb-scene/src/ink/snap.rs`、`kb-domain/src/shape.rs`），AI 用 `draw` 的形状原语画批注、跟着卡走，工具条弹出画笔 / 色点；设计在 [design/ink.md](design/ink.md)，截图 `shots/brush/`。缺口：在卡里给一段文字画下划线、圈一个词，要 kb-scene 报出文字子串的位置，还没做。

## P6 关系白板

- 包：① 四种关系的连线样式（全在主题里）；② `relation_board` 组件；③ 一种布局（力导向）+ `Layout` 注册表；④ 搜索框 + `focus`。
- 包 ⑤ **聚焦**：选中一张卡按聚焦，相关的卡（默认一层，可以展开到两层，可以按关系类型筛选）平滑移到它周围临时排开（按关系类型分方向，强的靠近），其他卡片淡出隐藏，连线只画这一圈的。临时位置只在内存里，不写库；退出聚焦时原样回到原位。聚焦中可以接着点另一张卡继续聚焦，有返回。
- 包 ⑥ **连线预算**：屏幕上同时画的连线有上限（主题 `[edge] budget`，默认 150），按"和选中、悬停的卡有关 → 用户确认过 → 权重高"排序，超出的不画，或者聚合成一条带计数的粗线。数量由主题里一个数决定，不写公式。
- 退出：加第二种布局只新建一个文件加一行注册；多位置显示同一节点时，改一处正文各处同步；聚焦进出不改动任何保存的位置。
- 状态：包 ①③④⑤⑥ 已合（cacd81a；连线预算只算可见的边 33a5689；第四批审查见 [review/2026-11-24-batch4.md](review/2026-11-24-batch4.md)），包 ② `relation_board` 组件已合 e54f6b6（见下）。做法见 [design/visual.md](design/visual.md)「连线和关系」：四种关系和语义关系类型的连线样式、预算和聚合线（`kb-scene/src/budget.rs`）、新 crate `kb-layout`（`force` 整理布局 Ctrl+L、`radial` 给聚焦用——第二种布局就是一个文件加一行注册）、聚焦（F / 工具条按钮，Esc 返回，临时位置只在 `kb-app/src/spotlight.rs` 的内存里）、右上角搜索框（Ctrl+F，结果来自 `search` 命令）。相机移动是界面的事，没有加 `focus` 命令。截图 `shots/p6/`（`kb-app --p6-shots <目录>`）。地图截图的取景改成逐个方向判断整块白板放不放得进窗口（`kb-app/src/focus.rs`）。真窗口未实测；"用户钉住"没有单独的数据，整理布局时选中的卡就是钉住的。包 ② 做法：`kb-domain/src/relation_board.rs`（数据、给 AI 的概要）、命令 `update_relation_board`、`kb-scene/src/components/relation_board.rs`（布局用 kb-layout，节点复用 pill 皮肤，连线用 `[edge.<名>]`，`Component::hits` 让点节点聚焦那张卡）；聊天里的 `ProgressRef` / `SessionEvent::Progress` 改成通用的 `ComponentRef` / `SessionEvent::Component`（带 kind）；check-deps 允许 kb-scene 依赖 kb-layout。截图 `shots/rb/`（`kb-app --rb-shots <目录>`）。

## P6b 检索（RAG）

- 设计见 [design/retrieval.md](design/retrieval.md)。
- 包：① `kb-retrieval` crate、`Embedder`、`embedding` 表；② 近邻检索；③ 混合检索；④ `search` 命令改用混合检索，候选只当建议显示。
- 退出：中文同义提问能找到没有共同字词的卡片；改一张卡只重算它的块；换模型后结果仍然对应当前正文。
- 状态：后端已合（e7a652f，提前做）：`kb-retrieval`（candle 跑 bge-small-zh-v1.5，512 维；首次下载加加载约 16 秒，每块约 9 毫秒）、`embedding` 表、混合检索、`search` 命令的 `mode` 参数。kb-mcp、kb-app、kb-cli（只在 chat、search 时）都经 `kb_retrieval::attach` 接线（859ea73，第三批审查合成一个入口）。没有界面。稳健性（c9b3ad4）：下载失败按退避重试并断点续传；块键是内容哈希，插一段只多算一块；token 按字和词粗估（系数在设置）。设置合并已和 AI、主题、命令层合成一个 `kb-settings`（第三批审查）。

## P7 草稿、每日整理、MCP

- 包：① 草稿和正式的不同外观（主题里的 `[status.draft]` 覆盖）；② 每日整理会话 + 定时；③ `kb-mcp`。
- 包 ① 已合（cacd81a，和 P6 一起）：`[status.draft]` 虚线框、略淡，七种风格都配了；`[status.merged]`、`[status.superseded]` 预留为淡化。演示笔记是已确认的（33a5689，演示库按版本号重建），AI 新建的卡和整理前的草稿才是虚线框。
- 包 ② 已合：后端 d0daaed（`kb_ai::organize`、`list` / `suggest` 命令、整理用假模型、`kb <库> organize`），界面 33a5689（定时器、会话列表、整轮一撤、设置里选时间）。做法见 [design/chat-ai.md](design/chat-ai.md)「每日整理」。
- 退出：整理一轮可以一次撤销；外部 MCP 客户端能用和 AI 完全相同的工具。
- 状态：包 ①② 已合（见上），包 ③ 已合（c7700a5，提前做）：`bin\kb-mcp.exe <库>`，stdio；暴露除 chat_session、chat_append 外的全部命令（含 undo、redo）和 `board_summary`，actor = mcp。加进 Claude Code 的方法见 `crates/kb-mcp/README.md`。和 kb-app 同时开同一个库还没实测。

## P7b 自动整理

- 设计见 [design/organize.md](design/organize.md)（原则、四类整理、结构变化）。
- 包：① 候选生成 + `suggested` 关系与确认交互；② 社区发现 + 主题命名 + 稳定匹配；③ 去重合并和过时标记（新 status 值和重定向）；④ 每日整理把以上串起来，出预览和摘要。
- 退出：整理一轮可以一次撤销；同一批数据连续整理两次，第二次几乎没有改动（结构稳定）；被拒绝的建议不再出现。
- 状态：① 完成（关系 status 和来源、建议上限、确认 / 拒绝命令、淡虚线和悬停按钮）；②③④ 完成（分支 p7b2）：`kb-graph` 社区发现 + 主题匹配（迟滞），`merge` / `supersede` / `propose_topic` / `accept` 命令，status 加 merged、superseded，整理分两步、大改动记成待确认（聊天栏里一句话一个确认按钮），退出条件测试 `kb-cli/tests/organize_stable.rs`。截图 `shots/p7b2/`。第五批审查后：夹在 `batch` 里的待确认命令退回，整理不碰进度和手绘，检索不出被合并的卡。真模型没试过。

## P8 打磨和打包

- 包：① 一万节点下的视口裁剪和性能；② 崩溃恢复演练、数据库损坏时从 Markdown 重建；③ Windows 安装包；④ 数据库：op_log 归档（旧操作压缩成快照点，撤销历史保留可配置的条数），中文全文检索从逐字改成单字 + 双字组合以提高相关性，定期 checkpoint 和 `VACUUM`，用十万节点假数据量一次写入、查询、启动时间。
- 退出：一万节点 60 帧；强杀进程 50 次后数据无损。
- 状态：包 ① 做了一轮（分支 perf）：视口裁剪和每帧缓存（`kb-scene/src/cull.rs`），一万节点界面线程 P50 进 16 ms（P95 在负载下还有超的）；第二轮按负责人「不能有一丝卡顿」：缓存重建、聚焦排布、聊天预览挪到后台线程（规则在 [architecture.md](architecture.md) 第 3 节），基准改成一段一万节点的使用过程，门槛 `scripts/perf-gate.ps1`（最大 ≤ 16 ms、P99 ≤ 8 ms）**还没过**，剩下的尖峰见审查文档；批量写入 884 → 154 秒（5.7 倍，接受：保留临时文件再改名，崩溃安全优先），再次打开 51 → 约 6 秒，quick_check 改成只在上次没正常关时做；数字和剩下的取舍见 [review/2026-11-24-p8-perf.md](review/2026-11-24-p8-perf.md)；包 ② 完成（分支 crash）：强杀演练 `kb-store/examples/kill_drill.rs` 两次各 50 轮全部通过；数据库损坏或丢失时改名留着并从 Markdown 重建（见 [design/data.md](design/data.md) 损坏和丢失），测试 `kb-store/tests/recover.rs`，报告 [review/2026-11-24-p8-crash-drill.md](review/2026-11-24-p8-crash-drill.md)；包 ③ 第一步已做（fb2de6c）：`scripts/package.ps1` 产出便携 zip（三个 exe + assets + 使用说明.txt，约 20 MB），默认设置和主题编进可执行文件，exe 旁边的 `assets/` 只是改了立即生效的覆盖层；第二步已做：`scripts/installer.ps1` 先跑 package.ps1 再用 Inno Setup 6（`scripts/installer.iss`）出 `dist/knowledge-engine-<版本>-setup.exe`，免管理员装到 `%LOCALAPPDATA%\Programs\KnowledgeEngine`，开始菜单快捷方式、可选桌面快捷方式和用户 PATH 里加 `kb`，卸载项写 HKCU，卸载只删安装目录、不碰知识库和 `%APPDATA%\knowledge-engine`；界面文字用 `[Messages]` 覆盖成中文（Inno 6 官方没有中文语言包）；工具装法 `winget install --id JRSoftware.InnoSetup --source winget --scope user`；还没有应用图标，快捷方式用 exe 自带图标，代码签名未做。包 ④ 已做：op_log 超过 `[store] keep_ops`（默认 10000）的旧记录由写入线程空闲时分批归档成检查点，撤销、重做、回放碰到检查点之前报「太久以前的操作，已归档」；fts 单字加双字，派生表版本 4；WAL 超 `wal_limit` 时 checkpoint，关库前空闲页超 `vacuum_free_percent` 才 VACUUM；十万节点基准见 [review/2026-11-24-p8-db-bench.md](review/2026-11-24-p8-db-bench.md)。

## P9 借鉴 MarginNote

负责人 2026-11-24 同意借鉴 MarginNote 5（理念：一张卡多处显示；AI 只提示、人来决定）。
- 包：① 标题自动链接：正文、聊天里出现已有卡片的标题（含 frontmatter `aliases` 同义词）就标出来，点开浮出卡片预览；本地匹配，不用 AI，只匹配标题；② 回忆模式：卡片只露标题，点开揭示，结果写回进度组件；③ 模式胶囊：画面底部一排小胶囊切换 记录 / 整理 / 回忆；④ 对话提示偏向引导：系统提示里让 AI 多提问、少直接给答案（复习时）。
- 退出：①一万张卡下匹配一段正文不超过 1 ms；②③在两种窗口尺寸、各缩放级别截图过。
- 状态：包 ① 聊天栏部分已合（758b96c）：规则 `kb-domain/src/title_link.rs`、一万标题匹配一段约 0.002 ms、截图 `shots\link\`，设计见 [design/chat-ai.md](design/chat-ai.md)「标题自动链接」；白板卡片正文里的链接未做（见该节）。②③④ 未开始。

## P10 嵌套空间和枢纽

- 规则见 [design/space.md](design/space.md)，施工方案见 [design/space-build.md](design/space-build.md)（为什么、比较过的做法、碰到的别的系统）。收起样子默认 B 叠纸，A 是主题选项。
- 状态：① 网页样张已做（`lab/space.html`，截图 `shots/space-lab/`）；② 已合；③ 已合（截图 `shots/p10-3/`；perf-gate 等空闲机器跑）；④ 已合（`camera.rs` 管路径和换坐标系，进出框只有这一个入口；双击框飞进去，Esc 或点面包屑飞出一层；拖到框上松手就是 `move` 带 `parent`；在框里建卡就放进这个框；Ctrl+L 整理当前空间；截图 `shots/p10-4/`）；⑤ 已合（树状图：后台排当前空间两层，`kb-layout/tree.rs`、`kb-app/tree_view.rs`、`kb-scene/tree_lines.rs`，开着时只能选中和进框；聚焦和树状图共用 `background.rs` 的 `Keyed`；截图 `shots/p10-5/`）；⑦ 已合（待确认列表由命令线程从「整理」会话读出，白板和聊天栏读同一份，`Request::resolve` 是唯一入口；`decline` 命令；已拒绝的按 Jaccard 比较不重提；截图 `shots/p10-7/`）；⑧ 已合（笔迹和组件带 `parent`，用局部坐标；框被删除或合并时改挂到上一层；跟卡的笔迹随卡换空间；`draw`、`update_progress`、`update_relation_board` 都可以带 `parent`；截图 `shots/p10-8/`）；⑥乙 已合（悬停出四边小墨点，拖到同一空间的另一张卡上就连线；双击语义线写批注，写空就清除，`connect` 的 `note: ""`；建议线和包含线不能写批注；截图 `shots/p10-6b/`）；⑨ 已合。P10 的包不改 `demo.rs`、`notes.txt`、`assets/demo/`；主题 `default.toml` 和 `kb-app/src/window.rs` 大家都碰，一律在自己的工作树里做、交分支给协调者合。
- 顺序：第 1 轮 ②；第 2 轮 ③ ‖ ⑥甲；第 3 轮 ④ ‖ ⑨；第 4 轮 ⑤、⑥乙、⑦、⑧（都要在 `board.rs` / `window.rs` 里加一处接线、在 `kb-scene/src/lib.rs` / `kb-app/src/main.rs` 加 `mod`，逻辑放各自的新文件，工作树里并行，协调者按 ⑤⑥乙⑦⑧ 的顺序合）。‖ 两边没有共用文件。
- 退出：一万张有层级的假库在空闲机器上过 `scripts/perf-gate.ps1`（门槛见 architecture.md 第 3 节）；两种窗口、各缩放级别、进出框的截图；「负责人确认」收起样子、展开动画的手感、框和标签的样子。

**② 框内坐标（数据规则）**（Sonnet）
- 目标：space-build.md「一条不变式」和「框的几何」。kb-layout 新 `space.rs`（从里往外算外框和子 → 父变换）、`place.rs`（放到最相关兄弟旁边的空处，也给 `settle` 推开重叠用）；kb-command 新 `nest.rs`（主父规则 = 第一条 confirmed 包含关系、框 = 枢纽节点的第一个实例；`follow` 的五条照 space-build.md：拖进 / 拖出删旧主父那一条、拖进后代拒绝、两边都变以实例为准、父实例被删改挂祖父并换算位置、框长大沿祖先推开兄弟），`Engine::plan` 末尾调它（没有改动跳过，只看碰到的键，不复制快照）；`move`、`place` 加可选 `parent`；新命令 `settle`（全库跑 `follow`）；`propose_topic` 新主题卡放在成员所在的空间（`propose_topic.rs:98`–`108` 现在按世界坐标取平均）；`external.rs` 删卡时子实例挂到被删实例的父级、位置用被删实例的位置；设置 `[space]`（槽、比例、内边距、每框合并线数）。打开知识库时（`restore::board` 之后，第一次是一次性迁移）和每日整理第 ① 步各调一次 `settle`。一个测试：接受一个主题后成员换了父级、位置在框里不重叠，撤销一次全回去；合并一张有子实例的枢纽卡不失败（`kb-cli/tests/`）。
- 可改：`crates/kb-layout/src/{lib.rs, space.rs, place.rs}`；`crates/kb-command/src/{lib.rs, nest.rs, settings.rs}`、`commands/{move_.rs, place.rs, settle.rs, propose_topic.rs, mod.rs}`、`Cargo.toml`（依赖和注释）；`assets/commands/defaults.toml`；`crates/kb-store/src/core/external.rs`（只改 `:86` 那段）；`crates/kb-ai/src/organize.rs`（只加第 ① 步那一次调用）；`crates/kb-app/src/vault.rs`（`open` 里一行）；`scripts/check-deps.ps1`（kb-command 白名单加 kb-layout）；`docs/design/data.md`（「空间父级」一行写清 pos 是父级局部坐标）、`docs/architecture.md` 2.1 表。
- 不碰：kb-scene、主题、`demo.rs`。
- 事实：`kb-command/src/lib.rs:122` 是所有命令唯一的规划入口（`exec` 在 `:85`）；`commands/move_.rs:12` 参数只有 `instance`、`pos`；`commands/place.rs:47`、`propose_topic.rs:107` 建实例时 `parent: None`；主父规则现在在 `kb-scene/src/tree.rs:53`（第一条包含关系，不看状态），多实例取第一个 `tree.rs:46`；`propose_topic` 在 `[organize] confirm` 里（`assets/prompts/ai-defaults.toml:50`），`accept` 之前不写包含关系；合并拿掉实例在 `merge.rs:73`–`76`；成环检查 `notes.rs:46`、`commands::reaches`；撤销冲突规则 `undo.rs:32`–`35`；`kb-store/src/core/external.rs:86` 把子实例 `parent` 清空但位置还是局部的；运行中有文件监听（`kb-store/src/vault.rs:63`）；`instance.parent` 存取在 `kb-store/src/sql_state.rs:13`、`:38`；`scripts/check-deps.ps1:21` 是 kb-command 白名单；`assets/commands/defaults.toml` 现有 `[replay] [relations] [topic]`；`kb-app/src/vault.rs:15` `open`、`:21` 读命令层设置（只读一次）、`:30` `restore::board`。
- 欠账：软件外删掉一张有子实例的枢纽卡，子实例都挂到被删卡的位置上、叠在一点（`external.rs` 不依赖 kb-layout，排不开；`settle` 只按包含关系挪卡，认不出哪些是刚改挂的）。要等用户拖开，或它们被收进别的框时重新放。

**③ 两层裁剪和框（场景）**（Opus，依赖 ②）
- 目标：space-build.md「两层裁剪」「动效」前半。后台 `Spaces`（新 `kb-scene/src/space.rs`）替换 `map.rs`；`tree.rs` 改成按 `instance.parent` 算深度和分支色；`cull.rs` 的键去掉级别和地图上层、内容换成 `Spaces`；`board.rs` 只画当前空间两层、每层自己的有效缩放、`Frame` 报进入 / 退出；框和收起的卡的画法放新 `frame.rs`（B 叠纸、A 只有名字和数量、左上角标签）；展开 / 收起的散开动画；合并连线（粗细表示条数），退役 `budget.rs` 的格子聚合和 `edge::bundle` 的数字；点级退出白板（`lod.rs`、`looks.rs` 的 `deep`）；主题删 `[map]`、`[map.label.*]`、`[state.deep]`、`[edge.bundle]` 数字，加 `[frame]`、`[motion] unfold`（主题里不开 `[space]`）。缓存键只剩主题版本和快照版本；样式只给画出来的合并；字太小的卡画后台备好的纸形。聚焦：这一圈按 `Ui.focus` 画在当前空间，`spotlight.rs` 的位置改成当前空间坐标。假库 `fake.rs` 改成有三四层枢纽、`parent` 和局部坐标都填好；`bench.rs` 的过程加一段进框、出框，另加一段平铺一万张（没有包含关系）的全景平移；跑 perf-gate，平铺那段过不了就报回来。
- 可改：`crates/kb-scene/src/{space.rs, frame.rs, tree.rs, cull.rs, board.rs, basis.rs, budget.rs, edge.rs, lod.rs, looks.rs, lib.rs}`，删 `map.rs`；`crates/kb-theme/src/theme.rs`；`assets/theme/default.toml`、`assets/theme/styles/{bauhaus,blueprint,ink}.toml`；`crates/kb-app/src/{fake.rs, bench.rs, shots.rs, spotlight.rs}`，以及 `window.rs` 里把 `[space]` 设置交给 `Board` 的那一处；`docs/design/visual.md`（「按层级显示和地图文字」一节换成指向 space.md 的一句）、`docs/design/space.md`（「现状」「改动范围」两节删掉，改成指向 space-build.md）。
- 不碰：kb-command、kb-store、`interact.rs`、`demo.rs`；进出框后相机怎么换算是 ④ 的事，这里只报。
- 事实：缓存键 `cull.rs:44`（含级别、上层），`board.rs:180` 比较它；全景全走完整路径 `board.rs:244`–`259`；每帧给全部实例算端点 `board.rs:233`；淡点规则 `map.rs:26`–`34`，被 `board.rs:228`、`cull.rs:79`、`:106` 调；地名 `board.rs:394`–`400`；格子聚合 `budget.rs`、画 `edge.rs:120`、调用 `board.rs:375`；`lod.rs:6` 三级；`looks.rs:16` 状态里有 `deep`；`shots.rs:166` 读 `theme.map.enter`；主题 `[map]` 在 `default.toml:68`、`[state.deep]` `:137`、`[edge.bundle]` `:412`；`fake.rs:145` 已有一层包含关系、`:134` `parent: None`；聚焦位置是世界坐标（`kb-app/src/spotlight.rs:111`）。

**④ 进出框、面包屑、拖进框（界面）**（Opus，依赖 ③）
- 目标：space-build.md「相机和路径」。kb-app 新 `camera.rs`（路径、按 ③ 报的进入 / 退出换坐标系、用 kb-motion 飞相机）、新 `crumbs.rs`（kb-ui 面包屑，顶部）；双击框 = 飞进去；Esc、点面包屑 = 飞出一层；拖动位移按层换算，拖到框上松手 = `move` 带 `parent`；搜索跳转先设路径；整理排布（Ctrl+L）改成整理当前空间。
- 可改：`crates/kb-app/src/{camera.rs, crumbs.rs, window.rs, interact.rs, ops.rs}`；`crates/kb-scene/src/viewport.rs`（只加换坐标系的纯函数）。
- 不碰：kb-scene 其余文件、主题（面包屑的样子用已有 `[ui.*]`；要新键先找协调者）。
- 事实：Esc `window.rs:235`；滚轮缩放 `window.rs:292`；整理排布 `window.rs:397` → `ops.rs:250`（按区域）；搜索跳转 `window.rs:410` 直接改视口；拖动松手 `ops.rs:212` 按世界坐标位移发 `move`；视口 `kb-scene/src/viewport.rs`（`zoom_at`、`center_on`）。

**⑤ 树状图（框视图 / 树状图切换）**（Sonnet，依赖 ④）
- 目标：space.md 规则 5。kb-layout 新 `tree.rs`（从左往右，一层一列）；后台算当前空间两层的临时位置（照 `spotlight.rs` 的做法，新 `kb-app/src/tree_view.rs`）；白板按临时位置画、父子线走 `route.rs` 的折线；工具条加切换按钮。不存。
- 可改：`crates/kb-layout/src/{tree.rs, lib.rs}`；`crates/kb-app/src/{tree_view.rs, board_bar.rs, main.rs}`（`main.rs` 只加 `mod`），`window.rs` 一处接线；`crates/kb-scene/src/board.rs` 一处接线 + 新 `kb-scene/src/tree_lines.rs`、`lib.rs`（只加 `mod`）；主题 `[edge] tree_*` 如需。
- 事实：聚焦的临时位置走 `Ui.focus`（`kb-scene/src/ui.rs:20`）和 `board.rs:213` 的 `shift`；切换按钮照 `board_bar.rs:107` 的聚焦按钮。

**⑥ 随意连线和批注**（Sonnet；甲依赖 ②，乙依赖 ④）
- 甲（数据）：关系加可选说明 `note`（kb-domain `relation.rs`，frontmatter 读写 `kb-store/src/md_relation.rs`），`connect` 带 `note`、碰到已有的边就改说明；用户随手连的默认类型放 `assets/commands/defaults.toml`。数据往返测试覆盖 `note`。可改：`crates/kb-domain/src/relation.rs`、`crates/kb-store/src/md_relation.rs`、`crates/kb-command/src/commands/connect.rs`、`docs/design/data.md`（3.2 语义关系一段），以及新字段牵连的结构体字面量：`crates/kb-cli/src/synth.rs:149`、`crates/kb-retrieval/src/hybrid.rs:140`、`crates/kb-store/examples/bench.rs:17`、`md_relation.rs:66`、`:99`、`commands/suggest.rs:78`、`merge.rs:59`（用 `..` 的不用改）。和 ③ 没有共用文件。
- 甲状态（2026-11-25，分支 p10-6a）：已做。`type` 改可选（缺省取 `relations.default_type`，在 defaults.toml）；已确认的边带不同的 `note` 算改说明，相同或没写 `note` 仍报"已经有了"。
- 乙（界面）：悬停显出四个连接点、从连接点拖到另一个元素就 `connect`；双击线写批注（输入框照卡片编辑的做法）；线中间画手写小字，字小到看不清不画。可改：新 `kb-scene/src/anchor.rs`、`edge.rs`、`edge_hit.rs`、`lib.rs`（只加 `mod`），`board.rs` 一处；`kb-app/src/{interact.rs, edit.rs}`，`window.rs` 一处；主题 `assets/theme/default.toml` 的 `[edge] note_*`。
- 事实：`connect.rs:16` 的 `type` 必填；`Relation` 在 `kb-domain/src/relation.rs:85`；连接点规则在 `route.rs`（四边中点）。

**⑦ 白板上的提议虚线框**（Sonnet，依赖 ④）
- 目标：space.md「确认在两处」。kb-app 把整理会话里待确认的 `propose_topic` 交给白板；白板在当前两层里圈住成员（成员收在收起的框里就圈那个框），淡虚线，上面确认 / 拒绝；和聊天栏是同一批，点哪边另一边同步。`Block::Proposal` 加"已拒绝"状态（serde 默认值），新命令 `decline` 照 `accept` 的写法。
- 可改：新 `kb-scene/src/proposal.rs`、`lib.rs`（只加 `mod`），`board.rs` 一处；`kb-scene/src/ui.rs`（`Ui` 加一项）；主题 `assets/theme/default.toml` 加 `[frame.proposal]`；`kb-domain/src/block.rs`；新 `kb-command/src/commands/decline.rs`、`mod.rs`；`kb-app/src/chat/{model.rs, mod.rs}`，`window.rs` 一处。
- 事实：`Block::Proposal` 在 `kb-domain/src/block.rs:25`（只有 `accepted`）；聊天栏确认在 `kb-app/src/chat/mod.rs:219`；`accept.rs` 没有拒绝；建议线的悬停按钮照 `edge_hit.rs`。

**⑧ 笔迹和组件进框**（Sonnet，依赖 ③）
- 目标：笔迹、组件的 JSON 加可选 `parent`（为空 = 根空间，旧数据照读），坐标是那个空间的局部坐标；在框里画的、放的写当前空间；墨迹层、组件层只画当前两层。
- 可改：`crates/kb-domain/src/{stroke.rs, component.rs}`；`crates/kb-command/src/commands/draw.rs`；`crates/kb-scene/src/ink/*`，`board.rs` 一处；`kb-app/src/sketch.rs`。
- 事实：`Stroke` 在 `kb-domain/src/stroke.rs:10`、`Component` 在 `component.rs:10`（都带 `region`、世界坐标）；跟卡笔迹现在按 `cull.at` 查全部实例（`board.rs:343`），改成按 `Spaces` 查。
- 状态（2026-11-25，分支 p10-8）：已做。`Stroke` / `Component` 加可选 `parent`（框的实例 id，空 = 根空间，旧数据照读），坐标是那个空间的局部坐标；`draw` 加 `parent` 参数（连卡的取卡所在空间）；手绘抬笔存当前空间（`Sketcher::release` 带 `camera.here()`），圈住的卡只算同一空间的；墨迹层、组件层按 `space::Shown`（当前空间加展开的框）用 kb-layout 的 `convert` 换到当前空间，别处不画。`draw` 和组件命令（进度、关系白板）都有可选 `parent`（给了要同时给 pos）；框被删 / 合并时里面的笔迹、组件在同一个操作里改挂祖父并换算（`nest.rs`），跟卡的笔迹跟着成员换空间；框里的笔迹按展开进度和位置跟着框走、线宽跟着缩。截图 `shots/p10-8/`；测试 `kb-cli/tests/nest.rs`。

**⑨ 整理时提议拆分过大的框**（Sonnet，依赖 ②）
- 目标：一个框里的东西超过 `[pivot] frame` 太多时，整理照 organize.md 待确认提出拆分（多层枢纽算法已会在子图上再分，这里只把结果接成提议）。
- 可改：`crates/kb-ai/src/{organize.rs, organize_agenda.rs, pivot_map.rs}`、`assets/prompts/organize.md`。
- 事实：拆分阈值 `kb-graph/src/pivots.rs:15`（`frame`）、`:17`（`screen`），设置在 `kb-ai/src/settings.rs` 的 `[pivot]`。
- 状态（2026-11-25，分支 p10-9）：已做。设置 `[pivot] split_at`（默认 30，旧枢纽成员超过才拆）；kb-graph 的 `Pivot.split_from` 标出拆分的几块；`organize_agenda.rs` 的 `topics` 把它们直接接成提议（留旧 id 的是改成员、其余是新主题，带 `split_of`）；`propose_topic` 的 `split_of` 接受后把成员从原草稿主题拿出；测试 `kb-cli/tests/organize_split.rs`。

- 多层枢纽算法已合（分支 pivot）：`kb-graph` 一层社区发现改成多层（space.md 枢纽怎么来），设置 `[pivot]`；整理按它提议新枢纽（含中心卡枢纽）；`kb <库> pivots --json` 按交换格式导出，`kb <空文件夹> synth cards=N` 写假库；样例 `lab/data/pivots-10k.json`。中心卡枢纽偏多、十万张最上层合过头已调（34011d2，见 [review/2026-11-24-pivot-tune.md](review/2026-11-24-pivot-tune.md)）；建议关系 version 为空时写坏 frontmatter 已修（cba55d0）。
- 聊天里新建卡当场建议已做（分支 suggest）：一轮说完后按本地向量近邻写 `suggested` 关系，设置 `[ai] instant_suggest` / `instant_suggest_min`，见 design/organize.md 自动连接；测试 `kb-cli/tests/instant_suggest.rs`。`batch` 里的 `create` 也算（84f710b）；打分只用向量近邻，向量没准备好时不写，留给每日整理。

## P11 侧边导航和编辑页

- 设计见 [design/editor.md](design/editor.md)：窄图标侧边栏；双击卡片原地放大成编辑页（默认铺满白板侧，按键切一半）；所见即所得；页面上直接画，笔迹跟着段落走。
- 包：① 网页样张；② 侧边栏；③ 编辑页和所见即所得；④ 编辑页上的笔迹和段落锚点。
- 状态：① 网页样张已做（分支 editor-lab，截图 `shots/editor-lab/`），等负责人看样；②③④排在 P10 之后。

## P12–P16 以后的功能（负责人 2026-11-25 同意，按这个顺序）

- **P11b 目录 + 卡片流页**：左边枢纽目录，右边一张张卡片，点开进编辑页；同一份数据，见 [design/space.md](design/space.md) 第三种视图。排在 P11 之后、P12 之前（复用编辑页和卡片画法）。
- **P12 闪卡页**：单独一个页面（侧边栏"回忆"进去，负责人定）。卡片只露标题，点开揭示，用户自评；按记忆曲线排下次复习，复习记录存 SQLite，结果写回进度组件。P9 包 ② 回忆模式并进这里。复习时 AI 只给提示（P9 包 ④）。
- **P13 主页看板**：一个页面由现有组件拼成：今天的待办、学习进度、最近的笔记、待确认的整理提议。
- **P14 日常管理**：待办卡 + "今天"页面；日期只用 frontmatter 的普通字段（如 `due:`），不加新语法。
- **P15 表格组件**：白板组件，数据在 `component` 表，改格子走命令（可撤销，AI 能填）。
- **P16 数据库视图**：一组卡的属性（frontmatter 普通字段）按表格 / 看板 / 画廊切换着看，筛选、排序；工作量相当一个完整阶段，排在 P10、P11 之后。
- 接入方式见 [design/extending.md](design/extending.md)：页面是侧边栏表里一行 + 一个页面文件，组件是组件表里一行。

## 待办和欠账

审查（[review/2026-11-24-p1p2.md](review/2026-11-24-p1p2.md)）里暂缓的项：

- 条 28（快照按区域分块）：P8 包 ① 量过一万节点，缓存重建帧约 35–40 ms，暂不做。条 29（样式合并缓存）、条 31（连线端点）已在 P8 包 ① 做。

P1、P2 结果里记下的与方案的出入，尚未做：

- 文件监听和增量索引已做（ddf3257）。收编无 id 的笔记、悬空双链即时连上也已做（1eb7b4b）。剩下：Obsidian 实际的保存、改名事件序列还没实测。
- 渐变填充（P4 和毛玻璃一起）。

第五批审查（[review/2026-11-24-batch5.md](review/2026-11-24-batch5.md)）暂缓的：

- 条 8：回放缓存按条数限，笔迹很多时改按字节限。条 18：语义笔迹每帧重建（成员查找已改成查表，P8 包 ①），假数据没有笔迹、没量。

第六批审查（[review/2026-11-24-batch6.md](review/2026-11-24-batch6.md)）暂缓的：

- 条 1、2：卡顿门槛没过，尖峰在全景平移（一万个实例全走完整路径，P50 约 20 ms）；`at` 表每帧给全部实例算一遍。
- 条 3 后半：标题自动链接的自动机在标题变了时仍在界面线程上重建，挪到 `background.rs`。
- 条 5：强杀后留下的 `*.md.tmp` 没人清。条 8：frontmatter `aliases` 的 YAML 多行列表读不出来。条 9：`draw` 的画笔名在命令说明里写死一份，不认识的画笔名静默当 pen。
- 条 12：fiber / noise / lines 底纹和 `misregister` 只剩退役风格在用，等 sketch 风格定了再决定删不删。条 15：笔迹手写字的字重、行高、偏移是字面量，收进主题 `[stroke]`。

P6、P7 留下的：

- P6 包 ② `relation_board`：真窗口里点节点聚焦没实测。
- 关窗口时正在补算的向量拿着命令层的强引用，进程退出时被硬杀（写入走操作日志，下次打开恢复）。整理已加取消。

P4 后端留下的：

- 命令 schema 已改成命令自己声明的 JSON Schema（ba62e56），CLI 不写命令时按它出帮助。

实验室和 Rust 的主题字段已经同步（一份 `assets/theme/default.toml`，风格在 `assets/theme/styles/`，见 [design/visual.md](design/visual.md) 5.1）。地图层级的 `[map]`、`[map.label.<层级>]` 也已同步（c203c42，实验室 `lab/map.js` 同一个算法）。线条颗粒在干净线条（passes ≤ 1 且无抖动）时 Rust 不画。

## 第一版不做

多人协作、3D、动态插件 ABI、移动端和 Web、多家会员登录、历史快照检查点、第二个模型接入。扩展点已经留好，做的时候不改核心。
