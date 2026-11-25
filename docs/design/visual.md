# 视觉

主题文件、分层覆盖、功能和皮肤、语义缩放、热重载、动效、视觉方向。渲染数据流见 [architecture.md](../architecture.md)。

## 5.1 主题文件

主题格式只有一份：`assets/theme/default.toml`。Rust 把它编进程序，实验室（`lab/`）直接读同一个文件。风格（`assets/theme/styles/<名>.toml`：chalk、blueprint、kraft、ink、bauhaus、riso）只写和默认不同的部分，盖在默认上面；Rust 里风格也编进程序，`kb-app --style <名>` 选用，实验室在面板里切换。层的顺序：内置默认 → 磁盘上的 default.toml → 风格 → 用户的 `<vault>/.kb/theme.toml`，同一个深合并规则。实际字段以 `assets/theme/default.toml` 为准，下面是最初的示意。

和示意相比多了：`[tokens]` 里的字体 token；`[global]` 的 `font_mono`、`texture`（纸面底纹：grid / dots / lines / fiber / chalk / noise）、`misregister`（双色印刷的套色错位，只挪底色）；`[pencil]` 的 `grain`（线条颗粒）；节点样式的 `band`（皮肤特征尺寸）、`fill2`、`accent`、`fill_mode`（solid / wash / hatch / dots / grain / none）、`stroke.dash`、`stroke.fade`（线色淡掉的比例，合并样式时乘进颜色透明度）、文字的 `font`；`[edge.<名>] arrow`；`[kind.<名>]` 可以带三级覆盖（盖在皮肤上）。平铺图案（底纹、颗粒、排线、网点）和铅笔哈希两边是同一个算法、同一个 hash32。

```toml
[tokens]                      # 颜色和数字只在这里出现一次
paper  = "#f7f6f3"
ink    = "#1b1b1f"
accent = "#3b6cf6"
r_card = 10
gap    = 12

[global]
background = "$paper"
font       = "Microsoft YaHei UI"

[lod]                         # 屏幕上的缩放比例
dot_to_label  = 0.25
label_to_card = 0.60
hysteresis    = 0.05          # 防止在阈值附近来回跳

[motion]                      # 任何数值变化都可以带过渡；没写的用 default
default = { ms = 160, ease = "out_cubic" }
lod     = { ms = 160, ease = "out_cubic" }
move    = { spring = { stiffness = 300, damping = 30 } }
appear  = { ms = 120, ease = "out_quad", from = { opacity = 0, scale = 0.96 } }
hover   = { ms = 90,  ease = "out_quad" }
press   = { ms = 60,  ease = "linear" }

[state.hover]                 # 五种状态的样子，任何元素通用，可按元素再覆盖
lift = 2
shadow = { blur = 20, dy = 6, color = "#0000002a" }
[state.press]
scale = 0.98
[state.selected]
stroke = { color = "$accent", width = 2 }
glow   = { radius = 8, color = "#3b6cf633" }
[state.focus]
stroke = { color = "$accent", width = 1.5 }
[state.disabled]
opacity = 0.4

[node.dot]                    # 所有节点类型的默认样子，分三级
size = [8, 8]
radius = 4
fill = "$ink"
title = { opacity = 0 }
body  = { opacity = 0 }

[node.label]
radius = 12
padding = [10, 4]
fill = "$paper"
stroke = { color = "$ink", width = 1 }
title = { size = 13, weight = 500, color = "$ink", opacity = 1 }

[node.card]
radius = "$r_card"
padding = "$gap"
shadow = { blur = 16, dy = 4, color = "#00000022" }
title = { size = 15, weight = 600 }
body  = { size = 13, line_height = 1.5, opacity = 1, max_lines = 12 }

[kind.task.card]              # 某一种节点类型的覆盖
stroke = { color = "$accent", width = 1.5 }

[edge.semantic]               # 四种关系各一段
color = "$ink"
width = 1.2
dash  = []

[component.progress]          # 组件自己的外观也在这里，字段和节点一样
fill2  = "#E9E2D6"            # 进度条的槽
accent = "#9BAE92"            # 进度条
band   = 8                    # 条高
[component.progress_questioning]   # 按状态盖上去
accent = "$red"

[stroke.pen]                  # 手绘笔迹
color    = "$ink"
width    = 2.4
pressure = 0.6

[ui.panel]                    # 自绘控件，字段和节点一样（fill 可以是渐变，可以加 blur 毛玻璃）
fill = { linear = ["#ffffffee", "#f7f6f3ee"], angle = 90 }
blur = 12
[ui.button]
radius = 8
padding = [10, 6]
[ui.chat]
width = 380
bubble_radius = 12

[input]                       # 唯一用 egui 的地方，转成 egui 样式，做到看不出是 egui
fill = "transparent"
caret = "$accent"
selection = "#3b6cf633"
```

