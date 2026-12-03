# 手绘：画笔、形状、贴纸、AI 画画

白板上的笔迹。主题和铅笔笔触见 [visual.md](visual.md)；命令层见 [commands.md](commands.md)。

## 一条笔迹（kb-domain `stroke.rs`）

一条笔迹 = 画笔名 + 控制点 + 几个可选项，全部是数据：

| 字段 | 意思 |
|---|---|
| `tool` | 画笔名，对应主题 `[brush.<名>]`（旧库里的 `pen`、`highlighter` 照样读） |
| `points` | `[x, y, 压力]`，所在空间（`parent` 指的框，空 = 根空间）的局部坐标，已平滑、拟合 |
| `color` | 色板名（`coral`、`sky`……取它的 `line`，换调色板跟着变）或 `#rrggbb`（调色板的明度档、自选色），不写就用画笔自己的颜色 |
| `size` / `alpha` | 粗细（画笔配方 `width` 的倍数）、透明度（乘配方 `alpha`）；不写 = 1。画下时定死 |
| `arrow` | 末端画箭头（箭头顺着最后一段的方向） |
| `label` | 手写字（`font_hand`），写在末端旁边 |
| `deco` | 贴纸名，对应主题 `[deco.<名>]`；这时 `points` 只有两点：贴纸的横轴从第一点到第二点（长度就是大小，方向就是旋转） |
| `members` / `anchor` / `fit` | 跟着卡走。`fit = false`：anchor 是成员中心的外接框，圈保持和卡的空隙（手画的圈）。`fit = true`：anchor 是成员卡片矩形的并，按"九宫格"映射：落在框里的部分跟着框伸缩，框外的部分保持到最近一条边的距离（框、下划线、角上的贴纸、卡和卡之间的箭头都对） |
| `page` | 画在编辑页上：笔记 id + 挂点（字 / 页边 / 页顶）+ `home`，points 相对挂点（kb-domain `page_anchor.rs`，见 editor.md「在页上画」）；这时 `region` 是 Id(0)、不进白板空间；白板卡上按卡宽缩着画（editor.md「在页上画」） |

一条笔迹一次 `Change::Stroke`，撤销、日志、橡皮擦都和手画的一样。

## 画笔是主题数据（`[brush.<名>]`）

加一种画笔 = 主题里加一段，不改代码。字段：`color`、`width`（世界单位）、`alpha`、`pressure`（压感对粗细 0–1）、`passes`（叠几遍）、`spread`（后几遍错开多少屏幕像素）、`fade`（每遍透明度倍数）、`jitter`（沿法线抖动，屏幕像素）、`width_var`（粗细起伏）、`grain`（颗粒 0–1）、`dash`（[实, 空]，世界单位）、`cap`（`round` / `flat`）、`under`（压在别的笔迹下面，荧光笔、水彩）。没有图标字段：工具条上每种画笔画的是它自己的配方画出的一小段样条（`pencil.rs` 的 `sample`：一条固定的平缓 S 形，走和手画同一个 `brush`），加画笔不用画图标。

一份配方变成图元只在 kb-scene `pencil.rs`（`brush`）：每遍一条带子，干净时是实心多边形，有颗粒时铺 `Grain`。卡片边框用的铅笔笔触（`[pencil]`）不变。

默认一套：`pen` 细笔、`pencil` 铅笔、`marker` 马克笔、`highlighter` 荧光笔、`watercolor` 水彩、`crayon` 蜡笔、`dashed` 虚线。颜色都写 token（`$ink`、`$mark`、`$wash`）或色板，换调色板跟着变。按[视觉语言](visual-language.md)：线都是墨色，钢笔、铅笔、马克笔、虚线干净（铅笔和 `[pencil]` 一样一遍、轻抖动），只有蜡笔、水彩带一点纹理；颜色只在荧光笔和水彩的平涂里。画笔、色板的名单不在主题里：写在 `assets/draw.toml`（kb-theme 和 kb-command 共读，唯一来源；AI 的 draw 命令枚举和工具条共用），主题加载时核对每个名字都有 `[brush.名]` / `[palette.名]`；工具条的顺序就是名单顺序，颜色前面加 `ink`（画笔自己的颜色），后面是七个区域色的名字（coral sun lime green teal sky violet；draw 命令另外收 `#rrggbb`，名字在命令里核对）（色名和色值见 [ui-redesign.md](ui-redesign.md)「材质系统」，换色板的施工见 [restyle-v3.md](restyle-v3.md) 1.6）：名单写的是色名不是色值，所以和色板是同一份、不会各走各的。贴纸名单和顺序写在 `assets/draw.toml` 的 `decos`（和画笔、色板同一份，AI 的 draw 命令枚举、工具条、加载时核对 `[deco.名]` 共用）；每种贴纸的大小、默认贴在卡的哪里、斜多少写在同文件 `[sticker]`（默认）和 `[sticker.名]`（只写不同的）。

