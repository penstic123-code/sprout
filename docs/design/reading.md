# 阅读和摘录

负责人 2026-11-25：PDF、EPUB 阅读页；边读边摘录（MarginNote 那种）：选一段字或框一块区域摘成卡片，卡片记住出处，点回原文跳到原位置；摘录进收集盒或直接拖到画布。施工状态见 [roadmap.md](../roadmap.md)「阅读和摘录」。

一句话：**摘录是一张普通笔记，多一个 `excerpt_at` 字段指回原文位置；高亮不另存，书上画出来的标记就是"指向这本书的摘录卡"。**

范围：本文只管阅读页、渲染、选区、高亮、摘录卡和回跳。书怎么进库（文件放哪、书卡、正文抽取、OCR、进检索）归导入管线，见 [inbox.md](inbox.md)（记录页 + 收集盒 + 导入）；本文第 5 节只列阅读器对它的要求。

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

PDFium 不能多线程并发（绑定层串行），所以**kb-reader 的一条文档线程独占它**（第 7 节）：阅读页渲染、文字层和导入管线取字、OCR 都排在这一条线程的同一个队列里，全程序不另开第二份 PDFium。`pdfium.dll` 从 bblanchon 的 GitHub 发布页下（官方来源），版本钉在打包脚本里；打包时把 PDFium 和它带的 FreeType、libjpeg-turbo、OpenJPEG、lcms、zlib 的许可证一起放进 `NOTICE`。

### EPUB：解析用 rbook，排版用我们自己的

- rbook 0.7.13（Apache-2.0）读容器、元数据、书脊顺序、目录、每章 XHTML。不用 `epub` crate（GPL-3.0）。
- 每章 XHTML（是 XML）用 quick-xml 走一遍，转成 kb-domain 的 Markdown 块模型（[architecture.md](../architecture.md) 第 6 节：段落、标题、列表、引用、代码、图片行），**CSS 不照搬**：书用我们的纸、宋体、版心排。
- 排版和画就是编辑页那一套（kb-text + vello，矢量），一章 = 一张只读的编辑页。缩放随便放大都清晰，不用位图。

### 进 wgpu + vello 管线

- **PDF 页 = 位图**：文档线程按屏幕像素出位图，走已有的 `Prim::Image` 和 kb-render `images.rs` 的缓存（分档、上限、最久没画的先丢）。现在 `images.rs` 只认"知识库里的文件路径"；改成按 src 的前缀分发给不同的"像素来源"：文件照旧交解码线程，`page:<书 id>/<页>` 交文档线程（切块时 `page:<书 id>/<页>#<k>:<列>,<行>`，页每边切 k 份，缓存的档 = 这一块的长边像素；放大超过 `tile_from` 时阅读页按 `ReaderSettings::grid` 算 k、逐块出图元）。来源由 kb-app 注册（`books.rs`），kb-render 仍然不认识书；帧末把仍在要的整份交各来源，滚出视野没再画的撤掉。
- 放大超过一档（`[reader] tile_from`）只渲染看得见的那几块（PDFium 可以按矩阵渲染页的一部分），块大小在设置里。
- **选区、摘录标记、闪一下 = 矢量**，画在位图上面（kb-scene 出图元），不进位图，所以换高亮不用重渲染页。

## 2. 阅读页

