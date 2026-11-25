# 阅读和摘录

负责人 2026-11-25：PDF、EPUB 阅读页；边读边摘录（MarginNote 那种）：选一段字或框一块区域摘成卡片，卡片记住出处，点回原文跳到原位置；摘录进收集盒或直接拖到画布。施工状态见 [roadmap.md](../roadmap.md)「阅读和摘录」。

一句话：**书是一张来源卡加一个原文件；摘录是一张普通笔记，多一个 `source` 字段；书的正文是派生数据，进检索。** 高亮不另存，书上画出来的标记就是"指向这本书的摘录卡"。

## 1. 渲染：选 PDFium

### 比较（查询日期 2026-11-25，版本取自 crates.io API）

| 做法 | 许可证 | Windows 打包 | 中文 | 选字和坐标 | 结论 |
|---|---|---|---|---|---|
| **pdfium-render 0.9.6** 绑 PDFium（Chrome 的 PDF 引擎） | 绑定 MIT/Apache-2.0；PDFium BSD-3 类；预编译库 bblanchon/pdfium-binaries MIT | 程序旁边带一个 `pdfium.dll`（`pdfium-win-x64.tgz`，不要 V8/XFA 版） | Chrome 同一套，内嵌字体和 CMap 都成熟；没嵌字体时用系统字体 | 有：逐字 `PdfPageTextChar`（带框）、文字段、搜索 | **选它** |
| hayro 0.9.0（纯 Rust，LaurenzV） | Apache-2.0/MIT | 不用 dll | 有 CMap 解析 | 还没有取字；作者自述性能（无字形缓存）和对坏文件的稳健还在做 | **备选**：成熟后可以把 `hayro-interpret` 的 Device 直接接 vello，变成矢量 |
| mupdf 0.8.0（MuPDF） | **AGPL-3.0** | 静态链接 | 好 | 好 | 不用：整个程序得开源成 AGPL，或买商业授权 |
| pdf.js | Apache-2.0 | 要带浏览器引擎 | 好 | 好 | 不用：我们没有网页运行时 |
| lopdf / pdf-extract | MIT | — | 取字对中文差，不能渲染 | — | 不用 |

出处：`github.com/ajrcarey/pdfium-render`（动态绑定 / `static` 特性、默认 `thread_safe` 把每次调用串在一把全局锁后面、0.8.31 修好字框）；`github.com/bblanchon/pdfium-binaries`（Windows 产物名、MIT）；`github.com/LaurenzV/hayro`（1600 多份 PDF 视觉回归、未完成项）；crates.io 上 `mupdf` 的 license 字段。

PDFium 不能多线程并发（绑定层串行），所以**一条阅读线程独占它**（第 6 节）。`pdfium.dll` 从 bblanchon 的 GitHub 发布页下（官方来源），版本钉在打包脚本里；打包时把 PDFium 和它带的 FreeType、libjpeg-turbo、OpenJPEG、lcms、zlib 的许可证一起放进 `NOTICE`。

### EPUB：解析用 rbook，排版用我们自己的

- rbook 0.7.13（Apache-2.0）读容器、元数据、书脊顺序、目录、每章 XHTML。不用 `epub` crate（GPL-3.0）。
- 每章 XHTML（是 XML）用 quick-xml 走一遍，转成 kb-domain 的 Markdown 块模型（[architecture.md](../architecture.md) 第 6 节：段落、标题、列表、引用、代码、图片行），**CSS 不照搬**：书用我们的纸、宋体、版心排。
- 排版和画就是编辑页那一套（kb-text + vello，矢量），一章 = 一张只读的编辑页。缩放随便放大都清晰，不用位图。

### 进 wgpu + vello 管线

- **PDF 页 = 位图**：阅读线程按屏幕像素出位图，走已有的 `Prim::Image` 和 kb-render `images.rs` 的缓存（分档、上限、最久没画的先丢）。现在 `images.rs` 只认"知识库里的文件路径"；改成按 src 的前缀分发给不同的"像素来源"：文件照旧交解码线程，`page:<书卡 id>/<页>` 交阅读线程。来源由 kb-app 注册，kb-render 仍然不认识书。
- 放大超过一档（`[reader] tile_from`）只渲染看得见的那几块（PDFium 可以按矩阵渲染页的一部分），块大小在设置里。
- **选区、摘录标记、闪一下 = 矢量**，画在位图上面（kb-scene 出图元），不进位图，所以换高亮不用重渲染页。

