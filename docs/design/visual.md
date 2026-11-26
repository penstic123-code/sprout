# 视觉

> **2026-11-25 起外观在重做**：本页的颜色、字体、纸卡样子已被网页样张取代（见 [ui-redesign.md](ui-redesign.md)），定稿前程序外观冻结；本页里的结构规则（层级、缩放档、线和框的行为）仍然有效。

主题文件、分层覆盖、功能和皮肤、语义缩放、热重载、动效、视觉方向。渲染数据流见 [architecture.md](../architecture.md)。

## 5.1 主题文件

主题格式只有一份：`assets/theme/default.toml`。Rust 把它编进程序，实验室（`lab/`）直接读同一个文件。层的顺序：内置默认 → 磁盘上的 default.toml → 桌面风格（`settings.toml` 的 `[look] style`：`warm` 暖白（默认，就是 default.toml 本身）/ `cool` 冷灰 / `dark` 深色，`assets/theme/styles/` 一份一个文件，只写和 default 不同的部分，编进程序；离屏截图可用 `--style <名>`）→ 字体设置层（由 `settings.toml` 的 `[fonts]` 生成的小覆盖，kb-app `themes.rs`，默认设置时为空）→ 用户的 `<vault>/.kb/theme.toml`，同一个深合并规则。旧的七种风格已退役，在 `assets/theme/retired/styles/`，不加载。实际字段以 `assets/theme/default.toml` 为准，下面是最初的示意。

令牌的现行写法（j：面墨线、`[elev.*]` 成对的高度、`[type]` 字距档、`[ease]` 贝塞尔、`oklch()` / `mix()` 颜色、`[palette.*] src` + `[region]` 配方推出的一家区域色、`[palette_alias]` 旧色板名）见 [restyle-v3.md](restyle-v3.md) 第 1 节，下面的示意只说明机制。

和示意相比多了：`[tokens]` 里的字体 token；`[global]` 的 `font_mono`、`texture`（纸面底纹：grid / dots / lines / fiber / noise）、`misregister`（双色印刷的套色错位，只挪底色）；`[pencil]` 的 `grain`（线条颗粒）；节点样式的 `band`（皮肤特征尺寸）、`fill2`、`accent`、`fill_mode`（solid / wash / hatch / dots / grain / none）、`stroke.dash`、`stroke.fade`（线色淡掉的比例，合并样式时乘进颜色透明度）、文字的 `font`；`[edge.<名>] arrow`；`[kind.<名>]` 可以带两级覆盖（盖在皮肤上）。平铺图案（底纹、颗粒、排线、网点）和铅笔哈希两边是同一个算法、同一个 hash32。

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
[state.selected]              # 墨色 1.5 px 选中框，屏上粗细不变；锁住的换淡墨 + 小锁（ui-redesign.md「白板编辑规矩」）
stroke = { color = "$ink", width = 1.5 }
[state.focus]
stroke = { color = "$accent", width = 1.5 }
[state.disabled]
opacity = 0.4

[node.label]                  # 所有节点类型的默认样子，分两级（点级已退出白板，字看不清画纸形，见 space.md）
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

[edge.semantic]               # 三种关系各一段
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

[ui.menu]                     # 自绘控件，字段和节点一样（fill 可以是渐变，可以加 blur 毛玻璃）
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

