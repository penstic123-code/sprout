# 记录页、收集盒、导入（P11c 设计）

施工状态见 [roadmap.md](../roadmap.md) 的 P11c。原则沿用 P7：用户只记录，AI 每天整理一次，原始材料保留。阅读页和摘录在 `reading.md`，它用这里的导入管线和收集盒规则。

## 1. 收集盒是一条存好的查询，不是新层

**收集盒 = 没放到任何白板上的卡**（主题卡除外）。不加状态、不加字段、不加表：卡一被 `place` 到白板上就自动离开收集盒，从白板上全部拿掉又自动回来（收回的单张卡在架子上留着带样式的实例，不算在任何白板上，仍在收集盒里；第 4 节）。

**收集盒里也可以有白板（主人 2026-11-26 定）**：读书白板（[reading.md](reading.md)）、聊天里"做成白板"做出来的白板，默认都在收集盒，在收集盒页显示成文件夹卡（封面 + 名字 + 张数），点开进去；被放进别的白板后离开收集盒。认法（S2a 定）：**一块区域上有卡、而且全是草稿 = 在收集盒**（还没整理过的材料）；里面有一张转正就离开。只看卡已有的 `status`，不加字段（命令 `inbox` 的 `boards`，每项带 `book`：是哪本书的摘录）。从白板收回的子白板也在 `boards` 里，一块一条（第 4 节）。读书白板 = 名字是书名的区域，第一次摘时由 `excerpt` 的 `board` 建。托盘（S2b）借 `card_face`（顶层，收集盒页、托盘、白板目录共用）画卡。（收集盒白板存在哪、"点开进去"：见 [map.md](map.md)）

- 为什么不用 `status: draft`：草稿说的是"AI 还没看过"，收集盒说的是"还没摆"。整理会把草稿转正，转正的卡仍然可能没摆；导入的旧笔记是 confirmed，也没摆。两件事分开，各用已有的东西表达。
- 做法：`query` 用三个卡本身的键 `created`、`boards`、`topics`，定义登记在 [properties.md](properties.md)「卡本身的键」（和视图的 `updated` 在同一张表）。
- 收集盒是 `assets/commands/defaults.toml` 里一条存好的查询，和"今天"同一个机制：

  ```toml
  [views.inbox]
  filter = [{ key = "boards", op = "missing" }, { key = "kind", op = "ne", value = "topic" }]
  sort = [{ key = "created", desc = true }]
  ```

- AI 和 MCP 看收集盒就是 `query { view: "inbox" }`，不加新工具。
- **收集盒页的数据（S2a）**：只读命令 `inbox { group }`（卡按天 / 主题分组，带种类、记录时间、正文头、附件名、建议去处；另列收集盒里的白板）、`last_organize`（最近一轮整理摆了哪些，每张带操作 id，逐张撤回就是已有的 `undo { op }`；"一轮" = 整理会话里 AI 的操作、相邻间隔不超过 `[inbox] run_gap` 秒）。建议去处是卡上的属性 `dest`（区域名或 id），界面按回答里的 `at` 照办 `place`。整理提示还没写 `place` 和 `dest`（整理那边的事），所以真库里"昨晚整理"一行和色签要等它补上才出现。
- **卡面摘要和附件卡**（只在 kb-command `card_face`；收集盒、目录视图、白板托盘同一份）：正文除了指向 `files/` 的链接和图片**再没有自己的字**，才算附件卡（缩略图 + 整个文件名，第一个附件）；有自己的字的卡（导入的对话、引着附件的笔记）画摘要。附件行不进摘要，夹在话里的附件链接只留显示文字；正文里的链接原样不动。照片、视频、录音卡按功能名画，不看这条。认链接听 kb-domain `media::links`（走 `markdown::refs`）。摘要里标题只留字（`markdown::lead_lines`），全局搜索、闪卡搜索和"从笔记选卡"的摘要也是这一套；`search` 命令给的片段仍是原文。离屏看真实导入的效果：`kb-app <导入过东西的临时库> --shots import <目录>`。
- **整理只摆有把握的**（主人 2026-11-25 定，取代"整理不再替你摆卡"）：每日整理把有把握的草稿 `place` 到最相关的白板；拿不准的留在收集盒，并给出建议去处（一个属性，界面画成空心色签），用户点一下照办或自己拖。昨晚摆了哪些要能逐张撤回（操作日志里本来就有）。样子见 [ui-redesign.md](ui-redesign.md) 收集盒规矩。

## 2. 分类和时间

