# 导航和编辑页（P11 设计）

> **2026-11-26**：样子和交互（导航、编辑页、搜索、设置、对话栏、红色、字体）以 [ui-redesign.md](ui-redesign.md) 为准，本页只留数据、命令和接线；下面写样子的地方已换成指向它的一句话。

负责人 2026-11-24 要侧边导航和放大的编辑页，编辑页上能直接画画。2026-11-25 看了第一版样张，嫌它沉闷、呆板，要求换成定稿视觉（[visual-language.md](visual-language.md)，样张 `refs/directions/chosen.html`）。同一天加了三样随 P11 一起做的东西：全局搜索、设置页、画笔种类和颜色。施工入口在 [roadmap.md](../roadmap.md)「P11」。

**样张**：`node lab/serve.mjs` 后打开 http://localhost:8642/editor2.html，网址参数 `?s=full | half | search | settings` 切状态，`&y=像素` 往下翻。截图用 `node lab/archive/old-canvas/shoot-editor2.mjs`（无头浏览器，不开窗口），存在 `shots/editor-lab2/`：两种窗口（1280×800、1920×1080），每种六张（铺满、铺满往下翻、一半、搜索、设置、设置往下翻）。样张里的数值都在文件顶部 `:root`，施工时搬进主题（见文末「主题段」）。第一版样张（`lab/archive/old-canvas/editor.html`、`shots/editor-lab/`）作废，留着对照。

## 整体

- 样子（纸、桌面、颜色、沉浸）见 [ui-redesign.md](ui-redesign.md)「编辑页规矩」「材质系统」。界面近乎无色，颜色只来自内容和区域色；没有"每屏一处红"。
- 不写说明文字。按钮只有墨色细线小图形，悬停才出名字。

## 导航

- 导航是顶部胶囊条（主页 / 白板 / 日程 / 闪卡 / 阅读 / 收集盒）加右上四枚平放圆钮（搜索、＋、设置、我），样子见 [ui-redesign.md](ui-redesign.md)「导航和对话栏」。没有"会话"入口（对话栏自己就是）。自建页面从主页最下面一行"我的页面"进，导航不加项（主人 2026-11-26）。
- 一个入口 = 页面表里一行（名字、图标、打开什么）+ 一个页面文件（[extending.md](extending.md)"页面"一行）。页面表只有一份，在 kb-app `page.rs` 的 `rows()`；画法是 kb-ui `navbar.rs`，摆放是 kb-app `layers.rs` 的 `nav_strip`。
- 现在只有白板一个页面：主页、日程、闪卡、阅读、收集盒、"我"先都打开白板（亮的是点的那一项），各自的页面做出来时把那一行改成 `Opens::Page`；搜索叫出整窗搜索浮层（S4 已做，见 restyle-v3.md 1.13），设置打开设置页（S5 已做，见下面「设置页」），＋ 开一张沉浸空白纸（见「编辑页」）。
- 打开程序先看哪一页由 `page.rs` 的 `START` 定：主人定先看主页，主页页面做出来后把它从"白板"改成"主页"。
- 聊天栏是浮动面板，可收起到左下一枚圆钮，样子见 [ui-redesign.md](ui-redesign.md)「导航和对话栏」，摆放是 `layers.rs` 的 `chat_panel` / `chat_fab`。

## 编辑页

### 打开、关上、占多大