## 2. 阅读页

- 是 [extending.md](extending.md) 说的一个页面：侧边栏加一行"阅读"（书架：书卡按最近读的排，纸卡平铺），点一本进阅读页。页面文件在 kb-app（和编辑页同级），版面在 kb-ui。
- **主方案：左书右白板，并排**。沿用编辑页的两种占法（[editor.md](editor.md)）：默认"一半"——书在白板那一侧的左半边，右半边是活的白板，可以平移、缩放、往上拖卡；按同一个键切成书铺满。摘录时眼睛不离开书，拖到右边就上板，这是 MarginNote 的核心手感，切换做不到。
- **样子**（定稿纸质风格，[visual-language.md](visual-language.md)）：每一页是一张纸，放在桌面上，纸边、两层贴面影，**不歪**（读书要正）；PDF 页本身就是纸面，EPUB 页用 `card` 纸 + 宋体正文 + 手写章名。页与页竖着叠下去，中间露一点桌面。顶部一行元信息小字：书名、页码；工具只有几样安静的墨色小图形（目录、缩放），没有说明文字。
- **摘的手势，不切模式**：在字上拖 = 选字；在空白处或按住一个键拖 = 框区域（键在设置里）。松手后选区旁出一个小按钮"摘"，点它（或回车）进收集盒；直接把选区拖到右边白板 = 摘录并放在落点。
- **书上的摘录标记**：摘过的字下面一笔朱红的画的线（`[pencil.brush]`，首尾收细）；框过的区域四角是选中那种裁切线（实心细条）。不用荧光底色（规则 3、6）。标记取主题 `[reader.mark]`。

## 3. 数据

| 东西 | 存在哪 | 可重建 |
|---|---|---|
| 原文件 | `<vault>/books/<文件名>.pdf`（或 `.epub`）（导入时复制进来，不引用库外路径） | 否 |
| 书 | 一张来源卡 `notes/<书名>.md`：`kind: source`，`file: books/…`，作者等是普通属性；白板上就是现有的来源卡构图（[visual-language.md](visual-language.md)） | 否 |
| 摘录 | 普通笔记，`status: draft`；正文是引用 `> 原文`（自动成摘录皮肤），框的区域是一行图片；一条语义关系 `excerpt_of` 指向书卡；出处在 `source` 字段 | 否 |
| 框选截图 | `<vault>/attachments/excerpts/<摘录 id>.png`，正文里普通的 Markdown 图片引用，走已有的图片管线。P11c 的图片导入用同一个 `attachments/` | 否 |
| 高亮 | 不单独存：就是摘录卡。SQLite 派生表 `excerpt_index(book, node, 页或 cfi, rects)` 从 Markdown 解析，书上画标记时查它 | 是 |
| 书的正文 | SQLite 派生表 `book_text(book, unit, text, hash)`，从原文件抽出 | 是 |
| 读到哪 | SQLite 一张小表 `reading(book, position, at)` | 否（丢了只是回到第一页） |

`source` 是一个保留字段（kb-store `md.rs` 认，和 `relations` 一样写成单行 JSON），只记**位置**，书是谁由 `excerpt_of` 关系说（不存两遍）：

```yaml
source: { page: 12, rects: [[72.0, 410.5, 380.2, 14.0]], quote: "原文前后各一小段", at: "2026-11-25" }
# EPUB：{ cfi: "epubcfi(/6/14!/4/2/8:31)", quote: "…" }
```