收集盒页顶上两个安静的切换：**时间**、**主题**。都是同一条查询加 `group`：

- **时间**（默认）：`group = "created"`。页面分四层：年 → 月 → 周（周一起，裁到本月）→ 卡，卡按天分小标题；今年和往年同一套结构，新的在前。默认只开最新的年、它最新的月和月里最新的一周；空的不出；一个节点下最多开一周。"都照建议放好"在月这一层，管整个月。年、月节点名后不写张数（主人 2026-12-02）。样子和数在 [ui-redesign.md](ui-redesign.md)「收集盒规矩」。
- **主题**：`group = "topics"`。主题就是每日整理给的分类（[organize.md](organize.md) 涌现主题，`propose_topic` 提的 `kind: topic` 卡，包含关系 `children`）。没进任何主题的一组排最前（整理还没看到的新记录）。一张卡在两个主题里就两处都出现（包含本来是多父）。
- 不另造分类字段。frontmatter 的 `tags:` 照旧是普通属性，可以 `query` 筛，不当默认分组。
- 卡片画法和白板同一张纸（kb-scene `sheet.rs` 的卡片级），按行排；一组几千张时只画看得见的那一屏（查询只回 id 和标题，纸按需画）。

## 3. 记录页

> 样子和入口以 [ui-redesign.md](ui-redesign.md)「编辑页规矩」「收集盒规矩」为准。主人定：记录页和新建并成一个（S1）。

- **入口**：导航右上的"＋"开一张沉浸空白纸，路径显示"收集盒"；全局快捷键（默认 `Ctrl+Alt+N`，设置 `[record] hotkey`）打开同一张纸，程序没在前台、甚至最小化时也能唤起：窗口还原到前台，光标在纸上。程序没开时不管（托盘和开机启动以后再说）。
  - S1 已做：＋ 和窗口里的 Ctrl+Alt+N 都开这张纸（接线见 [editor.md](editor.md)「打开、关上、占多大」）。没做：系统级热键（窗口不在前台时唤起）、`[record] hotkey` 设置、`Ctrl+Enter` 换新纸、空纸不建卡（现在开纸就 `create` 一张标题"新卡片"的草稿，空着关掉也留着；要么加删除命令，要么等页上能改标题后改成打第一个字才建）、纸上改标题（标题现在只读，E3 只编正文）。
- **复用编辑页**：同一个页面部件（所见即所得、粘贴图片、在纸上画）。没有"保存"：存法和编辑页一样（停笔后整段写入，走 `create` 一次、之后 `patch`），所以不会丢字。新建纸底只有图片钮（语音、附件没做）。
- **写完**：关掉这张纸就进收集盒（`Ctrl+Enter` 换一张新纸）。新卡是 `status: draft`、没摆 → 就在收集盒里，等每日整理。空纸不建卡。
- **图片**：粘贴或拖进纸里，和编辑页插图同一条路：`attach { file, into: { note, after_block } }`（[canvas-objects.md](canvas-objects.md)、[editor.md](editor.md)「插入图片」），在光标处插入一行 Markdown 图片。

## 4. 从收集盒拖到白板

> 样子以 [ui-redesign.md](ui-redesign.md)「白板托盘规矩」为准：白板上从底下升起的托盘（S2b），收集盒页自己不拖，也不再滑到一半。

