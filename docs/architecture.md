# 架构

crate 划分、依赖方向、数据流、线程模型、技术选型。读者：AI 编码代理、以后的贡献者。

## 1. 技术选型

版本取自 crates.io，查询日期 2026-11-24（`https://crates.io/api/v1/crates/<名字>`）。窗口、GPU、绘制、排版、输入框这几行已由实验 8.1 实测锁定，见表后说明。

| 用途 | 选定 | 版本 | 说明 |
|---|---|---|---|
| 窗口、输入 | winit | 0.30.13 | 0.31 还是 beta，不用 |
| GPU | wgpu | 30.0.2 | Windows 上 Vulkan 优先，DX12 兜底 |
| 白板绘制（形状、连线、笔迹、文字） | vello + kurbo | 0.12.0 / 0.13.1 | 矢量绘制，任意缩放都清晰；kurbo 用 vello 转出的 `vello::kurbo`，不单独引 |
| 白板文字排版 | parley | 0.13.0 | 排好的字形交给 vello 画 |
| 字形轮廓 | skrifa | 0.49.0 | 只在 kb-render `glyphs.rs`：字形轮廓按字体单位存成 vello 的 16 位整数路径点、文字按行拼好缓存（不走 vello `draw_glyphs`：楷体汉字轮廓段多，那条路每帧要搬几 MB 路径数据）；和 vello、parley 内部是同一版，不多编译，不开默认特性 |
| 界面控件（聊天栏、按钮、菜单、列表、面板） | 自绘：`kb-ui` + taffy 排版，经同一个 vello 画出 | taffy 0.16.0 | 与白板同一套主题、同一套动效 |
| 文字输入框（只有它） | egui + egui-wgpu + egui-winit | 0.37.0 | 需要 Rust 1.95 以上；框由 kb-ui 画（主题 `[ui.input]`），egui 只打字（透明、无边框）；卡片上的编辑框同理 |
| 数据库、全文搜索 | rusqlite（bundled，FTS5） | 0.43.0 | |
| 空间索引 | rstar | 0.14.0 | 只有 kb-scene 用；图算法（社区发现等）在 kb-graph 里自己写，不用 petgraph |
| 异步、并行 | tokio / rayon | 1.54 / 1.12 | tokio 只管网络 |
| 文件监听 | notify | 9.0.0 | |
| 剪贴板（粘贴图片、文件列表） | arboard | 3.7.0 | 在命令线程上读（kb-app `paste.rs`）；egui-winit 已带同一版，不多编译；2026-11-25 查 crates.io，3.7.0 发布于 2026-10-15 |
| 录音播放、解码 | rodio（自带 symphonia） | 0.23.0 | kb-app `player.rs` 播放线程和 `media_probe.rs` 波形探测共用同一个解码器；default-features 关掉，只开 playback、mp3、mp4、flac、vorbis、wav；2026-11-25 查 crates.io |
| 交给系统默认程序打开 | opener | 0.9.0 | 视频、解不开的录音（Windows 上是 ShellExecute），零编解码依赖；2026-11-25 查 crates.io |
| PDF 渲染、取字 | pdfium-render（动态绑定 pdfium.dll，预编译库 bblanchon/pdfium-binaries chromium/8125） | 0.9.6 | 只在 kb-reader（check-deps 规则十）；特性只开 pdfium_8125，不开 thread_safe（只有文档线程用）、不开 image；dll 由 scripts/fetch-pdfium.ps1 按 SHA256 下到 third_party/pdfium/，package.ps1 放到程序旁边并把许可证原文拼进 NOTICE.txt；2026-11-25 查 crates.io |
| 图片和扫描页 OCR | windows（Windows.Media.Ocr，系统自带，中文识别组件随中文语言包装） | 0.62.2 | 只在 kb-reader（check-deps 规则十）；特性 Media_Ocr、Graphics_Imaging、Storage_Streams、Globalization、Foundation_Collections；和 winit / wgpu 拉进来的是同一版，不多编译；本地、不联网、不带模型和运行库；实测见 docs/review/2026-11-26-in2-ocr.md；2026-11-25 查 crates.io |
| 快照发布 | arc-swap | 1.9.5 | |
| MCP | rmcp + tokio（只在 kb-mcp 里） | 3.11.0 / 1.54.1 | stdio 服务器 |
| 模型 HTTP | reqwest | 0.13.5 | 直接调 Claude Messages API（流式 + 工具），不引入第三方 SDK；native-tls（系统 Schannel）。kb-ai 在后台线程里为每个 Claude 请求起一个小的 tokio current_thread 运行时，用异步版读流：三个时限分开——`timeout_secs` 总时限、`header_wait_secs` 等响应头、`cancel_poll_secs` 只是等待时醒来查取消的间隔 |

三个决定：

