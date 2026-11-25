# 记录页、收集盒、导入（P11c 设计）

施工状态见 [roadmap.md](../roadmap.md) 的 P11c。原则沿用 P7：用户只记录，AI 每天整理一次，原始材料保留。阅读页和摘录在 `reading.md`，它用这里的导入管线和收集盒规则。

## 1. 收集盒是一条存好的查询，不是新层

**收集盒 = 没放到任何白板上的卡**（主题卡除外）。不加状态、不加字段、不加表：卡一被 `place` 到白板上就自动离开收集盒，从白板上全部拿掉又自动回来。

- 为什么不用 `status: draft`：草稿说的是"AI 还没看过"，收集盒说的是"还没摆"。整理会把草稿转正，转正的卡仍然可能没摆；导入的旧笔记是 confirmed，也没摆。两件事分开，各用已有的东西表达。
- 做法：[properties.md](properties.md) 的 `query` 多认三个卡本身的键（和 `title kind status` 一样，不是 frontmatter 字段）：
  - `created`：建卡日期，从 ULID 的时间戳取（`YYYY-MM-DD`，按日期比）。
  - `boards`：放在哪些白板上（白板名的列表）；没摆就是缺这个值。
  - `topics`：直接包含它的主题卡标题（列表）；不在任何主题里就缺值。
- 收集盒是 `assets/commands/defaults.toml` 里一条存好的查询，和"今天"同一个机制：

  ```toml
  [views.inbox]
  filter = [{ key = "boards", op = "missing" }, { key = "kind", op = "ne", value = "topic" }]
  sort = [{ key = "created", desc = true }]
  ```

- AI 和 MCP 看收集盒就是 `query { view: "inbox" }`，不加新工具。
- **整理不再替你摆卡**：现在每日整理的第一步会把没摆的草稿 `place` 到最相关的白板（`assets/prompts/organize.md` 第 3 条最后一项）。有了收集盒，摆不摆由用户拖，整理只做转正、提议关系、主题。删掉那一项即可，别的不动。（待主人定，见末尾问题 1。）

## 2. 分类和时间

收集盒页顶上两个安静的切换：**时间**、**主题**。都是同一条查询加 `group`：

- **时间**（默认）：`group = "created"`，一天一组，组头是元信息字号的日期（今天、昨天、11 月 23 日）；组内新的在前。
- **主题**：`group = "topics"`。主题就是每日整理给的分类（[organize.md](organize.md) 涌现主题，`propose_topic` 提的 `kind: topic` 卡，包含关系 `children`）。没进任何主题的一组排最前（整理还没看到的新记录）。一张卡在两个主题里就两处都出现（包含本来是多父）。
- 不另造分类字段。frontmatter 的 `tags:` 照旧是普通属性，可以 `query` 筛，不当默认分组。
- 卡片画法和白板同一张纸（kb-scene `sheet.rs` 的卡片级），按行排；一组几千张时只画看得见的那一屏（查询只回 id 和标题，纸按需画）。

## 3. 记录页

- **入口**：侧边栏（[editor.md](editor.md)）表里加一行"记录"；全局快捷键（默认 `Ctrl+Alt+N`，设置 `[record] hotkey`）在程序没在前台、甚至最小化时也能唤起：窗口还原到前台，打开记录页，光标在纸上。程序没开时不管（托盘和开机启动以后再说）。
- **样子**（定稿纸质风格，[visual-language.md](visual-language.md)）：桌面中间一张编辑页同款的白纸，宽版心、大留白；第一行就是标题，打出来是手写标题字，回车后是宋体正文。没有按钮、没有提示文字。右下角一小叠纸，是今天记下的几张，叠的厚度随张数，点它进收集盒。
- **复用编辑页**：同一个页面部件（所见即所得、粘贴图片、在纸上画），去掉路径栏和关系栏。没有"保存"：存法和编辑页一样（停笔后整段写入，走 `create` 一次、之后 `patch`），所以不会丢字。
- **写完**：`Ctrl+Enter` 换一张新纸，写完的那张缩小落进右下角那一叠（`[motion]` 一段过渡）。新卡是 `status: draft`、没摆 → 就在收集盒里，等每日整理。空纸不建卡。
- **图片**：粘贴或拖进纸里，走下面的导入管线（单个文件），在光标处插入一行 Markdown 图片。

## 4. 从收集盒拖到白板