样式字段（节点、控件、组件通用）：尺寸、圆角、内边距、填充（纯色 / 线性渐变 / 径向渐变 / 图片）、描边（含虚线）、阴影（可多层）、发光、背景模糊、透明度、缩放、位移、字体字号字重行高颜色。

## 5.2 分层覆盖

所有层用同一个结构 `StylePatch`（每个字段都可以不填），同一个合并函数，后者盖前者：

```
全局默认 [node.<lod>]
  → 区域      region.style     （SQLite，由 style 命令写入）
  → 节点类型  [kind.<kind>.<lod>]
  → 实例      instance.style   （SQLite，由 style 命令写入）
  → 节点状态  [status.<status>]（draft、merged、superseded）
  → 交互状态  [state.<名>]
```

区域和实例的覆盖只能填 `StylePatch` 里已有的字段，值可以写 `$token`。合并结果按（主题版本、区域、类型、实例覆盖哈希、LOD 级别）缓存。

## 5.2a 功能和皮肤分开

画布上的每个对象 = **一个功能** + **一套皮肤**，两者独立：

- **功能（kind）**：内容是什么、能做什么。决定数据格式、内容槽（标题、正文、清单项、图片、来源、公式……）、交互（勾选、展开）、给 AI 的概要。例如 note、concept、question、todo、quote、definition、image、formula、topic、group、progress。功能写在 `kb-domain` 和组件注册表里。
- **皮肤（skin）**：长什么样。决定装饰（`decor`：胶带、打孔线、丝带、页眉色带、叠放的背卡……）、内容槽的顺序（`slots`）和对齐（`align`），以及在三级缩放下的样子。主体永远是标准圆角矩形，圆角超过短边一半就是胶囊或圆，所以没有单独的形状字段。皮肤**全部是主题数据**：`[skin.<名>]`。只有出现一种新装饰图元时，才在 `kb-scene/src/skins/`（和 `lab/skins/`）各加一个文件。
- 内容槽：标题、副标题、正文、清单、图片、来源、公式、数量、类型标签。笔记只有标题和正文，其余的槽从正文 Markdown 里认（`- [ ]` 清单、`$$…$$` 公式、Markdown 图片语法 → 图片、`— ` 来源、`*一行斜体*` 副标题；标题以问号结尾带问号章；数量 = 包含的子节点数），规则在 `kb-scene/src/content.rs`。折行在场景里按字号估宽度做（`measure.rs`），排版高度两边一致。
- 任何功能都能穿任何皮肤。皮肤声明自己能放哪些内容槽；功能的内容槽放不下时，按皮肤规定的顺序截断，不报错。
- 选皮肤也走 5.2 的分层：主题里每个功能有默认皮肤 `[kind.<名>] skin = "..."` → 区域 → 实例（`style` 命令写 `skin`）。样式层：`[node.<级>]` → 皮肤 → 功能 → 区域 → 实例 → 状态。同一个功能在不同区域、不同风格里可以穿不同皮肤。
- 风格（一整份主题）= 一组皮肤加调色、字体、笔触。换风格不改任何功能。

## 5.3 语义缩放：一个形状，三组参数

点、标签、卡片不是三种东西，是同一个圆角矩形在三组参数之间插值。`Style` 里的每个字段（尺寸、圆角、颜色、文字透明度）都能插值，所以点变卡片就是一次数值过渡，在原地发生。

- 规则在 `kb-scene/src/lod.rs`，是纯函数：（屏幕缩放、阈值、上一级）→ 级别（带回差）。级别一变，目标样式就变，过渡由 `kb-motion` 按 `[motion] lod` 的时长做，没有单独的混合比例。
- 尺寸字段 `fixed`（0–1）决定尺寸单位：1 = 屏幕像素（点、标签不随缩放变），0 = 世界单位（卡片）；它本身也插值，所以标签长成卡片是连续的。
- 阈值、过渡时长、缓动全部来自主题。

## 按层级显示和地图文字（包 P3b）