1. **白板只用 vello，不用 glyphon / cosmic-text。** 少一套文字栈。glyphon 0.12 同样基于 wgpu 30，留作文字清晰度不过关时的退路（见 8.3）。
2. **除了打字的框，界面全部自绘。** egui 的长处是输入法和文本编辑，短处是外观像开发工具、动效少，所以只用它的输入框：聊天输入框，以及编辑卡片时盖在卡片上的输入框。全程序只有一条输入法路径。按钮、菜单、气泡、面板都由 `kb-ui` 画，和白板一样读主题、走同一套动效，整个软件只有一种风格、一个调法。
3. **版本锁死在 workspace 根 `Cargo.toml`。** 已核实 vello 0.12、glyphon 0.12、egui-wgpu 0.37 都要求 wgpu ^30，egui-winit 0.37 要求 winit ^0.30.13，可以共用一个设备。vello 约每 6–8 周发一个不兼容版本，升级时整组一起升，且只有 `kb-render` 一个 crate 碰 vello。

实验 8.1 已实测（2026-11-24，`spikes/`，Cargo.lock 锁定上表全部版本，均为精确版本 `=x.y.z`）：

- parley 0.13 和 vello 0.12 用同一个 skrifa 0.49、同一个 peniko 0.6.1、同一个 `FontData`（linebender_resource_handle），parley 排好的字形直接交给 vello，不用换 parley 版本，也不用退到 glyphon。唯一的接缝：parley 的 `NormalizedCoord` 是 i16 的包装，vello 要裸 i16，`kb-render` 里转一下（可变字体才有，平时为空）。
- wgpu、winit、peniko、kurbo 各只有一个版本。skrifa 还有第二个版本 0.44，来自 egui 0.37 的 epaint（它自带文字栈，不是可选依赖）。它只在 egui 内部用，不和我们的类型交互，代价是多一点体积，接受。
- wgpu 只开 Vulkan 和 DX12 两个后端，不用 wgpu 的"全部后端"默认值：它会顺带初始化 OpenGL，在 AMD 780M 核显上直接崩溃。Vulkan 优先：DX12 下 vello 的着色器用 FXC 编译，每次启动约 8 秒；Vulkan 交给驱动编译，驱动有磁盘缓存。静态 DXC（`static-dxc`）编译时要从 GitHub 下载预编译库，不走 crates.io，不用。环境变量 `WGPU_BACKEND=dx12` 可换回。
- parley 开 `complex-scripts` 特性（把 ICU4X 的中日文分词词典编进程序）。中文按字断行不靠它（UAX #14 本来的规矩，白板卡片的行已在 kb-scene 折好）；但不开时每排一段中文 ICU4X 都往 stderr 打一行"No segmentation model"，词边界（以后编辑页的选词、光标）也是错的。
- egui 输入框要设 `ime_composition.legacy_visuals = false`，否则 Windows 上拼音显示成选区而不是下划线；egui 自带字体没有汉字，要加载系统微软雅黑。

## 2. 模块边界

### 2.1 crate 划分