- 是 [extending.md](extending.md) 说的一个页面：导航里的"阅读"（书架），点一本进阅读页。页面文件在 kb-app（和编辑页同级），版面在 kb-ui。
- **样子**以 [ui-redesign.md](ui-redesign.md)「阅读规矩」为准：书架是书脊一排加转身（顶行不写本数、转身的书下面不写页数和提示，主人 2026-12-02）；读书时沉浸（其余都退下），默认一半——书在左、右边是活的白板，一个钮切铺满（"一半"只留给阅读页）；一页一张纸，竖着连续滚，不歪。摘录时眼睛不离开书，拖到右边就上板，这是 MarginNote 的核心手感。
- **加书**：书架顶行的加书钮（没书时中央一块凹下去的空书位（不描边），点它也加书）走 `Request::Import`，书卡由导入建（[inbox.md](inbox.md) 5.1）。
- **读书白板（主人 2026-11-26 定）**：阅读页右边那块活的白板，每本书一块，名字就是书名，第一次打开这本书时建。拖到右边的摘录落在这块白板上。右边也可以换成别的白板（顶栏里选），摘录就落到选中的那块；同一本书读几次都用同一块读书白板。这块白板本身默认在收集盒里，等整理或用户把它放进别的白板（成为一张文件夹卡 / 子白板）才离开收集盒。数据（S7 定）：读书白板 = 名字是书名的区域，第一次摘的时候建（空区域不在收集盒里，建早了也看不见）；"摘"把卡放进它的空位（`excerpt` 的 `board`），所以摘录都落在这块白板上、它全是草稿时整块在收集盒；`inbox` 的白板项带 `book`，收集盒点它回这本书的阅读页。落地情况见 restyle-v3.md 1.24。
- **读书时叫出 AI（主人 2026-11-26 定）**：沉浸阅读页左下角一枚小圆钮（同聊天栏收起后左下角那枚），点开浮出聊天面板，对话可以问正在读的这本书和这一页；再点收起。
- **摘的手势，不切模式**：在字上拖 = 选字；在空白处或按住一个键拖 = 框区域（键在设置里）。松手后选区旁出一个小按钮"摘"，点它（或回车）进收集盒；直接把选区拖到右边白板 = 摘录并放在落点。
- **选中即摘（主人 2026-12-02 定）**：顶栏一枚图标钮（和"摘"同一枚引文图标，悬停名字「选中即摘」，亮着 = 开），默认关，开关记在 `settings.toml` 的 `[reader] pick`（默认在 `assets/theme/look.toml`）。开着时松开文字选区就等于点了"摘"：走同一条 `excerpt` 命令、落在右边那块白板、书上画标记，状态条说「已摘」带撤销图标。不满 2 个字的选区（单击、手滑）不触发（`excerpt.rs` 的 `picks`，纯函数、有测试）；框区域要明确按"摘"。关着时一切照旧；阅读页目前没有 Ctrl+C 复制选区的路径（本来就没有），所以关着也不受影响。
- **书上的摘录标记**：摘过的字下面一笔朱红细线（几何线，首尾收细，`#D4472A`，不走画笔）；框过的区域四角是朱红裁切线。不用荧光底色（规则 3、6）。数见 ui-redesign.md「阅读规矩」。标记取主题 `[reader.mark]`。

## 3. 数据

| 东西 | 存在哪 | 可重建 |
|---|---|---|
| 原文件、书卡 | 导入管线定（inbox.md）；阅读器只要求第 5 节那几条 | — |
| 摘录 | 普通笔记，`status: draft`；正文是引用 `> 原文`（自动成引文皮肤），框的区域是一行图片；一条语义关系 `excerpt_of` 指向书卡；出处在 `excerpt_at` 字段 | 否 |
| 框选截图 | `<vault>/files/<摘录 id>.png`（附件文件夹统一是 `files/`，[inbox.md](inbox.md) 5.2；`import_file` 不分子文件夹），经 `Store::import_file` 以卡 id 命名写入，正文里普通的 Markdown 图片引用，走已有的图片管线 | 否 |
| 高亮 | 不单独存：就是摘录卡。SQLite 派生表 `excerpt_index(node, book, page, cfi, rects)` 从 Markdown 解析（`Store::excerpts(book)` 读），书上画标记时查它 | 是 |
| 读到哪 | SQLite 一张小表 `reading(book, position, at)`（`position` 是页码或 CFI 的文本，现在只记 PDF 页码）；进书等回上次那页滚到页顶（回跳摘录盖过它）后立即记一次当前页、刷新 `at`（只看第 1 页不翻页也算读过），之后页码一变就经命令线程记（kb-app `Request::Reading` → `Store::set_reading`，写入线程落盘；回 `Store::readings`）。不进操作日志、不可撤销。书架按它排最近读的在前（未读的按最近摘录或书卡新旧），主页“最近在读”读它（[views.md](views.md)「主页面板」） | 否（丢了只是回到第一页） |
| PDF 批注笔迹 | SQLite `stroke` 表（`PageAnchor::At::Pdf { page }`，点为 PDF 页面坐标 pt），复用 `draw` / `erase` 命令落盘并天然接入撤销/重做栈；白板书卡渲染自动过滤 `At::Pdf` 不串画；分屏顶栏切换右侧目标白板经专用镜头通道不关闭阅读页 | 否 |