- 从托盘拖一张卡到白板，松手就放下；松回托盘就取消。放完一张托盘不收，可以接着拖下一张。
- 托盘里点开一块收集盒白板再拖出单张卡：这张卡已经在那块白板上有实例，挪的是它本身（`move` 带 `parent` 或 `region`，后代跟着换白板），不另 `place` 一个；一步、一次撤销。
- 反向收回：把白板上的卡片或子白板拖到收集盒托盘或底部工具条的收集盒图标上松手（拖动时对象浮在托盘与工具条之上），发 `Request::Unplace`。单卡撤回：实例搬到架子上（样式、大小留着，同子白板的架子；`board::shelved_card` 认它，不算在任何白板上），笔记保留；这张笔记白板上一个实例都不剩时双向删掉有它的 `Contains` 边；白板上还有别的实例，或架子上已有一个，就只删这个实例。再 `place` 这张卡时把架子上的同一个实例搬回来（样式、大小调用方没给就用原来的），一次撤销。**子白板不删**：框连同一层层往里的子框、子卡、组件、笔迹原样搬到收集盒的架子上（kb-domain `shelf.rs`：一块固定 id 的区域，根空间不画它、落点不认它、白板列表里没有它），父级和局部坐标都不变；框离开原来的父框照"拖出到根空间"改包含关系（space-build.md 第 1 条），框里的包含关系不动。不变式：收回再摆回 = 内容一样。一次撤销即可完整还原。收集盒里它显示成一块白板（`inbox` 的 `boards` 一块一条，带 `frame`），不是一堆散卡。
- 托盘右上角为全屏图标，点击进入收集盒全屏页；全屏页左上角带返回白板图标。
- 拖出收集盒里的一整块白板：摆的是它本身，不另建、不复制，一次操作一次撤销。独立的白板（区域）= `nest_board { board, region | parent, pos }`：建一张子白板枢纽卡和它的框，区域里的实例、组件、笔迹原样搬进来（根空间的挂到框下，局部坐标不变，排版和嵌套子白板都在），区域删掉；演示板（框）= 保留它（`demo_steps::keep_at`）并挪到落点；收回的子白板（架子上的框）= `move` 回落点（带 `parent` 或 `region`），同一个框、同一棵子树。
- 放下 = 一次 `place { node, region: 当前白板, pos: 松手处的世界坐标, parent: 松手处的框 }`；落点算框复用 P10 ④ 拖进框那一处的命中，不另写。
- 多选一起拖：一个 `batch`，里面每张一个 `place`，以松手处为左上角按主题里的间距排成小网格。一次撤销。
- 卡的状态不变：草稿拖上去还是草稿，整理照常看它。
- 收集盒页上没有建议去处的卡也要能放：卡上右键 →「放到…」，开选白板的弹层（`board_picker`，目录视图「移到…」用的同一个），选中后这张卡摆到那块白板的空位（`Effect::Gather` 带这一张，一条 `batch`，一次撤销）。有建议的卡照旧点色签放。

## 5. 导入管线

一个入口、一条管线：**来源 → 文件进库 → 建卡（分批走命令层）→ 取文字（后台排队）→ 进检索**。反方向（导出成 Markdown 文件夹和 JSON Canvas）见 [export.md](export.md)。

### 5.1 入口

- 收集盒页右上角一个"导入"按钮，点开两项"选文件…""选文件夹…"（系统选框一次只能选一种，都能多选）；把文件或文件夹拖到窗口上（winit `DroppedFile`）。对着白板拖进单个或几个文件是直接放上去（5.3），不走下面的确认。
- **先清点、点头才导（主人 2026-11-30）**：这两个入口先在后台线程数一遍来源（kb-import `scan.rs`，只读库外文件），进度行写出按种类的数量（笔记、N 段对话（草稿）、附件、认不出会跳过的），"开始导入" / "取消"。数的是来源里有什么，重复的要到导入时才认得出。一样能导的都没有时"开始导入"点不了。清点中可以 × 掉。
- **结果**：导完（含中途停下）这一行变成"新增 N · 跳过重复 N · 失败 N"加"查看"和 ×；"查看"进目录的"导入的资料"，停在装得下这次那些卡的那一层（[space.md](space.md)「第三种视图」）。新增只数内容卡（不含主题卡）；失败是读不了的文字和放不进 `files/` 的附件。
- 书架的加书钮（阅读页书架顶行，没书时中央虚线空书位）直接走 `Request::Import` 选 PDF，不清点确认；进度和结果行与收集盒是同一份状态。
- 命令行 `kb <库> import <路径>`（kb-cli 子命令），同一个函数。
- **外部来源写进收集盒**：投递口是几个文件夹：知识库里的 `inbox/`，加设置 `[import] drop_dirs` 里列的（P18 手机收件就是把同步盘中转文件夹的 `inbox/` 列进来，[sync.md](sync.md) 第 3 节）。任何东西（`.md`、`.txt`、图片、PDF、对话导出 `.json`）出现在那里，就被同一条管线导入，然后移走（Markdown、文本变成 `notes/` 里的卡，图片和 PDF 移进 `files/`）。监听投递口归 kb-import 自己（一个 `notify` 监听加启动时扫一遍），kb-store 的监听仍只管 `notes/`。一个投递文件的 `operation_id` 由文件名和内容哈希算出：崩溃在"建好卡、还没移走"之间，或两台电脑都看到同一个文件，再收一遍时 id 相同，直接去重。做法（kb-import `drop_box.rs`）：东西进了库才删投递口里那份（认不出、读不了、附件放不进的留在原处；对话导出先把原文件放进 `files/`）；每个文件一个 batch，操作 id 经 `Ctx::op` 交给命令层；文件只读一遍（算操作 id 的字节也拿去读文字、复制附件），一轮扫描共用一份快照和判重索引（收下一个文件写进了库才重建）；写成了才删投递口里的那份；修改时间不到 0.5 秒的（可能没写完）等下一轮；不认识的文件留在原处不动。
- 导入不是工具命令：它读写库外的文件、复制附件，不是对快照的一组 `Change`。它在新 crate `kb-import` 里，建卡这一步才调命令层。建卡只用已有的命令：`create`（可带 `id`、`kind`、`aliases`、原样的属性行 `props`；照片 / 录音 / 视频卡也是它，附件由导入线程先经 `Store::import_file` 放进 `files/`，命令线程上不复制大文件）、`connect`（主题卡的成员）。主题卡不是单独的一步：成员那一步带着"主题卡还没交就先建、再连成员"（上级文件夹的主题卡更先），所以每批里的成员都连着它们的主题卡，中途取消文件夹结构也是全的；`created` 只数真正新建的卡，拼成 `batch` 交给调用方的 `Submit`（界面接命令线程，命令行接 `Engine::exec`）；kb-import 只依赖 kb-domain、kb-settings。