- 沉浸：从卡点开，导航、对话栏、白板都退下，桌面上只剩一张纸；样子和进出过渡见 [ui-redesign.md](ui-redesign.md)「编辑页规矩」。"铺满 / 一半"只留给阅读页，编辑页没有。
- 编辑页打开时白板不卸载，关掉回到原来的视图。
- **打开只有一个入口** kb-app `page_view.rs` 的 `PageView::open(笔记, Origin)`：`Origin::Card(实例)`（聚焦看的"展开"；白板上双击卡先进聚焦看 focus_view.rs，见 restyle-v3.md 1.33）、`Origin::Note`（关系里点名字，不在白板上）、`Origin::Inbox`（收集盒新纸）。来路只管路径和状态行右边放什么。
- **退下**：`PageView::zen()` 为真时 board_page.rs 不画导航、面包屑、右上工具条、白板上的按钮和手绘工具条，搜索框不摆；PAGE 层先盖一层桌面色（整窗登记命中表），白板的快捷键除撤销 / 重做外不管。聊天面板打开时收起、关上时还原；收起后左下角的圆钮（`chat_fab`）照常在，点了在纸上面叫出聊天（CHAT 层在 PAGE 上面）。
- **纸外**（kb-app `page_shell.rs`，摆放 `back` / `more` / `foot` 各一个函数，数在 `[ui.page]`）：左上返回（关上）+ 路径（kb-ui `path.rs`：几段名字、段间小箭头；收集盒新纸前一个黄点），右上"⋯"，纸底状态行（左"已保存"，右字数；新纸换成三颗记录钮）。正文在纸底淡出（kb-scene `page::fade`，线性渐变 `Paint::Linear`）。
- **新纸**：导航"＋"或 Ctrl+Alt+N（窗口里的快捷键）→ 命令线程 `create`（不 `place`，草稿就在收集盒）→ 回来沉浸打开它。图片钮开选文件框插图（见「插入图片」）；"⋯"、语音、附件钮接到 `intents.rs` 的 `page_shell_todo`，命令有了再发。
- **画笔工具条**：主人定放在纸的下面、可以拖动挪位置（restyle-v3.md 第 5 节）。E5 已做：kb-app `page_pen.rs`，纸下居中、坐在状态行上面（`[ui.page_pen]`），打字 · 画笔 · 橡皮擦三颗，画笔、橡皮擦再点一次弹出白板同一张小纸（`ink_pop.rs`）；按住条上空处拖开，位移记在 PageView，摆放只在 `page_shell.rs` `pen`。

### 版面

版面（纸宽、字号、标题、路径、状态行）见 [ui-redesign.md](ui-redesign.md)「编辑页规矩」，数在 `[ui.page]` `[ui.page_text]` `[ui.page_paper]`。纸边还留不留给页边笔迹（E5）待主人定，见 [restyle-v3.md](restyle-v3.md) 第 5 节；E5 先不加宽纸，页边笔迹用纸现有的左右留白 `pad[0]`。

- **关系**写成几行小字：`属于` / `相关` / `出自` / `被提到`；建议关系（`suggested`）更淡，悬停出确认和拒绝。点一个名字打开那张卡。
- 纸放在屏幕哪儿只有 kb-scene `page/layout.rs` 的 `paper` 一处（沉浸：宽 720 居中、顶 64；一半留给阅读页）；版面引擎（`page/`）只吃纸的矩形和主题值，换整体版面只改 `paper` 和 kb-app `page_shell.rs`。

### 排版块

块模型就是 kb-domain `markdown.rs`（pulldown-cmark，包 14）的 `Block` 列表。编辑页只把每种 `Kind` 映射成一种排法，不再自己解析：

| `Kind` | 排法 |
|---|---|
| `Para` | 正文；双链和链接加一条细下划线 |
| `Heading(1..=6)` | 比正文大一级，上方多留白 |
| `Item { task: None, .. }` | 一条短墨线开头（不用圆点），按 `depth` 缩进 |
| `Item { task: Some(_), .. }` | 小方框；做完的涂实、里面一个纸色的勾，字淡成 `ink3` 加一条划线 |
| `Quote` | 左边一条区域色竖条，出处小字在下 |
| `Code { lang }` | 桌面色（`desk`，"纸上挖个洞看见桌面"；`card2` 已退役）的一块，等宽字，一圈极淡的边 |
| `Image { dest }` | 贴在纸上的照片，见「插入图片」 |
| `Rule` | 居中三个小墨点 |

- 表格、分栏、嵌入卡片等 P15 再说；`markdown.rs` 不认的东西按段落原样显示。

### 所见即所得的编辑