`excerpt_at` 是 frontmatter 里的一个字段（不叫 `source`：Obsidian 常用它。写成单行 JSON，躺在笔记的属性里原文写回，类型只由 `crates/kb-domain/src/excerpt.rs` 的 `Excerpt` 认），只记**位置**，书是谁由 `excerpt_of` 关系说（不存两遍）：

```yaml
excerpt_at: {"page":12,"rects":[[72.0,410.5,380.2,14.0]],"quote":"原文前后各一小段","at":"2026-11-25"}
# EPUB：{"cfi":"epubcfi(/6/14!/4/2/8:31)","quote":"…","at":"…"}
```

- PDF 的 `rects` 用页面自己的坐标（点，PDF 用户空间），和缩放、渲染分辨率无关。
- EPUB 用标准 CFI（转块时记下元素路径，偶数下标规则照 CFI 规范），别的阅读器也认。
- `quote`（选中文字和前后一小段）是兜底：书换了版本、CFI 解不开时按原文找回位置（W3C Web Annotation 的 TextQuoteSelector 同一个思路）。
- 摘录走命令层：新命令 `excerpt { book, page | cfi | turn, rects?, quote?, text | image, pos? }`，一次改动（建卡 + 关系 + 可选的放到白板），一次撤销；`at` 日期由命令盖。`turn` 用于导入的 AI 对话（第几轮，命令校验该轮存在），卡标题为「对话标题 #n」；书籍摘录卡标题为「书名 p.页码」（EPUB 只有书名）。`image` 是截图在 `files/` 里的文件名：调用方先经 `Store::import_file` 放好，命令只校验是图片文件名（不收路径，规划时不写文件，所以能进 batch、能预览；撤销后文件留着，不影响数据）。
- 书卡被多张摘录指着，按 [space.md](space.md) 规则 1 自然成为一个枢纽：一本书的摘录收在书卡下面。

## 4. 回跳

双击白板上的摘录卡（认得出处时）：这本书没开着就先打开它，再滚到原文；不认得出处的照常聚焦打开。

摘录卡底部的出处（"《书名》 p.12"，引文皮肤本来就有出处行）是一个可点的地方，按组件 `paint` 报点按处同样的路子由 kb-scene 报矩形。点它：打开阅读页（已开就切过去）→ 滚到那一页、让那几个矩形落在视野上三分之一 → 标记重画一遍（朱红那一笔从头写到尾，`[motion] excerpt_flash`），像有人重新划了一下。EPUB 先解 CFI，解不开按 `quote` 找；都找不到就停在那一章开头，元信息行出处变淡。对于来自导入对话的摘录卡，在编辑页点击它指向的对话时，页面自动滑到摘录对应的那一轮（`PageView::open_turn`）。

## 5. 阅读器对导入管线的要求

导入（文件进库、建书卡、正文抽取、OCR、进检索、AI 读书）见 inbox.md。阅读器只需要：

- **一本书 = 一张书卡**（来源卡），书卡上能找到库内原文件的相对路径。摘录的 `excerpt_of` 指向它，回跳靠它找到文件。
- **原文件留在库里、原样不改**：`rects` 和 CFI 都是相对原文件的，文件被转码或重排就对不上。
- **页坐标一致**：导入管线抽正文、做 OCR 时，PDF 用同一个引擎（PDFium）和同一种页坐标（PDF 用户空间，点），这样检索命中可以直接画成书上的位置，扫描版 OCR 出的字框也能当文字层用来选字。
- **文字层**：阅读器选字要逐字框。原生 PDF 由文档线程现取，不用导入管线存；扫描版的 OCR 结果按页存在 `extract` 表的 `lines`（inbox.md 5.5），阅读器读它当文字层。
- **检索单位带位置**：正文切块（PDF 按页、EPUB 按小节）每块带 `page` 或 CFI，搜索结果、AI 引用点开就能打开阅读页定位。
- **共用引擎**：PDFium 只由 kb-reader 的文档线程持有（它不能并发）；导入管线要取字就把请求排进同一个队列（最低优先级，随时给看得见的页让路），不另开一份 PDFium。取字和 OCR 的代码也放在 kb-reader 的 `extract/` 模块（inbox.md 5.5），不另开 crate。