### 5.2 文件放哪

- 附件一律放 `<vault>/files/`，按原文件名，重名且内容不同时加后缀（同 `标题 2` 的规则），内容相同（`kb_domain::fnv64` 相同）就复用已有那份。笔记里写相对链接 `../files/<名>`，`kb_domain::image::path`（以后的 media 模块）本来就这么解析。
- 往 `files/` 里放文件只有一个入口：存储接口 `Store::import_file`（[canvas-objects.md](canvas-objects.md)「交互」定的那个，kb-store 实现），导入、`attach`、编辑页插图都调它。占名字用"新建，已存在就失败"（`create_new`），两处同时导入同名文件也不会互相覆盖。
- 原始材料保留：库外导入是复制，原文件不动；`inbox/` 投递口是移动（文件还在库里，只是换了地方）。撤销一次导入只撤卡，不删 `files/` 里的文件，再导入时按内容复用。

### 5.3 每种来源怎么建卡

| 来源 | 一张卡 | 状态 |
|---|---|---|
| Markdown 文件（库外；`.md`、`.markdown`，`.txt` 同样一张） | 一个文件一张；标题 = 文件名；frontmatter 照收（规则同下） | confirmed |
| Obsidian 库 | 同上，加下表的映射 | confirmed |
| 单张图片、音频、视频 | `kind: photo` / `audio` / `video`，正文一行指向 `../files/` 的图片行，标题 = 文件名，和不带位置的 `attach`（[canvas-objects.md](canvas-objects.md)）建出来的一样；导入先在自己的线程上把文件放进 `files/` 再交 `create`，不调 `attach` | 库外导入 confirmed |
| PDF | 正文一行指向 `../files/书.pdf` 的 Markdown 链接（文字是书名）；标题 = 文件名（元数据里的书名、`author`、`pages` 要 PDFium，只有 kb-reader 文档线程能读，IN3 没做，以后由取文字顺带补）；皮肤是来源卡 | 同上 |
| 别的 AI 的对话导出（ChatGPT、Claude.ai 的 `conversations.json`，按内容认，不看文件名） | 每段对话一张卡；标题 = 对话标题，id 按对话开始时间生成；正文一轮一个 `## 序号 · 说话人` 标题（写法只在 `kb_domain::excerpt::turn_head`），ChatGPT 取 `current_node` 那一支；原导出文件放进 `files/`，正文末尾一行链回 | draft |
| 记录页、`inbox/` 投递口 | 同上各行 | **draft**（新记录，每日整理会看） |

拖到白板上的文件里有 `.json` 时整批走收集盒导入（`drop_in::imports`），不当附件。认不出的 `.json` 跳过，只点名导它一个时报错（投递口里的留在原处）；zip 包不直接读取，需先解压。

**一个文件读不了只算它自己**：不是 UTF-8 的文字、放不进 `files/` 的附件记进结果的"失败"，别的照常导。

**拖到白板上是同一套内容处理**：对着白板拖进（附件钮选来、粘贴来）的 Markdown 和文本走 `kb_import::bring`，frontmatter、别名、来源记录、判重和批量导入一样，区别只在去处是鼠标处；和摆上去的步骤拼成一个 batch，一次撤销（kb-app `attach_files.rs`）。库里已有同一篇：把那一张放过来；它已经在这块白板上（同一个框里）就不再摆一张，选中它并跳过去。同一批拖进来的几个文件之间的相对链接不解析（和批量导入单个文件一样）。图片、音视频、PDF、CSV 直接放白板的做法不变，不记来源。