- 收集盒页默认铺满白板侧。按下一张卡开始拖，页面滑到右半边（和编辑页"占一半"同一个切换、同一段过渡），左半边露出白板；松手在白板上就放下，松回列表就取消。页面停在一半，可以接着拖下一张；再按切换键回到铺满。
- 放下 = 一次 `place { node, region: 当前白板, pos: 松手处的世界坐标, parent: 松手处的框 }`；落点算框复用 P10 ④ 拖进框的命中（`camera.rs` / 拖进框那一处），不另写。
- 多选（Ctrl / Shift 点选）一起拖：一个 `batch`，里面每张一个 `place`，以松手处为左上角按主题里的间距排成小网格。一次撤销。
- 卡的状态不变：草稿拖上去还是草稿（虚线框），整理照常看它。

## 5. 导入管线

一个入口、一条管线：**来源 → 文件进库 → 建卡（分批走命令层）→ 取文字（后台排队）→ 进检索**。

### 5.1 入口

- 收集盒页右上角一个"导入"按钮（选文件或文件夹）；把文件或文件夹拖到窗口上（winit `DroppedFile`）。
- 命令行 `kb <库> import <路径>`（kb-cli 子命令），同一个函数。
- **外部来源写进收集盒**：知识库里的 `inbox/` 文件夹是投递口。任何东西（`.md`、图片、PDF）出现在那里，就被同一条管线导入，然后从 `inbox/` 移走（Markdown 变成 `notes/` 里的卡，图片和 PDF 移进 `files/`）。P18 手机快速记录只要把文件写进这个文件夹（同步盘、局域网都行），不用别的接口。
- 导入不是工具命令：它读写库外的文件、复制附件，不是对快照的一组 `Change`。它在新 crate `kb-import` 里，建卡这一步才调命令层。

### 5.2 文件放哪

- 附件一律放 `<vault>/files/`，按原文件名，重名且内容不同时加后缀（同 `标题 2` 的规则），内容相同（`kb_domain::fnv64` 相同）就复用已有那份。笔记里写相对链接 `../files/<名>`，`kb_domain::image::path` 本来就这么解析。
- 原始材料保留：库外导入是复制，原文件不动；`inbox/` 投递口是移动（文件还在库里，只是换了地方）。撤销一次导入只撤卡，不删 `files/` 里的文件，再导入时按内容复用。

### 5.3 每种来源怎么建卡

| 来源 | 一张卡 | 状态 |
|---|---|---|
| Markdown 文件（库外） | 一个文件一张；标题 = 文件名；frontmatter 照收（规则同下） | confirmed |
| Obsidian 库 | 同上，加下表的映射 | confirmed |
| 单张图片 | 正文一行 Markdown 图片（目标 `../files/图.jpg`），自动是封面皮肤；标题 = 文件名 | 库外导入 confirmed |
| PDF | 正文一行指向 `../files/书.pdf` 的 Markdown 链接（文字是书名）；标题 = PDF 元数据里的书名，没有就用文件名；`author`、`pages` 写成普通属性；皮肤是来源卡 | 同上 |
| 记录页、`inbox/` 投递口 | 同上各行 | **draft**（新记录，每日整理会看） |

批量导入的是 confirmed：那是用户已有的东西，不让每日整理逐张过一遍（几千张会一直吃 token）；主题仍由整理按关系图分（不逐张请模型）。新记录才是草稿。

建卡日期：没有 ULID `id` 的文件，用文件创建时间和修改时间里早的那个生成 ULID（`ulid` crate 按时间戳生成），所以"时间"视图里旧笔记排在它当初写的日子。

### 5.4 Obsidian 的映射

依据 Obsidian 官方帮助的链接写法（help.obsidian.md「Internal links」「Embed files」）。

- **跳过**：`.obsidian/`、`.trash/`、`.canvas`（JSON Canvas 白板，jsoncanvas.org；以后可以映射成区域，这次不做）。
- **文件夹 → 主题卡**：每个文件夹建一张 `kind: topic` 的卡（标题 = 文件夹名，`children` = 里面的笔记和子文件夹的主题卡），`status: draft`。这样"主题"视图一导入就有分类，和整理是同一个概念：之后整理按重叠匹配（迟滞）认它们，改名改成员都要用户确认（`propose_topic` 在待确认里）。（是否锁定见问题 2。）
- **frontmatter**：`aliases`、`tags` 和别的普通字段原样收（属性存原文，不丢）。软件自己认的字段（`node::RESERVED_KEYS` 里 `aliases` 以外的）和 Obsidian 用户的字段撞名时（比如自己写的 `status: 进行中`），改名加前缀 `ob_` 当属性留着。一条规则，不猜意思。
- **id**：源文件的 `id` 是 ULID 且库里没有 → 照用（从本软件导出再导回时，引用不断）；库里已有 → 按存储"同一 id 第二个文件换新 id"的规则换。不是 ULID → 按上一条改成 `ob_id`。
- **重名**：Obsidian 允许不同文件夹里同名；`notes/` 是平的，按已有规则加后缀（`标题 2.md`）。
- **双链**：先按 Obsidian 的规则把每个链接解析到源库里的某个文件（写了路径按路径，否则按唯一文件名），再改写成那篇在本库里的最终标题：`[[文件夹/名]]` → `[[名]]` 或 `[[名 2]]`。`|别名`、`#小节` 保留（本库的双链规则只取标题部分）。解析不了的原样留着（本库记成 pending）。
- **嵌入**：`![[图.png]]` → 目标为 `../files/图.png` 的标准 Markdown 图片；`![[某篇]]` → `[[某篇]]`（不做内嵌）；`![[书.pdf]]` → PDF 链接。被笔记引用的附件跟着笔记走，不单独建卡；库里没被任何笔记引用的图片和 PDF 按上表各建一张卡。
- **重复导入**：同一篇（标题和正文的 `fnv64` 都相同）已在库里就跳过，所以同一个库导两次不会翻倍。改过的笔记再导是一张新卡；双向同步不在这里（P17）。