| crate | 只做一件事 | 依赖 |
|---|---|---|
| `kb-domain` | 类型和纯规则：节点、四种关系、视觉实例、区域、笔迹、组件数据、消息内容块、`Change`（原子改动）及其逆操作、快照类型、存储接口（trait） | serde、serde_json（属性值的引号读写）、aho-corasick（纯算法，标题自动链接用）、pulldown-cmark（Markdown 块模型，无默认特性） |
| `kb-reader` | 书的解析、渲染、文字层、选字；文档线程（唯一持有 PDFium）和它的优先队列；附件取文字 `extract/`（按扩展名查格式表，PDF 文字层 / Windows OCR，排在队列最低一档） | domain、settings（取出的文字经 kb-app 接的回调写进存储，不认识 `Store`） |
| `kb-settings` | 分层设置：编进程序的默认值 + 知识库 `settings.toml` 逐项覆盖；表递归合并的唯一规则（主题分层也用它） | 无内部依赖 |
| `kb-theme` | 读主题文件，分层合并，算出最终样式 | settings |
| `kb-store` | Markdown 读写、SQLite、单一写入线程、操作日志、重建索引、文件监听；快照的发布处（`feed.rs`，ArcSwap，写入线程是唯一发布者） | domain、settings |
| `kb-command` | 命令注册表；命令 → 一组 `Change`；版本检查、撤销；历史回放缓存（每个 `Engine` 一份）；空间父级的一致（`nest.rs`，每次规划后 `follow`） | domain、settings、layout |
| `kb-layout` | 布局算法注册表（纯函数：节点和边进，坐标出） | domain |
| `kb-graph` | 图算法：社区发现、多层枢纽、主题匹配（纯函数：id 和带权边进，分组出；用哪些边、阈值多少由 kb-ai 的整理定） | domain |
| `kb-scene` | 快照 + 视口 + 主题 → 绘制清单（`DrawList`）；LOD 规则；皮肤装饰；铅笔笔触；组件注册表；命中检测 | domain、theme、motion、layout（组件里的布局） |
| `kb-ui` | 自绘控件（按钮、菜单、列表、面板、聊天气泡）：taffy 排版、命中检测、状态（悬停 / 按下 / 选中 / 聚焦 / 禁用）→ `DrawList`。一帧一个 `Ui`：`Ui::new(..)` → 按层从下往上摆（`Ui::layer`）→ `finish()` 得到 `Output { list, events, animating }`；命中表在 kb-ui（hits.rs）：各层 `claim` 自己占的矩形，`top(p)` 取最上面一层，只有那一层的控件响应指针；用上一帧的表，弹出层是 `Layer::POPUP`；控件的值由调用方持有，控件只发事件。`Output.list` 的 background 是主题背景色，kb-app 合成时只取 items 叠在白板上。状态样式在 `[ui.state.*]`，不用节点的 `[state.*]`。要自己断行的控件（聊天消息）通过 `kb_ui::Measure` 量字宽，kb-app 用 `kb_text::Measurer` 实现；在哪断、哪些标点不放行首用 `kb_scene::measure` 同一份规则 | theme、scene 的 `DrawList` 类型、motion、text（只用 `Measurer` 量字宽：带图标的按钮要把图标 + 字整体居中） |
| `kb-motion` | 动效：任何样式数值变化时按主题里的时长、缓动或弹簧过渡；纯函数 + 小状态表 | theme |
| `kb-render` | `DrawList` → vello → wgpu 纹理 | scene 的 `DrawList` 类型、text（排好的字形，经 `kb_text::parley` 认识排版结果） |
| `kb-text` | 排版和编辑状态：段落排版、量字（`Measurer`）、命中测试、光标和选区（`Field`）；parley 只在这里，纯 CPU | 无内部依赖 |
| `kb-ai` | 模型接入注册表、会话循环、`embed`。工具定义和白板概要的唯一入口在 kb-command（`tool_schema.rs` 的 `tool_specs`、`summary.rs` 的 `board_summary`），AI 和 MCP 共用；多层枢纽从快照搭图（`pivot_map.rs`），算法交给 kb-graph | domain、command、settings、graph |
| `kb-app`（bin） | 窗口、事件循环、egui 输入框、把以上各部分接起来 | 全部 |
| `kb-tutorial` | 教程库生成器：读 `assets/tutorial/tutorial.toml`，经命令层建成真的卡、框、线、门；`kb tutorial` 和程序第一次打开共用（design/library.md） | domain、command |
| `kb-import` | 导入：库外文件、文件夹、Obsidian 库 → 收集盒里的卡（来源、链接映射、判重、分批、取消、进度），投递口监听；建卡拼成 `batch` 交给调用方，不认识命令层和存储实现。导出（`export` 模块，design/export.md）：快照 → 库外的 Markdown 文件夹和 JSON Canvas，框的大小用 kb-layout | domain、layout、settings |
| `kb-cli`（bin） | 命令行 → 命令层；`kb import`、`kb export` 经 kb-import；命令调用经 kb-bridge（程序开着就转发） | ai、bridge、command、domain、graph、import、retrieval、store、tutorial |
| `kb-mcp`（bin） | MCP 工具 → 命令层，经 kb-bridge（程序开着就转发） | bridge、command、domain、retrieval（只在自己开库时经 `kb_retrieval::attach` 接线） |
| `kb-bridge` | 一个库一个主人（3.1）：本机命名管道（一问一断、只许当前用户）、转发的调用 `Call` 和主人的回答 `answer`、`Link`（kb-cli / kb-mcp 连上主人或自己当主人）、`claim` / `serve`（kb-app 拿库、开管道）；主人锁本身在 `kb-store/src/owner.rs` | domain、command、store |
| `kb-retrieval` | 本地向量（candle）+ 全文，RRF 混合检索；后台线程按块哈希增量算向量；模型首次使用时下载到 `%APPDATA%\knowledge-engine\models\`。接线只有 `attach(存储, 文件夹)` 一个入口；存储持有检索，检索只弱引用存储 | domain、settings（存储经 `VectorStore` trait） |

### 2.2 依赖方向

```
                    kb-domain            kb-theme ── kb-motion
                   /   |    \    \        /     \
            kb-store   |  kb-layout  kb-scene   kb-ui   (都产出 DrawList)
                   kb-command             \     /
                    /      \             kb-render (只认 DrawList)
                kb-ai       \               |
                    \        \              |
                     +------- kb-app -------+
                              |
                    kb-cli / kb-mcp (command + store)；kb-import 只认 domain（导出另用 layout 算框），批次由 kb-app / kb-cli 交给命令层