- 层级来自包含关系和区域：主父节点取第一条包含关系，区域是第 0 层，没有父节点的是第 1 层；和所在区域同名的根节点（中心主题）就是区域本身，算第 0 层。规则在 `kb-scene/src/tree.rs`。
- 不管缩放到什么程度，屏幕上最多同时显示**两层**带文字的层级（`[map] levels = 2`）：当前缩放下的"上层"和"下一层"。缩放过 `[map] enter[k]` 时第 k+1 层成为上层，回差 `hysteresis` 防止在阈值附近闪（同 5.3 的规则，`lod::step`）。更上一层退成背景上很淡的大字，再往上不画；比下一层更深的节点盖状态 `[state.deep]`，缩成淡点，不画文字。
- 换层就是目标样式变了：节点按 `[motion] map` 过渡成淡点或长回来，地名淡入淡出、字号字距连续变化，都由 kb-motion 做。
- **地名**：区域和有子节点的节点的名字，像地图上的地名，标在那一团（它和它下面所有节点）的平均中心。字号、字距按屏幕像素固定，不随缩放变。`[map.label.0]` 是退到背景的上一层，`1` 是上层，`2` 是下一层；字段有字号、字重、颜色（可写 `@line`，取所在区域的色板）、透明度、字距、字体。字距靠逐字摆放实现。
- **同一个名字只写一处**：名字就是某张卡标题的团（有子节点的节点、和区域同名的中心主题），只在点级（卡上没字）时标地名；跨过点级阈值 `dot_to_label` 后地名淡出、卡上的字淡入，两边都是现成的过渡，所以是一次交叉淡入淡出。正常缩放下背景大字因此也不会从卡后面透出来；只有没有同名卡的区域还会在标签级标背景字。实验室 `lab/map.js` 没跟这一条。
- 避让：层级高、团大的先放；上层、下一层的地名不能和别的地名、没淡成点的节点重叠（间距 `[map] gap`），中心放不下就试这一团的上方、下方，都不行就不画（已画的淡出）。背景字画在节点下面，只和背景字互相避让。规则在 `kb-scene/src/map.rs`，实验室 `lab/map.js` 是同一个算法。
- 截图：`kb-app --map-shots <目录>`（`shots/map/`）。

## 连线和关系（包 P6）