- **功能（kind）**：内容是什么、能做什么。决定数据格式、内容槽（标题、正文、清单项、图片、来源、公式……）、交互（勾选、展开）、给 AI 的概要。例如 note、concept、question、todo、quote、definition、image、photo（照片）、text（画布上的自由文字）、formula、topic、group、progress。功能写在 `kb-domain` 和组件注册表里。
- **皮肤（skin）**：长什么样。决定装饰（`decor`：`backs band gutter quote-mark numeral wave`；B1 退役了 `say qmark rule-stub rule-tick`，皮肤 `idea` `question` 在 `[skin_alias]` 指回 `card`）、内容槽的顺序（`slots`）和对齐（`align`），以及在两级缩放下的样子。主体永远是标准圆角矩形，圆角超过短边一半就是胶囊或圆，所以没有单独的形状字段。皮肤**全部是主题数据**：`[skin.<名>]`。只有出现一种新装饰图元时，才在 `kb-scene/src/skins/`（和 `lab/archive/old-canvas/skins/`）各加一个文件。
- 内容槽：标题、副标题、正文、清单、图片、来源、公式、数量、`rule`（粗墨横线）、`foot`（页脚，替掉 `tag`；页脚一行排皮肤 `foot` 写的几样，kb-theme `FootPart`）。笔记只有标题和正文，其余的槽从正文 Markdown 里认（`- [ ]` 清单、`$$…$$` 公式、Markdown 图片语法 → 图片、`— ` 来源、`*一行斜体*` 副标题；标题以问号结尾带问号章；数量 = 包含的子节点数），规则在 `kb-scene/src/content.rs`。装饰钩子 area / claims / title_mark 现在都拿得到内容（Info：内容 + 线描图）。折行在场景里按字号估宽度做（`measure.rs`），排版高度两边一致。
- 任何功能都能穿任何皮肤。皮肤声明自己能放哪些内容槽；功能的内容槽放不下时，按皮肤规定的顺序截断，不报错。
- **卡面、边框、标题装饰**（样张 j，B1）不是皮肤，是三组可选的覆盖：`[face.<名>]`（plain 纯白 / tint 淡色底 / sticky 便利贴 / stock 卡纸 / dark 深色）、`[border.<名>]`（none / thin / thick）、`[heading.<名>]`（none / mark 荧光笔，默认 / line 下划线 / tab 页签）。样式（实例覆盖、皮肤、功能都行）里写 `face = "sticky"` 之类选一份，`Theme::resolve` 在那一层先盖上（顺序：标题装饰 → 边框 → 卡面，便利贴因此能去掉荧光笔）。浮条只写这三个名字（`PatchEdit::{Face, Border, Heading}`）。区域色跟框走：卡没选色时取所在框实例覆盖的 `tint`（kb-scene `looks.rs`）；不在区域里的卡取 `[global] tint`。
- 选皮肤也走 5.2 的分层：主题里每个功能有默认皮肤 `[kind.<名>] skin = "..."` → 区域 → 实例（`style` 命令写 `skin`）。样式层：`[node.<级>]` → 皮肤 → 功能 → 区域 → 实例 → 状态。同一个功能在不同区域、不同风格里可以穿不同皮肤。
- 风格（一整份主题）= 一组皮肤加调色、字体、笔触。换风格不改任何功能。

## 5.2b 调色盘（换纸色和皮肤）

- 选中一张或几张卡，选区下方（放不下就上方）出一块小底，跟着相机走；这是给卡换纸色和皮肤的唯一入口。样子是白板浮条，见 [ui-redesign.md](ui-redesign.md)「白板编辑规矩」；卡面三种还是四种待主人定，见 [restyle-v3.md](restyle-v3.md) 第 5 节。
- 上排纸色：纸白（清除），再按主题 `[paint] papers` 的顺序。涂色写实例覆盖 `tint = "<色板>"` 和 `fill = "@soft"`（旧数据里的 `@bg` 读作 `@soft`）：纸取那一家的淡底。已手写别的 `fill` 的只换 `tint`；手写覆盖解析不了的卡不改，状态句说明有几张没改（`kb_theme::PatchEdit`）。
- 下排皮肤小样：第一块"自动"清掉 `skin`，再按 `[paint] skins`；小样按卡片真实画法缩小，按（主题版本、功能、大小）缓存。
- 当前那块下面一道细墨线；选中的几张不一样就不标。点一块，选中的一起改，一次撤销。框和纸叠暂不能涂（框的画法不读实例覆盖）；拖动、框选、拖线时和树状图、聚焦里不出。色板是七个 OKLCH 区域色（加别名，数据不动），不再是六类色板加一档红，见 [restyle-v3.md](restyle-v3.md) 1.6。

小样的纸比块的形状高时，按块的宽高比截短（只截短，不加长）。纸的厚度和纸外缘在小样里保底一个屏幕像素（miniature.rs），白板远看照旧省掉。