- PDF 的 `rects` 用页面自己的坐标（点，PDF 用户空间），和缩放、渲染分辨率无关。
- EPUB 用标准 CFI（转块时记下元素路径，偶数下标规则照 CFI 规范），别的阅读器也认。
- `quote`（选中文字和前后一小段）是兜底：书换了版本、CFI 解不开时按原文找回位置（W3C Web Annotation 的 TextQuoteSelector 同一个思路）。
- 摘录走命令层：新命令 `excerpt { book, source, text | image, place? }`，一次 `batch`（建卡 + 关系 + 可选的放到白板），一次撤销。截图先写文件再执行命令（文件名就是新卡 id，撤销后成孤儿文件，留给备份清理，不影响数据）。
- 书卡被多张摘录指着，按 [space.md](space.md) 规则 1 自然成为一个枢纽：一本书的摘录收在书卡下面。

## 4. 回跳

摘录卡底部的出处（"《书名》 p.12"，摘录皮肤本来就有出处行）是一个可点的地方，按 `Component::hits` 同样的路子由 kb-scene 报矩形。点它：打开阅读页（已开就切过去）→ 滚到那一页、让那几个矩形落在视野上三分之一 → 标记重画一遍（朱红那一笔从头写到尾，`[motion] excerpt_flash`），像有人重新划了一下。EPUB 先解 CFI，解不开按 `quote` 找；都找不到就停在那一章开头，元信息行出处变淡。

## 5. 检索和 AI：和 P11c 导入合成一条路

- **导入只有一个命令** `import_book { path }`：复制文件进 `books/`、建书卡、记进收集盒。P11c 的"PDF 导入"就是它，不另写；EPUB 同样。扫描版 PDF（没有文字层）照样能读、能框区域摘录，只是正文检索不到（OCR 以后再说）。
- **抽正文**：`kb_reader::attach(存储, 文件夹)`（和 `kb_retrieval::attach` 一样的接线法）起后台任务，看到新书卡就把正文写进 `book_text`。切块单位：PDF 按页；EPUB 按章里的小节（标题切开，太长再按段落凑到 `[reader] unit_chars`）。`hash` 是内容哈希，书没换就不重抽。
- `book_text` 进 FTS（同一套中文分词）和 `embedding`（node_id = 书卡 id，块 = 单位序号），kb-retrieval 的混合检索原样受益；结果带 `page` / `cfi`，点结果打开阅读页到那一页。
- AI：`search` 命中书时返回书卡 + 页码 + 片段；新只读命令 `read_book { book, from, to }` 取一段正文（按 token 预算截断）。隐私和现在一样：只有 AI 读到的那几页离开电脑。

## 6. 只记录、AI 每天整理

摘录 = 记录：一律是草稿，默认进收集盒（收集盒怎么看、怎么拖上板由 P11c 定；摘录不另设入口）。直接拖到白板的，也照样是草稿，只是已经有了位置。每日整理按 [organize.md](organize.md) 的第一步对待它：转正、`suggest` 关系（和同书的其他摘录、和别的卡）、`place`（默认放在书卡所在的框里）；第二步照常去重、提主题。原文和原摘录永远不改。

## 7. 性能（不卡顿）

界面线程只做：按视口算哪些页看得见、出图元、拿缓存里手上最合适的那档位图。其余都不在界面线程上：

- **阅读线程（kb-reader，一条）**：独占 PDFium，一个按优先级排的队列：看得见的页 > 前后各 `[reader] prefetch` 页 > 文字层（逐字框，选字用）> 抽正文（一次一页，随时让路）。新请求进来时丢掉已经滚出视野的旧请求。
- 打开书时只取页数和每页尺寸（PDFium 有不加载页面的取尺寸接口），立刻排出整本的竖向位置，几百页也是一瞬间；页面没渲染好之前是一张空纸，换档时低一档的位图先拉伸顶着（和图片一样）。
- 缓存上限按字节（`[reader] cache_mb`），帧末丢最久没画的。
- 选字的命中测试是纯函数（字框表 + 拖动矩形），在 kb-reader 的选字模块里，文字层没到就先不让选。
- EPUB 一章的排版在后台算好再换上。
- perf-gate 加一段：一本 500 页的 PDF 连续滚动、放大缩小，界面线程每帧仍守 [architecture.md](../architecture.md) 第 3 节的门槛。