**记住来源**：导入建的每张内容卡（主题卡除外）带一个 `imported` 属性（键、字段、读法见 [properties.md](properties.md)「导入来源」，kb-import `provenance.rs` 填）。

批量导入的是 confirmed：那是用户已有的东西，不让每日整理逐张过一遍（几千张会一直吃 token）；主题仍由整理按关系图分（不逐张请模型）。新记录才是草稿。

建卡日期：没有 ULID `id` 的文件（笔记、附件卡、文件夹的主题卡都一样），用文件创建时间和修改时间里早的那个生成 ULID（`ulid` crate 按时间戳生成），所以"时间"视图里旧笔记排在它当初写的日子。

### 5.4 Obsidian 的映射

依据 Obsidian 官方帮助的链接写法（help.obsidian.md「Internal links」「Embed files」）。

- **跳过**：`.obsidian/`、`.trash/`、`.canvas`（JSON Canvas 白板，jsoncanvas.org；以后可以映射成区域，这次不做）。
- **文件夹 → 主题卡**：导入的文件夹（不只 Obsidian 库，一条规则）里每个有内容的子文件夹建一张（来源根本身不建，它就是被导入的那个库；根下的 `notes/`、`files/` 是知识库和导出的布局，也不建，所以导回 [export.md](export.md) 导出的文件夹不多出主题卡） `kind: topic` 的卡（标题 = 文件夹名，`children` = 里面的笔记和子文件夹的主题卡），`status: draft`。这样"主题"视图一导入就有分类，和整理是同一个概念：之后整理按重叠匹配（迟滞）认它们，改名改成员都要用户确认（`propose_topic` 在待确认里）。库里已有同名的主题卡就认它、只补还没有的成员，所以同一个库导两次不会多出主题卡。深的文件夹先建，父主题卡连子主题卡时它已经在。（是否锁定见问题 2。）
- **frontmatter**：`aliases`、`tags` 和别的普通字段原样收（属性存原文，不丢）。软件自己认的字段（`node::RESERVED_KEYS` 里 `aliases` 以外的，加上来源记录 `imported`）和 Obsidian 用户的字段撞名时（比如自己写的 `status: 进行中`），改名加前缀 `ob_` 当属性留着。一条规则，不猜意思。两条 `---` 之间只要有一行不是属性（正文拿 `---` 当分隔线），整份都当正文，一个字不丢。
- **id**：源文件的 `id` 是 ULID 且库里没有 → 照用（从本软件导出再导回时，引用不断）；库里已有 → 按存储"同一 id 第二个文件换新 id"的规则换。不是 ULID → 按上一条改成 `ob_id`。
- **重名**：Obsidian 允许不同文件夹里同名；`notes/` 是平的，按已有规则加后缀（`标题 2.md`）。
- **双链**：先按 Obsidian 的规则把每个链接解析到源库里的某个文件（写了路径按路径，否则按唯一文件名），再改写成那篇在本库里的最终文件名（本库的双链先按文件名解析）：建卡前向存储预定每张卡的文件名（`Store::claim_stem`：按 `file_stem` 加后缀依次找磁盘上没有、也没被别人预定的名字），卡落盘时 `pick` 一定落在预定的名字上，期间别处新建的同标题卡绕开它，所以`[[文件夹/名]]` → `[[名]]` 或 `[[名 2]]`。`|别名`、`#小节` 保留（本库的双链规则只取标题部分）。解析不了的、不唯一的原样留着（本库记成 pending）。标准 Markdown 链接（方括号里是文字、圆括号里是 `某篇.md` 的路径）同样解析，改写成 `[[某篇|文字]]`；标准图片指向来源里的附件的，改成指向 `../files/` 的图片。链接怎么认归 `kb_domain::markdown::refs`。
- **嵌入**：`![[图.png]]` → 目标为 `../files/图.png` 的标准 Markdown 图片；`![[某篇]]` → `[[某篇]]`（不做内嵌）；`![[书.pdf]]` → PDF 链接。被笔记引用的附件跟着笔记走，不单独建卡；库里没被任何笔记引用的图片和 PDF 按上表各建一张卡。
- **重复导入**：跳过等于不收来源里这一份，所以认得严（kb-import `twin.rs`）：标题相同、去掉链接后的正文相同，链接指着同样的东西（附件按放进 `files/` 后的名字，同内容才会同名；笔记链接按目标名字，本库改写过的路径和重名后缀不比），并且来源写的属性和别名库里那张都有（库里后加的不算差别）。拿不准就当新卡：同名的图片内容不同、正文一样但标签不同、只剩链接而链接不同的两篇，都各是一张。同一次导入里的两个相同文件各建一张（判重只比库里已有的）。同一个库导两次不会翻倍。改过的笔记再导是一张新卡；双向同步不在这里（P17）。
- **跳过时补来源记录**：认到的那张还没有 `imported`（也没有同名的手写属性）就补上这次的来源，和这次导入别的改动记成同一次撤销；已经有记录的保留第一次的。所以升级前导进来的东西，把原文件夹再导一次就能进"导入的资料"，不会多出卡。