## 好画（kb-scene `ink/snap.rs`）

- **形状辅助**：抬笔后认形状：差不多直 → 直线；直线末尾折回一个小钩 → 箭头；首尾相接、有四个拐角 → 矩形；首尾相接、圆滑 → 椭圆，长短轴差不多就是圆。认出来就换成标准形状的控制点（几何准确，手绘感只来自画笔的笔触），认不出就保留原样。阈值是 `[stroke] snap`（偏离占对角线的比例）。
- **按住拉直**：画的时候停住不动 `[stroke] hold` 秒，这一笔变成从起点到当前点的直线，继续拖就是橡皮筋。
- **压感**：触笔有压力就用，鼠标是 1；平滑和拟合照旧（`ink/fit.rs`）。
- 标准形状的点由 kb-domain `shape.rs` 生成（直线、箭头、矩形、椭圆），命令层和白板共用。

## 贴纸是矢量配方（`[deco.<名>]`）

`lines`：开口折线；`fills`：闭合形状（铺 `fill`，`outline` 为真时再描一遍边）。坐标在单位框里：x 从 0 到 1 是贴纸的横轴，y 从 -0.5 到 0.5（再乘 `aspect` 是实际高宽比）。用 `brush` 指定的画笔画，所以和手画的笔迹一个味道。墨线描边，颜色只平涂在 `fills` 里（`palette` 或选的色板的中间色）；只有线的贴纸（勾、箭头、回形针、印章）是墨线，选了颜色才用色板的线色。`shapes`：平涂的色块（纸胶带的底和花纹、图钉头、夹子铁皮、邮票齿边），每块 `color`（`@soft` / `@solid` / `@line` 取色板那一档，用户选的颜色优先、没选取贴纸的 `palette`；或 `$face` / `$ink` / `$shade` 写定色）、`alpha`、`rings`（闭合多边形）、`dots`（圆 `[x, y, 半径]`），画在 `fills` 之后、`lines` 之前，不描边。默认：sparkle、star、heart、leaf、check、hand_arrow、flower、sun、cloud、bulb、bubble、flag、ribbon、ticket、arrow_sticker、washi（素色 / dots / stripes / grid）、tape、pin、clip、binder、postage、postmark、stamp。贴纸小纸按 `[stroke] deco_cols` 折行，每格画贴纸本身（带当前颜色），细长的（`aspect` < `deco_slant`）斜着放。选贴纸工具时小纸自动弹开；挑一枚小纸就收起，在白板上点一下贴一张，贴完回到选取（同新建白板）；还没挑时点白板只收起小纸、不贴。

## AI 画画（命令 `draw`）

`draw` 的 schema 在 `kb-command/src/commands/draw.rs`，自动成为 AI 工具、MCP 工具和 CLI。`shape` 选一种：

- `underline` / `circle` / `box`：画在 `target`（卡片 id 或标题）上，`fit` 笔迹，卡动了跟着走。
- `arrow`：`from` → `to`（卡或 `[x, y]`），可带 `note` 手写字；连卡时两头停在卡边外。
- `sticker`：`name`（贴纸名，枚举取自 draw.toml `decos`）贴在 `target` 的某个角或上沿正中（`at`：`top_left` / `top_right` / `bottom_left` / `bottom_right` / `top`），或 `[x, y]`；不写 `at` 时按贴纸自己的默认——纸胶带、图钉、夹子在上沿正中，其余右上角。
- `line` / `rect` / `ellipse`：标准形状，`points` 给两点（起止或对角）。
- `path`：自由笔迹，`points` 是一串 `[x, y]`，命令里平滑。

都可以带 `brush`、`color`。手画落库也走 `draw`（`shape` 不写，直接给 `tool`、`points`）。没有卡片尺寸时，命令按一个标称卡片大小算框，画的时候九宫格映射到卡的真实矩形，所以边距总是对的。系统提示只有一句：用来强调、连线、批注，克制着用。

## 工具条