### 5.5 取文字：PDF 和图片

- 新 crate `kb-extract`（叶子，只依赖外部库）：文件 → 每页的文字和行框（行的矩形，页面坐标）。按扩展名查一张提取器表，加一种格式加一行（`reading.md` 的 EPUB 若要进检索就加一行）。
- **PDF**：`pdfium-render` 0.9.6（Chrome 的 PDF 引擎 PDFium 的 Rust 封装，github.com/ajrcarey/pdfium-render），带每个字的位置，中文字体映射可靠。`pdfium.dll` 用 github.com/bblanchon/pdfium-binaries 的发布包（PDFium 源码的官方编译没有发布二进制，这是各封装通用的来源），随安装包一起放。PDF 的读取和页面位图只在 kb-extract 这一处加载 pdfium，阅读页也从这里取（选型与 `reading.md` 共用）。
  - 一页的文字层字数少于 `[import] pdf_min_chars`（扫描件）→ 用 pdfium 把这页画成位图交给 OCR。
- **图片 OCR**：Windows 自带的 `Windows.Media.Ocr`（learn.microsoft.com/uwp/api/windows.media.ocr.ocrengine），经 `windows` crate 0.62.2（特性 `Media_Ocr`、`Graphics_Imaging`、`Storage_Streams`）调用。理由：本地、不联网、不下载模型、不加运行库；中文识别组件随中文语言包安装（这台电脑 `C:\Windows\OCR\zh-cn` 已有）。按 `OcrEngine::MaxImageDimension` 缩图；没装中文组件就按用户语言建，都没有就不取文字（卡照样导入，以后装了再补）。
  - 比较过：`ocrs`（纯 Rust，只认拉丁字母，github.com/robertknight/ocrs）不行；PaddleOCR 经 ONNX（`oar-ocr` 0.11）中文最好、手写也强，但要 onnxruntime，`ort` 至今没有正式版（crates.io 2026-11-25 查），官方之外的下载源也不合我们的规矩，留作识别率不够时的升级；Tesseract 中文差、要 C++ 依赖；发给 Claude 看图准但图片离开电脑（问题 3）。
  - 施工第一步是一个小实验：几张中文截图、照片、扫描页、手写，量 Windows OCR 的识别率和每页时间，数字记进 `docs/review/`；不够再上 PaddleOCR。
- **存哪**：SQLite 新表 `extract(hash, page, text, lines, engine)`，按文件内容哈希存，同一份文件只取一次。它可以从文件重算但贵，所以派生表版本升级时不清；库损坏重建后缺的行由后台重新排队补上。

### 5.6 进检索、给 AI 读

- 一张卡的可检索文字 = 正文 + 正文里链到的图片、PDF 的取出文字（按页）。fts 和向量都这样建；向量块键照旧是内容哈希，所以一本书只算一次，加页只多算几块。搜索命中附件时结果带 `page`。
- `read` 的结果多一个 `files: [{ path, pages, text }]`，`text` 按 `[import] read_chars` 截断；`read { node, file, pages }` 读指定几页，AI 可以一段段翻书。不加新工具。

### 5.7 大批导入不卡

- 导入在自己的线程里跑（和整理定时器同一种做法：只拿命令层的弱引用、带取消标志）。
  1. 先扫一遍、数出总数。
  2. 每 `[import] chunk` 张（默认 200）一个 `batch` 交给命令线程，中间用户的拖动、编辑照常插队。一次导入的所有批次记成一次撤销动作（和整理的 `Request::Organized` 同一种）。
  3. 取文字排在建卡之后，单独一条后台线程一页一页做，做完一份写一次 `extract` 表，检索的后台线程照常增量算向量。