### 5.5 取文字：PDF 和图片

- 取文字在 kb-reader 的 `extract/` 模块（[reading.md](reading.md) 第 7 节；不另开 crate）：文件 → 每页的文字和行框（行的矩形，页面坐标）。能取字的格式只有一张表 `kb_domain::extract::format`（加一种格式加一行，EPUB 若要进检索就加一行），kb-reader 按它分派、`media::attached` 按它挑附件。
- **PDF**：`pdfium-render` 0.9.6（选型和出处见 [reading.md](reading.md) 第 1 节），带每个字的位置，中文字体映射可靠。**PDFium 只有一个持有者：kb-reader 的文档线程**（它不能并发），导入取字是这条线程队列里优先级最低的一种活，随时给阅读页看得见的页让路；导入线程只往队列里交请求、收结果，不自己加载 pdfium。`pdfium.dll` 的来源和打包归 reading.md 包 RD1。
  - 一页的文字层字数少于 `[import] pdf_min_chars`（扫描件）→ 用 pdfium 把这页画成位图交给 OCR。
  - `[import]`、`[export]` 的默认值只在 `assets/import/defaults.toml` 一个文件：kb-reader（取文字）、kb-import（导入、导出）、kb-command（`read_chars`）都读它，各认自己那几项。
- **图片 OCR**：同在 kb-reader `extract/`、同一条文档线程的最低优先级上做。用 Windows 自带的 `Windows.Media.Ocr`（learn.microsoft.com/uwp/api/windows.media.ocr.ocrengine），经 `windows` crate 0.62.2（特性 `Media_Ocr`、`Graphics_Imaging`、`Storage_Streams`，另要 `Globalization` 建识别语言、`Foundation_Collections` 读行和词）调用；图片文件由 WIC 的 `BitmapDecoder` 解码，扫描页的位图经 `SoftwareBitmap::CreateCopyFromBuffer` 交过去。理由：本地、不联网、不下载模型、不加运行库；中文识别组件随中文语言包安装（这台电脑 `C:\Windows\OCR\zh-cn` 已有）。按 `OcrEngine::MaxImageDimension` 缩图；没装中文组件就按用户语言建，都没有就不取文字（卡照样导入，图片以后装了再补；扫描页这时留下文字层里那几个字，整份存下，不在每次打开时重试）。`OcrLine::Text` 在汉字之间插空格，行文字由词拼起来，两边都是宽字时不加空格。
  - 比较过：`ocrs`（纯 Rust，只认拉丁字母，github.com/robertknight/ocrs）不行；PaddleOCR 经 ONNX（`oar-ocr` 0.11）中文最好、手写也强，但要 onnxruntime，`ort` 至今没有正式版（crates.io 2026-11-25 查），官方之外的下载源也不合我们的规矩，留作识别率不够时的升级；Tesseract 中文差、要 C++ 依赖；发给 Claude 看图准但图片离开电脑（问题 3）。
  - 小实验已做（[review/2026-11-26-in2-ocr.md](../review/2026-11-26-in2-ocr.md)）：印刷体中文正常字号全对、每页几十毫秒，很小的字错形近字；照片和手写没量，真有人导入时再量，不够再上 PaddleOCR。