白板底部居中一条浮起的纸（kb-app `toolbar.rs`，位置只在 `layers.rs` `toolbar`；`[ui.toolbar]` 纸 + s-float、圆角 m，`[ui.toolbar_tool]` / `[ui.toolbar_glyph]` 钮）：选取 · 卡片 · 画笔 · 文字 · 白板 · 收集盒 ｜ 撤销 · ⋯，只有图标、指针停 `[motion] tag_delay` 后钮上方出名字签（kb-ui `hover_tag`，名字在 `[toolbar] tags`），按下就收。收集盒钮默认在条上（主人 2026-12-03：太重要），点了叫出 / 收起托盘（同 I；顶部导航是整页，这里是托盘），它和别的工具一样可收进"⋯"；条上没有任何数字；只有正拖着白板卡片时条左上角外沿才出一枚安静的小胶囊（`[ui.toolbar_badge]`，不带数）当落点，松在上面收回收集盒。条上放哪些工具、什么顺序是用户的摆法（kb-app `toolbar_set.rs`：工具名单 `ENTRIES` 只此一份，条、"⋯"菜单、备选架都从它出；选取和"⋯"固定；存设置 `[toolbar] bar`，没写 = 选取 卡片 画笔 文字 白板 收集盒 ｜ 撤销 ⋯，不认识的名字忽略），"⋯"菜单列没上条的工具再加「自定义」。自定义：点「自定义」进编辑态，条尾变成「恢复默认」「完成」（图标 + 悬停名，名字 `[toolbar] tags` 的 `reset` `done` `custom`），条上方多一张备选架放没上条的；点条上的钮收回"⋯"，点备选架里的上条（放条尾），拖条上的钮换位；点完成、Esc、点条外都收起；每一步立刻存设置，随时可逆。竖线画在最后一串字形钮（撤销、"⋯"）前面。选取是当前工具时箭头涂黄（`[ui.toolbar_tint]`，图标的 tint 层）；画笔按钮画的是当前画笔的样条（带当前颜色、粗细、透明度）；文字、卡片是"放一个"的工具：点钮拿在手里（钮垫底，指针在白板上变十字），在白板上点一下（没拖，拖仍是平移）才在那里建；建完回到选取，Esc 或点选取放下。点在卡上只选中卡，点在空白或展开的框里才建，建进那个框。已拿着卡片时再点卡片钮，弹出卡面缩略图面板（同浮条的卡面选项，名单 `[float_bar] faces`，名字 `[toolbar] faces`，第一项「默认」），选了卡面工具仍拿着，用于之后的新卡。快捷键 N 不受影响，仍直接建在光标处；双击空白（卡片级缩放）同样建卡、落在双击处，建法同 N（kb-app `interact.rs` `Action::New` → `create_at`），远看（标签级）双击区域空地仍是飞过去。钮上卡片图标的淡彩垫这种卡面的底色；新建时近看镜头不动，远看平滑飞到卡片级对准新卡（同进框那段飞）。白板：有选中的卡 / 框就把它们收进一个新框（一次撤销），没选中就在点的地方建一块空白框，新框直接进改名；附件（移进"⋯"）开系统选文件框、选完照拖进来的文件放上白板（kb-app `image_pick.rs`，和沉浸新纸的图片钮共用），撤销同 Ctrl+Z。"⋯"点开一张小菜单（样子同右键菜单）：橡皮擦、贴纸、套索、表格、传送门、附件（传送门、附件是一次性的事，点了就做），其中之一是当前工具时"⋯"垫底。画笔、贴纸、橡皮擦已选中时再点一次（"⋯"里再选一次），上方弹出一张浮起的小纸（kb-app `ink_pop.rs`，`[ui.ink_pop]`：纸 + s-float、圆角 m、连续曲率角）。条上方隔一层签高是一行"区域名 · n 张"（白板露出来那块的正中落在哪块展开的区域，`[ui.toolbar_note]`）；远看、小纸或菜单开着时这两行不出。只在白板上：沉浸编辑页的笔条是 kb-app `page_pen.rs`（同一张小纸、同一份画笔设置，见 editor.md「在页上画」）。

- **画笔**：一排画笔样条（当前的下一条短墨线，`[ui.ink_pick_selected] mark`）；当前颜色一格 + 粗细滑杆；透明度滑杆；收藏的笔一排（`[ui.ink_fav]`，用那支笔自己的画笔、颜色、粗细、透明度画样条，和当前笔一样时拿起来）+ "＋"（满 `[stroke] favorites` 支就灰掉），右键一支删掉（Windows 上触笔长按就是右键）。
- **调色板**（kb-ui `widgets/palette.rs`，通用，B4b 的浮条选色也用）：点颜色格就地展开。第一排是画笔自己的颜色 + `assets/draw.toml` 色板名单各色板的线色（存色板名）；下面每个 `[stroke] shades` 一排，墨那一列从 `[stroke] neutral` 出发、其余从色板实色，各走一步区域色配方（`Recipe::apply`），存 `#rrggbb`；再下面最近用过的颜色（最多 `[stroke] recent` 个）；最后是自选色：饱和度 / 明度方块 + 色相带（HSV）。
- **滑杆**：kb-ui `widgets/slider.rs`（浅凹槽 + 左边一段墨 + 纸头，`[ui.slider*]`）。范围在主题 `[stroke] size_range / alpha_range / eraser_range`；粗细、透明度按画笔各记一份，只管之后的新笔迹。
- **贴纸**：一格格贴纸（每排 `deco_cols` 个，多了折行，每格是真贴纸）+ 当前颜色一格（同样展开调色板）。贴纸工具：在白板上拖一下，从按下处到松手处就是贴纸的横轴；只点一下用 `[stroke] deco_size`。
- **橡皮擦**：一条大小滑杆（擦到的半径，屏幕逻辑像素）。
- **存哪**：用户调过的都在设置 `[pen]`（kb-app `pen.rs` 读写，写走命令线程 `Request::Pen`，只改那一项）：`size = { 画笔 = 倍数 }`、`opacity = { 画笔 = 倍数 }`、`eraser`、`favorites = [{ brush, color, size, opacity }]`、`recent = ["#rrggbb"]`。滑杆松手才写盘。主题只给默认数和范围；没存过的 = 1、1、`[stroke.eraser] width`。