- 四种关系各一段 `[edge.<名>]`：`reference`、`semantic`、`contains`、`spatial_parent`。语义关系先找按关系类型写的一段（`[edge.supports]`、`contradicts`、`depends_on`、`causes`、`example`、`extends`、`uses`……），没有就用 `[edge.semantic]`；新关系类型只加一段主题，不改代码。字段：`color`、`width`、`arrow`（屏幕像素，0 不画）、`dash`（[实, 空]，屏幕像素）、`weight`。七种风格都写了自己的颜色。
- **关系状态**：`[edge.status.<名>]` 盖在类型样式上，字段 `alpha`（颜色透明度乘上它）、`dash`（换成这个虚线）。AI 提议的 `suggested` 画成同类型的淡虚线，七种风格各配一段；被拒绝的 `rejected` 不画；confirmed 不用写。鼠标离建议线 `[edge] hover` 像素以内（不在卡上）时，线的中点出一块小底 `[ui.edge_actions]`，里面确认、拒绝两个图标按钮 `[ui.edge_button]`，点了发 `confirm_relation` / `reject_relation`，Ctrl+Z 可撤销。聊天栏里整理留下的待确认，确认按钮是 `[ui.chat_accept]`：没点时空心描边、强调色的勾（读作"去点"），点过是 `[ui.chat_accept_selected]` 的实心淡底灰勾（"已办"）。命中在 `kb-scene/src/edge_hit.rs`，按钮在 `kb-app/src/edge_bar.rs`。
- **连线预算**：屏幕上同时画的连线不超过 `[edge] budget`（默认 150）。排序：和选中、悬停的卡相连 → 已确认的关系先于建议关系 → 两头都已确认 → `weight` 大；同分保持快照顺序，每帧稳定。超出的按两头落在哪对格子里（`[edge.bundle] cell`，屏幕像素）分组，两条以上合成一条聚合线，粗细随条数（每翻一倍加 `grow`），中间写条数；单独一条的不画。规则在 `kb-scene/src/budget.rs`。压成淡点的节点（`map::visible` 为假）的边不进预算，也不画。演示库的笔记全是已确认；默认演示库按 `.kb/demo-version` 判断版本，旧版会重建（用户自己的库不碰）。
- **聚焦**：选中一张卡按 F 或右上角的聚焦按钮。相关的卡（默认一层，可切两层，可按关系筛选）由 `kb-layout` 的 `radial` 布局临时排到它周围：每种关系一个方向，`weight` 大的离中心近；圈外的卡盖状态 `[state.faded]`（淡出、不能点），连线只画这一圈。移动和淡入淡出按 `[motion] focus` 过渡。临时位置只在内存里，不写库；聚焦中点另一张卡接着聚焦，Esc 或返回按钮回上一层，再按聚焦按钮退出，卡片回到原位。聚焦中不能拖动、框选、建卡。
- **聊天草稿框**：Shift+回车换行，框随行数向上长，最多 `[ui.input_draft]` 的 `title.max_lines` 行，再多在框里滚动；行数取 egui 排完版的结果，框高晚一帧跟上。
- **搜索框**：右上角，框的样子取 `[ui.input]`，大小 `[ui.board_bar]`，结果底 `[ui.search_results]`。打字走 egui；结果来自 `search` 命令（混合检索），选一条就选中那张卡、相机移过去（放大到卡片级）。Ctrl+F 把焦点给搜索框。
- **整理布局**：Ctrl+L 用 `force` 布局整理选中的卡所在的区域（没选就是视野中心的区域），选中的卡钉住不动。旧位置是初值，位移有成本；结果作为一次 `batch(move…)` 提交，带着算的时候的版本号，库在这期间被改过就整次作废。间距 `[layout] spacing`。
- **节点状态**：`[status.<名>]` 盖在实例覆盖之后、交互状态之前。`draft` 是虚线框，线色按 `stroke.fade` 淡掉（各风格自配：深墨色的风格淡得多，牛皮纸换成铅笔色），比已确认的框轻、一眼看出"还没定"；卡身和字不淡；`merged`、`superseded` 已预留（淡下去），给以后的自动整理用。
- **走线**：每张卡四个连接点（上下左右四条边的中点）。两张卡在哪个方向上隔得更开，就用那个方向上面对面的一对点；中间走横平竖直的折线，拐角是圆角（`[edge] corner`），拐弯处离终点 `[edge] stub`（都是世界单位，跟着缩放）：同一张卡连出的几条线共用一段主干，到终点前才分岔。规则在 `kb-scene/src/route.rs`，只认矩形（嵌套布局、组件里的连线也用它）；线照旧是铅笔笔触。建议线的悬停命中、按钮位置都按折线算。聚合线仍是直线。
- **树的配色**：中心主题用区域的色板；根的每个直接子节点（分支）按包含关系的顺序轮流取 `[tree] tints` 里的色板，分支下面的卡继承它。`[tree] root` / `branch` / `leaf` 是三种位置各自的差异（默认：中心主题和分支用中间色、后代用浅底），这一层盖在区域覆盖之后、实例覆盖之前（用户给单张卡改的色板仍然生效）。位置在 `kb-scene/src/tree.rs` 的 `Role`。
- **树形摆放（演示库）**：格子步长 `[layout] tree`。标签级的胶囊是屏幕像素固定的，白板缩小时格子跟着缩，所以横向步长要满足 胶囊宽 ÷ (`dot_to_label` − `hysteresis`) 还有余，卡片才在任何缩放下都不相碰；竖向步长要比最高的卡高。分支正好在它两列卡片的中间，主干从两列之间穿过。
- 截图：`kb-app --p6-shots <目录>`（`shots/p6/`）；走线、配色、各缩放：`kb-app <临时库> --ui-shots <目录>`（`shots/ui/`）。

## 组件和手绘（包 P5 ②③）