- **Markdown 是唯一来源**。编辑按块进行：光标所在的块用 parley 的编辑能力（光标、选区、折行），输入法组字走 egui（全程序只有一条输入法路径，见 [architecture.md](../architecture.md)）。
- **只重写改过的块**：一个块改完（光标离开、停顿 `[ui.page_edit] save_idle`、关页、换一篇笔记、点到页外），把正在编辑的那几块按它们的 `src` 字节范围换成新写出的 Markdown：没改过的块写回原文、块之间原来的空白照旧，所以文件里只有改过的块的字节变了，其余块原样不动，别的编辑器写的格式、空行、注释都不丢。块 → Markdown 的写法放 kb-domain 新文件 `markdown_write`（`markdown.rs` 只读，不往回生成）。写回走命令层 `patch`，进操作日志、可撤销；同一块里连续打字合成一次撤销。
- **快捷写法**：行首打 `# `、`- `、`1. `、`> `、`[] `、```` ``` ````、`---` 当场变成对应的块（存的就是这几个符号）；Ctrl+B / Ctrl+I 加粗、斜体；`[[` 弹出卡片名补全，选中写成双链。
- 光标所在的块也不露出 Markdown 符号；只有代码块里打的就是原文。
- **量字只有一条路**：页上每块正文都不预先折行，交给 kb-text 真排（kb-scene `page::Wrap`，kb-app `crates/kb-app/src/page_text.rs` 实现），和渲染器画字、编辑时点字同一份排版；排版器启动时在后台建好。
- **写出去读得回来**：段落、标题、引文、列表项的每一行按行首规则转义（行首的 `#` `>` `-` `+` `=` `~`、`1.` 这类前面加反斜杠，前导空白写成字符实体），列表项的缩进按它自己的 `depth`（同层照同层、深一层对齐上一层项的正文起点），所以写出再读回块的种类、层级和字不变（`markdown_write` 的往返测试守着）。改过的块也保住原来的写法：又粗又斜（`***x***`、`**_x_**`，读法里是单独一种 `StrongEmph`）写回还是又粗又斜；列表项用原来的符号（`*`、`+`、`1)`，`Draft::marker`），不统一成 `- `；HTML（`<!-- 注释 -->` 块、行内 `<br>`，读法里是 `Mark::Html`）原样写、不转义。Ctrl+B / Ctrl+I 在斜体 / 加粗上叠成又粗又斜，再按一次拆回去。
- **选区**：只在光标那一块里。Shift+方向键、Shift+Home / End、Shift+点击（点在别的块就选到这块的头或尾）、按住拖都是接着选；跨块选还没有。
- **光标始终看得见**：键盘动过光标（打字、回车、方向键、粘贴）后，光标进了纸底淡出带或出了纸上沿，页就沿 `[motion] page_scroll` 滑到刚好看得见（离边 `[ui.page_edit] follow`）；滚轮直接到、不滑，鼠标点字不带动页（kb-app `page_view.rs`）。
- **组字**：点字、换块、收掉编辑、关窗口之前先结束组字——组到一半的字（拼音）拿掉、不进正文，并叫系统输入法也收掉。
- **关窗口**：退出前各页把没写回的字交给命令线程，命令线程按顺序做完再退出，停手写回的那 1.5 秒里打的字不丢。

### 写回对不上时（改动永远不丢）

编辑中正文可能在别处被改（AI 整理、改名改链接、别的编辑器）。两头各一条规则，都在 `crates/kb-domain/src/rewrite.rs`：

- **界面跟上新正文**（`locate`）：拿"前面、正在改的这段、后面"三段去比新正文。三段都在、或只有前面变了（这段 + 后面还在结尾）、或只有后面变了，就整段平移过去；都不对再找这段整块出现、离原处最近的位置。这段可能是发出去还没回来的某次写回，也可能还是原文，按"先新后旧"认。这段本身在别处被改了才算对不上：把没写回的照样发出去，再收掉这次编辑。
- **命令线程落笔**（`splice`）：原处还是旧字就换原处；不是就找旧字整块出现（前后到行首行尾只有空白，不落在别的字中间）、离原处最近的地方；旧字是空的（末尾新接的段落）接在正文结尾；**真找不到就把新字当新的块接在正文末尾**，别处改的那份留在原处，两份都在，用户自己删。写不进库（笔记没了、库出错）回执告诉界面，界面把这次编辑重新记成没写回，停手后再写。

### 插入图片

- **怎么放**（E4 已做）：从资源管理器拖到页上，或粘贴（剪贴板里的图片数据或文件，Ctrl+V 时字照常由输入框贴、图片和文件交命令线程读），或点收集盒新纸底下的图片钮选文件（系统选文件框，依赖 `rfd`，在自己的线程上开）。拖进来的落点在两块之间就插在那里，落在一块中间就插在这块后面，落在第一块上面插在第一块后面；粘贴和选文件插在光标那块后面，没在打字就接在最后；多张依次排下。正在改的块先写回再插（页上的块序号就是写回后正文里的块序号）。接线：kb-app `page_view.rs` `insert` → `Request::Insert` → 一个 `batch` 的 `attach`（带 `into`）。
- **数据路径**：和画布上的照片同一套，存放规则以 `docs/design/canvas-objects.md`（画布对象设计，「照片」「插入」两节）为准，这里只写编辑页多出的部分：
  1. 文件复制进知识库的附件文件夹 `files/`（放哪、怎么命名、按内容哈希去重、粘贴截图叫什么，都按 canvas-objects.md；复制走它定的 `Store::import_file`，命令层不碰磁盘）。
  2. 在这篇笔记里插一行 Markdown 图片（`![说明]` 后面括号里写相对路径），独占一个块。相对路径怎么写、怎么读只有 `kb_domain::image::path` 一份（canvas-objects.md 里它会扩成 media 模块），写的时候由它的反函数从"笔记所在文件夹 → 媒体文件"算出相对路径，不手拼字符串。
  3. 两步合成一次命令：canvas-objects 的 `attach` 加一个可选目标 `into { note, after_block }`——给了就不建新的照片笔记，而是往这篇笔记里插图片行（一个 `batch`，一次撤销）。撤销只删那一行，复制进来的文件留着（原始材料不删）。AI、MCP、命令行同样能往一篇笔记里插图。
- **怎么画**：冲印照片贴在纸上——近白的相纸、一圈白边、贴着的影子，按笔记 id 和块序号微歪（±1.2°）；宽度是版心的 78%，竖图按高度不超过一屏的 0.6 收；说明文字（Markdown 的 alt）是照片下一行宋体小字，点它直接改。不加胶带、回形针。
- 图在后台解码（kb-render `images.rs` 已有的线程和缓存上限），解好之前和文件不在时是一块 `desk` 色空图位；比例按文件头先定，解好时版面不跳。
- 第一版不调大小、不裁剪。夹在一段文字中间的行内图片只显示说明文字（`markdown.rs` 就是这么读的）。

## 在页上画

- 笔、荧光笔、橡皮、套索和白板同一套（`kb-scene/src/ink/`，画笔配方见 [ink.md](ink.md)）。整张纸都能画：字上面、页边、块和块之间。
- **不切换模式**（未做）：手写笔直接画，鼠标、键盘是打字；没有手写笔时按住一个键用鼠标画（键在设置页）。E5 现在是纸下画笔条选工具：选了画笔、橡皮擦，纸上的指针归笔（起笔先写回打字），选"打字"回到打字；页上的工具只在页上，画笔、颜色、粗细和白板同一份。贴纸、套索页上没有。
- **笔迹跟着文字走**：每一笔记下挂在哪一块、挂在哪儿：
  - 落在字上的（圈一个词、划线）挂在离笔迹中心最近的那个字：块 + 块里第几个字 + 相对这个字的偏移（页面单位）。前面加字、换行、切一半时版心变窄，字跑到哪笔迹跟到哪。
  - 落在页边的（批注、括号、箭头）挂在块的边上：块 + 左边 / 右边 + 相对块顶和版心边的偏移。块往下移它一起下移；版心变窄它贴着版心边走。
  - 落在第一块上面（标题那一带、空纸）的挂在页顶。
  - 块怎么认：块的纯文字 + 同样文字的第几个（存文字而不是哈希：认不出时要按相似度找）。规则只在 kb-domain `page_anchor.rs`。正文每次经 `patch` 改（编辑页写回、AI、命令行），`patch` 在同一次操作里把这篇的笔迹挂点搬到新正文的同一块（块没被改到按位置认，改到了按相似度认；字号按块里前后没变的部分推），一次撤销；编辑中还没写回的块按原挂点近似摆。文件在别处被改了，文字对不上的按相似度（字符二元组 Dice ≥ 0.5）找最像的块，再找不到就留在原来的高度、变淡（`[ui.page_ink_orphan]`），等用户擦掉。拖到新地方未做。
- 笔迹不写进 Markdown，存在 SQLite 的 `stroke` 表（和白板同一张，[data.md](data.md)），kb-domain `Stroke` 多一个可选的 `page` 挂点（笔记 id + 上面那几项 + `home`），`region` 是 Id(0)，`parent` / `members` 不填，点是相对挂点的页面单位。落库走 `draw` 的 `page` 参数；白板不画带 `page` 的笔迹；删笔记时一起删。撤销、橡皮、日志都和白板笔迹一样；用别的编辑器打开笔记看不到它。截图 `--shots page` 的 `*-ink`、`*-ink-edited`。
- 样张里：一个手画的圈套住"同一种语法形式"，一支箭头指到页边手写的"就记这一句"，列表右边一道大括号；切到一半时三样都跟着字走。

## 全局搜索

- 侧边栏的搜索或 Ctrl+K，任何页面上都能叫出来。桌面蒙一层淡纸色，正中偏上浮一张纸：一行大号字是打的字，下面一条细线，再下是结果。Esc 关。
- 结果分两组，组名是小字：**卡片**（`search` 命令，混合检索，和 AI 用同一个 kb-retrieval）、**会话**（会话标题和消息里的字）。每条：标题，下面一行摘要（命中的词加粗，不用红、不用荧光），右边小字写它所在的枢纽或日期。
- 当前条是"拿起来的纸"：纸色、上浮一点、影子。上下键移动，回车打开编辑页，Shift+回车飞到白板上那张卡（命令层的事，留着）。样子见 [ui-redesign.md](ui-redesign.md)「搜索规矩」。
- 打字时不等结果：沿用 kb-app `search.rs` 现有的"同一时间只有一次在路上"。它已升级成这个浮层（S4，白板上的搜索框删了），不另起一套。会话那一组用一个新的只读命令按字查 SQLite 里的聊天记录（几千条消息线性扫描足够，不建索引），结果限条数。

## 设置页

导航右上的设置打开，盖住白板露出来的那块（同闪卡页，聊天面板留着），样子见 [ui-redesign.md](ui-redesign.md)「设置规矩」，落地见 [restyle-v3.md](restyle-v3.md) 1.16。聊天栏里原来的设置面板已删，只留这一处。

| 小节 | 内容 | 存在哪 |
|---|---|---|
| 字体 | 标题、正文各一排字体块（`[fonts] choices` 列的几种），字号小 / 中 / 大三档 | `settings.toml` 的 `[fonts]`（接法见 [restyle-build.md](restyle-build.md) 第 5 节） |
| 外观 | 三张小桌面（暖白 / 冷灰 / 深色）+ 便签色 | `settings.toml` 的 `[look] style`（`warm` / `cool` / `dark`，选哪份 `assets/theme/styles/*.toml`，V4 出的三份） |
| 画笔 | 画笔样条、墨色点；没有手写笔时按住哪个键画（未做） | `settings.toml` 的 `[pen] default_brush`、`default_color`（默认值 `assets/pen/defaults.toml`；白板开机取它） |
| AI | 聊天用哪个模型（`task.chat.model`）、例行活用哪个模型（`task.routine.model`；分法见 [tokens.md](tokens.md) 第 5 节，`hard` 只在文件里改）、每日整理时间、聊天里建卡时当场连线（开关）、密钥（"已存在本机 · 更换"，密钥在 Windows 凭据管理器） | 知识库 `settings.toml`（kb-settings，[chat-ai.md](chat-ai.md)） |
| 备份与同步、导出 | 见 [ui-redesign.md](ui-redesign.md)「设置规矩」「导入导出规矩」；数据设计见 [sync.md](sync.md) | 同上 |

- 改了立即生效，没有"保存"按钮。设置页**只写 `settings.toml`**（发 `Request::SetLook` 给命令线程，它写完重读、回 `Reply::Look`；经命令线程持有的那一份设置，[ownership.md](../ownership.md)「设置」），程序不写任何主题文件：字体、风格这几项由 kb-app `themes.rs` 从设置生成一层小覆盖，插在风格层和用户 `theme.toml` 之间（[restyle-build.md](restyle-build.md) 第 5 节同一层），设置变了重新合并、主题版本加一。

## 画笔种类和颜色

- **颜色和调色盘是一份数据**：画笔能选的颜色是墨 + 七个区域色（[ui-redesign.md](ui-redesign.md)「材质系统」，名单见 [ink.md](ink.md)）；和卡片元信息的小点、框的样式、调色盘用同一份。名单仍在 `assets/commands/defaults.toml` 的 `[draw] colors`（AI 的 `draw` 命令和工具条共用）。
- **种类**：仍是 [ink.md](ink.md) 的 `[brush.*]` 配方和 `[draw] brushes` 名单。工具条弹出的那块里，每种画笔不再画图标，而是**用它自己的配方画一小段样条**（kb-scene `pencil.rs` 的 `brush` 照常出图元），所以加画笔不用画图标，`[brush.*] icon` 字段可以删掉。
- 弹出块（vpen 做完整，样子和控件见 [ink.md](ink.md)「工具条」）：画笔样条一排；当前颜色一格 + 粗细滑杆；透明度滑杆；点颜色格就地展开调色板（墨 + 七色的线色一排，下面 `[stroke] shades` 几档明度，最近用色，自选色方块 + 色相带）；收藏的笔一排 + "＋"（右键删）。橡皮擦再点一次是大小滑杆。用户调过的存设置 `[pen]`（`size` / `opacity` 按画笔、`eraser`、`favorites`、`recent`，kb-app `pen.rs`）；`[pen] default_brush / default_color` 和设置页"画笔"小节归 S5。

## 主题段

样张 `:root` 里的值搬进 `assets/theme/default.toml`（kb-scene、kb-ui 里不写字面量）：

- `[ui.nav_strip]` `[ui.nav]` `[ui.nav_item]` `[ui.nav_corner]`：顶部导航那一条、胶囊、胶囊里的项、右上圆钮。
- `[ui.page]`：`gutter`、`col`、`col_left`、`margin_note`、一半时的左边距和影子；纸本身用卡片那份纸（纸色、纸纹、厚度影），不另写。
- `[ui.page_text]`：大标题、小节标题、引文、正文、小字、代码六级字号和颜色（编辑页比白板卡片大，单独一组）。
- `[ui.page_print]`：照片白边、微歪范围、宽度占比；`[ui.page_ink_orphan]` 沿用。
- `[ui.search]`（已替换 `[ui.search_results]`，S4）、`[ui.settings]`、`[motion.page]`（打开 / 关上、一半切换、停顿多久写回）。
- `[ui.page_print]` 的宽占比字段叫 `share`（check-look V6 不许 `width` 写小数）；开关过渡是 `[motion.page]`，一半 / 铺满切换是 `[motion] page_half`；`[ui.page]` 另含 `relation`（关系类别词表：contains / semantic / reference）。

## 拆包建议

都依赖：包 13（`window.rs` 拆分）、包 14（`markdown.rs`）合完，定稿视觉换完（纸的画法复用）。

| 包 | 内容 | 文件范围 | 依赖 | 模型 |
|---|---|---|---|---|
| E1 侧边栏和页面表 | 窄栏、悬停名字、当前项；页面表（白板、会话、搜索、设置；收集盒、回忆先不显示）；extending.md 补"页面"一行 | kb-ui 旧侧栏部件（B3 换成 `widgets/navbar.rs`）；kb-app 新 `pages` + 包 13 拆出的页面切换处；`assets/theme/default.toml` `[ui.sidebar*]`；`docs/design/extending.md` | 13 | Sonnet |
| E2 编辑页版面（只读） | 打开 / 关上的过渡、纸、页头、`Kind` → 排法、关系小字、照片显示（解码、空图位） | kb-scene 新目录 `page/`（版面、块排法、照片）；kb-app 新 `page_view`（开关、一半、滚动）；`[ui.page*]` `[motion.page]` | 13、14、E1 | Opus |
| E3 所见即所得 | parley 块内编辑、输入法、只重写改过的块、快捷写法、`[[` 补全、合并撤销 | kb-domain 新 `markdown_write`；kb-scene `page/` 的光标和选区；kb-app `page_view`、`egui_layer.rs`（输入法）；写回用已有 `patch` | E2 | Opus |
| E4 插入图片〔已做〕 | 拖入、粘贴落点、新纸图片钮选文件；`attach` 加 `into { note, after_block }` | kb-command `attach` 命令文件；kb-domain media 模块（相对路径反函数）；kb-app `page_view`（拖放、粘贴） | E3、canvas-objects.md CO2（media 模块、`import_file`、`attach`、剪贴板依赖） | Sonnet |
| E5 页边笔迹 | 页上用同一套画笔；字 / 页边两种挂点、跟着字走、改块时更新挂点、找不到变淡 | kb-domain `stroke.rs`（`page` 挂点）；kb-store 不改表（json 多一个字段）；kb-scene `page/` 画笔迹、复用 `ink/`；kb-app `page_view` | E2（改块时更新挂点要 E3） | Opus |
| E6 全局搜索浮层 | Ctrl+K、浮层、两组结果、键盘走、打开 / 飞到卡；查会话的只读命令 | kb-app `search.rs`（升级）；kb-ui 浮层画法；kb-command 新命令文件（查会话）；`[ui.search]` | E1 | Sonnet |
| E7 设置页 | 四个小节；字体列表和示范字；只写 `settings.toml`；`themes.rs` 的设置生成层加上风格、画笔；删掉聊天栏里的旧设置面板 | kb-app 新 `settings_page`、`chat/view.rs`（删旧面板）、`themes.rs`；kb-render `fonts.rs`（系统字体列表）；kb-settings；`[ui.settings]` | E1、包 19（设置单一主人）、restyle-build.md R6（字体层）、tokens.md T4（模型分任务，同改设置面板） | Sonnet |
| E8 画笔样条和颜色 | 弹出块画样条代替图标、删 `[brush.*] icon`；`[draw] colors` 对齐六类色板墨色 | kb-app `toolbar.rs`（原 ink_bar.rs）；kb-scene `pencil.rs`（只加画样条的入口）；`assets/theme/default.toml`；`assets/commands/defaults.toml`；`docs/design/ink.md` | 无 | Sonnet |

先后：E1、E8 先开（E8 不依赖别的）；E1 合完 E2、E6、E7 并行；E2 合完 E3；E3 合完 E4、E5 并行。每批合完对照 `shots/editor-lab2/` 截两种窗口。

- **沉浸写作时叫出 AI（主人 2026-11-26 定）**：沉浸编辑页和阅读页一样，左下角一枚小圆钮，点开浮出聊天面板，可以问正在写的这篇；再点收起。样子同聊天栏收起后的那枚（[ui-redesign.md](ui-redesign.md)「导航和对话栏」）。