- **存哪**：SQLite 新表 `extract(hash, page, text, lines, engine)`，按文件内容哈希（`fnv64_bytes`）存，同一份文件只取一次；`page` 从 0 数，`lines` 是每行框的 JSON（第 i 个框是 `text` 第 i 行，原点左下、y 向上，PDF 用点、图片用原图像素）。它可以从文件重算但贵，所以派生表版本升级时不清；`extract_file(name, size, mtime, hash)` 记每个 `files/` 名字现在是哪份内容，也由取字结果写、同样不清。缺的行这样补：程序打开时在后台线程把 `files/` 的大小和修改时间和 `extract_file` 比一遍，只把不在表里或变了（被原地替换）的文件一次排上（`Extractor::add_all`）。
- **排队**：往 `files/` 放文件只经 `Store::import_file`，它放好后调 kb-app 装的回调（`Vault::on_import`），把文件交给 kb-reader 的 `extract::Extractor`；`Extractor` 一份一份走：`Job::Hash`（读文件算内容哈希、记大小和修改时间，不打开文档）→ 存储里已有这份内容就只交名字（`Store::put_extract(name, stamp, hash, None)`）→ 否则 `Job::Pages` 数页、一页页排 `Job::Extract`，整份取完经 `Store::put_extract(name, stamp, hash, Some(pages))` 写一次（交给写入线程，不等落盘）。文件哈希只在文档线程上算，写入线程不碰文件内容。中途出错整份放弃，下次打开再排。

### 5.6 进检索、给 AI 读

- 一张卡的可检索文字 = 正文 + 正文里链到的图片、PDF 的取出文字（按页）。fts 和向量都这样建；向量块键照旧是内容哈希，所以一本书只算一次，加页只多算几块。搜索命中附件时结果带 `file` 和 `page`。
- `read` 的结果多一个 `files: [{ path, pages, from, to, text }]`（`pages` 是总页数，`text` 是 `from`–`to` 页，按 `[import] read_chars` 截断，`to` 是读到的最后一页）；`read { node, file, pages }` 读指定几页（`3` 或 `3-5`，从 0 数），AI 可以一段段翻书。不加新工具。
- **做法（IN4）**：卡引用哪些附件由 `kb_domain::media::attached` 从正文读（单独成段的图片和任何链接，指向 `files/`，格式按 `extract::format`）。kb-store `crates/kb-store/src/attach_index.rs` 管两张派生表：`attach_index`（卡→名字，文件在不在都记）、`fts_file`（一页一行的全文）；名字→哈希查权威表 `extract_file`。卡被索引时和一份文件取完字时（`Core::put_extract` 按名字找引用它的卡，所以附件后到、被替换都接得上）重写，后者还通知订阅者，后台线程只重读"脏"的卡（`Store::take_attachment_dirty`）。向量块：每页按行攒成不超过 `[retrieval] chunk_chars` 字的块，块键仍是内容哈希。`search` 的正文榜和附件榜轮流取名额；命中在附件时结果带 `file` 和 `page`，`read { file, pages }` 按它读。

### 5.7 大批导入不卡

- 导入在自己的线程里跑（kb-import，带取消标志）：它只读库外文件、复制附件、拼好每批请求，**建卡一律交给命令线程执行**，自己不调 `exec`。这样发起写入的仍只有命令线程一处，不重犯整理定时器的欠账（[ownership.md](../ownership.md) 第 2 节第 3 条）。命令行 `kb import` 没有命令线程，直接在自己线程上调同一个函数。
  1. 先扫一遍、数出总数。总数是"单元"：一张卡或一张文件夹的主题卡；进度 `Event::Progress { done, total }` 开始报一次 0，之后每批报一次。
  2. 每 `[import] chunk` 张（默认 200）一个 `batch` 交给命令线程，中间用户的拖动、编辑照常插队。一次导入的所有批次记成一次撤销动作（和整理的 `Request::Organized` 同一种）：`Report::ops` 按先后列出每批的操作 id，交给命令线程记。一批没写成就停下，之前的批次留着（`Report::failed`）。
  3. 取文字排在建卡之后，交给 kb-reader 文档线程的最低优先级队列一页一页做（不另开线程），做完一份经存储接口写一次 `extract` 表（写入线程落盘），检索的后台线程照常增量算向量。
- 收集盒页顶上一行进度"导入 120 / 3400"和一个 ×（只显示状态）；× 置取消标志，停在当前批次之后，已建的卡留下（也可以整次撤销），照样出结果行。
- 界面线程上不做任何导入的活，符合 [architecture.md](../architecture.md) 第 3 节的不卡顿规则。

## 6. 碰到的别的系统