## 其余

- 采样和拟合（`ink/fit.rs`）：拖动时相邻点至少隔 `[stroke] sample` 屏幕像素；抬笔后每点和前后各 `smooth` 个点取平均，再按 `tolerance` 用 Ramer–Douglas–Peucker 去点；画的时候 Catmull-Rom 按屏幕长度细分。笔迹切成线段建 R 树（`ink/index.rs`），橡皮擦和视野剔除都查它。
- 手画的圈（`ink/follow.rs`）：首尾距离不超过外接框对角线的 `[stroke] close` 倍就算圈，中心落在圈里的卡记成成员。
- `[stroke.eraser]` 的 `width` 是擦到的默认半径（屏幕像素，用户拖过橡皮擦滑杆就用设置 `[pen] eraser`），擦过还没松手的笔迹透明度乘它 `color` 的透明度；`[stroke.lasso]` 是套索的虚线。
- **套索圈笔迹、存为图片**：套索松手时除了中心落在圈里的卡，还圈笔迹：一条笔迹落在圈里的点占全部点的 `[stroke] lasso_cover`（0.5）以上才算（kb-app `sketch.rs`；点按它此刻在白板上的位置算，跟着卡的、框里的都对；只有看得见的空间里的笔迹）。圈中的笔迹记在 `Selection`（`selection.rs`，只跟着套索那一次选择，换了选择、Esc、点空白都清）。圈中至少一条笔迹时，笔迹上方（圈中了卡、卡的浮条占着上方时放笔迹下面）出一条只有一颗钮的小浮条（kb-app `stroke_bar.rs`，纸和钮同浮条，图标 `save_image`，悬停名 `[toolbar] tags` 的 `save_image`「存为图片」）。点它开系统存文件框（默认名「Sprout 涂鸦 日期 时间.png」），选完把**只有圈中笔迹**（圈中的卡不进图）画成 PNG：透明底，大小贴着笔迹外框（含笔宽、箭头、手写字、贴纸的外扩）再留 `[stroke] export_pad` 的透明边，缩放 = 白板此刻的缩放和 dpr 再乘 `[stroke] export_scale`（2；dpr 一起乘，抖动、颗粒这些按屏幕像素算的东西也跟着放大，成图就是白板上那一眼的放大），一边超过 `[stroke] export_max` 就按比例缩小倍数。画法就是白板上那一条（kb-scene `ink/export.rs` 用 `paint::stroke` 换一个视口，荧光笔、水彩先画），所以和屏上一样。点钮那一刻绘制清单就定死；画和写盘在存文件框的同一条后台线程上（kb-app `stroke_save.rs`，用 `image_pick::Pick`），离屏渲染读回走 kb-render `capture.rs`（自己起无窗口设备，不借窗口的设备、不依赖 shots 特性，发布版也能用），界面线程不等；结果走全局状态条：「已存为图片」或「存为图片失败：原因」，关掉存文件框没有话。编辑页（沉浸页、聚焦看）没有套索，所以只有白板有这颗钮。
- **选中的笔迹有光晕**：圈中的笔迹在白板上垫一圈贴着笔画的柔光（`[stroke] halo`：色同卡片选中光晕、笔画外每边 `reach`、分 `layers` 层由淡到浓叠出柔边；kb-scene `ink/paint.rs` `halo`，由 `Layer::frame` 在笔迹之前铺，没选中笔迹时整段不跑）。只在白板，`ink/export.rs` 不调它，导出的 PNG 没有；贴纸不画。
- 截图：`kb-app <库> --shots ink <目录>`（图在 `ink/brush/`）；工具条和它的小纸、菜单、自定义编辑态（`edit` `edit-custom` `custom`）、拖卡落点（`drag`）：`--shots toolbar`（`toolbar/`）；圈中笔迹后的「存为图片」条：`--shots float` 的 `*-stroke-bar`（kb-app `stroke_bar_shots.rs`）。