```

`kb-settings` 是叶子（只依赖 toml），kb-theme、kb-command、kb-ai、kb-retrieval 用它读分层设置，图里不画。

硬规则（用 `cargo deny` 或一个检查脚本在 CI 里卡住）：

- `kb-domain` 不依赖任何内部 crate，不出现 wgpu、vello、egui、rusqlite、tokio。
- `kb-render` 不认识节点、关系、主题，只认识 `DrawList`。
- `kb-scene`、`kb-ui` 不出现任何颜色、尺寸、时长的字面量，全部来自 `kb-theme`。
- `kb-scene` 和 `kb-ui` 不自己做插值，过渡一律交给 `kb-motion`。
- `kb-command` 通过 `kb-domain` 里的存储接口写数据，不直接依赖 `kb-store`；由 `kb-app` 在启动时接线。

## 3. 并发和线程

| 线程 | 做什么 | 不许做什么 |
|---|---|---|
| UI / 渲染线程 | 事件、egui、组装 `DrawList`、提交 GPU；调度优先级提到最高（kb-render `urgent.rs`，main 开头调一次：机器忙时不被同级线程挤掉一个时间片）。外壳 `window.rs` 把事件和每帧交给当前页面（`page.rs`）；白板的每帧步骤只在 `stage.rs`（take_built → begin → 页面造 Ui → draw），窗口、截图、bench 共用；叠在白板上的 kb-ui 一帧只有一个 `Ui`，走 `layers::run`；盖在白板上的几页（闪卡、设置、主页、日程、收集盒、阅读）是 overlays.rs 的一张表：一个小接口 `Overlay`、共用一份 `PageIn`、要外壳做的事交回 `Effect`，白板页面对表循环，加一页 = 一个 impl + 登记一行；导航亮哪一行只由外壳 `route` 写；自建页面（主页、日程页等）走 `UserPages`，日程页没有自己的页面循环，用 `UserPages::fixed`；层序常量在 layers.rs（不同名字不取同一个值）；盖层页的页底只由外壳 `layers::cover_back` 整窗铺并挡指针，页自己不铺不挡，指针给不给白板只看 `top(p) == Layer::BASE` | 读写磁盘、等锁、等网络、做和数据量成正比的活 |
| 位图解码（kb-render `images.rs`，一条） | 读图片文件、按 EXIF 摆正、短边缩到显示尺寸那一档（2 的幂，长边不超过 2048）；解好交回渲染器，叫窗口重画一帧；解码 panic 接住当解不开 | 碰 GPU、碰界面状态 |
| 排字线程（kb-render `crew.rs`，全程序一组，半数逻辑核，线程名 kb-type-N） | 一帧里缓存没有的字一起排版、取字形轮廓、拼行（`text.rs` `prepare`），界面线程等它们做完再画这一帧；界面线程在等它们，所以优先级和界面线程一样（`urgent.rs`） | 碰 GPU、碰缓存（结果交回界面线程放进去）；把字留到下一帧（新字晚一帧冒出来不行） |
| 小线程（一次性或一条，做完或丢掉句柄就退出） | kb-app：`books.rs` 书页位图转发（kb-book-pixels，收文档线程的回信、送进位图缓存）、`vault.rs` 打开后补取字扫描（kb-extract-scan，只排没取过的）、`image_pick.rs` 文件框（rfd 会阻塞）、`page_text.rs` 量字器预建、`themes.rs` 主题后台加载、`open_folder.rs` 开文件夹（opener 会等子进程）、`settings_page/mod.rs` 桌面色预算、`backup_job.rs` 备份 / 恢复（打 zip、解 zip，一次一条；库的副本经写入线程做）；kb-ai `local/process/group.rs`（macOS）登录检测线程里第一次找本机 CLI 时读一次登录 shell 的 PATH（最多等 3 秒，超时连 shell 的进程组一起杀）；kb-render `source.rs` 位图解码（kb-images，即上一行） | 碰窗口、写库；结果只经通道 / 回调交回界面线程 |
| 后台计算（kb-app `background.rs`，每处一条） | 白板裁剪缓存重建（kb-scene `cull.rs` 的 `Job::run`）、聚焦排布、聊天里的白板预览；只算最新交来的一份，结果放 ArcSwap 给界面取；界面换下来的大块旧数据也送回这里释放 | 写库、碰窗口 |
| 本机 CLI 一轮（Claude Code / Codex，kb-ai `local/`） | 就在 AI 的轮次线程上跑；它另开三条短线程写标准输入、读标准输出、读标准错误，进程一结束就退出。子进程树（CLI + kb-mcp）装在一个 Job 里，一轮结束、取消、超时或软件退出时整棵结束 | 直接写库（只经 kb-mcp → 管道 → 命令线程） |
| 本机 CLI 登录检测（kb-app `ai.rs` `check_logins`） | 启动时、每次点选连接时起一条短线程，问两个 CLI 找得到吗、kb-mcp 在不在、登没登录（一次三四秒；macOS 找程序也在这里等），结果（每条连接的 `State`）经 `Request::Logins` 交回命令线程后退出；命令线程只读结果，从不等它（回来前是"检查中"） | 碰库 |
| 命令线程（kb-app 一个） | 收界面的请求（拖动、建卡、编辑、撤销），在命令层规划后交给写入线程并等结果；做完回一个事件，界面换快照。关窗口时界面先停 AI 一轮，再发 `Quit` 并等它做完手上的请求退出（退出前 `kb_ai::stop_turns` 立起所有在跑的聊天轮的取消标记并最多等两个 `cancel_poll_secs`，让各轮线程自己结束子进程树，不留孤儿），知识库随之关掉；按截止时刻看钟（每处理完一个请求或等到时刻都看），到点起整理线程跑每日整理（kb-app `organize_timer.rs`），期间照常处理请求；整理线程跑完经 `Request::Organized` 把整轮操作 id 交回，记成一次撤销；读不了设置不整理；持有唯一一份设置 | 碰窗口和 GPU |
| 整理线程（kb-app `organize_timer.rs`，同时只有一条） | 跑 `kb_ai::organize`：写入和 AI 聊天一轮一样经命令层交给写入线程，结果 id 交回命令线程 | 碰窗口；kb-app 自己调 `exec` |
| 文档线程（kb-reader `thread.rs`，一条，线程名 kb-reader） | 唯一持有 PDFium（由 kb-app `main.rs` 起，`Reader` 归 main；书页位图 `Books` 和取文字 `Extractor` 各取一个客户端）（绑 dll 约 0.5 秒也在这里）；一个优先队列：开书 > 看得见的页 > 预取 > 文字层 > 导入取字（最低档，一次一页）；每个客户端（阅读页、导入管线）交“现在还缺的全部活”，新的一份换掉旧的；回信寄给提活的客户端并调它的 wake；取文字的客户端（kb-reader extract 模块的 `Extractor`）没有自己的线程，就在这个 wake 里收信、排下一件，整份取完经 `Store::put_extract` 交给写入线程（不等落盘） | 碰 GPU、界面状态；直接写库（取字结果经存储接口） |
| 导入线程（kb-import `run.rs` 的 `spawn`，一次导入一条，线程名 kb-import） | 读库外文件、解析 Obsidian 链接、经 `Store::import_file` 复制附件、拼每批的 `batch`；批次由导入线程在 `kb-app/src/ops/transfer.rs` 里直接调命令层 `exec`（同整理线程），写入仍只有一个写入线程；每批后报进度、看取消标志（停在当前批之后）；所有批次的操作 id 经 `Request::Transfer` 回命令线程，记成一次撤销 | 碰窗口、直接写库 |
| 导出线程（kb-import 的 `export::spawn`，一次导出一条，线程名 kb-export） | 读快照和 `files/`，往库外的目标文件夹写笔记、附件、`.canvas`；每 `[export] chunk` 个单元报进度、看取消标志 | 写知识库、调 `exec`、碰窗口 |
| 投递口线程（kb-import `drop_box.rs`，一条，线程名 kb-import-drop） | 一个 notify 监听 `inbox/` 和 `[import] drop_dirs`，启动时先扫一遍；每个文件一个 batch（操作 id 由文件名和内容哈希算，重收去重），交给命令线程，写成了删掉投递口里的那份 | 调 `exec`、碰窗口；监听 notes/（归 kb-store） |
| 写入线程（一个） | 独占 SQLite 写连接和 Markdown 写入，从通道收操作；存储关掉时先停文件监听、再等它退出，之后库的文件没人拿着。空闲时分批归档 op_log；WAL 超过 `[store] wal_limit` 时 checkpoint；关库前空闲页超过 `vacuum_free_percent` 才 VACUUM（`kb-store/src/maintain.rs`） | — |
| 管道线程（`kb-bridge/src/pipe.rs`，主人进程一条，线程名 kb-bridge） | 守着本库的命名管道，一次服务一个连接：读一句、答一句、断开。程序里把调用经 `Request::Remote` 排进命令线程并等回答；kb-mcp 当主人时直接调命令层，收到程序的「让出」就关管道、放库 | 碰窗口；程序里自己调 `exec`（只经命令线程） |
| `kb here` 的问话线程（`kb-cli/src/here.rs`，只在这个一次性命令里） | 经管道问开着的软件并等回答（管道读写设不了超时）；主线程只等 `[here] timeout_ms`，到点进程退出 | 开知识库；写任何东西 |
| Tokio | 模型流式请求、MCP | 直接写库 |
| Rayon | 布局、索引重建、历史回放；输入是不可变快照 | 直接写库 |

- 快照是一整份 `Snapshot`，放在 kb-store `feed.rs` 的 `ArcSwap` 里；每次写入后写入线程克隆整份发布（欠账，见 [roadmap.md](roadmap.md)），读的人不等锁。
- 快照查询各只有一个入口，都在 kb-domain：`Snapshot::instance`（按 id 二分）、`member_edges` / `members`（已确认的包含关系，子节点在用）、`region_named`（按 id 或名字找白板）；关系可不可信只看 `Relation::trusted`；存盘的哈希只用 `kb_domain::fnv64`。
- 拖动卡片时位置只存在 UI 的临时状态里，松手才发一次 `move`（一个 batch）。发出后到这次写入的快照回来之前，卡片按预览位置画（乐观的临时状态）；有请求没做完时界面不换快照，等命令线程的完成事件一起换，免得预览和新位置叠加一帧。
- 搜索用只读连接（WAL 下不挡写入）。
- **不卡顿规则**（负责人：整体使用时不能有一丝卡顿和停帧）：界面线程上不做任何和数据量成正比的活——逐个实例合并样式、建索引、扫全部关系、解析全部笔记、释放整份快照都不行。这类活是（快照、主题、视图状态）的纯函数，交给后台计算，做好之前界面照旧画上一份（白板画缓存里那份快照，级别差一级的样式由 kb-motion 的过渡盖住）；写入、搜索、整理布局走命令线程。门槛由 `scripts/perf-gate.ps1` 量：一万节点的一段使用过程，界面线程每帧最大 ≤ 16 ms、P99 ≤ 8 ms。
- 布局算完的坐标通过 `batch(move…)` 提交，带算的时候的版本号；期间被改过就丢弃重算。

**已设计未施工的线程**（施工的包把它们挪进上表、登记进 check-rules R14 名单；主人见 [ownership.md](ownership.md)）：

- 〔已施工，已登记 R14〕kb-app 播放线程（player.rs，线程名 kb-player，第一次放录音时起）：rodio 放录音、opener 打开视频；界面发命令，每帧不等锁读"在放哪条、放到哪"。录音波形探测走 background.rs 的 `Latest`（media_probe.rs），不另起线程；缓存在 `.kb/cache/media/`。
- kb-store 备份线程（[design/sync.md](design/sync.md)）：慢的复制在这里，一致点由写入线程的 `Job::Backup` 给。不许写库。
- kb-sync 同步线程（[design/sync.md](design/sync.md)）：读写中转文件夹、加解密；远端操作交给命令线程。不许调 `exec`、碰写入线程。
- 视图出数、媒体探测不是新线程：各是 kb-app `background.rs` 里的一处。

### 3.1 一个库一个主人

同一时刻只有一个进程拥有一个知识库：`Vault::open` 先拿 `.kb/owner.lock` 上的系统文件锁（`kb-store/src/owner.rs`，进程退出或崩溃时系统自动放开），拿不到回 `StoreError::Busy`。别的进程不再自己开库，而是经本机命名管道把命令调用（名字 + JSON 参数 + actor + 禁用名单）转发给主人，在主人那边执行。为什么：两个进程各有写入线程和快照时，界面只靠每秒比一次版本号发现对方写过、然后整库重读（十万篇时是卡顿），撤销历史各记各的，并发写还会互相撞成版本冲突；归一个主人后写入只有一条队列，界面实时看到，撤销和操作日志只有一份。

- 管道名 = `\.\pipe\knowledge-engine-<规范路径小写的 fnv64>`；一条连接一问一答就断，帧是 4 字节小端长度 + JSON。请求 `{"call": Call}` 或 `"yield"`，回答 `{"Ok": 值}` / `{"Err": 文字}`。
- 安全：只收本机连接（PIPE_REJECT_REMOTE_CLIENTS），DACL 只有当前用户；FILE_FLAG_FIRST_PIPE_INSTANCE 防别人先占名字；客户端只给识别级身份。没有网络端口。
- 程序（kb-app）：`kb_bridge::claim` 拿库——kb-mcp 开着就请它让（它先关管道再放锁），一次性的 kb 命令开着就等它做完，另一个程序窗口开着就报错退出；拿到后 `Ops::spawn` 用 `kb_bridge::serve` 开管道，调用排进命令线程（`Request::Remote`），写入记进撤销历史，Ctrl+Z 撤得掉。关窗口时先关管道再放库。
- kb-cli、kb-mcp：`kb_bridge::Link`。有管道就转发；没有就自己开库（kb-mcp 同时开管道，别人转发给它、程序来了就让）；库被拿着又没管道（程序正在打开、一次性命令在跑）就等。kb-cli 的 chat、organize、pivots、import、export、usage 要本进程拿着库，程序开着时报一句请在程序里做。
- 两条路回答出自同一个 `kb_bridge::answer`（MCP 要文字、CLI 要 JSON），工具表、禁用名单一样，actor 照旧是 mcp / cli；管道那头自称 user 一律不收。管道那头也不能自称 ai：软件内对话走本机 CLI（Claude Code / Codex）时，主人开一张本轮凭据（`Engine::grant`），调用里带令牌（`Call.turn`），身份和限制按凭据取，写入记在凭据里由那一轮整批记撤销（[design/chat-ai.md](design/chat-ai.md)「本机 CLI」）。
- 直接开 `Core` 的工具（崩溃演练、测试）不拿锁，`Core::sync` 的"每秒比一次版本号"留给它们。

- 附件：`Store::import_file` 在调用方线程上跑（`attach` 在命令线程，导入的附件在导入线程；kb-store `files.rs`），先写临时文件再硬链接占名字，所以两处同时放同名文件也不互相覆盖。

## 4. 渲染数据流

```
快照 ─┐
视口 ─┼→ kb-scene ──→ DrawList ──→ kb-render ──→ 纹理 ──→ egui 外壳叠在上面
主题 ─┘
```

`DrawList` 只有八种图元：圆角矩形、路径、文字段、阴影（发光是彩色阴影）、图片、裁剪、透明度层、背景模糊。填充可以是纯色或渐变。每个图元带着算好的颜色和几何。白板和界面控件都产出 `DrawList`，同一个渲染器画。

- 换皮肤 = 图元参数变了，图元种类不变。vello 只有一套管线，不为皮肤建管线。
- 已有：实心圆角矩形、圆角矩形描边、折线、多环多边形（铅笔笔触）、阴影、文字段、裁剪（`Clip` … `Unclip` 成对，可嵌套；kb-ui 的列表和面板用它）、位图；其余按需再加。
- 位图 `Prim::Image { rect, src, alpha }`（铺满 rect、居中裁）：src 是知识库里的相对路径，由 `kb_domain::image::path` 从 Markdown 写法解析（卡片、编辑页共用这一条规则）。kb-scene 只出图元、自己先铺占位；kb-render 的 `images.rs` 拥有缓存：每帧查表，缺的那档交给解码线程，解好的 RGBA 包成 ImageBrush 一直复用（vello 图集按 Blob 认，一张只上传一次），超过上限丢最久没画的（帧末做，这一帧画过的不丢）；解不开的在换快照时（`Renderer::retry_images`）再试。vello 0.12 在没有后绑定资源的帧会丢掉图集，所以每帧在画面外垫一笔透明渐变（`images.rs` 的 `keep_atlas`）。知识库文件夹由 kb-app 的 window.rs 传给 `Surface::new`，解码线程的醒来回调是窗口的 `request_redraw`；离屏截图用 `Renderer::wait_images` 等解完再画。
- 圆角矩形的边框只有一个入口 `kb_scene::pencil::Pen::border`（卡片、控件共用；干净线条时就是标准描边；屏上粗细不变的界面线——选中框、手柄、框选框——走同文件的 `pencil::ring`，可带角形），`scripts/check-deps.ps1` 规则八卡住别处直接出 `Prim::Stroke`。虚线也走这里：`Prim::Stroke` 带 `dash`，渲染器沿边切段，放进一条路径描一次。
- 背景模糊 vello 不直接提供，`kb-render` 用一次缩小 + 模糊的 wgpu 后处理实现；P1 先只做前七种，模糊放 P4 包①。
- 以后要更特别的效果（纸张纹理、噪点、手绘抖动），在 `kb-render/src/effects/` 加一个 WGSL 效果文件，主题里用 `effect = "<名>"` 引用；不改 `DrawList` 的其他图元。
- 聊天里嵌入的白板预览：同一个 `kb-scene` 换视口出绘制清单，裁进预览卡（`DrawList` 有图片图元之前不画成纹理），按（区域、版本、主题版本、尺寸）缓存。

线的手动弯法是布局：存在 SQLite 的 `bend` 表，进快照的 `Snapshot::bends`，经 `Change::Bend` 撤销；关系内容（Markdown）不带它。kb-scene 只读快照和界面传来的拖动预览（`Ui::bend`），在 `route::bent` 里算出线的三点。

### 4.1 画一次、算一次、同一份

- 页面画法小件只有 kb-app `paint.rs`；点在矩形里只用 `kb_ui::geom::contains`；浮起菜单只有 `pop_menu.rs`；单行框按键只在 `egui_layer.rs`。
- 组件数据按快照版本在后台解析一次（白板 kb-scene `space.rs`，页面 kb-app `comps.rs`，聊天卡在预览线程）；画和点出自同一次 `paint`。盖页派生数据（抽屉、卡版面、区域色、筛过的卡、补全标题表、`blocks.toml`）在数据到达或戳变时算一次，frame 只摆和画。
- 主题重载、设置页三张小桌面在后台线程算，好了才换上；部件名登记在 kb-ui `parts.rs`，主题加载后核对。
- 开发工具（离屏截图 `--shots`、基准 `--bench`、假数据 `--fake`，约七千行）在 kb-app 的 cargo 功能 `shots` 后面：`cargo build -p kb-app --features shots`，正式程序不编进去；命令行开关表在 `crates/kb-app/src/cli.rs`（不认识的 `--xxx` 报错），开发工具入口在 `crates/kb-app/src/tools.rs`。
- 截图两遍一样：`--shots` 开库前调 `kb_command::fix_for_shots()`（id 按计数），假数据遍历散列表前先排序，日期时钟用 `shots::DAY` 和 `pin_clock`。
- 命令层删除只有 `notes::remove` 一条规则；`Snapshot::removal` 只给 kb-store 的外部删除。
- 操作日志：归档过的操作 id 再提交当成做过（返回原版本号），只有撤销、重做对已归档操作报错。

## 5. 测试

必保的是下面四类，之后每个批次收尾跑一次。除此之外各 crate 里还有按需写的测试（`tests/` 目录和 `*_tests.rs`，数量以仓库为准）；新加的只写修一个问题真正需要的。

| 测试 | 内容 |
|---|---|
| 数据往返 | 随机生成节点、四种关系、实例 → 写入 → 清空索引 → 重建 → 与原数据逐项相等；Markdown 写出再读入，文件字节不变 |
| 撤销 | 随机命令序列逐条执行再逐条撤销，最终状态等于初始状态；对象被后续操作改过时撤销返回冲突 |
| 并发写 | 8 个线程同时发带 `expected_revision` 的命令，结果等同于某个串行顺序，过期版本全部被拒，没有丢失的更新 |
| 崩溃恢复 | 在写入流程的每一步之间强制中断，重启后 pending 操作被重做，Markdown 与 SQLite 一致 |

外观不写自动化测试，靠 P1、P4 的负责人确认。

## 6. 核心文字与 Markdown 基建（已落地）

以下两项架构决定均已落地，理由见 [decisions.md](decisions.md)：

- **kb-text（排版和编辑）**：叶子 crate，只放 parley 的排版和编辑状态：`Typesetter`（段落排版，画字、量字、编辑共用这一个排版函数）、`Measure`（量字宽和折行的唯一接口，实现只有 `Measurer`；kb-ui 的控件、kb-app 的各页都按它量，kb-ui 的取整规则在 measure.rs 的 `fit`，图标 + 字的钮宽问 `Ui::labelled_width`）、`Field`（一段字的光标、选区、输入法组字范围，命中测试和移动直接在 parley 的排版上走），纯 CPU，不碰 GPU 和窗口。kb-render 用它出字形（经 `kb_text::parley` 认识排版结果的类型），kb-app 用它量字和管编辑页的光标；光标、选区、组字下划线的矩形由 kb-app 算好交给 kb-scene 的编辑页版面画。egui 只交来键盘和输入法事件（kb-app `page_keys.rs`），并按光标位置放系统输入法的候选框。parley 只许 kb-text 依赖、源码里只有 kb-text 和 kb-render 写 `parley::`（`scripts/check-deps.ps1` 规则十一）。白板卡片的折行仍用 kb-scene 的估宽（每帧要快，字距按同一个 `tracking` 加进去），编辑页里光标所在的块用真排版。字体只有一处来源：`kb_text::fonts::context()` 注册自带字体和 `kb_text::fonts::install` 装好的用户字体（kb-app 开窗前、建页面之前装一次）。
- **Markdown 块模型**：`kb-domain/src/markdown.rs` 是 Markdown 的唯一读法（pulldown-cmark 0.13，无默认特性，开任务项、公式、双链、表格扩展）：输出平的块列表（段落、标题、列表项（层级/序号/任务）、引用、代码（语言）、表格、单独成段的图片、分隔线），块里是行内片段（普通、强调、加粗、行内代码、公式、双链、链接），每块带原文字节范围；BOM、CRLF 在入口处理。检索分块、卡片内容槽、聊天、双链找和改名、图片路径都从它映射，不再各自解析。写回由 `kb-domain/src/markdown_write.rs` 负责，仅替换改动块的字节范围。
- **崩溃日志、收盒命令与 PDF 批注持久化**：程序启动时挂载全局 panic hook，崩溃堆栈与环境信息落盘至 `<vault>/.kb/logs/crash-<timestamp>.log`；白板卡片或子白板拖回收集盒通过命令层 `unplace` 执行（子白板连同内部后代实例、组件与笔迹原子撤回，双向清理断链 `Contains` 边，保留笔记且支持一次撤销完整还原）；阅读页 PDF 荧光笔与画笔批注通过 `PageAnchor::At::Pdf { page }` 复用 `draw` / `erase` 命令与 SQLite `stroke` 表持久化并接入撤销栈。