- **组件**：白板上不是笔记的东西（进度、关系白板）。关系白板 `[component.relation_board]`：底和字同进度卡，`scale` 是里面节点（皮肤 `pill`）的缩放，节点多到放不下时节点和间距一起再缩；连线用 `[edge.<关系类型>]`（没有就 `[edge.semantic]`），类型名写在线中间；引用了卡的节点是正式样，只有标签的是草稿样（虚线、淡）；点引用了卡的节点就在全局白板上聚焦那张卡。样子是 `[component.<kind>]`，字段和节点一样（卡片底 `fill`、边 `stroke`、圆角、`padding`、字 `title` / `body` / `tag`、尺寸 `size` 是世界单位）；`[component.<kind>_<状态>]` 盖在上面。画法在 kb-scene `components/`，白板上和聊天里的卡走同一段代码，只是尺寸单位不同（聊天里按逻辑像素）。
- **进度**：标题一行；有明确分母时右上角写"2 / 5"，下面一条进度条（槽 `fill2`、条 `accent`、条高 `band`）和状态词；没有分母就不画条，右上角写状态词，下面写最近一条证据。存在疑问、阻塞用 `$red`，取消整体淡下去。七种风格各配了槽、条和边的颜色。
- **手绘工具**：白板左下角一排图标按钮 `[ui.ink_bar]`：选择、画笔、荧光笔、橡皮擦、套索。左键归当前工具；触笔有压力就用，鼠标固定为 1。拖动中的笔迹只在界面临时状态里，抬笔发一条 `draw`（橡皮擦这一笔擦到的发一条 `erase`），各一次动作，Ctrl+Z 可撤销。套索圈住的卡变成选中，之后照常拖动。
- **笔迹的样子**：`[stroke.pen]`、`[stroke.highlighter]` 的 `color`、`width`（世界单位，跟着白板缩放）、`alpha`（荧光笔半透明，整条一个多边形，自己叠的地方不加深）、`pressure`（压感对粗细的影响 0–1）。荧光笔压在画笔下面，笔迹都压在卡片上面。铅笔风格（`[pencil]` 不是干净线条）下画笔走铅笔笔触，荧光笔铺颗粒。`[stroke.eraser]` 的 `width` 是擦到的半径（屏幕像素），擦过还没松手的笔迹透明度乘它 `color` 的透明度；`[stroke.lasso]` 是套索的虚线。荧光笔颜色是 token `mark`，每种风格各配一个。
- **采样和拟合**（kb-scene `ink/fit.rs`）：拖动时相邻点至少隔 `[stroke] sample` 屏幕像素；抬笔后每点和前后各 `smooth` 个点取平均，再按 `tolerance`（屏幕像素）用 Ramer–Douglas–Peucker 去点，只存控制点；画的时候 Catmull-Rom 按屏幕长度细分，放大后仍然圆滑。笔迹切成线段建 R 树（`ink/index.rs`），橡皮擦和视野剔除都查它。
- **语义笔迹**（`ink/follow.rs`）：首尾距离不超过外接框对角线的 `[stroke] close` 倍就算圈，中心落在圈里的卡记成成员。卡移动后，圈按成员中心的外接框映射过去，圈和卡之间原来的空隙保持不变，手画的样子留着；拖动预览时圈也跟着走。成员都删了就照原样画。
- 截图：`kb-app <库> --p5b-shots <目录>`（`shots/p5b/`）。

## 5.5 热重载

文件变了 → 解析并校验 → 通过就把新主题（版本号加一）用 ArcSwap 发布，下一帧生效。P1 实现：`kb-theme/src/watch.rs` 每 200 ms 比较一次修改时间（编辑器"写临时文件再改名"也可靠），变了就唤醒主线程重新加载；只有主线程读主题，暂不需要 ArcSwap。校验失败就继续用旧主题，状态栏角落亮一个小标记，细节写日志。界面上不弹说明文字。

## 5.6 调外观的工作方式

负责人说想要的感觉，代理只改 `theme.toml`，程序开着就能看到变化。只有要新增一种**字段**时才动代码：`kb-theme` 加字段，`kb-scene` / `kb-ui` 用它。

## 5.7 动效

- 每个可见元素有一个稳定 key（节点实例 id、控件路径）。每帧算出目标样式，`kb-motion` 把当前值按主题里的过渡推向目标；没有变化的元素不占时间。
- 状态切换（悬停、选中……）、LOD 切换、位置变化、出现消失都是"目标样式变了"，没有单独的动画代码。
- 有动画在跑才持续重绘，静止时不刷新。
- 系统设置了"减少动态效果"时，所有时长按 0 处理。Windows 读"显示动画"设置（`kb-app/src/os_motion.rs`），每帧读一次，传给白板和各块 kb-ui 状态。

## 8.4 视觉方向（负责人已定大方向）

手绘、多色、柔和、低饱和。共用调色：纸底 #F4EFE6，文字 #3E3A35，次要文字 #6B645B；六色（浅底 / 线色 / 中间色）雾蓝 #DCE4EA #8FA6B8 #CAD6DF、鼠尾草 #E1E8DB #9BAE92 #D3DDCB、陶土 #F0E0D5 #C99A7E #E9CFBF、淡紫 #E6E0EC #A99BB8 #D9D0E3、燕麦 #F1E8D0 #CDB57E #EADBB5、灰粉 #F0DFE0 #C9A0A4 #E8CDCF。卡片类型标签在卡片底部。**形状必须标准**（几何准确），手绘感只来自铅笔笔触：主题 `[pencil]` 的 `passes`（1–3 遍细线叠加）、`jitter`（≤0.5 屏幕像素的细小抖动）、`width_var`（线宽 ±15%）、`overshoot`（拐角出头），种子取元素 id，全为 0 即干净直线。卡片样子是皮肤数据 `[skin.<名>]`（见 5.2a），尖角处自动出头，圆角处不出头。具体变体（线条 / 水彩 / 方格本 / 便签）待负责人选，都只是主题数据，P1 先按"线条·中等"做默认主题。