## 5.2c 框的皮肤和背景

- 区域样式三种（B1）：`[frame]` 本身是浅槽，`[frame.look.outline]` 只有边线（区域色深一档）、`[frame.look.none]` 只剩名字；退役的 rule / tag / noline 退回 `[frame]`。区域名跟着白板缩放（世界单位，最小 `stack.name_min` 屏幕像素），前面一枚区域实色小签、后面张数。收起的框画成文件夹：页签 + 满版封面照 + 名字和张数 + "– 标题"目录。
- 框的样子 = `[frame]` → 框皮肤 `[frame.look.<名>]`（只写不同的字段，加载时合好）→ 枢纽卡实例覆盖里的 `frame`、`tint`/`fill`、`grain`，由 `Theme::frame_for` 合并，kb-scene `looks.rs` 缓存。
- 默认四种：细线（`[frame]` 本身）、`rule` 粗栏线、`tag` 纸签、`noline` 无线。
- 背景不是皮肤：纸色 = `tint` + `fill = @soft`，纹理 = `grain`，无背景 = `fill = $clear`，三种距离下都只画边线和字。
- 调色盘只选框时出三排；`[paint]` 加了 `frames`、`frame_scale`、`grain`、`pads`。

## 5.3 语义缩放：一个形状，三组参数

> 档位的样子以 [ui-redesign.md](ui-redesign.md)「远看规矩」为准：缩小原样 → 只剩居中标题（屏上至少 12 px，不画淡墨条）→ 区域合成一叠带封面。下面"按屏上大小切档、带回差"的机制不变，阈值换成屏上字号（restyle-v3.md 第 5 节第 5 条）；`[lod] greek / tiny` 的淡墨条不再用。

点、标签、卡片不是三种东西，是同一个圆角矩形在三组参数之间插值。`Style` 里的每个字段（尺寸、圆角、颜色、文字透明度）都能插值，所以点变卡片就是一次数值过渡，在原地发生。

- 规则在 `kb-scene/src/lod.rs`，是纯函数：（屏幕缩放、阈值、上一级）→ 级别（带回差）。级别一变，目标样式就变，过渡由 `kb-motion` 按 `[motion] lod` 的时长做，没有单独的混合比例。
- 尺寸字段 `fixed`（0–1）决定尺寸单位：1 = 屏幕像素（点、标签不随缩放变），0 = 世界单位（卡片）；它本身也插值，所以标签长成卡片是连续的。
- 阈值、过渡时长、缓动全部来自主题。
- 远看的纸形再小一档：短边屏上不到 `[lod] flat`（逻辑像素）的卡只画一块平涂的面，没有影、棱、淡墨条（restyle-v3.md 2.10）；一屏几千张时每张卡一个图元。

## 材质和字的画法（V2，restyle-v3.md 第 2 节）

- **一个面**：`kb-scene/src/sheet.rs` 是唯一的画法，白板的卡、标签级的纸、远看的纸形、纸叠、编辑页的纸和 kb-ui 的控件底（`paint.rs draw_box`）都调它。从下到上：环境影 `shadow2` → 接触影 `shadow`（`Prim::Shadow`，vello 解析式模糊矩形）→ 面 → 棱。四项由样式里的 `elev = "<名>"` 从 `[elev.*]` 整组取（`Theme::resolve`）。
- **棱**：三块同圆角的实心矩形（底沿色、往上收 `width` 的顶沿色、上下各收 `width` 的面色），底沿和顶沿色先叠在面色上算成不透明色；屏上宽不到半像素只画面色那块。**凹槽**：同样的收边法画底沿一线亮，再在槽里裁一块，放一个槽顶外面的模糊矩形，模糊尾巴落进槽里就是内上影。影子按 R2 的规则省：偏移和模糊都不到半像素的层不出。
- **满版照片**：`sheet::photo`（裁到圆角 → `Prim::Image` 铺满居中裁）。编辑页的照片左右各出血 `[ui.page_print] bleed`、圆角 `radius`。
- **字距**：`draw::Text.tracking`（em），kb-render 交给 parley 的 `LetterSpacing`、排版缓存的键带上它；量字的三处都用同一个值：kb-scene `measure.rs` 的估宽每个字加 `tracking` 个字号，kb-ui 的 `Measure::width` 和 kb-text `Measurer::width` 都多一个 `tracking` 参数。字体（自带 + 用户加的）由 `kb_text::fonts::install` 开窗前装一次，画字、量字、编辑页拿到同一批。
- **图标**：`kb-scene/src/doodle.rs` 画干净的墨线（`Prim::Line`，圆头圆角），路径按图标边长放大，线宽是调用方给的屏幕像素（界面图标 `[ui.icon] stroke = $w_ico` × dpr），不随图标大小变。
- **透明度层**：`Prim::Layer { clip, alpha, transform }` / `Unlayer`（vello `push_layer`），给子白板进出的交叉淡化和拖起的整块半透明用。
- 纸纹（`Tile::Paper`）卡和纸都不再铺，渲染器的纹理留给闪卡封纸；`NodeStyle.grain` / 框的 `grain` 只剩调色盘纹理格读，B4b 一起删。