- 收集盒页顶上一行进度"导入 120 / 3400"和一个 ×（只显示状态）；× 置取消标志，停在当前批次之后，已建的卡留下（也可以整次撤销）。
- 界面线程上不做任何导入的活，符合 [architecture.md](../architecture.md) 第 3 节的不卡顿规则。

## 6. 碰到的别的系统

| 系统 | 要改什么 | 数据主人（文档） | 时点 |
|---|---|---|---|
| 查询 | `created`、`boards`、`topics` 三个键；`[views.inbox]` | properties.md | 包 ① |
| 每日整理 | 提示里删掉 `place` 那一项 | organize.md、chat-ai.md 每日整理 | 包 ①（主人定了再改） |
| 知识库文件夹 | 加 `files/`、`inbox/` | data.md 3.1 | 包 ② |
| SQLite | 加 `extract` 表 | data.md 3.3 | 包 ② |
| 文件监听 | 现在只听 `notes/`，加听 `inbox/` | data.md、kb-store `watch.rs` | 包 ③ |
| 检索 | 附件文字进 fts 和向量、结果带 `page` | retrieval.md | 包 ④ |
| `read` | 带附件文字、按页读 | properties.md 的命令节旁边，或 retrieval.md | 包 ④ |
| 皮肤自动认 | 正文是一个 PDF 链接 → 来源卡 | visual-language.md | 包 ④ |
| 技术选型、线程 | pdfium-render、windows、global-hotkey；导入线程、取文字线程；新 crate kb-import、kb-extract 和依赖方向 | architecture.md 第 1–3 节、`scripts/check-deps.ps1` | 包 ②③ |
| 打包 | `pdfium.dll` 进便携包和安装包 | `scripts/package.ps1` | 包 ② |
| 侧边栏、编辑页 | 两个页面各是表里一行；记录页复用编辑页部件；"占一半"切换 | editor.md | 包 ⑤ |
| 阅读和摘录 | 用 kb-extract 取文字和画页；摘录卡进收集盒（没摆即在盒里，不需要别的） | reading.md | 阅读包 |
| 手机快速记录 | 只写 `inbox/` | roadmap P18 | P18 |

## 7. 拆包

| 包 | 内容 | 文件范围 | 依赖 | 建议模型 |
|---|---|---|---|---|
| ⓪ 样张 | 记录页、收集盒页（时间 / 主题两种分组、拖到半边白板）的网页样张，定稿纸质风格 | `lab/inbox/`、`lab/*.html` | 无，可以马上做 | Opus（要审美） |
| ① 查询和收集盒 | 三个键、`[views.inbox]`；整理提示删 `place` | kb-command `query.rs`、`props.rs`、`assets/commands/defaults.toml`、`assets/prompts/organize.md` | 无 | Sonnet |
| ② 取文字 | 先做 OCR 小实验；kb-extract（pdfium、Windows OCR、提取器表）；`extract` 表；`files/`；打包 pdfium.dll | 新 crate `kb-extract`、kb-store 加表、`scripts/package.ps1`、根 `Cargo.toml` | 无，可与 ① 并行 | Opus |
| ③ 导入 | kb-import（来源、Obsidian 映射、分批、取消、进度）、`kb import`、`inbox/` 投递口 | 新 crate `kb-import`、kb-cli、kb-store `watch.rs` | ② | Opus |
| ④ 检索和读 | 附件文字进 fts / 向量、`page`、`read` 的 `files`；PDF → 来源皮肤 | kb-retrieval、kb-store 索引、kb-command `read.rs`、`search.rs`、主题的自动皮肤规则 | ②（可与 ③ 并行） | Sonnet |
| ⑤ 两个页面 | 记录页、收集盒页、拖到白板、全局快捷键、拖文件进窗口、导入进度 | kb-ui 页面部件、kb-app 页面和接线、主题 `[ui.*]` | ⓪ 主人看过、P11 ②③（侧边栏、编辑页）、①、③ | Opus |

顺序：⓪ ① ② 并行 → ③ ④ 并行 → ⑤。⑤ 之前收集盒已经能从 AI、命令行用（`query { view: "inbox" }`、`kb import`）。

## 8. 要主人定

1. 每日整理还要不要顺手把卡摆上白板？推荐**不摆**：都留在收集盒，你想放哪张就拖哪张；AI 只负责分主题、连关系。
2. 导入 Obsidian 时，原来的文件夹当成固定分类，还是只当起点、让 AI 以后调整（调整都要你点确认）？推荐**当起点**。
3. 手写字、照片里的字本地认不出来时，要不要允许发给 Claude 看图来认（图片会离开电脑，每张单独确认或在设置里统一开）？推荐**默认不发**。