## 6. 只记录、AI 每天整理

摘录 = 记录：一律是草稿，默认进收集盒（收集盒怎么看、怎么拖上板由 P11c 定；摘录不另设入口）。直接拖到白板的，也照样是草稿，只是已经有了位置。每日整理按 [organize.md](organize.md) 的第一步对待它：转正、`suggest` 关系（和同书的其他摘录、和别的卡）；整理还摆不摆卡跟 [inbox.md](inbox.md) 第 8 节问题 1 的结论走，若保留摆放，摘录默认放在书卡所在的框里；第二步照常去重、提主题。原文和原摘录永远不改。

## 7. 性能（不卡顿）

界面线程只做：按视口算哪些页看得见、出图元、拿缓存里手上最合适的那档位图。其余都不在界面线程上：

- **文档线程（kb-reader，一条）**：独占 PDFium，一个按优先级排的队列：看得见的页 > 前后各 `[reader] prefetch` 页 > 文字层（逐字框，选字用）> 导入取字和 OCR（一次一页，随时让路）。新请求进来时丢掉已经滚出视野的旧请求。
- 打开书时只取页数和每页尺寸（PDFium 有不加载页面的取尺寸接口），立刻排出整本的竖向位置，几百页也是一瞬间；页面没渲染好之前是一张空纸，换档时低一档的位图先拉伸顶着（和图片一样）。
- 缓存上限按字节（`[render] image_cache_mb`），帧末丢最久没画的。
- 选字的命中测试是纯函数（字框表 + 拖动矩形），在 kb-reader 的选字模块里，文字层没到就先不让选。
- EPUB 一章的排版在后台算好再换上。
- perf-gate 加一段：一本 500 页的 PDF 连续滚动、放大缩小，界面线程每帧仍守 [architecture.md](../architecture.md) 第 3 节的门槛。

## 8. 碰到的别的系统

| 系统 | 数据主人 | 什么时候做 |
|---|---|---|
| kb-reader（新 crate） | 原文件的解析、渲染、文字层、文档线程；导入取字和 OCR（`extract/`，inbox.md 5.5）也在这里、排进同一队列；只依赖 domain、settings；pdfium-render、rbook、quick-xml、`windows` 的 OCR 特性只许出现在这里（check-deps 加一条） | 文档线程，按需 |
| kb-render `images.rs` | 位图缓存；多一种像素来源 | 每帧取，缺的交来源 |
| kb-store | `excerpt_index` / `reading` 表（`excerpt_at` 字段随属性写回） | 写入线程；派生表重建时一起重建 |
| kb-command | `excerpt` | 命令线程，可撤销 |
| kb-scene / kb-ui | 书页图元、摘录标记、出处的点击区；阅读页版面；主题 `[reader.*]`、`[ui.reader]` | 界面线程，只出图元 |
| kb-app | 阅读页、导航一项、注册像素来源、拖到白板 | — |
| 收集盒和导入（P11c，inbox.md） | 摘录按收集盒的规矩入盒；书怎么进库归它 | — |
| 每日整理（P7b） | 不加新规则，摘录就是草稿 | 每日 |
| 编辑页（P11） | EPUB 一章复用它的只读排版；摘录卡在编辑页里出处同样可点 | — |

## 9. 拆包建议