## 按层级显示

只画两层、框和收起的卡、合并连线、纸形，规则见 [space.md](space.md)，怎么接进代码见 [space-build.md](space-build.md)（白板 `kb-scene/src/board.rs`、`space.rs`、`frame.rs`，样子在主题 `[frame]`）。

## 连线和关系（包 P6）

- 三种关系各一段 `[edge.<名>]`：`reference`、`semantic`、`contains`。语义关系先找按关系类型写的一段（`[edge.supports]`、`contradicts`、`depends_on`、`causes`、`example`、`extends`、`uses`……），没有就用 `[edge.semantic]`；新关系类型只加一段主题，不改代码。字段：`color`、`width`、`arrow`（屏幕像素，0 不画）、`dash`（[实, 空]，屏幕像素）、`weight`。七种风格都写了自己的颜色。
- **关系状态**：`[edge.status.<名>]` 盖在类型样式上，字段 `alpha`（颜色透明度乘上它）、`dash`（换成这个虚线）。AI 提议的 `suggested` 画成同类型的淡虚线，七种风格各配一段；被拒绝的 `rejected` 不画；confirmed 不用写。鼠标离建议线 `[edge] hover` 像素以内（不在卡上）时，线的中点出一块小底 `[ui.edge_actions]`，里面确认、拒绝两个图标按钮 `[ui.edge_button]`，点了发 `confirm_relation` / `reject_relation`，Ctrl+Z 可撤销。聊天栏里整理留下的待确认，确认按钮是 `[ui.chat_accept]`：没点时空心描边、强调色的勾（读作"去点"），点过是 `[ui.chat_accept_selected]` 的实心淡底灰勾（"已办"）。命中在 `kb-scene/src/edge_hit.rs`，按钮在 `kb-app/src/edge_bar.rs`。 这条建议有理由（kb-domain `Relation::reason`：evidence 去掉 `from:` 开头的来源记号）时，小底里按钮左边显示这句，字块 `[ui.edge_reason]`（宽 size[0]、最多 title.max_lines 行，写不下末尾 …）。
- **提议的新主题**：整理会话里待确认的 `propose_topic` 在白板当前两层里圈住成员（成员收在收起的框里就圈那个框），淡虚线 `[frame.proposal]`（线、虚线、圆角、`pad` 离成员多远），不填色；框右上角压在边线上两个小字按钮 `[ui.proposal_accept]`（确认，墨色）、`[ui.proposal_decline]`（拒绝，淡）。画在 `kb-scene/src/proposal.rs`，按钮在 `kb-app/src/proposal_bar.rs`；确认 / 拒绝和聊天栏的按钮同走 `ChatPane::resolve`，点哪边另一边同步。
- **连线预算**：屏幕上同时画的连线不超过 `[edge] budget`（默认 150）。排序：和选中、悬停的卡相连 → 已确认的关系先于建议关系 → 两头都已确认 → `weight` 大；同分保持快照顺序，每帧稳定。超出的不画。规则在 `kb-scene/src/budget.rs`。跨框的关系合成一条细的合并线，条数多墨深一点（`[edge.bundle]`），规则见 [space.md](space.md) 规则 4。演示库的笔记全是已确认；默认演示库按 `.kb/demo-version` 判断版本，旧版会重建（用户自己的库不碰）。
- **聚焦**：选中一张卡按 F 或右上角的聚焦按钮。相关的卡（默认一层，可切两层，可按关系筛选）由 `kb-layout` 的 `radial` 布局临时排到它周围：每种关系一个方向，`weight` 大的离中心近；圈外的卡盖状态 `[state.faded]`（淡出、不能点），连线只画这一圈。移动和淡入淡出按 `[motion] focus` 过渡。临时位置只在内存里，不写库；聚焦中点另一张卡接着聚焦，Esc 或返回按钮回上一层，再按聚焦按钮退出，卡片回到原位。聚焦中不能拖动、框选、建卡。
- **聊天草稿框**：Shift+回车换行，框随行数向上长，最多 `[ui.input_draft]` 的 `title.max_lines` 行，再多在框里滚动；行数取 egui 排完版的结果，框高晚一帧跟上。
- **搜索框**：右上角，框的样子取 `[ui.input]`，大小 `[ui.board_bar]`，结果底 `[ui.search_results]`。打字走 egui；结果来自 `search` 命令（混合检索），选一条就选中那张卡、相机移过去（放大到卡片级）。Ctrl+F 把焦点给搜索框。
- **整理布局**：Ctrl+L 用 `force` 布局整理选中的卡所在的区域（没选就是视野中心的区域），选中的卡钉住不动。旧位置是初值，位移有成本；结果作为一次 `batch(move…)` 提交，带着算的时候的版本号，库在这期间被改过就整次作废。间距 `[layout] spacing`。
- **节点状态**：`[status.<名>]` 盖在实例覆盖之后、交互状态之前。`draft` 是虚线框，线色按 `stroke.fade` 淡掉（各风格自配：深墨色的风格淡得多，牛皮纸换成铅笔色），比已确认的框轻、一眼看出"还没定"；卡身和字不淡；`merged`、`superseded` 已预留（淡下去），给以后的自动整理用。
- **走线**：每张卡四个连接点（上下左右四条边的中点）。两张卡在哪个方向上隔得更开，就用那个方向上面对面的一对点；中间走横平竖直的折线，拐角是圆角（`[edge] corner`），拐弯处离终点 `[edge] stub`（都是世界单位，跟着缩放）：同一张卡连出的几条线共用一段主干，到终点前才分岔。规则在 `kb-scene/src/route.rs`，只认矩形（嵌套布局、组件里的连线也用它）；线照旧是铅笔笔触。建议线的悬停命中、按钮位置都按折线算。合并线是直线，端点落在两个框边上。
- **随意连线和批注**（P10 ⑥乙）：卡片级、悬停一张卡时四边中点各出一个小墨点（`[edge] anchor_*`，`kb-scene/src/anchor.rs`）；从点上（只算卡外侧那一半）按下拖到同一个空间里的另一张卡上松手就 `connect`（预览是连接点同色的淡线 `ghost_*`，跨空间、落在框上松手没有动静；树状图、聚焦、手绘时不出点）。双击一条确认的线写批注（建议线只出确认 / 拒绝；包含线不能写批注）：输入框盖在线中点（`kb-app/src/note_edit.rs`，照卡片编辑的做法），回车 / Esc / 点外面保存，写空清掉说明。已有批注画在线中点：桌面色衬底盖住线，上面一行小号宋体（`note_*`，折算到屏幕上小于 `note_min` 不画）。截图：`kb-app --fake --edge-note-shots <目录>`（`shots/p10-6b/`）。
- **树的配色**：中心主题用区域的色板；根的每个直接子节点（分支）按包含关系的顺序轮流取 `[tree] tints` 里的色板，分支下面的卡继承它。`[tree] root` / `branch` / `leaf` 是三种位置各自的差异（默认：中心主题和分支用中间色、后代用浅底），这一层盖在区域覆盖之后、实例覆盖之前（用户给单张卡改的色板仍然生效）。位置在 `kb-scene/src/tree.rs` 的 `Role`。
- **树形摆放（演示库）**：格子步长 `[layout] tree`。标签级和卡片同大（同一张纸，只换上面的字），按世界单位缩放，所以横向步长比最宽的卡宽出留白、竖向步长比最高的卡高，任何缩放下都不相碰。分支正好在它两列卡片的中间，主干从两列之间穿过。
- 截图：连线 `kb-app <库> --shots line <目录>`；各缩放 `kb-app <库> --shots board <目录>`。