| 系统 | 要改什么 | 数据主人（文档） | 时点 |
|---|---|---|---|
| 查询 | `created`、`boards`、`topics` 三个键（登记在 properties.md「卡本身的键」）；`[views.inbox]`。已做（ca5becf）：`created`、`boards`、`topics` 三个键、`[views.inbox]`、整理提示已删 `place`。 | properties.md | 包 IN1 |
| 每日整理 | 提示里删掉 `place` 那一项 | organize.md、chat-ai.md 每日整理 | 包 IN1（主人定了再改） |
| 知识库文件夹 | 加 `files/`、`inbox/` | data.md 3.1 | 包 IN2 |
| SQLite | 加 `extract` 表 | data.md 3.3 | 包 IN2 |
| 投递口监听 | kb-import 自己监听 `inbox/` 和 `[import] drop_dirs`；kb-store `watch.rs` 不改 | 本文、[ownership.md](../ownership.md) | 包 IN3 |
| 检索 | 附件文字进 fts 和向量、结果带 `page` | retrieval.md | 包 IN4 |
| `read` | 带附件文字、按页读 | properties.md 的命令节旁边，或 retrieval.md | 包 IN4 |
| 皮肤自动认 | 正文是一个 PDF 链接 → 来源卡 | visual-language.md | 移交视觉重做（包 B1），IN4 不做 |
| 技术选型、线程 | windows（OCR）、global-hotkey；导入线程；新 crate kb-import 和依赖方向（pdfium-render、kb-reader 文档线程归 reading.md） | architecture.md 第 1–3 节、`scripts/check-deps.ps1` | 包 IN2、IN3 |
| 导航、编辑页 | 两个页面各是表里一行；记录页复用编辑页部件 | editor.md | 包 IN5 |
| 阅读和摘录 | 取文字和画页共用 kb-reader 的文档线程；摘录卡进收集盒（没摆即在盒里，不需要别的） | reading.md | 阅读包 |
| 手机快速记录 | 只写 `inbox/` | roadmap P18 | P18 |

## 7. 拆包

包名带 `IN` 前缀，免得和别的设计的包撞名。

| 包 | 内容 | 文件范围 | 依赖 | 建议模型 |
|---|---|---|---|---|
| IN0 样张 | 记录页、收集盒页（时间 / 主题两种分组、拖到半边白板）的网页样张，定稿纸质风格 | `lab/archive/old-canvas/inbox/`、`lab/*.html` | 无，可以马上做 | Opus（要审美） |
| IN1 查询和收集盒 | 三个键、`[views.inbox]`；整理提示删 `place`。已做（ca5becf） | kb-command `query.rs`、`props.rs`、`assets/commands/defaults.toml`、`assets/prompts/organize.md` | 无；和 views.md 的 VW1 改同两份文件，排在 VW1 前面或并进 VW1 | Sonnet |
| IN2 取文字（已合 f011550） | 先做 OCR 小实验；kb-reader `extract/`（提取器表、Windows OCR，PDF 取字走文档线程最低优先级）；`extract` 表 | kb-reader `extract/`、kb-store 加表、根 `Cargo.toml` | reading.md RD1（PDFium 和文档线程） | Opus |
| IN3 导入 | 已做（分支 in3）：kb-import（来源、Obsidian 映射、分批、取消、进度、投递口监听）、`kb import` | 新 crate `kb-import`、kb-cli、`scripts/check-deps.ps1` | IN2、canvas-objects.md CO2（`attach`、`import_file`） | Opus |
| IN4 检索和读（已做）| 附件文字进 fts / 向量、`page`、`read` 的 `files`；"PDF → 来源皮肤"自动认已移交视觉重做（包 B1），本包没做 | kb-retrieval、kb-store 索引、kb-command `read.rs`、`search.rs`、主题的自动皮肤规则 | IN2（可与 IN3 并行） | Sonnet |
| IN5 两个页面 | 记录页、收集盒页、拖到白板、全局快捷键、拖文件进窗口、导入进度 | kb-ui 页面部件、kb-app 页面和接线、主题 `[ui.*]` | IN0 主人看过、editor.md E1–E4（侧边栏、编辑页、插图）、IN1、IN3 | Opus |

顺序：IN0、IN1 并行，IN2 等 RD1 → IN3、IN4 并行 → IN5。IN5 之前收集盒已经能从 AI、命令行用（`query { view: "inbox" }`、`kb import`）。

## 8. 要主人定

1. ~~每日整理要不要摆上白板~~：主人已答（2026-11-25）——AI 只摆有把握的，拿不准的留在收集盒带着建议，见 [ui-redesign.md](ui-redesign.md)「收集盒规矩」；`place` 等数据规矩不变。
2. 导入 Obsidian 时，原来的文件夹当成固定分类，还是只当起点、让 AI 以后调整（调整都要你点确认）？推荐**当起点**。
3. 手写字、照片里的字本地认不出来时，要不要允许发给 Claude 看图来认（图片会离开电脑，每张单独确认或在设置里统一开）？推荐**默认不发**。