## 8. 碰到的别的系统

| 系统 | 数据主人 | 什么时候做 |
|---|---|---|
| kb-reader（新 crate） | 原文件的解析、渲染、文字层、正文抽取；只依赖 domain、settings；pdfium-render、rbook、quick-xml 只许出现在这里（check-deps 加一条） | 阅读线程，按需 |
| kb-render `images.rs` | 位图缓存；多一种像素来源 | 每帧取，缺的交来源 |
| kb-store | `source` 字段读写、`excerpt_index` / `book_text` / `reading` 表 | 写入线程；派生表重建时一起重建 |
| kb-command | `import_book`、`excerpt`、`read_book` | 命令线程，可撤销（`read_book` 只读） |
| kb-retrieval | 照旧算向量；多认一种块来源（`book_text`） | 后台增量 |
| kb-scene / kb-ui | 书页图元、摘录标记、出处的点击区；阅读页版面；主题 `[reader.*]`、`[ui.reader]` | 界面线程，只出图元 |
| kb-app | 阅读页、侧边栏一行、注册像素来源、`kb_reader::attach` 接线、拖到白板 | — |
| 收集盒（P11c） | 摘录、导入的书都按它的规矩入盒 | — |
| 每日整理（P7b） | 不加新规则，摘录就是草稿 | 每日 |
| 编辑页（P11） | EPUB 一章复用它的只读排版；摘录卡在编辑页里出处同样可点 | — |

## 9. 拆包建议

| 包 | 内容 | 文件范围 | 先后 |
|---|---|---|---|
| R1 PDFium 打底 | 先做一个小实验：中文 PDF（内嵌字体 / 不内嵌 / 扫描版各一份）渲染和取字对不对、dll 加载和打包；再建 kb-reader：打开、页尺寸、阅读线程和优先队列、按档渲染、文字层、选字模块 | `crates/kb-reader/`、根 `Cargo.toml`、`scripts/check-deps.ps1`、打包脚本、`NOTICE` | 第一 |
| R2 位图来源 | `images.rs` 按前缀分发像素来源；分块渲染 | `crates/kb-render/src/images.rs`、kb-app 注册处 | R1 后，和 R3 并行 |
| R3 数据和命令 | `source` 保留字段、三张表、`import_book`、`excerpt`；截图写文件 | `crates/kb-store/`（md.rs、schema、索引）、`crates/kb-command/src/commands/{import_book,excerpt}.rs`、`crates/kb-domain/`（Excerpt 类型） | R1 后，和 R2 并行 |
| R4 阅读页 | 侧边栏一行、书架、阅读页（一半 / 铺满）、滚动缩放、选字、框区域、"摘"按钮、书上标记、回跳和闪一下；主题 `[reader.*]`、`[ui.reader]`、`[motion] excerpt_flash` | kb-app 页面文件、`crates/kb-ui/` 版面、`crates/kb-scene/` 书页和标记、`assets/theme/default.toml`、`settings.toml` 默认 | R2、R3 后；施工前先出离屏样张给负责人看 |
| R5 正文进检索 | `kb_reader::attach`、`book_text` 进 FTS 和向量、搜索结果带页码、`read_book` | kb-reader、kb-retrieval 块来源、kb-command 新增 `read_book` 命令、`search` 结果 | R3 后；**P11c 的 PDF 导入直接用 R3 + R5，不另做** |
| R6 EPUB | rbook + XHTML → 块、CFI 生成和解析、复用编辑页只读排版、按小节切块 | kb-reader `epub/`、kb-app 阅读页接 EPUB | R4、R5 后，并且要等编辑页（P11）和块模型合入 |
| R7 拖上板 | 选区拖到右边白板、收集盒里的摘录拖上板 | kb-app 拖放 | P11c 收集盒之后 |

退出条件（给 roadmap）：一本几百页的中文 PDF 和一本 EPUB，摘一段字、框一块图，卡片出现在收集盒；点出处回到原位并闪一下；搜索和 AI 能搜到书里的话并给出页码；perf-gate 绿；负责人确认样子。