## 组件和手绘（包 P5 ②③）

- **组件**：白板上不是笔记的东西（进度、关系白板）。关系白板 `[component.relation_board]`：底和字同进度卡，`scale` 是里面节点（皮肤 `pill`）的缩放，节点多到放不下时节点和间距一起再缩；连线用 `[edge.<关系类型>]`（没有就 `[edge.semantic]`），类型名写在线中间；引用了卡的节点是正式样，只有标签的是草稿样（虚线、淡）；点引用了卡的节点就在全局白板上聚焦那张卡。样子是 `[component.<kind>]`，字段和节点一样（卡片底 `fill`、边 `stroke`、圆角、`padding`、字 `title` / `body` / `tag`、尺寸 `size` 是世界单位）；`[component.<kind>_<状态>]` 盖在上面。画法在 kb-scene `components/`，白板上和聊天里的卡走同一段代码，只是尺寸单位不同（聊天里按逻辑像素）。
- **进度**：标题一行；有明确分母时右上角写"2 / 5"，下面一条进度条（槽 `fill2`、条 `accent`、条高 `band`）和状态词；没有分母就不画条，右上角写状态词，下面写最近一条证据。存在疑问、阻塞用 `$red`，取消整体淡下去。七种风格各配了槽、条和边的颜色。
- **手绘**：画笔、形状辅助、贴纸、AI 画画、工具条，见 [ink.md](ink.md)。