| 包 | 内容 | 文件范围 | 先后 |
|---|---|---|---|
| RD1 PDFium 打底（已合 ecc154e；kb-reader 测试和打包前要先跑 `scripts/fetch-pdfium.ps1`） | 先做一个小实验：中文 PDF（内嵌字体 / 不内嵌 / 扫描版各一份）渲染和取字对不对、dll 加载和打包；再建 kb-reader：打开、页尺寸、文档线程和优先队列（留好最低一档给导入取字）、按档渲染、文字层、选字模块 | `crates/kb-reader/`、根 `Cargo.toml`、`scripts/check-deps.ps1`、`scripts/package.ps1`（`pdfium.dll` 进便携包和安装包）、`NOTICE` | 第一 |
| RD2 位图来源 | `images.rs` 按前缀分发像素来源；分块渲染。已合（b4a9904）；分块的 `[reader] tile_from / tile_side` 设置没人用，已删（要分块时再加）；`[render] image_cache_mb` 在 `assets/render/defaults.toml`；`prefetch`、视野中心优先、`Books::paths` 登记归 RD4 | `crates/kb-render/src/images.rs`、kb-app 注册处 | RD1 后，和 RD3 并行 |
| RD3 数据和命令 | `excerpt_at` 字段、`excerpt_index` 和 `reading` 两张表、`excerpt`；截图写文件 | `crates/kb-store/`（md.rs、schema、索引）、kb-command 新增 `excerpt` 命令、`crates/kb-domain/`（Excerpt 类型） | RD1 后，和 RD2 并行 |
| RD4 阅读页 | 导航一项、书架、阅读页（一半 / 铺满）、滚动缩放、选字、框区域、"摘"按钮、书上标记、回跳和闪一下；主题 `[reader.*]`、`[ui.reader]`、`[motion] excerpt_flash` | kb-app 页面文件、`crates/kb-ui/` 版面、`crates/kb-scene/` 书页和标记、`assets/theme/default.toml`、`settings.toml` 默认 | RD2、RD3 后；施工前先出离屏样张给负责人看 |
| RD5 EPUB | rbook + XHTML → 块、CFI 生成和解析、复用编辑页只读排版 | kb-reader `epub/`、kb-app 阅读页接 EPUB | RD4 后，并且要等编辑页（P11）和块模型合入 |
| RD6 拖上板 | 选区拖到右边白板、收集盒里的摘录拖上板 | kb-app 拖放 | P11c 收集盒（inbox.md IN5）之后 |

包名带 `RD` 前缀，免得和 recursive-expand.md、restyle-build.md 的包撞名。导入管线的 IN2（取字）在 RD1 之后才能开；IN2 和 RD3 都给 kb-store 加表（`schema.rs`、schema 版本），排先后。

退出条件（给 roadmap）：一本几百页的中文 PDF 和一本 EPUB，摘一段字、框一块图，卡片出现在收集盒；点出处回到原位并闪一下；perf-gate 绿；负责人确认样子。

## 阅读页代码分工与摘录反馈（W6-B，2026-12-01）

- 阅读页 `read_page/book/` 一份职责一个文件：`state.rs`（数据）、`place.rs`（书页几何）、`view.rs`（一帧：缝拖动、滚动、按层调下面各块）、`pages.rs`（书页和笔迹）、`touch.rs`（指针在书页上）、`top_bar.rs` / `search_bar.rs` / `toc.rs` / `sel_bar.rs` / `dock.rs`（顶栏、搜索条、目录、选区动作条、底栏和样式面板，各有自己的 `place` 摆放函数）、`dots.rs`（色点一排）、`input.rs`（点击、橡皮擦命中）、`excerpt.rs`（摘录参数、书页上的标注画法）、`field.rs`（egui 输入框：书内搜索、T 文字标注）。版面数都在主题 `[ui.read]`。
- 顶栏全是图标钮（返回、本书白板、目录、书内搜索），名字悬停才出；本书白板钮的名字是当前目标白板的名字。
- 框选摘录的框是淡填充加柔影，不描边（`[ui.read] mark_box`）。
- 框选截图的 PNG 在文档线程编好（`Reply::Cropped.png`），界面线程只转发；保存失败走全局状态条（`Reply::Failed`），不只打日志。
- 摘完（不是"注"）状态条说"已加入"加一枚"跳过去"（`Tail::Jump`），点它把镜头再带到那张卡。
- T 文字标注框的收尾键同全程序（`egui_layer::ending`：回车、Esc、点到外面都是存）。