## 5.5 热重载

文件变了 → 解析并校验 → 通过就把新主题（版本号加一）用 ArcSwap 发布，下一帧生效。P1 实现：`kb-theme/src/watch.rs` 每 200 ms 比较一次修改时间（编辑器"写临时文件再改名"也可靠），变了就唤醒主线程重新加载；只有主线程读主题，暂不需要 ArcSwap。校验失败就继续用旧主题，状态栏角落亮一个小标记，细节写日志。界面上不弹说明文字。

## 5.6 调外观的工作方式

负责人说想要的感觉，代理只改 `theme.toml`，程序开着就能看到变化。只有要新增一种**字段**时才动代码：`kb-theme` 加字段，`kb-scene` / `kb-ui` 用它。

## 5.7 动效

- 每个可见元素有一个稳定 key（节点实例 id、控件路径）。每帧算出目标样式，`kb-motion` 把当前值按主题里的过渡推向目标；没有变化的元素不占时间。
- 状态切换（悬停、选中……）、LOD 切换、位置变化、出现消失都是"目标样式变了"，没有单独的动画代码。
- 有动画在跑才持续重绘，静止时不刷新。
- 时长和曲线以 [ui-redesign.md](ui-redesign.md)「材质系统」的三档时长、三条曲线为准（上面 `[motion]` 的旧时长作废，子白板进出 320 + 260，不再是飞进框 420）。
- 系统设置了"减少动态效果"时，所有时长按 0 处理。Windows 读"显示动画"设置（`kb-app/src/os_motion.rs`），每帧读一次，传给白板和各块 kb-ui 状态。

## 8.4 视觉方向

已由 [visual-language.md](visual-language.md) 取代（负责人 2026-11-24：整体黑白线描，可以有色彩）：调色、线宽、圆角、字体、形式和皮肤、封面、界面都以那一份为准。铅笔笔触的参数含义仍是 `[pencil]` 的 `passes`、`jitter`、`width_var`、`overshoot`，种子取元素 id，全为 0 即干净直线；尖角处自动出头，圆角处不出头；新增 `taper`（两端收细）和闭合形状收笔越过起点（几何线和画的线分两组，见 visual-language.md「线」）。
