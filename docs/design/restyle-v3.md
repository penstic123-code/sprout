# 施工方案：把样张 j 搬进程序

样张定稿（`lab/v3.html` 的 j 版，提交 713fd59）。规矩和数只有一份：[ui-redesign.md](ui-redesign.md)；令牌在 `lab/material.css` 的 `body.vj` 段，各屏的数在 `lab/v3-*.js` 的表里（ED、SH / RD、ME、FC、PL / MX）。样张的代码只作参照，程序按自己的规矩重写：一个文件一件事，规矩和画法分开，颜色、尺寸、时长都是 `assets/theme/*.toml` 里的数据，kb-scene / kb-ui 里不写字面量，插值只在 kb-motion。

本页只写怎么搬：令牌进哪个主题段、渲染要补什么、字体、拆包、和旧设计冲突的地方。包的先后和状态只记在 [roadmap.md](../roadmap.md)。

主人 2026-11-26 定稿（样张提交 b6f1fc1 起）：冷灰换暖白、区域换成浅槽、卡要连续曲率角（V4，见 1.12、2.10）；白板编辑改成两级浮条 + 聚焦看（B4a–c）；闪卡首页文件夹、揭开默认翻面（P12b / c）。下文旧段落里和这几条冲突的，以这几处为准。

**取代了什么**（下文"新 `x`"是要新建的模块，不带扩展名）：

- [restyle-build.md](restyle-build.md) 的第 1、2、4 节（纸面编辑风格的 token、卡片构图、连线、风格文件）和 [visual-language.md](visual-language.md) 的样子（暖纸、宋体、手写标题、每屏一处红、纸纹、歪斜）都作废，以本页和 ui-redesign.md 为准。restyle-build.md 第 5 节的字体设置机制（R6 已合）照用。
- [visual.md](visual.md) 讲的机制（主题文件、分层覆盖、功能和皮肤分开、语义缩放、热重载）照用，只换数和档位。
- 主人 2026-11-25 说过布局以后可能大改：每页摆在屏上哪儿只有一个小函数，数在主题里，不抠细节。里子（数据、命令、排版、命中、状态）先做好。

## 1. 令牌进主题

原则：样张里一个令牌 = 主题里一个值。`[tokens]` 整段按 j 重写；各段只引令牌。kb-theme 加的新类型在第 1.8 节一次列齐，由 V1 一个包加完。

### 1.1 面、墨、线

| 样张 | 主题 `[tokens]` | 类型 |
|---|---|---|
| `--page` 桌面 | `desk` | `Rgba` |
| `--tray` | `tray` | `Rgba` |
| `--inset` | `inset` | `Rgba` |
| `--panel-j` | `panel` | `Rgba` |
| `--face` 纸 | `face`（取代 `card`） | `Rgba` |
| `--hover` | `hover = "mix($face, $clear, 0.45)"` | `Rgba` |
| `--ink` / `--ink-2` / `--ink-3` | `ink` / `ink2` / `ink3` | `Rgba` |
| `--ink-4`（墨 34%） | `ink4` | `Rgba` |
| `--ink-sticky` | `ink_sticky` | `Rgba` |
| `--focus`（墨 50%） | `focus` | `Rgba` |
| `--hair-c` / `--track` | `hair` / `track` | `Rgba` |
| 影色（V1 搬的是冷黑 (28,36,48)，定稿换暖 (40,33,26)，见 1.12） | `shade` | `Rgba`（影子各层只写透明度，颜色引它） |
| `--sink` 浅槽底（定稿新加，见 1.12） | `sink` | `Rgba` |

- `mix(a, b, t)` 是主题值的新写法：在 oklab 里把 a 往 b 走 t，**主题加载时算成一个颜色**，画的人只拿结果。所以不算"kb-motion 以外的插值"。
- 删掉的旧 token：`card`、`thick`、`ring`、`grain`、`red`、`red_soft`、`print`。用到它们的段由 V1 换掉（`grain` 只留给闪卡封纸，见 1.6）。

### 1.2 影、棱、高度

| 样张 | 主题 | 类型 |
|---|---|---|
| `--e1-lite` / `--e1` / `--e2` | `[tokens]` 里六个影子表：`sh_e1l_near` `sh_e1l_far` `sh_e1_near` `sh_e1_far` `sh_e2_near` `sh_e2_far`（接触影 + 环境影各一层，`blur` `dy` `spread` `color`） | `ShadowStyle`（已有，`spread` 已有） |
| `--edge`（顶白 1px + 底墨 12% 1px，都在面里面） | `bevel = { top = "#FFF", bottom = "<shade 12%>", width = 1 }` | 新 `BevelStyle` |
| `--edge-ink` | `bevel_ink` | `BevelStyle` |
| `--well`（内上影 + 内底一线白 60%；分段槽、拨钮槽。区域和坐标面改用 `--sink-sh`，见 1.12） | `well = { shadow = { blur = 2, dy = 1, color = … }, bottom = "#FFFFFF99", width = 1 }` | 新 `WellStyle` |
| `--s-ctl` / `--s-card` / `--s-float` / `--s-press` / `--s-ink` | 新段 `[elev.ctl]` `[elev.card]` `[elev.float]` `[elev.press]` `[elev.ink]` `[elev.well]` `[elev.flat]`，每段写 `bevel`、`shadow`、`shadow2`、`well` 四项 | 新 `Elev`；`NodeStyle` 加 `elev: Name` |

- `NodeStyle` 加 `bevel: BevelStyle`、`well: WellStyle` 两个字段，和已有的 `shadow` / `shadow2` 一起就是一个面的全部。`elev = "card"` 像 `skin` / `tint` 一样是"选哪一个"：`Theme::resolve` 先按名字把 `[elev.card]` 的四项盖上去，最终样式里不留名字。所以悬停 `[ui.state.hover] elev = "card"`、按下 `elev = "press"`，四项照常插值。
- 屏里只用成对的高度，不直接引 `sh_e*`：这条写进 `scripts/check-theme.ps1`（`[elev.*]` 以外的段引 `$sh_e` 就红）。
- 旧的 `sh_thick` `sh_contact` `sh_ambient` `sh_lift` `sh_float` `sh_page` `sh_print*` 和 `NodeStyle.thick`、`grain*`、`tilt`、`mark` 删掉（j 的纸不歪、没有厚度切口、没有纸纹、选中不用裁切线）。

### 1.3 圆角、间距、线宽

| 样张 | 主题 `[tokens]` |
|---|---|
| `--r-s` 6 · `--r-ctl` 10 · `--r-m` 12 · `--r-card` 16 · `--r-l` 20 · `--r-pill` | `r_s` `r_ctl` `r_m` `r_card` `r_l` `r_pill = 999` |
| 间距 2 一格、只用偶数 | 只列用到的偶数阶：`s2 s4 s6 s8 s10 s12 s14 s16 s18 s20 s24 s28 s32 s48 s64`（名字就是像素数，读起来不用查表） |
| `--ico-w` 1.4 · `--ico-w-tick` 1.8 | `w_ico` `w_ico_tick`（屏上逻辑像素，见 2.6） |
| 选中框 1.5、区域边线 1.5、远看连线 1.3 / 1.6 | `w_sel` `w_line` `w_link` `w_link_far` |

- 偶数格写进 `check-theme.ps1`：`[ui.*]` 段里的尺寸只许引 `$s*` 或偶数。白板上的世界单位同样用偶数。

### 1.4 字

| 样张 | 主题 | 类型 |
|---|---|---|
| 字体只有一种（Lab Kai） | `font_ui = "'PB Kai', 'Microsoft YaHei UI', sans-serif"`；`font_title` `font_body` `font_text` 都引它；`font_mono` 不变 | `Font` |
| 字重只有 400 / 500 | `w_regular = 400` `w_medium = 500`；`check-theme.ps1` 查 `weight` 只许这两个 | `f32` |
| 字阶（j 的 `--t-*`） | `[tokens]` 一档一个：`t_ui_s 11` `t_meta 11.5` `t_btn 13` `t_body 14` `t_sub 14.5` `t_title 19` `t_region 21` `t_page 26` `t_num 64`；各屏表里的别的字号（17、22、30…）照写进各自的段，引 `$t_*` 能引的就引 | `f32` |
| 字距四档 `--tr-s/m/l/xl` + `--tr-tight` | 新段 `[type] tracking = [[14, 0.06], [17, 0.08], [25, 0.04], [999, 0]]`（字号上限, em）、`tight = 0.02` | 新 `TypeRule`，`TextStyle` 加 `tracking: f32`（em） |
| 等宽数字 | 不用做：霞鹜文楷 0–9 本来就等宽（每个数字 600 单位，2026-11-25 用 fontTools 量过）；V3 换字体后再量一次，写进 `fonts.rs` 的说明 | — |

- **字距按字号取档是一条规矩**，放 kb-theme 一个函数 `type_rule::tracking(size)`，在合样式时算进 `TextStyle.tracking`，不是每帧算。`TextStyle.tracking` 不为 0 时就是手写的例外（书页 0、周历事件块 `$tr_tight`）。白板上的字按设计字号（缩放 1 时）取档，em 跟着缩放走。
- 现有 `LabelStyle.tracking`（屏幕像素）没有人读，V1 删掉，地名也走 `TextStyle.tracking`。

### 1.5 动

| 样张 | 主题 `[motion]` | 类型 |
|---|---|---|
| `--d-1` .12 · `--d-2` .18 · `--d-3` .24 | `press = { ms = 120, ease = "std" }`、`hover = { ms = 180, … }`、`panel = { ms = 240, … }`；`default` 改成 `hover` | `Transition`（已有） |
| `--ease` (.2,.8,.2,1) · `--ease-in` (.4,0,1,1) · `--ease-spring` (.3,1.3,.5,1) | 新段 `[ease] std = [0.2, 0.8, 0.2, 1]`、`exit = [0.4, 0, 1, 1]`、`spring = [0.3, 1.3, 0.5, 1]` | `Ease` 加 `Bezier([f32; 4])`，名字在加载时换成控制点；kb-motion `ease.rs` 解三次贝塞尔（牛顿迭代几步，纯函数） |
| 各屏有名字的动画（飞走、撕纸、翻面、子白板…） | 各屏的段里一项一行，例如 `[motion] subboard_fly = { ms = 320, ease = "std" }` | `Transition` |
| 系统要求少动画 | 已有 kb-app `os_motion.rs`，照接 | — |

- 旧的 `out_cubic` `out_quad` `in_out_cubic` 留着（相机等现有过渡还在用），新写的段只用 `[ease]` 里的三条。

### 1.6 区域色：一个色源，一个函数

样张：七个 OKLCH 源色，每个推出一家四个。程序里同样只有一个色源和一个推导函数。

```toml
# 区域色：只写源色（OKLCH）。别的颜色都由 [region] 的配方推出来，一处都不手写。
[palette.coral]  src = "oklch(0.76 0.13 35)"
[palette.sun]    src = "oklch(0.86 0.15 88)"
[palette.lime]   src = "oklch(0.86 0.16 122)"
[palette.green]  src = "oklch(0.76 0.14 150)"
[palette.teal]   src = "oklch(0.76 0.11 180)"
[palette.sky]    src = "oklch(0.76 0.11 235)"
[palette.violet] src = "oklch(0.72 0.13 295)"

# 一家：每个配方 = 从源色出发的一步（换明度彩度，或往别的颜色里淡，或只降透明度）。
[region]
soft  = { into = "$face", t = 0.16 }      # 淡底：小签、挂靠提示
line  = { l = 0.55 }                      # 深一档：线图、空心框、淡底上的字（同色相同彩度）
tray  = { l = 0.90, c = 0.012 }           # 区域托盘：各区域一样深，只差色相
mark  = { alpha = 0.35 }                  # 卡标题荧光笔
tint  = { into = "$face", t = 0.16 }      # 卡面"淡色底"（ED 表：卡面 84% + 柔和色）
goal  = { into = "$face", t = 0.18 }      # 日程：挂到目标时中期块的底
event = { into = "$face", t = 0.07 }      # 周历事件块的底
```

- kb-theme 新文件 `region`，只有一个函数 `derive(src, recipes, tokens) -> Family`：主题加载时给每个色板算好一家（`solid` + 配方里每一项），存进色板。颜色引用 `@solid` `@soft` `@line` `@tray` `@mark` `@tint` …，取当前区域那一家；`Slot` 从固定的 `Bg / Line / Mid` 改成配方名（`Name`）。加一种用法 = 加一行配方，不改代码。
- **取色只有一条规则**：区域色 = `Theme::region_solid(区域样式)`；视图行带区域样式文本，kb-scene 画时取色，不另存色。目标的颜色是另一条（kb-command `goal_colors`，设置 `[view] goal_colors`，没写颜色的顶层目标按 id 取）。
- `Rgba::parse` 认 `oklch(l c h)` 和 `mix(a, b, t)` 两种写法（换算公式照 CSS Color 4，放 `color.rs`）；超出 sRGB 的按 CSS 的做法压彩度。
- 便签：`sticky = "$palette.sun"`（实色）、`sticky_pink = "mix(<coral>, $face, 0.6)"`（珊瑚 40% 进纸色）；写在 `[tokens]`，用的是同一个 `mix`。
- **旧名字**：白板数据（实例覆盖的 `tint`）里存的是旧色板名，不改数据，加 `[palette_alias]`：`fog → sky`、`sage → green`、`clay → coral`、`lilac → violet`、`oat → sun`、`rose → coral`、`red → coral`。样张数据里的 `--lav` `--mint` `--butter` 同理（`lav → violet`、`mint → green`、`butter → sun`）。旧的 `bg` / `line` / `mid` 三格不再存在：面色写 `@soft`，`@line` 不变。
- 画笔墨色（`assets/draw.toml` 色板名单）和调色盘都从这七个源色取（样张设置页的 INKS = 墨 + 七色），见冲突第 13 条。
- 闪卡封纸（`#EBE6DE`、纹理 0.10、齿孔）不进通用令牌，放 `[recall.seal]`，P12c 用。阅读的朱红 `#D4472A` 放 `[reader.mark]`。这两处是全应用仅有的不从区域色来的颜色。

### 1.7 控件状态

已有机制正好对上：kb-ui 每个部件是一份 `NodeStyle`，状态叠 `[ui.state.hover]` `[ui.state.press]` `[ui.state.focus]` `[ui.state.selected]` `[ui.state.disabled]`。j 的状态写成：

- hover：`elev = "card"`，字色 `$ink`；平放的行和图标钮另有 `[ui.state.hover_flat]`：只垫 `$hover`。
- press：`elev = "press"`、`lift = -1`、`scale = 0.97`，过渡取 `[motion] press`。
- focus：新字段 `NodeStyle.ring: StrokeStyle` + `ring_gap`（2px 墨 50%，离 2px），只键盘焦点出。
- 墨色实心钮：部件 `elev = "ink"`，按下 `[ui.state.press_ink]` 只剩棱。

### 1.8 kb-theme 新类型一览（V1 一次加齐）

`BevelStyle { top, bottom, width }`、`WellStyle { shadow, bottom, width }`、`Elev`（四项）、`NodeStyle.{bevel, well, elev, ring, ring_gap}`、`TextStyle.tracking`、`Ease::Bezier`、`TypeRule`、`Family` + `region::derive`、`Rgba::parse` 的 `oklch()` / `mix()`、`[palette_alias]`。删：`NodeStyle.{thick, grain, grain_size, grain_max, tilt, mark}`、`LabelStyle.tracking`。

### 1.9 V1 落地时和上面不同的地方（2026-11-26）

- **配方的 `t` 和 `mix()` 同一个意思**：`into + t` = 在 oklab 里从源色往 into 走 t。所以"源色 16% 进纸色"写 `soft = { into = "$face", t = 0.84 }`（tint 0.84、goal 0.82、event 0.93）。上面 1.6 的代码块是旧写法，以 `default.toml` 为准。
- 换算公式放 kb-theme 新文件 `crates/kb-theme/src/oklab.rs`（sRGB ↔ OKLab / OKLCH，CSS Color 4 色域映射），`color.rs` 只管写法；`mix()` 是 `Rgba::mix` 一个函数，区域推导也用它。
- `$palette.<名>` 可以在 `[tokens]` 里引源色（加载时把源色当 token 塞进去），便签色就这样写。
- 区域色名和 `@soft` 之类写法放在 `load.rs` 的 `expand`（主题文件和实例覆盖都过这一处），不在 `ColorRef` 反序列化里（那里拿不到 token）。旧色板名在加载时复制成别名条目，读的人不认别名。
- 字距例外是 token `tr_tight`（各段要能引），`[type]` 只有 `tracking`。没写 tracking 的字在 `Theme::resolve` 按最终字号取档；`[frame]` 的 label / count（`text_style` 整段读）还没走这条，留给 V2。
- 新规矩写进现有的 `scripts/check-look.ps1`（V11 偶数格、V12 只引成对高度、V13 字重两档、V14 `oklch(` 只在 `[palette.*]`），没有另开 `check-theme.ps1`；`check-shots.ps1` 的红色两条（V9a、V9d）删了。现在没有风格文件（都在 `retired/`），"三份风格文件跟着改名"不用做。
- **没删的字段**：`NodeStyle.{thick, grain, grain_size, grain_max, tilt, mark}` 当时还在，后来 V2、B4a、B4b 陆续删完，`grain` 最后在 cleanup10 删（连同 `Frame.grain` 和主题里的 `grain` 键）。`LabelStyle.tracking` 删了。
- **旧 token 留了一段"旧名（过渡）"**（`[tokens]` 末尾）：别的段还在引的 `font_title` `font_serif` `font_body` `font_hand` `font_text`（都指 `font_ui`）、`red`（→ 墨）、`ring` `print` `grain`、旧影子名（指到 e1 / e2 各层）、`r_paper` `r_ui` `w_hair` `w_rule` `t_lead` `t_display` `t_numeral` `u_*` `lh_*` `o_*`。各段的包换成新令牌后删对应的行。`$card` → `$face`、旧间距 `$s1…$s8` → `$s4 $s8 $s12 $s16 $s24 $s32 $s48 $s64`（值不变）、`weight = 600` → `500` 已在全文件机械换掉。
- `font_ui` 是 `'PB Kai', 'Microsoft YaHei UI', sans-serif`：PB Kai 由 V3 裁出（`scripts/subset-font.py`，Regular 400 + Medium 500），pb-hand 已删。字体设置（kb-app `themes.rs`）顺着 `$` 引用取字体列表。
- `[ui.state.hover]` 先写成平放的样子（垫 `$hover`）：现在的部件都是平放的，直接写 `elev = "card"` 会给每个悬停的行底下加影。凸起部件的 hover / press 用哪一档由 C 包分部件接上；`ring` 已写进 `[ui.state.focus]`，画它也是 C。

### 1.10 C 落地（2026-11-26）

- **状态按部件的高度挑一份**（kb-theme `Theme::ui_style`）：部件写了 `elev = "<名>"`、又有 `[ui.state.<状态>_<名>]` 就用它，否则用 `[ui.state.<状态>]`。和 1.7 的名字反过来：不带后缀的是平放的（`hover` 垫 `$hover`、`press` 只缩 0.97、`selected` 字墨 500），凸起的小件是 `hover_ctl`（`elev = "card"`）/ `press_ctl`（`elev = "press"`、下沉 1、缩 0.97），墨色钮是 `hover_ink`（空）/ `press_ink`（去掉两层影，只剩棱），写了 `elev = "flat"` 的平放控件的当前是 `selected_flat`（纸 + `elev = "ctl"`）。这样没写 elev 的旧部件（聊天栏、侧栏、调色盘……）样子一点不变，等各屏的包给它们写上高度；`hover_flat` 删了。按着时的过渡取 `[motion] press`。
- **部件**：`[ui.button]` 胶囊钮（34 高，纸 + ctl）、`[ui.ink_button]`、`[ui.round_button]`、`[ui.square_button]`（`icon_button_as` / `button_as` 换部件，没加新函数）、`[ui.icon_button]` 平放（`elev = "flat"`，当前凸起）、`[ui.chip]` 片（`button_as(.., "chip")`，chip.rs 是调色盘的块，没动）、`[ui.segmented]` + `[ui.segmented_item]`（旧的 tabs 部件 改名 `segmented.rs`，`Ui::tabs` → `Ui::segmented`，下划线和 `[ui.tab*]` 删了）、`[ui.toggle]` `[ui.toggle_selected]` `[ui.toggle_knob]`（新 `toggle.rs`：槽只认焦点和开关，悬停、按下落在头上）、`[ui.check]` `[ui.check_selected]` `[ui.check_mark]`（新 `check.rs`）、`[ui.menu]`（纸 + float、圆角 m）+ `[ui.menu_item_hover]` 垫 `$inset`，当前行字重 500、右边一个勾（不再用左竖线）。
- **焦点圈**：`draw_box` 最后画，离面 `ring_gap`、圆角跟着长；`[ui.state.focus]` 里原来顶替的描边删了。圆角在 `draw_box` 里最多到短边一半（`r_pill` 读作胶囊）。
- 菜单触发器仍是 `button` 部件（凸起胶囊）。

### 1.11 B3 落地（2026-11-26）

- **导航**：kb-ui `widgets/navbar.rs`（`Ui::navbar`，旧 `sidebar.rs` 的窄栏删了，可收起面板改名 `widgets/panel.rs` 的 `Ui::panel`）。部件 `[ui.nav_strip]`（整条高 52、圆钮离右边 24、圆钮间 10）、`[ui.nav]`（胶囊：纸 + float）、`[ui.nav_item]`（平放，当前 = `selected_flat`）、`[ui.nav_corner]`（圆钮 40，平放；"我"当前时拿起来）；`[ui.sidebar*]` 删。页面表 kb-app `page.rs` `rows()`：没做的页面先打开白板，亮点的那一项；开机页 `START`（VW3 起是"主页"，`Opens::Home`）；新 `Opens::New`（＋，先在白板正中建卡），`Opens::Chat` 删（对话栏自己就是）。
- **摆放**：kb-app `layers.rs` 每层一个函数：`nav_strip`、`chat_panel`、`chat_fab`，白板露出来的那块 `board_area`（导航条下面、面板右边）由它们推出；面包屑、右上工具条贴这块的角（工具条的 dpr 双乘顺手修了）。
- **聊天面板**：`[ui.chat]` 面板色 + float、圆角 l，宽 272、离左下 12；会话名 + 小箭头是 kb-ui 新 `drop_title.rs`（`[ui.chat_head]` `[ui.chat_head_arrow]`）；两枚小圆钮（选取、收起）；过去的对话盖住消息和输入框（"新对话" `[ui.chat_new]` + 会话列表）；收起后左下 `[ui.chat_fab]` 圆钮 + `[ui.chat_fab_dot]` 黄点（新 token `notice` = 黄源色）；选取模式：`chat_list` 多一个 `pick` 参数（每轮一个圈 `[ui.chat_pick]`，没选的按 `[ui.chat_unpicked]`（`$o_half`）淡下），输入框换成操作条 `[ui.chat_pickbar]` + 两颗 `[ui.chat_pick_button]`；气泡改成内嵌色平放、字换 `t_*` 令牌，输入框 `[ui.chat_input]`。图标新增 home / plan / cards / book / pick / panel / chevron_up。
- **聊天面板归外壳**：状态是 `ChatPane`（`Cx::chat`），白板页和个人页都画（画它用 `layers.rs` `chat`）；别的页点链接回白板。
- **没接上的**：（已补：做成白板 / 放进收集盒走命令 `keep`，见 commands.md 4.6）；黄点已由 S2a 接上（1.19）；会话没有时间和"做过白板"的记录，过去的对话不分今天 / 昨天组、没有白板小签；新对话入口挪进过去的对话，设置只从导航进；顶行的"n 条待整理 · 今晚 23:00"没做（同样等收集盒）。

### 1.12 主人 2026-11-26 定稿：暖白、浅槽（V4）

值只看 ui-redesign.md「材质系统」那张表和 `lab/material.css` 的 `body.vj` 段，这里只写搬法。V1 按冷灰搬过，所以这是新活。

- **暖白**：`[tokens]` 换值不换名：`desk` `tray` `inset` `panel` `face` `ink` `ink2` `ink3` `shade` 九个。影子各层、`bevel` 底沿、`well`、`hair`、`track`、`ink4`、`ink_sticky`、`focus`、`hover` 都是 `mix()` 从这九个推出来的，跟着变，透明度不动（V4 逐层对一遍样张）。暖白桌面 #F3ECDF，纸 #FFFDF8。
- **浅槽（sink）**：和 2.3 的凹槽不是一种。凹槽（`--well`，分段槽、拨钮槽）照旧；浅槽给白板区域和日程坐标面：不描边，槽里两层软内影（一层散开、一层贴着上沿）+ 槽外底下一线亮，底色比桌面亮。主题：
  - 新 token `sink`（中性米白）。`oklch()` 只许写在 `[palette.*]`（check-look V14），所以写算好的十六进制，旁注源值。
  - 新 `[elev.sink]`。`WellStyle` 加两个字段：`shadow2`（第二层内影）、`lip`（槽**外**底下一线亮；现有 `bottom` 是槽**内**底线，两者各管各的）。
  - 区域配方 `[region] tray` 改成 material.css 区域那行的明度、彩度（比现在亮、色相更足）。
  - 用的人：区域（B1：`[frame]` 去掉 `stroke`，`elev = "sink"`，底 `@tray`）。~~坐标面（S10a：`elev = "sink"`，底 `$sink`）~~ 作废，四象限已换凸起纸（1.20）。
- **连续曲率角**：渲染能力，见 2.10；角形系数是主题值（`[tokens] corner_card`），同归 V4。
- **V4 落地（2026-11-26）**：九个 token 换暖白值，加 `sink`（`#F4F1EA`）、`well_sink`、`[elev.sink]`、`WellStyle.{shadow2, lip}`，`[region] tray = { l = 0.905, c = 0.022 }`，`[elev.well]` 只剩分段槽、拨钮槽。和上面不同的：
  - **区域现在就是浅槽**（原归 B1 的那三行先做了，简报要的）：`[frame]` 去掉描边、底 `@tray`、`elev = "sink"`（`Frame.elev` 只取那一档的 `well`，`sheet::face` 画）；没选区域色的框底取新字段 `[frame] plain = "$sink"`（"@tray" 没有色板时原来是透明，框会整个不见）。`[frame] radius` 从 `$r_paper` 改成 `$r_l`（屏上像素，不描边的槽配一点几的圆角像没剪齐）；样张是世界单位 22–30，B1 定。框皮肤 rule / tag / noline 没按浅槽重排，归 B1。
  - **坐标面**：S10a 已改凸起纸（1.20），`[elev.sink]`、`$sink` 只剩别处用。
  - **三张桌面**：`assets/theme/styles/{warm,cool,dark}.toml`，设置 `[look] style`（默认值 `assets/theme/look.toml`，`kb-app settings::look_style`），themes.rs 盖在磁盘 default.toml 和字体层之间；`kb_theme::STYLES` 编进程序，`load_with` 的覆盖层改成一串。暖白就是 default.toml，`warm.toml` 是空的。离屏截图加了 `--style <名>`。深色：外壳一套暗色 token + 外壳的影和棱重写；新加"纸上的一套" token `paper` `paper_ink` `paper_ink2` `paper_ink3`（default.toml 里 = `$face` `$ink` `$ink2` `$ink3`），纸类的段（`[node.*]` `[skin.*]` `[component.*]` `[ui.page_text]`、纸叠、区域淡底配方）只引它们，深色只换这四个值，卡另用只在深色里有的 `[elev.paper]`；区域淡底往 `$paper` 里淡、浅槽 `l 0.19 c 0.008`；七个源色降明度。样张的衬线展示字、纸齿、桌面中心柔光、外壳的一圈发丝描边没搬（字体只有一种、不铺纸纹、桌面不做渐变）。
- 为什么单开 V4 不塞进 B1：换色是全应用的（每个面、每屏），改的是 V 系列管的 `[tokens]` `[elev.*]` 和 `sheet.rs`；B1 只管白板的段。先合 V4，B1 和各屏包直接拿到新令牌和新角。

### 1.13 S4 落地（2026-11-26）

- **浮层**：kb-app `search_overlay.rs`（版面 `geo` 一处算，画 `frame`、事件 `handle`、打字和键盘 `field`），`layers.rs` 新层 `SEARCH`（在导航之上，蒙层盖整窗；`Pass.search` 有值才画）。kb-ui 新 `widgets/search_row.rs`（一条结果）、`Ui::icon`（不可点图标）、`draw_spans`（行内样式）。部件 `[ui.search_veil]`（`$veil` = 桌面色 62%）`[ui.search]`（宽 640、最高 576、离顶和左右边 64）`[ui.search_input]`（行高 68，字 22 / 500）`[ui.search_group]` `[ui.search_row]`（+ `_selected` = 卡面 + 棱 + e1）`[ui.search_swatch]` `[ui.search_snippet]`；旧 `[ui.search_results]` 删了。
- **入口**：导航放大镜、Ctrl+F、Ctrl+K 都叫出浮层；点蒙层、Esc 收起，上下键循环，回车 / 点一条跳到那张卡。白板右上角原来的搜索框和下拉结果删了（工具条只剩树状图、聚焦）。
- **和样张不同**：已补（chatkeep）：第二组"会话"（`search_chat`，点一条打开那个会话）、右边的区域小签（`[ui.search_tag]`，没摆的不画）、行首按种类的图标（text、source 有专图，其余卡片图标）；摘要命中字是加粗 + 下划线，下划线用字色，做不到"墨 35%"的淡线（kb-scene 的行内下划线没有单独的色）；标题字 14.5（令牌 `t_sub`）、组名 11.5（`t_meta`）、摘要 13，没有 15 / 12；面板顶 64（样张 12vh）、最高 576（72vh）都是像素，不跟窗口高；放不下的条不显示（不滚动），上下键只在显示的几条里走；沉浸编辑页开着时没挡 Ctrl+K（编辑页打字时快捷键本来就不进白板）。
- **截图**：`--fake --shots chat` 的 `full/<尺寸>-search.png`（egui 打的输入行字在离屏截图里画不出，截图里输入行是空的）。

### 1.14 P12b 落地（2026-11-26）

- **在哪**：kb-app `recall_page/`（mod 管状态和点击，place 是唯一的摆放函数，folder、today、floats、grid 各画一块，look 按卡包色合样式，data 读命令回答；各文件见 code-map.md）。数全在 `[ui.recall*]`，卡包色按卡包的颜色名当 tint 现合（`@solid` `@soft` `@line` 和新配方 `[region] deck`），没有写死的颜色。截图 `--fake --shots cards`（kb-app recall_shots，假卡包）。
- **和 B3 说的不同**：闪卡没有改成 `Opens::Page`，而是新 `Opens::Cards`：闪卡页盖在白板页面里露出来的那块上（同编辑页，层 `RECALL` 在白板各层之上、聊天面板之下），因为聊天面板归白板页面、样张的闪卡页留着它。聊天面板归外壳之后再改成独立页面。外壳切页面时也调新页面的 `open(Page)`（白板页面借此收起闪卡页）；导航亮行的规则是 `Opens::is_place`。
- **数据**：ops.rs 新 `Request::Read(命令, 参数)` → `Reply::Read`（页面要的只读命令，页面自己读回答）。快照换了版本才重取 `decks`，`deck_cards` 按（包, 排序）缓存。
- **做了**：顶行今天（大数字、分段条 + 图例、开始）；文件夹（后片 + 页签、按张数露卡、前片封面 = 卡包色径向渐变 + 闪卡线图、名字、到期 / 总数、记住比例条）；悬停抬起 + 露的卡往上抽（kb-motion）；右栏浮当前那包最多 6 张、各歪一点；点文件夹 = 开始复习（没到期就进包），封面左上圆钮 = 进包；卡包里网格 + 状态片 + 两档排序；搜索按卡包名收起文件夹；Esc 从卡包回首页。
- **复习入口**：`Recall::study(deck)`（None = 全部到期）打开复习页，取 `review_queue { deck }`，见 1.19。
- **没做（留给后面）**：封面照片（卡包没有封面数据，要加属性时写进 recall.md）；浮卡飞出、轻漂、点一张翻面；前片翻开 16° 只做成往下错开；停 90ms 才换包；打开卡包的 FLIP、网格 3D 翻面；拖卡到卡包（命令 `deck_move` 有，界面没接）；多选；搜问题 / 答案（要一个按闪卡搜的只读命令，或 `deck_cards` 带 query）；"＋"新卡 / 新卡包（钮在，没接，`deck_create` 有，缺输入框）；AI 出的卡那一排；"⋯"改名换色删；子卡包分节；约多少分钟、连续几天（没有数据）；左栏放不下时滚动。

### 1.15 S1 落地（2026-11-26）

- 接线、入口、退下的做法写在 editor.md「打开、关上、占多大」（单一来源）。摆放：纸 kb-scene `page/layout.rs` `paper`；纸外 kb-app `page_shell.rs` 的 `back` / `more` / `foot`；数 `[ui.page]`（`paper_w` `side` `paper_top` `past` `pad` `fade` `rise` `bar` `bar_gap` `foot` `foot_gap`）、`[ui.page_paper]`（面色、`r_l`、float）、`[ui.page_text]`（30 / 20 / 17 · 1.95，一种字体）、`[ui.page_path*]`、`[ui.page_status]`、`[ui.page_record]`；新图标 more / mic / clip / image。层序改成 PAGE 5 < CHAT 6 < NAV 7。
- **和表里不同**：进出过渡照样张（纸从下面 14 浮上、桌面淡入，240），不再从卡的矩形长出来；纸上的路径小字、标题下短粗墨线删了（路径挪到纸外）；B4c 的聚焦看展开时直接调 `PageView::open(node, Origin::Card(inst))`。
- **没做**：画笔工具条（E5 没有页上画，见 editor.md）；"⋯"菜单和语音、附件钮没做（新纸只有图片钮）；编辑页、聚焦看的大标题能改（点进去打字，灰的"无标题"打了字就没了）；"＋"空白纸什么都没写就离开，自动删掉、不留撤销。、系统级热键，见 inbox.md §3；页头的"改于"、~~引文竖条换区域色~~（PX5 已做成 2px 竖条）、标签色条；元信息行末区域色签已做（PX5），地点和标签色签缺数据；连线卡片（样张纸底两张引用卡）、第一个引文的红引号仍是旧画法——这些是块的画法，不在外壳里。

### 1.16 S8 落地（2026-11-26）

- **页面**：kb-app `crates/kb-app/src/me_page.rs`（`Page` 第二页，导航"我"= `Opens::Page(1)`；画法 `draw` 窗口和截图共用）、`crates/kb-app/src/me_layout.rs`（唯一的摆放函数 `place`）、`crates/kb-app/src/me_data.rs`（读命令回答、格子分档、本月按天的花费）。版面数 `[ui.me]`（kb-theme 新 `crates/kb-theme/src/me.rs` `MeRule`），样子是部件 `[ui.me_page]` `[ui.me_card]` `[ui.me_name]` `[ui.me_head]` `[ui.me_big]` `[ui.me_num]` `[ui.me_meta]` `[ui.me_legend]` `[ui.me_row]` `[ui.me_cell]`（+ `_1`–`_4`、`_now`）`[ui.me_split]`（+ `_tab`）`[ui.me_chat]` `[ui.me_routine]`（+ `_dot`）`[ui.me_stub]`；新令牌 `ink12` `ink20` `ink24` `ink40` `ink58` `ink60`（墨的几档，跟着 `$ink` 走）。kb-ui 新 `Ui::scroll`（竖滚的一块）、`Ui::styled`（调用方合好的样式画一块底，区域色、格子分档用）。
- **命令**：新只读 `note_stats`、`usage_days`（commands.md 4.4b）；kb-domain `UsageDay` + `Store::usage_days`；`[usage]` 倍率从 ai-defaults.toml 挪进命令层 `assets/commands/defaults.toml`，加价目 `prices`，`kb usage` 改读这一份。页面经 `Request::Stats` 要数，快照版本变了再要。
- **页面切换**：`Page::open` 返回 bool，个人页上点搜索、设置、＋ 时外壳回开机页（白板）交给它（`Nav::back_to_start`）。
- **和样张不同**：聊天面板由外壳画（1.11），版面在整窗居中；花费写美元 `$`（价目是官方美元价，不编汇率）；名字字号用 `t_title`（19）、卡标题 `t_sub`（14.5），样张 17 / 15；卡内边距 24（间距令牌，样张 26）；格子悬停不显示日期和张数；备份与同步卡不摆（主人 2026-11-26 先不做备份和同步），AI 卡占满一行；内容比窗口高时整页滚动。个人页开着时命令线程回给白板页面的回复（会话列表等）不送到白板页面（外壳只给当前页，原有限制）。
- **截图**：`--fake --shots me` 的 `me/<尺寸>-me.png`；截图不开库，按命令回答的样子编一份数（me_shots.rs），区域取 `--fake` 快照。

### 1.17 S5 落地（2026-11-26）

- **在哪**：kb-app `settings_page/`（mod 管状态、小节表 `sections` 和点击，place 是唯一的摆放函数，view 画）；层 `SETTINGS` 和闪卡页同一格（同时只开一个），盖白板露出来的那块，聊天面板留着。导航"设置"改成 `Opens::Settings` 打开设置页（`is_place`，亮那一枚）；聊天面板里的设置面板、密钥框、`Request::ClearKey` 删了，设置只有这一处。kb-ui 新 `widgets/tile.rs`（`Ui::tile` 样张块、`Ui::sample_text` 换字体的示范字）。数全在 `[ui.settings*]`。
- **写设置**：点一下先改页上那一份，再发 `Request::SetLook(路径, 值)` 给命令线程，它 `kb_settings::set` 写知识库 settings.toml、重读，回 `Reply::Look`；外壳（window.rs）按它的 `look` 换主题层（`themes::Files::set_look` → `reload`，版本加一）。AI 那几项仍走 `SetModel` / `SetOrganize` / `SetKey`。kb-app `settings::Look` = `[look] style` + `[fonts]` + 新 `[pen]`，挂在命令线程那一份 `Settings` 上。
- **设置键**：`[look] style`（`choices` = 三张桌面的名字）、`[fonts] title` `body` `size`（`choices` = 字体块列的几种，默认霞鹜文楷 / 思源宋体 / 微软雅黑）、`[pen] default_brush`（默认 "pen"）`default_color`（默认 "ink" = 画笔自己的墨色），默认值在 `assets/pen/defaults.toml`。白板开机和设置改完时把 Sketcher 的笔、颜色换成它们。
- **小桌面**：每张按内置主题 + 那一份 styles/ 合一份主题，读 `[ui.settings_desk]` `_card` `_sticky` 的底色（主题版本变时重算）。
- **和样张不同**：备份与同步、导出两节没画（等 B 包、EX1 的界面；导出后端在，缺选文件夹）；便签色三颗没做（没有这项设置）；"没有手写笔时按住哪个键画"没做（白板没有这个功能）；"+ 字体文件"没做（缺选文件，且用户字体只在开窗前装一次）；"建卡时连线"开关没做（AI 设置里没有这一项），所以这几节现在没有拨钮；画笔块不写名字（主题配方没有中文名，样条就是它）；值的触发器是胶囊钮（`menu`），不是样张的纯字 + 小箭头；密钥只能换不能清。R6 说的三处 `Measure` 已由 `kb_text::fonts::install` 解决，没再动。
- **截图**：`--fake --shots settings` 的 `settings/<尺寸>-top.png`、`-bottom.png`、`1280x800-dark.png`。

### 1.18 B1 落地（2026-11-26）

- **三组可选的覆盖**（给 B4b 的浮条）：`NodeStyle` 加 `face` `border` `heading` 三个"选哪一份"的名字，主题 `[face.plain|tint|sticky|stock|dark]`、`[border.none|thin|thick]`、`[heading.none|mark|line|tab]`，每份是一层普通覆盖；`Theme::resolve` 在写了名字的那一层先盖上那一份（同 `elev`，顺序标题装饰 → 边框 → 卡面，便利贴去掉荧光笔靠这个）。实例覆盖只写名字；`PatchEdit::{Face, Border, Heading}` 改覆盖文本（命令层 `style` 只存文本，不用加命令字段）。颜色仍是 `tint`，区域样式仍是 `frame`（`outline` / `none`，[frame] 本身是浅槽）。字号三档没做（浮条的"字号"另要一组 `[size.*]`，B4b 定）。
- **画法**：标题装饰是 `NodeStyle.hl`（`HeadingStyle`：荧光笔色 + 行框里的位置 band + 左右伸出 pad、下划线宽、页签 [宽, 露出高] + 离左边、色），荧光笔和下划线一行一条（kb-scene `slots.rs`），页签垫在纸下（`node.rs`）。边框是 `stroke` 往卡里收半个线宽。标题均衡分行（行数不变时二分到最窄，按估宽，不碰字体）；窄卡（宽 < `narrow[0]`）标题换 `narrow[1]`。闪卡（属性 `flashcard: true`，`Content.flashcard`）底下多垫一张同样的纸（`peek = [往下, 两边收]`）。满版照片是皮肤 `bleed`：图片槽从卡顶铺到两边、裁进卡的圆角和角形。
- **区域**：圆角改世界单位 `$r_region = 24`（样张 22–30，卡 16 往上一档；屏上像素的一点几在大槽上像没剪齐）；区域名跟着白板缩放（21 / 500，最小 `name_min` 13 屏幕像素），前面区域实色小签（18 × 9）、后面张数（`Pivot.count`）。框的色板先取框自己实例覆盖的 `tint`（主人挑的），卡没选色时跟所在框的色（`looks.rs`，只借 `tint`）；不在区域里的卡取新 `[global] tint = "sun"`（只垫在白板节点的最底层，控件不垫）。`[frame] stroke` 改 `FrameLine`（颜色可写 `@line`），`FrameTab` 换成 `pad` `chip` `gap`（纸签 tag 退役）。
- **文件夹**（收起的框）：纸顶区域色页签（`stack.tab` + `tab_color`）、封面照满版铺在上部（裁进纸的角）、名字 + 张数大字、目录"– 标题"（`stack.bullet`）、不画墨线和行间线；两张背纸几乎不歪。
- **连线**：所有关系同一种：`$ink4`、`$w_link`（1.3 屏上像素）、两头点 3；引用线不再是虚线，矛盾不再单独上色。
- **旧皮肤**（冲突 15）：退役 `say` `qmark` `rule-stub` `rule-tick`（文件删了，`Decor` 去掉），皮肤 `idea` `question` 删，`[skin_alias]` 指回 `card`；`kind.note` 默认穿 `card`（便签是卡面，不再是默认），`skin.sticky` 留着 = `face = "sticky"`；`numeral` `band` `quote-mark` `gutter` `backs` `wave` 留构图、换 j 的字和墨；`skin.cover` 改成满版照片 + 一行角注。`[paint] skins` `frames` 跟着改名。
- **深色**：区域浅槽 `[region] tray` 从 l 0.19（和桌面一样，看不见）降到 0.145；卡上分隔线改引新 token `paper_hair`（= 纸上的墨 10%），不再随外壳的 `$hair` 变亮。
- **闪卡首页**：文件夹页签、封面裁剪改用主题角形（`sheet::corner`），小块和点仍是 1。
- **和表里不同 / 没做**：区域里的卡按框的内缩比例（设置 `[space] scale`）画得比散卡小——样张的区域里卡是原大，这是几何设置不是样子，没动；文件夹靠屏上大小自动收起（`walk.rs`），近看会摊开，"文件夹一直收着、双击进子白板"要一条按实例的规矩（B4c）；卡纸的淡齿纹没做（不铺纸纹）；区域名垫桌面色、远看放大归 B2（已做，1.19）；`Part::Rule` 槽和 `rule` 字段还在（现在没有皮肤用）。截图：`--shots board` 的 `paper/`（样张那块白板，五个缩放 × 两种窗口）。

### 1.19 B2 落地（2026-11-26）

- **三档**（kb-scene `lod.rs` `Far`）：按当前空间里卡片正文的屏上像素切，整块白板同一档：≥ `[lod] middle`（7）近看原样缩小；到 `[lod] map`（4.2）是中间档；再小是地图档；两道门槛各带回差 `band`。`label_to_card` 降到 0.5（样张近看一直原样到 0.5，标签级在这之下才会用到，现在实际不出）。
- **中间档**（`kb-scene/src/glance.rs`，farlook 分支 2026-11-27 改）：卡还是它自己——纸、卡面、页签、边框、皮肤装饰（色带、引号、行号栏、背卡）走近看同一段（node.rs `paint_far`），正文不画；标题取整句写得下的最大字号（装饰让过以后的内容区宽 84%、高 80%，行数按高），按纸的单位排一次（lod.rs `title_size`，每卡缓存），缩放时整组跟着纸缩放，像一张图：字号连续变、断行不变，不每帧重找字号、重折行；封顶 `title_max × 正文字号 / [lod] middle`，即中间档开头时屏上不超过 `title_max`（22），再往小缩跟着变小；屏上小到 `[lod] title_min`（7）才停在 7px、写满放得下的行、省略号收尾（宁可小也写全）；标题那块高不够写一行 `read`（9）的字就不写。纸缩过 `plain` 时标题按没省装饰的内容区放，不挪不重排。整组横竖居中、各行左齐，压着同近看的标题装饰（淡到 `[lod] mark`）；待办标题前一个方框（边长 `[lod] check[0]` × 字号，全做完实心勾）；照片卡是照片 + 底下一条页脚高的纸边；悬停、选中照近看换影、画选中框；框摊不摊见 2.8。纸短边小于 `[lod] plain`（40 逻辑像素）只画纸面和影，装饰、边框、页签、纸棱不画（一屏几百张时省开销）。原来的"白卡 + 色条"（`[lod] strip`）删了。
- **远看收成一块**（`kb-scene/src/cover.rs`，主题 `[frame.cover]`；farlook 分支 2026-11-27 改成一叠真纸）：每个框自己判——框里多半的卡远看标题的字号（lod.rs `title_size`，同卡上真写的，带封顶）小于 `[lod] read` 就收，带回差 `band`（walk.rs）。收起时画成一叠：环境影 → 底下露三张（`sheets` = [往下, 两边收, 横移]，错开一点；纸色取框里卡的卡面，前三种不同的，子框取它的区域淡底，不够用 `sheet`；各带贴着的影和纸的棱）→ 区域实色页签 → 卡面（纸，同近看的棱和影），盖满框自己的矩形，缩放时不挪不缩、只换样子；页签、底下的纸、圆角是屏上像素，块窄到页签占不下左半边时一起按比例收（小块不变成圆）。卡面上部 `top`（56%）是框摊开时的框底，上面是框里的真微缩（`kb-scene/src/mini.rs`）：里面的卡照原版面等比缩小，各是自己纸色、圆角、棱和影的小纸片（短边小于 `[lod] flat` 是一块平涂），子框是它的框底、里面照样摆进去；四周留 `mini.inset` × 短边，最多 `mini.most` 张。各个缩放都一样，和摊开的对得上。版面按空间缓存，快照或主题换了才重算。封面照和居中图标删了；用户挑的封面线图只画在摊开的框的名字签上。下面那截纸写名字（只写"·"前那段、最多 3 行、各行均衡、取放得进的最大整数字号，连 `read` 都放不下就不写）和张数。远看时框的收拢和摊开都不过渡（walk.rs），一个框都不摊开时里面的卡不挑。
- **每种功能的默认皮肤**（kindlook 2026-11-27）：每种常用功能有自己的默认皮肤，中间档一眼分得出：问题淡彩加问号圆贴，想法便利贴加灯泡，来源牛皮纸加书签，定义卡片纸，公式蓝格，概念色带，摘录卡纸，笔记仍是白卡。记号是皮肤的 `mark`（一枚 `[deco.*]` 贴纸，kb-scene `skins/mark.rs`），近看和远看同一段画，纸小于 `[lod] plain` 不画。框摊不摊见 2.8 的规矩。
- **连线**：远看两个框之间只画一条线（后台合好的合并线，框边到框边，框摊开也不拆，lift.rs 按远看分键），框里的线照画；全部换 `[edge.far]`（墨 25%、粗细同近看），合并线不按条数加深；远看时当前空间的线垫在所有框底下面，框里的线紧贴在自己框的框底上面（board.rs `Layers`）。
- 图解不开（kb-render `Renderer::missing_images` 报的）：近看图位画淡墨图片线图（`[photo]`），远看退回纸 + 标题，封面照跳过它。
- **区域名**：`[frame] tab` 加 `back`（`$desk`）`back_pad` `back_radius`，名字底下一直垫一块桌面色（平时落在桌面上看不出，放大到 13 px 压到线、卡上时读得出）。
- **删了**：`[lod] greek / tiny`、`Item::greek`、`SpaceView::label` 和远看纸形上的淡墨条；文件夹目录里字太小（`stack.tiny`）的行不再画灰条，直接不写。视图组件"行看不清就只留标题"改按 `[lod] middle`。
- **区域里的卡原大**：设置 `[space] scale` 0.4 → 1，原因和几何上查过的地方写在 [recursive-expand.md](recursive-expand.md) 第 2 节；跟着把 `[frame] open / peek` 从 160 / 80 降到 48 / 32（框里的卡看得清，区域一直摊开成托盘，直到地图档）。`paper_shots` 的版面按样张 N 的坐标重摆（比例 1 时局部坐标就是世界坐标）。
- **区域改成凸起的平纸**（主人 2026-11-26，取代 1.12 / 2.10 的浅槽）：`[frame]` 默认 `elev = "tray"`（新 `[elev.tray]`：`$sh_tray_near` 贴地一线 + `$sh_tray_far` 很淡很低的一片，没有棱、内影、亮边，比卡的 `card` 低一档），底 `@tray` 改成比桌面亮一点（[region] tray l 0.905 → 0.955、c 0.024，同 ui-redesign.md「安静」那版主人要的色彩；深色 0.145 → 0.235），没选色的取新 token `$plate`（桌面往纸色走 40%，深色同理）；角形照旧。`frame::open` 按 elev 整组画（落影按纸的尺寸单位，和卡一样缩放）。`outline` / `none` 不变；四象限坐标面（`$sink`、`[elev.sink]`）没动，留给 PX4。四象限不再用区域的 `$plate` + `[elev.tray]`，改走 `[component.view]`，和页上别的块同一张纸。
- **和表里不同 / 没做**：区域没有"图标"这项数据，线图按框的种子从 `glyphs`（样张的 13 枚，`[doodle.g_*]`）里挑，和区域内容对不上（待主人定：要不要让区域选图标）；深层的框也是比例 1（没留"深层才缩"）。截图：`--shots board` 的 `paper/`（0.2 地图档、0.4 中间档、0.69、1.06、1.6 × 两种窗口）。

### 1.19 P12c 落地（2026-11-26）

- **在哪**：kb-app `recall_page/` 的 study 五个文件：`crates/kb-app/src/recall_page/study.rs`（规矩：队列、揭开、判对错、评分、换卡、拖卡、飞走的阶段）、`crates/kb-app/src/recall_page/study_place.rs`（唯一的摆放函数）、`crates/kb-app/src/recall_page/study_card.rs`（卡、翻面、封纸）、`crates/kb-app/src/recall_page/study_end.rs`（进度点、已做堆、结束页）、`crates/kb-app/src/recall_page/study_data.rs`（读 `review_queue` / `card` / `review` 的回答，摘出卡上的图）。版面和手势的数在新 `[recall.study]`、封纸在 `[recall.seal]`（kb-theme `recall.rs`），样子是部件 `[ui.study_*]`，动作是 `[motion]` 的 flip / tear / fly / pile / rise / bounce / settle；新图标 `wave`（模糊）。
- **接线**：`Recall::study(deck)` 开复习页，记下进来的那页（首页或卡包页）；它开着时外壳当沉浸处理（`zen`：导航退下、聊天收起），复习页铺满整窗。Esc、返回、完成都回进来的那页。评分走新 `Request::Act("review")`（记成一次动作，可撤销）；改评先 `Act("undo", op)` 再评。揭开方式是设置 `[recall] reveal = "flip" | "tear"`（`assets/theme/look.toml`，kb-app `settings::Look.reveal`）。
- **翻面**：没翻前问答只有问题、右下折角；揭开时整块套 `Prim::Layer` 横向缩放（绕卡中心），过半换成上问下答。作答、填空翻面前就是上问下答（框要露着），翻过去换成对照 / 整句；选择题不翻，判完只换颜色。撕纸那种：答案区盖封纸（纸纹 `Tile::Paper` + 齿孔），点卡或空格撕开，落下、转开、淡掉。
- **截图**：`--fake --shots cards` 里的 study（`crates/kb-app/src/study_shots.rs`）：每种题型揭开前后、翻面半路、封纸和撕到一半、拖卡、结束页，两种窗口。
- **和样张不同 / 没做**：评分钮不写下次间隔（没有"预演排期"的只读命令）；结束页只有张数和分钟，没有连续天数（没有数据），三堆用起点高低错开、不按 70ms 延时；填空的框列在答案区一行一个，不嵌在句子里（kb-scene 的字没有行内框的位置）；撕纸只能点一下撕开，不能拽着撕；卡右上的铅笔没做；全部到期那一路卡上不画卡包签和卡包色（`review_queue` 不给每张卡的卡包）；队列取回来以后每张卡各发一次 `card` 取答案。

### 1.19 B4a 落地（2026-11-26）

- **手势**（kb-app `interact.rs`）：左键拖空白 = 平移（没拖就松手 = 清选中），Shift 拖空白 = 框选（kb-scene `hit.rs` `Index::pick`：卡碰到就选、展开的区域整块进来才选）；右键拖平移去掉，中键拖保留。展开的区域单击名字或框身空处都选中它（框身排在卡、线的把手后面：`Index::region_at`），双击照旧（框身空处建卡、名字进入）；选中的展开区域命中顺序不抬。选中的卡画在最上层、命中也排最后（`Index::new` 的 raised）——是"选中时在最上"，不存层次，取消选中回原来的先后。
- **吸附**（新 kb-scene `snap.rs`，纯函数）：移动吸 `[edit] grid` 8；只拖一张时先吸别的卡（屏上画出来的）的边 / 中线（屏上 `snap` 6 px 内），每轴一条对齐细线。别的卡的外框按下时抄进复用缓冲，拖动中每次移动不分配。改大小时动的那条边吸 8 格；Shift 锁比例（角按宽），Alt 从中心往两边长；最小尺寸 `min_card` 120 × 72、照片宽 `min_photo` 100（高跟比例）。
- **手柄**（kb-scene 新 `marks.rs`，画和按同一份位置）：卡八个、照片视频四角、自由文字左右两边加四角（只改宽，高松手时按字重算、上边不动）；角压边、边短于 56 px 只留四角、抓取 16 px；指针按手柄方向换双箭头。改大小时卡按预览尺寸边拉边画（`Ui.size` + 走 drag 的中心偏移，松手等快照时也按它），指针旁墨色"宽 × 高"小签。
- **选中框**：`NodeStyle.outline`（`[state.selected] outline`：1.5 px、离边 3 px、墨；锁住 `faint` + 右上一枚 `lock` 12 px 的小锁 `[doodle.lock]`），圆角 = 卡的屏上圆角 + 离边、角形同卡；`Prim::Stroke` 加了 `corner`（kb-render 走 `corner_path`）。卡的选中框画在 node.rs（随状态淡入）；区域和文件夹不走 node.rs，在 `marks::paint` 里补。四角裁切线不画了（`NodeStyle.mark` 还在，kb-ui 的色片、图标钮用它）。框选框 1 px 墨 40% + 墨 3.5% 底，不再借 `[stroke.lasso]`。界面线经 `pencil::ring`（check-deps 规则八的同一个文件）。
- **锁定**：读笔记属性 `locked: true`（`kb_domain::prop::LOCKED` / `flag`）：不跟着拖、不出手柄、选中框淡墨 + 小锁。写它是 B4b 浮条"⋯ › 锁定"的事。
- **碰了 B2 的文件**（几行，合并时对一下）：`board.rs`（名字表进命中表、选中卡进上层、预览尺寸、`marks::paint` 替掉原框选框、`Board::index`）、`frame.rs`（`tab` 返回矩形）。
- **没做 / 和表里不同**：区域、文件夹不能改大小（大小由 kb-layout 按里面的卡算，`Instance.size` 对框不起作用，要改几何）；"按住再抬 3 px""小签跳到下一格轻轻一跳""窄卡标题降一档"没做（前两个是动效，后一个 B1 已按宽自动换）；"按过的卡到最上层"是选中时在上、不写层次（存层次要数据和命令）。截图：`--shots edit`（选中、框选、改大小、锁住 × 两种窗口）。

### 1.19 S2a 落地（2026-11-26）

- **在哪**：kb-app `inbox_page/`（mod 管状态、点击和读回答，place 是唯一的摆放函数，data 读命令回答、分格，card 一张卡的版面和画法同一个函数）；卡列的纯排法在 kb-scene `card_columns.rs`。层 `INBOX` 和闪卡页、设置页同一格（同时只开一个），盖白板露出来的那块，聊天面板留着；导航"收集盒"= 新 `Opens::Inbox`。数全在 `[ui.inbox*]`，飞走的时长 `[motion] fly`。
- **数据**：命令 `inbox`、`last_organize`（inbox.md 第 1 节）；写入经新 `Request::Act(命令, 参数)`（照建议 `place`、逐张撤回 `undo { op }`、"都照建议放好"一个 batch），记成一次动作。黄点：页没开时也按快照版本发 `query { view: "inbox", limit: 0 }`，置 `inbox_count`。
- **点开**：普通卡沉浸打开（`Origin::Inbox`）；白板项关页、导航亮回"白板"、镜头跳到它的第一张卡。
- **和样张不同 / 没做**：时间 / 主题是分段槽（样张是字 + 短线）；撤回图标借 `Reset`；导入、整理时间、"现在整理"没画（没有可接的请求）；抽屉面露头的卡、铆钉、拉开滑出没做；都照建议放好是同时飞走，没有错开 70ms；照片和白板缩略是凹槽占位（真图以后接），附件不写大小，语音没时长（波形按 id 定）；卡列按可用宽均分列宽；标题、正文行数按字宽估，卡底偶尔多一行空。整理提示还没写 `place` / `dest`，真库里昨晚整理一行和色签要等整理补上。
- **截图**：`--fake --shots inbox` 的 `inbox/<尺寸>-inbox.png`、`-last.png`、`1280x800-topics.png`。

### 1.20 S10a 落地（2026-11-26）

- **样子**：四象限和页上别的块同一张纸（`[component.view]`），不再用坐标面浅槽（1.12 那条作废）；上两栏是目标 | 中期的 board 画法。本周档空着，等 S10b。
- **在哪**：系统页 `plan`（`assets/pages/plan.toml`），kb-app `plan_page/`。

### 1.21 VW8 落地（2026-11-26）

- **样子**：主页四块（今天 / 待确认 / 学习进度 / 最近）用 `todo`、`proposals`、`bars` 三种新画法；块名 15/500 带张数（`t_block`）。色签颜色按白板 id 取，不是区域真色（待改）。

### 1.22 PX4 落地（2026-11-26）

- **样子**：卡页脚是皮肤数据 `foot`（出处 · 链接图标 + 线数 …… ⋯；照片是名字 …… 日期）；`[edge] corner` = 14；连续角不改半径令牌，`corner_path` 把半径当圆弧观感值（2.10）。

### 1.23 B4b 落地（2026-11-26）

- **样子**：两级浮条（一级一排图标钮，点开二级选项，左边返回箭头；预览只在内存），选项在主题 `[float_bar]`；新建便签钮落卡面便利贴（`[global] sticky`）；字号三档 `[text.*]`；自选色 "#rrggbb"；区域封面线图只在用户挑过才画。

### 1.24 S7 落地（2026-11-26）

- **在哪**：kb-app `read_page/`（mod 管书架 / 阅读页切换、文档线程的客户端和回信；shelf 书架的摆放 `layout` 和画法；book 阅读页的摆放 `column` / `pages`、选字、"摘"、书上标记、回跳；data 从快照读书、摘录标记、摘录出处）。导航"阅读" = 新 `Opens::Read`；书架在收集盒那一格（`layers::INBOX`），读书沉浸、在编辑页那一层（`layers::PAGE`），聊天收起、左下圆钮照旧叫出聊天面板。数在 `[ui.read]`（kb-theme `ReadRule`）和 `read_*` 部件，朱红是令牌 `mark_red`，书脊色 `spine1`–`spine8`；动效 `[motion] read_turn` `read_half` `excerpt_flash`。截图 `--fake --shots read`（临时库里的测试 PDF）。
- **数据**：读书白板 = 名字是书名的区域；"摘"发 `excerpt { …, board: 书名 }`，卡放进它离已有卡最近的空位（区域没有就建），全是草稿时它就在收集盒里；`inbox` 的 `boards` 每块多一个 `book`（卡是哪本书的摘录），收集盒点它打开这本书的阅读页。一半时白板镜头对到读书白板的卡、挪到右半边中间（`BoardPage::show_beside`），摘完镜头跟到新卡。
- **回跳**：读着书时在右边白板上打开这本书的摘录卡 = 书滚到原文、矩形落在上三分之一、那一笔重写一遍（`ReadPage::goto`，canvas.rs `open_card` 先问它）。卡上出处行可点（kb-scene 报矩形）没做。
- **和样张不同 / 没做**：框区域（拖空白处）没做——摘录要截图进 `files/`，要文档线程按页面矩形出位图再 `import_file`；书上已有的框摘录照样画四角裁切线。目录钮没出（kb-reader 还不读目录）；读到哪（`reading` 表）没接，书架按最近一张摘录排、封面下是页数 + "开始读"，没有进度条和上次时间；书脊没有作者和封面纹理（书卡只有文件名）；转身后其余书没有"让位"以外的动作；右边换别的白板、拖选区上板（RD6）、聊天问"这本书这一页"的上下文都没做；摘时小纸片飞进去没做。书页没切块（缩放最大 1.4，长边到不了 `tile_from`）。

### 1.25 PX2 落地（2026-11-26）

- **样子**：白板底部工具条 `toolbar.rs`（位置 `layers.rs toolbar`）：选取 · 画笔 · 文字 · 便签 · 框 · 图片 ｜ 撤销 · ⋯；手绘工具（贴纸、橡皮擦、套索）进 ⋯；B4b 右下的便签钮并进条里；新建卡片钮删（双击空白建卡）。
- **框** = 把选中的卡收进新框（`Request::Frame`，一次撤销）。
- **和样张不同**：画笔钮画当前笔的样条，只有选取涂黄。

### 1.26 S10b 落地（2026-11-26）

- **样子**：周历是 `calendar` 画法的周视图（`[week]`），日程页本周档 = 待安排 + 周历。窗口可翻页（原先固定当周，已改，见 views.md VW5）。
- **页面**：日程页并进 `UserPages::fixed`，没有自己的页面循环（顺手修了拖动中旧下标）。
- **旧库补块**：旧库的日程页缺本周档的两块（待安排、周历），本周档下面空着：由打开库时的模板对齐补上（见 views.md「页面」），不再靠建页时那一次。

### 1.27 S2b 落地（2026-11-26）

- **在哪**：kb-app `tray.rs`，I 键或点"n 条待整理"叫出；拖上白板 = `place`；托盘开着时底部工具条和小签退下。白板项只能点开不能拖。
- **欠**：松在托盘里没有飞回动画；收起那 .18s 工具条和托盘重叠一瞬。

### 1.28 S3 落地（2026-11-26）

- **样子**：拖文件进窗的蒙层、收集盒"导入"钮和进度行（取消）、设置页导出三态（选文件夹界面也有了）。投递口启动仍欠。

### 1.29 E5 落地（2026-11-26）

- **页上画**：画笔 / 橡皮擦，字 / 页边 / 页顶挂点；`patch` 同一次操作搬挂点，认不出的笔迹变淡。纸下可拖的画笔条 `page_pen.rs`。
- **欠**：手写笔 / 按键画、页上贴纸和套索、把认不出的笔迹拖到新地方；纸宽待主人定（见第 5 节 2）。

### 1.30 P11b 落地（2026-11-26）

- **样子**：目录 + 卡片流页 `list_page/`，入口在面包屑右端小圆钮（space.md「第三种视图」）。欠：目录里拖卡换家、目录选中一层后切到白板进到那个框、卡变高。

### 1.31 VW8b 落地（2026-11-26）

- **样子**：主页块 ⋯ 菜单（显示什么 / 怎么排 / 拿掉）、自建页改名、进度行点了聚焦、待确认行淡出；主页顶行是日期，没有改名入口（views.md VW8）。

### 1.32 boardwire 落地（2026-11-26）

- **样子**：卡页脚的 ⋯ 是真控件；框的 ⋯ 里"留白"三档（紧 / 标准 / 松，没有悬停预览，见 ui-redesign.md「白板编辑规矩」）。

### 1.33 B4c 落地（2026-11-26）

- **聚焦看**（kb-app 新 `crates/kb-app/src/focus_view.rs`）：双击卡、回车、右键"打开"（canvas.rs `open_card`；录音视频照旧是放、自由文字照旧原地编辑）。卡从板上画着的矩形飞到露出来的白板正中（`place` 一处：宽 `[ui.focus] card_w` 640、窄窗两边留 `side`，高随内容、最高 `max_h` 0.8 倍白板高，再多在卡里滚）。纸按停下来的位置排好，飞的途中整块套一层 `Prim::Layer`（只有位移和缩放），`[motion] focus_view` 280；墨色罩 `[ui.focus] veil`（墨 24%）跟着淡入淡出，层 `layers::FOCUS`（闪卡页那一格，只盖白板露出来的那块）。板上那张空着：kb-scene `Ui::hidden`（不画、命中框照记，飞回时按它）。
- **字和编辑**：同一份页面排版，kb-scene `page::Sheet` 的 `half: bool` 换成 `mode: Mode { Full, Half, Focus }`；Focus 的纸取这张卡在卡片级的样子（`Doc.paper`），字取新 `[ui.focus_text]`（标题 26、正文 16.5），不画元信息、关系、纸底淡出，标题下空 `meta_gap` 就接正文。打字就是编辑页的 `page_typing.rs`（停手写回，板上的卡跟着变）；页的后台取法从 page_view.rs 抽成 `page_doc.rs`（`DocFetch`），两边各拿一份。打字时 Esc 也直接飞回（样张）。
- **展开**：卡右上角里面一颗圆钮（`float_bar/enter.rs` 的同一个摆法，加了图标参数；新图标 `Icon::Expand` / `[doodle.expand]`）→ `PageView::open(node, Origin::Card(inst))`；聚焦看留在下面，关纸回到它。
- **子白板**：`[camera] fit` 换成 `fill = [92, 84, 48]`（上、下、两边留白）和 `push = 1.14`；`[motion] camera` 换成 `subboard_fly` 320、`subboard_fade` 260。进 = 飞到铺满再换层，交叉淡化；退 = 换层后交叉淡化，镜头同时飞回（两段相加）。camera.rs 换层时记 `Switch`，stage.rs 收去做淡化（新 `subboard.rs`）：旧白板是窗口每帧画完交回 `Stage::keep` 的上一帧图元（挪进挪出，不复制），在下面放大（退时缩小）淡出，新白板在上面从缩小（退时放大）长回原大淡入。缩放越过门槛自己进出的不淡化；不交回 `keep` 的截图、bench 也不淡化。
- **Esc 顺序**（nav.rs `escape` 一个函数）：关纸 → 聚焦看飞回 → 收托盘 → 聚焦退一层 → 关树状图 → 取消连线 / 收右键菜单 / 浮条回一级 → 清选中 → 退出一层框。聚焦看开着时白板的快捷键（删除、F、N、I、缩放……）都不管，撤销重做照旧。
- **没做 / 和表里不同**：标题不能在聚焦看里改——E3 的编辑器只改正文块，标题不是块（编辑页也改不了），要改标题得先给 Session 加一种标题块；没有画笔条（只打字）。深色卡面的卡聚焦看时字仍是纸墨色（`[ui.focus_text]` 一份，不跟卡面换色）。截图 `--shots focus`（飞到四分之一、停稳、打字、进子白板淡化一半、退回淡化一半 × 两种窗口）。

## 2. 渲染要补的能力

性能门槛不变：一万张卡的白板，`scripts/perf-gate.ps1` 在 1280 和 1920 两种窗口都要 P99 ≤ 8 ms、最大 ≤ 16 ms。**不用任何模糊滤镜**（毛玻璃、背景模糊都不做）。

### 2.1 成对的影

- 已有：`Prim::Shadow` 走 vello 的 `draw_blurred_rounded_rect`。它是解析式的（每个像素算一个误差函数），不是对画面做模糊，也不要离屏纹理，开销和一个填充差不多。e1、e2 每层一个 `Prim::Shadow`，`spread` 已有。所以"烤好的影"在这里就是这个图元，不另做影子贴图缓存。
- 已有的省层规则（R2）照用：偏移和模糊都不到半个屏幕像素的层不出图元，模糊不到半像素的画成实心。
- `sheet.rs` 的层改成：环境影 → 接触影 → 面 → 棱（见 2.2）。厚度层、纸纹层删掉。

### 2.2 棱：三层实心，不裁剪

CSS 的 `inset 0 1px 0 #FFF, inset 0 -1px 0 墨12%` 在面里面画一道顶亮、底暗。程序里用三个同圆角的 `Prim::Fill` 叠出来，不用裁剪也不用描边：

1. 整块 `bevel.bottom`（墨 12% 先叠在面色上，算成不透明色）；
2. 往上收 `width` 的一块 `bevel.top`（白）；
3. 上下各收 `width` 的一块面色。

每张卡多两个填充。棱的宽 × 屏幕比例 < 0.5 px 时只画第 3 层（远看自然省掉）。kb-scene `sheet.rs` 画纸、kb-ui `paint.rs` 画控件，共用 `sheet.rs` 里同一个函数，不写两遍。

### 2.3 凹槽（well）

分段槽、拨钮槽（区域托盘和坐标面定稿改成浅槽，见 2.10）。用已有图元拼：`Prim::Clip`（槽的圆角矩形）→ 一个 `Prim::Shadow`，矩形放在槽的正上方外面（上沿贴着槽顶），它的模糊尾巴漏进槽里 1–2 px，就是内上影 → `Prim::Unclip` → 底边一条 `width` 高的白 60% 填充（同 2.2 的收边法）。不加新图元。白板上一万张卡里凹槽只有区域托盘（区域数量级是几十），开销可以忽略。

### 2.4 满版照片

照片卡、文件夹卡、远看封面：`Prim::Clip`（卡的圆角矩形）→ `Prim::Image`（已有，铺满裁中）→ `Prim::Unclip`，再在上面画棱。编辑页照片左右各出血 24：图的矩形比版心宽，裁到纸的圆角里。不加新图元。

### 2.5 字距、等宽数字

- `draw::Text` 加 `tracking`（em）。kb-render `text.rs` 建排版时多推一个 `StyleProperty::LetterSpacing(tracking × size)`；排版缓存的键加上它。
- 量字也要同一个值，否则量的和画的对不上：kb-scene `measure.rs`、kb-ui `measure.rs`、kb-app `measure.rs` 都走 kb-render 的同一个排版入口，V2 先核三处是不是共用一个函数，不是就并成一个。
- 等宽数字不用做（见 1.4）。万一以后换的字体数字不等宽，再给 `draw::Text` 加 `features`（parley `FontFeatures`，`tnum`）。

### 2.6 图标：线宽按屏上像素

- 现在图标用画笔（`pencil.rs`，有笔压）画，线宽跟着图标大小缩。j 要的是干净的墨线、圆头圆角、线宽固定 1.4 px（14 px 以下的勾 1.8）。
- 改法：`Prim::Line` 加 `cap` / `join`（圆头、圆角；vello 描边本来支持）；kb-scene `doodle.rs` 出图标时先把路径按图标大小放大，再用 `w_ico × dpr` 描边——描边宽不参与放大。kb-ui 的图标和白板上的线图（远看封面上的 GLYPH 屏上 30 px）都走这一处。
- 白板上"屏上粗细不随缩放变"的线（选中框、连线、对齐线）已有先例（连线 `dot` 半径是屏幕像素），统一成：样式里写屏幕像素，画的时候不乘 k。

### 2.7 子白板的交叉淡化、拖起的幽灵

- 子白板进出要"旧白板放大淡出、新白板淡入"260 ms；托盘和闪卡拖起时要整块半透明。都要"一组图元整体乘一个透明度、做一次仿射"。
- 加一对图元 `Prim::Layer { alpha, transform }` / `Prim::Unlayer`（和已有的 `Turn` 同一种配对写法；vello `push_layer`）。只在动画那几百毫秒里出现，两边各自按视野裁剪过，最多两层。

### 2.8 远看三档怎么省

- **近看**：原样缩小。省层规则把棱、接触影在小于半像素时去掉。
- **中间档**：每张卡只剩面 + 居中放大的标题（屏上至少 12 px，最多两行，放不下省略号）。照片卡只画照片，文件夹卡照片 + 名字。标题的排版按"屏上字号"取，缓存键里放取整后的屏上字号，缩放时不每帧重排。影只留环境影一层（接触影小于半像素自然没了）。
- **框摊不摊**（只有一条规矩，哪一层都一样）：框里多半的卡标题屏上读得出（≥ `[lod] read`，带回差 `band`）就摊开，读不出才收起；不看框自己多大、在第几层（`[frame] open / peek / nest / hysteresis` 删，只留 `budget`）。子框跟它里面的卡同时读得清，放大一点就摊开，不用拖出来。
- **地图档**：每个区域合成一叠（卡面 + 页签 + 底下露两张），里面的卡**一张都不出图元**：白板的裁剪（kb-scene `cull.rs`，后台线程算）在这一档按区域给一叠，图元数 = 区域数 × 约 8，和卡数无关。一万张卡在地图档的开销只看区域数。
- 切档按屏上大小（正文屏上字号、区域短边屏上像素），不按缩放倍数；带回差。样张的 0.5 / 0.3 在默认字号下就是"正文屏上 7 px"和"再小一档"，数写进 `[lod]`，见第 3 节 B2。
- 门槛：V2、B1、B2 各跑一次 perf-gate（V2 是棱多两个填充，B1 是区域托盘和照片，B2 是三档切换）。

### 2.9 V2 落地（2026-11-26）

- **已画**：2.1–2.7 都接上了，画法只有 `kb-scene/src/sheet.rs` 一处（`paint` 整个面、`face` 面 + 棱 + 凹槽、`under` 落影、`photo` 满版照片），kb-ui `draw_box` 也调 `under` + `face`，控件和卡是同一种材质。`[node.card]` 改成 `elev = "card"`、圆角 `$r_card`；`[ui.icon]` 线宽 `$w_ico`。
- **面上的纹样**（方格、横线、点阵、托盘、木框、颗粒）另有一处 `kb-scene/src/surface.rs`，画在 `sheet.rs` 的面之上、字之下，框的 `frame.rs open` 和浮条胶囊也调它。线宽是屏上像素，间距跟着纸缩放，屏上间距小于 legible 就淡掉；平纸一个图元也不多。
- **棱、凹槽**按 2.2、2.3 原样：底沿 / 顶沿色先叠在面色上算成不透明色；凹槽是"收边法画底沿亮线 + 槽里裁一块放槽顶外的模糊矩形"。凹槽现在只有样式写了 `elev = "well"` 才出（C 的分段槽、B1 的托盘接）。
- **满版照片**：编辑页照片改成左右各出血 `[ui.page_print] bleed`（`$s24`）、圆角 `radius`（`$r_m`），竖图收窄后居中；相纸、白边、歪斜、两层影的字段删了（旧 token `print` `sh_print*` 一起删）。白板的照片卡、文件夹卡、远看封面换成满版由 B1 / B2 调 `sheet::photo`。
- **字距**：`draw::Text.tracking` → parley `LetterSpacing(tracking × size)`，排版缓存键带上它。量字没有并成"一个函数"：白板卡片每帧要快，仍用 kb-scene 的估宽（每个字加 `tracking` 个字号）；界面的 `kb_ui::Measure` / `kb_text::Measurer` 多一个 `tracking` 参数。并掉的是**字体来源**：`kb_text::fonts::install` 开窗前装一次用户字体，渲染器、四处 `Measure`（聊天栏、面包屑、提案条、导航栏）、编辑页的 `Typesetter` 都从 `fonts::context()` 取同一批，`Renderer::new` / `Surface::new` 不再收字体列表。R6 留下的"三处量字没拿用户字体"就此解决。
- **图标**：`Prim::Line` 本来就是圆头圆角，没加 `cap` / `join` 字段。`doodle.rs` 不再走画笔（笔压、抖动），墨线直接出 `Prim::Line`，宽是调用方给的屏幕像素。卡片里的装饰图（大问号、清单的勾）仍跟着卡缩放（调用方乘 k），只有界面图标固定 `$w_ico`。14 px 以下的勾用 `w_ico_tick` 没接（现在没有那么小的勾图标）。
- **`Prim::Layer { clip, alpha, transform }` / `Unlayer`** 加了（vello `push_layer`），`Turn` 保留（纸叠和背卡的歪斜还用它）。还没有出图元的人，B 包的子白板交叉淡化、拖起幽灵接上。
- **删了**：`NodeStyle.{thick, grain_size, grain_max, tilt}`、`sheet::turn`、`Painter::grain`、卡和框的纸纹画法、`check-look.ps1` 的 V10（纸面亮度，算的是纸纹）。**没删**：`NodeStyle.grain`、`[frame] grain`、调色盘纹理格（`miniature::grain` 现在两格一样）留给 B4b；`mark` 留给 B4a；`Tile::Paper` 和 `paper-fiber.png` 留给闪卡封纸。
- `[frame]` 的 label / count 还没按 `[type]` 取字距（框的字样式整段读，没有"写没写"的信息），留给改框的包。

### 2.10 浅槽、连续曲率角（V4，主人 2026-11-26）

- **浅槽缺什么**：V2 的凹槽只有一层内影、亮线画在槽里面。浅槽多一层内影（同样是"裁进槽里 + 槽顶外一块模糊矩形"，再来一块）、亮线画在槽外底下（不裁，同 2.2 的收边法往下挪 `width`）。都在 `sheet.rs` 的 `face` 里按 `WellStyle` 的字段出，不加图元。
- **连续曲率角**：主人要苹果式的角（直边进弯角曲率不突变）。样张用 CSS `corner-shape: superellipse(k)`，k = 1 圆弧、2 ≈ 苹果角（实验台 `?s=board&v=j&lab=1`，只在样张里）。
  - 画法一处：`sheet.rs` 一个纯函数 `corner_path(rect, radius, k)`，每个角用几段三次贝塞尔逼近超椭圆，k = 1 时就是现在的圆角矩形。`Prim::Fill` / `Prim::Clip` 加 `corner: f32`（默认 1），kb-render 编码时 k ≠ 1 才走这个路径。面、棱三层、满版照片和槽的裁剪、选中框（B4a）都拿同一个 k，kb-ui `draw_box` 同样。
  - 落影仍走 `draw_blurred_rounded_rect`（解析式，只认圆角矩形）：影是模糊的，角形差别看不出，不为它改。
  - 主题：`NodeStyle.corner`，`[node.card]` 引 `$corner_card`。别的面（钮、面板、纸）先留 1，见第 5 节待主人定。
  - 省：屏上圆角小于一个阈值（进 `[lod]`）时退回圆角矩形；远看本来就小。V4 跑一次 perf-gate。
  - **V4 落地（2026-11-26）**：`corner_path` 放在 kb-scene `draw.rs` 不在 `sheet.rs`（它是 `Prim::Fill / Clip` 的 `corner` 的定义，check-deps 只许 kb-render 用 `kb_scene::draw`）；每个角一段三次贝塞尔（控制点让曲线中点落在超椭圆 45° 那点上，n = 2^k，同 CSS `superellipse(k)`；k = 1 正好是通常的圆弧逼近）。kb-render `encode::smooth` 把它编成路径，k = 1 仍走 kurbo 圆角矩形，直角平涂的 `encode::Batch` 不变。**和上面不同**：角形不是只给卡——主人补答说所有圆角面都要，所以 `NodeStyle.corner` 没写的取 `[global] corner`（`Theme::resolve` 先盖它），`[node.card]` 引 `$corner_card`（= `$corner` = 2）。胶囊和圆不靠数据，`sheet::corner` 看到圆角到了短边一半就退回 1；屏上圆角小于 `[lod] corner`（4 逻辑像素）也退回 1，阈值经 `Painter.corner_min`（= `[lod] corner × dpr`）传进 `sheet::paint`。焦点圈、选中框、描边（`Prim::Stroke`）还是圆弧（选中框归 B4a）。

- **圆角半径（PX4）**：半径是圆弧观感值，超椭圆实际铺开 radius × (1−1/√2)/(1−2^(−1/n))。

### 2.11 远看平涂一档（perftile，2026-11-26）

- 量出来的：平铺一万张（`fake::flat`）在全景平移，屏上四千到七千张纸形，界面线程每帧约 12 ms（白板 7.2 + 渲染提交 4.8）。白板里最贵的是每帧给几千个矩形重建命中用的 R 树（约 1.9 ms）和逐张画纸形（约 3.5 ms：查节点、查皮肤、两层冻住尺寸的影、淡墨条，共一万八千个图元）；连线每帧给所有候选线（几千条）都把走法换到屏幕，预算只留 150 条。渲染提交里每个小圆角矩形编码约 0.45 µs（kurbo 现算圆角曲线 + vello 每个绘制对象的固定开销）。
- 改法：纸形的短边屏上小于 `[lod] flat`（逻辑像素，默认 12）只出一块平涂的**直角**面（不查节点、不查皮肤），每张卡一个图元；影、棱、不到一像素的圆角、淡墨条、远看的图都不画。渲染器把连着的、同一种不透明色、直角的填充并成一条路径编码（kb-render `encode::Batch`；不透明同色合起来画和分开画一样，相邻两块之间也不再透出缝）。这是 2.8「地图档」之前的一步省法，B2 的区域一叠来了以后，这一档只剩没整理过、还没合成一叠的散卡用。
- 命中检测不再建 R 树（kb-scene `hit.rs` 逐个扫上一帧画出来的矩形，每帧只问几次）；连线的走法只给预算留下的线换到屏幕。
- 结果：同一段 P50 约 3 ms、P99 约 4 ms（白板约 2.5 + 渲染约 1）；平铺一万张的全景平移算进 perf-gate 门槛（`bench.rs`）。

## 3. 字体

- **默认字体只有一种：霞鹜文楷**（LXGW WenKai v1.530，OFL 1.1）。界面、白板、编辑页、聊天都用它，字重 400 / 500。
- 仓库里已经有：`assets/fonts/pb-hand.ttf` 就是霞鹜文楷 Regular 的子集（8202 个字形，改名 "PB Hand"，许可证 `OFL-LXGWWenKai.txt`）。样张的 `lab/fonts/LabKai-*` 是另一个只含样张用字的小子集（1284 字形），不能直接搬。
- 做法（V3）：
  - 从官方发布的 v1.530 Regular、Medium 各裁一份：常用字取《通用规范汉字表》一级 + 二级（6500 字左右）+ 现在 `subset-font.py` 的字表 + ASCII 和中文标点。改名 **"PB Kai"**（OFL 的保留字体名不许改过的字体用，和 PB Hand 同理），文件 `pb-kai.ttf`、`pb-kai-medium.ttf`，两份合计约 7–8 MB，编进程序（`fonts.rs` 的 `FONTS`）。
  - 不带全量：全量两份四十多兆，生僻字由字体列表后面的系统字体（雅黑）补，这个回退本来就有。
  - `pb-hand.ttf` 删掉（同一个字体的旧子集，没有 Medium）。`pb-serif*` 先留着给书页（EPUB 正文是书自己的排版，ui-redesign.md 说书页不套界面字距），RD5 定了再决定删不删。
  - 许可证：`OFL-LXGWWenKai.txt` 留着，文件头写上改名和子集的说明；关于窗口里列出字体和许可证（打包时一起做）。
- **Jost 不用**：j 的所有屏都是 `font-family: var(--font)`（Lab Kai），Jost 只在 a–c 旧版里出现。
- 设置里选字体（R6 机制）不变：选的字体插在 `font_ui` 前面。R6 留下的三处 `Measure` 没拿用户字体，随 V2 并掉（2.5 要把量字并成一个入口）。

## 4. 拆包

规矩：每包一个 worktree，简报附 [package-rules.md](../package-rules.md)。`default.toml` 按段分给包，同一波里两个包不改同一段；新字段只由 V1 加。"里子"和"外壳"分开：外壳每页一个摆放函数（输入窗口矩形和主题段，输出各块矩形），数都在主题的那一段。

### 4.1 地基（不等主人定布局，马上可以做）

| 包 | 做什么 | 文件范围 | `default.toml` 段 | 先后 | 模型 |
|---|---|---|---|---|---|
| V0 `vdocs` | 按第 5 节改各设计文档（主人回答待定项后） | `docs/design/{editor,inbox,views,reading,recall,visual,space,ink,visual-language,restyle-build}.md` | 不改 | 随时，和代码包并行 | Sonnet |
| V1 `vtokens` | 1.1–1.8 全部：新类型、`oklch()` / `mix()`、`region`、`[elev.*]`、`[type]`、`[ease]`、`[palette*]` 和别名、`[tokens]` 重写；`Ease::Bezier`；`check-theme.ps1` 新规矩（偶数格、只引成对高度、字重两档、区域色只从 `[palette]` 来）、删红色相关规矩；三份风格文件跟着改名 | kb-theme `color.rs` `style.rs` `theme.rs` `load.rs` 新 `region` `type_rule`；kb-motion `ease.rs`；`assets/theme/default.toml`、`styles/*.toml`；`scripts/check-theme.ps1` | `[tokens]` `[palette*]` `[region]` `[elev.*]` `[type]` `[ease]` `[motion]` `[ui.state.*]` | 第一个，单独 | Opus |
| V2 `vdraw`（已做，见 2.9） | 第 2 节：`sheet.rs` 新层次、棱、凹槽、满版照片的裁法、`draw::Text.tracking` + kb-render 字距、量字并成一个入口（含 R6 三处）、`Prim::Line` 圆头、图标线宽按屏上像素、`Prim::Layer`；perf-gate | kb-scene `sheet.rs` `draw.rs` `painter.rs` `measure.rs` `doodle.rs`；kb-render `encode.rs` `text.rs`；kb-ui `paint.rs` `measure.rs` `icon.rs`；kb-app `measure.rs` | `[node.card]` `[node.label]` `[ui.icon]` | V1 后 | Opus |
| V3 `vfont` | 第 3 节：裁 PB Kai 两份、`fonts.rs`、删 pb-hand、`subset-font.py` 字表、许可证说明、量数字宽 | `assets/fonts/*`、kb-render `fonts.rs`、`scripts/subset-font.py` | 不改（字体 token 由 V1 写成 PB Kai） | 和 V2 并行 | Sonnet |
| C `vctl`（已做，见 1.10） | 控件：胶囊钮、圆钮、方钮、墨色实心钮、分段（槽 + 凸起当前档）、片、拨钮、勾选、菜单 / 小纸条（行悬停垫 `inset`）、焦点圈；状态只在 `[ui.state.*]` 写一次 | kb-ui `widgets/{button,icon_button,chip,menu,tabs}.rs`，新 `widgets/{segmented,toggle,check}.rs`（旧 tabs 部件已改名为 segmented），`paint.rs`（焦点圈） | `[ui.button*]` `[ui.icon_button*]` `[ui.menu*]` `[ui.tab*]` 新 `[ui.segmented*]` `[ui.toggle*]` `[ui.check*]` `[ui.chip*]` | V2 后 | Opus |
| V4 `vwarm`（已做，见 1.12、2.10） | 1.12 + 2.10：暖白九个 token、`sink` + `[elev.sink]`（`WellStyle.{shadow2, lip}`）、`[region] tray`、连续曲率角（`corner_path`、`Prim::Fill/Clip.corner`、`NodeStyle.corner`、`$corner_card`）；perf-gate；离屏截图对样张 | kb-theme `style.rs` `load.rs`；kb-scene `sheet.rs` `draw.rs`；kb-render `encode.rs`；kb-ui `paint.rs` | `[tokens]` `[elev.*]` `[region]` `[node.card]`（只加 `corner`） | C 后、B1 前 | Opus |

### 4.2 白板（里子为主）

先核现状（2026-11-25 读 kb-app `interact.rs` `canvas.rs`）：已有单击选中、Shift 加减选、拖卡移动、空白处拖 = 框选、右键 / 中键拖 = 平移、双击、四角改大小（`Grip`）、拖线连卡、拖进框、拖线弯把手、调色盘（`paint_bar`（已拆成 float_bar/），选中后跟在下方）、Esc 关编辑页 → 退聚焦 → 飞出一层框。下表只列缺口。

| 包 | 做什么 | 文件范围 | `default.toml` 段 | 先后 | 模型 |
|---|---|---|---|---|---|
| B1 `vboard`（已做，见 1.18） | 白板的样子（画法；选哪种由 B4b 的浮条写进实例覆盖）：卡（面 + 棱 + e1，V4 的连续曲率角，标题均衡分行、窄卡降一档）、卡面五种（纯白 / 淡色底 / 便利贴 / 卡纸 / 深色）、边框三档、标题装饰四种（无 / 荧光笔 / 下划线 / 页签）、区域样式三种（浅槽，无边线，见 1.12 / 只有边线 / 无）和区域名（前面彩色小签）、做成闪卡的卡底下多露一张卡边、满版照片卡、文件夹卡（收起的框：照片 + 名字 + 页签）、连线（屏上粗细、两头点）；数都在 ui-redesign.md「白板编辑规矩」；旧皮肤（numeral、qmark、rule、say、backs…）按 j 重画或退役，见冲突第 15 条 | kb-scene `node.rs` `frame.rs` `edge.rs` `slots.rs` `skins/*`、`space.rs`（托盘）；kb-app `paper_shots.rs`（演示白板换成样张那块） | `[node.*]` `[skin.*]` `[kind.*]` `[frame*]` `[edge*]` | V4 后 | Opus |
| B2 `vfar`（已做，见 1.19） | 远看三档（2.8 和 ui-redesign.md「远看规矩」）：切档按屏上大小；中间档居中标题；地图档区域一叠 + 封面（第一张照片铺上 56%，否则 `@tint` 底 + 线图）+ 区域名放大到方框宽；区域名小于 13 px 放大并垫桌面色；线从叠之间走、加深一档；删 `[lod] greek / tiny` 的淡墨条 | kb-scene `lod.rs` `board.rs` `space.rs` `frame.rs` `cull.rs`，新 `cover`（封面一个文件） | `[lod]` `[frame.stack]` 新 `[frame.cover]` | B1 后 | Opus |
| B3 `vchrome`（已做，见 1.11） | 顶部胶囊导航（六项 + 右上四枚，当前项浅底，"我"只在个人页凸起）替换左侧窄栏；聊天面板（面板色 + e2、会话名当标题 + 小箭头、两枚小圆钮、过去的对话盖住消息、收起到左下圆钮 + 黄点、选取模式 + 操作条）；每层摆放一个函数 | kb-ui 旧侧栏部件 → 新 `widgets/navbar.rs`，`widgets/chat_list.rs`；kb-app `layers.rs`（摆放）、`page.rs`（`Nav` 项）、`chat/view.rs` `chat/mod.rs` | `[ui.sidebar*]` → `[ui.nav*]`，`[ui.chat*]` | C 后 | Opus |
| B4a `vgesture`（已做，见 1.19） | 手势缺口：普通拖空白 = 平移、Shift 拖空白 = 框选（卡碰到就选、区域要整块进来）；近看点区域名选中区域（远看仍飞过去）；按下的卡到最上层；8 个手柄（照片只 4 角）、抓取范围两倍；最小尺寸；改大小时动的边吸 8 格，Shift 锁比例、Alt 从中心往两边长，正文边拉边重排、截在整行，指针旁一枚"宽 × 高"小签；移动吸 8 格 + 只拖一张时先吸别的卡的边 / 中线并画对齐细线；选中抬一点、按住再抬一点（只动位移和影）；框选框一根细线 + 淡底；选中框（屏上粗细不变，圆角和角形跟着卡走，调 V4 的 `corner_path`；锁住的淡墨 + 小锁）取代四角裁切线；手柄角压边、边太短只留四角、指针随手柄方向。数见 ui-redesign.md「白板编辑规矩」 | kb-app `interact.rs` `canvas.rs`；kb-scene `highlight.rs` `hit.rs`，新 `snap`（吸附规则一个文件，纯函数） | `[state.selected]` 新 `[edit]`（ED 表的数） | B1 后，可和 B2、B3 并行 | Opus |
| B4b `vfloat`（已做，见 1.23） | 直接新建便签的按钮（主人 2026-11-26，见第 5 节末）；两级浮条（ui-redesign.md「白板编辑规矩」浮条、预览两行，主人 2026-11-26 定稿）取代 `paint_bar`（已拆成 float_bar/）：一级一排图标钮、钮上画着当前值——卡：颜色 · 卡面 · 边框 · 标题 · 字号 · ⋯；区域：颜色 · 样式 · 封面 · ⋯；混选：颜色 · ⋯；点一颗原地展开成这一类选项 + 左边返回箭头，选了不收；指着选项先预览、移开还原；顶上放不下放下面。"⋯"：连线、复制、锁定、闪卡、删除（区域没有连线、闪卡）；右键只放操作，卡多"打开"（聚焦看），文件夹 / 区域多"进入"；选中文件夹 / 区域时右上"进入"圆钮；删除规则（删卡连线一起删、删区域卡留下）。数据先核：卡面、边框、标题装饰、字号档、锁定、区域样式、封面有没有现成实例覆盖字段或命令，缺的加 | kb-app `paint_bar`（已拆成 float_bar/） → 新 `float_bar`，新 `board_menu`；kb-command 视缺口加命令文件；kb-domain 实例覆盖字段 | `[ui.paint_*]` → `[ui.float_bar*]` | B4a、C 后 | Sonnet |
| B4c `vsubboard` 子白板和聚焦看 | 打开分三级（单击选中 → 双击 / 回车聚焦看 → 展开进沉浸编辑页）。**聚焦看**：卡从原位 FLIP 到中间放大（只动位移和缩放），白板压一层墨色罩（不模糊），板上那张先空着；标题、正文直接改，复用 E3 的编辑器（kb-text），随打随写回；右上"展开"进沉浸编辑页（S1 外壳，没合前用现在的编辑页），关纸回聚焦看；点罩子或 Esc 飞回。**子白板**：文件夹卡、区域双击照旧进——镜头先飞到铺满，再交叉淡化，退回反着走。Esc 顺序一个函数：关纸 → 关聚焦看 → 取消连线 → 关右键菜单 / 浮条回一级 → 清选中 → 退回上一层。数见 ui-redesign.md「白板编辑规矩」 | kb-app `camera.rs` `nav.rs` `board_page.rs`（Esc 处并成一处），新 `focus_view`；kb-scene 只用 `Prim::Layer` | `[motion]` 子白板、聚焦看几项，`[camera]`，新 `[ui.focus]` | B4b 后（Esc 顺序要菜单在） | Opus |

### 4.3 各屏（外壳为主；主人可能改布局，摆放每页一个函数）

| 包 | 对应 roadmap 原包 | 改什么 | 文件范围 | 先后 |
|---|---|---|---|---|
| S1 `vpage` 沉浸编辑页外壳 〔已做，见 1.15〕 | E2（已合）的外壳；E3 进行中不动 | 打开笔记时导航、聊天、白板退下，只剩纸（宽 720，顶 64，圆角 l，e2，正文 17 / 1.95、小标题 20、标题 30，底部淡出带 + 状态行）；左上返回 + 路径；右上"＋"开空白纸，路径"收集盒"，纸底图片钮（语音、附件没做）；inbox.md 的记录页并进这里（Ctrl+Alt+N 打开同一张空白纸）。"一半"只留给阅读页 | kb-scene `page/layout.rs`（`paper` 一处）`page/head.rs`；kb-app `page_view.rs` `layers.rs`（退下） | E3 合后、B3 后 |
| S2a `vinbox` 收集盒页（已做，见 1.19） | IN5 的收集盒页部分 | 收集盒的一项可以是笔记也可以是白板（第 5 节主人定）；顶行、时间 / 主题切换、卡列（340 / 28 / 14，1–3 列）、角注行、去处色签即按钮（飞走）、"昨晚整理"一行 + 逐张撤回、语音 / 照片 / 附件卡 | kb-app 新 `inbox_page`；kb-scene 卡列排法新文件；`[ui.inbox*]` | B1、C 后；"撤回"先核整理日志有没有按批撤销 |
| S2b `vtray` 白板托盘（已做，见 1.27） | IN5 的"拖到白板"部分（取代 inbox.md §4 的半页滑动） | I 键 / 点"n 条待整理"叫出；底部升起；一行横滚；拖起幽灵（`Prim::Layer`）、放下 = `place`；连续拖 | kb-app 新 `tray`；`[ui.tray*]` | S2a 后 |
| S3 `vimport` 导入导出界面（已做，见 1.28） | IN5 的导入进度 + 待设计的"导出" | 拖文件进窗的蒙层和虚线托盘、进度行（n / 总数、细条、×）、卡逐张落入、"取文字"慢跳墨点；设置页"导出"三态。后端缺口：导出还没有设计和命令（roadmap 待办"导出"），先开一个 EX1 后端包（Markdown + 附件、JSON Canvas）再做界面 | kb-app `drop_in.rs`、导入进度处；设置页导出一节 | IN3、EX1 后 |
| S4 `vsearch`（已做，见 1.13） | E6 | 外观换成 j：蒙层桌面色 62%、面板 640 宽、输入行 68 / 22 号 500、两组、行首内嵌色小块、命中字只加深 + 淡下划线、当前条 = 卡面 + 棱 + e1 | E6 原范围（kb-app `search.rs`、kb-ui 浮层、查会话命令）；`[ui.search]` | C 后，E6 未开就直接按本页开 |
| S5 `vsettings` 〔已做，见 1.17〕 | E7 | 小节换成：字体、外观、画笔、AI、备份与同步、导出；控件只四种（样张块 / 分段 / 拨钮 / 名字……值）；外观 = 三张小桌面（暖白 / 冷灰 / 深色，走 `[look] style`，三份由 V4 出）+ 便签色三颗；备份与同步那节等 B / S 包有了再出 | E7 原范围；`styles/` 换成三份桌面风格 | C 后 |
| S6 `vhome`（已做四块，见 1.21；剩每块点开改、页面改名） | P13、VW8 | 四张纸（今天 / 待确认 / 学习进度 / 最近），一个摆放函数（放得下三列 340 才排三列，最宽 1180）；每块是一个视图组件（today 列表、整理提议、进度、最近画廊），顶行只有日期 + 周几。〔VW3 已搭好页面机制（views.md VW3 行）：主页 = 第一张自建页面，kb-app `user_page/`，摆放 `place.rs`，数 `[ui.user_page*]`（不是 `[ui.home]`），格子 `[page]` 30 × 40；导航"主页"开它、开机先看它；页底"我的页面"+ 新页面 + 加一块；固定比例（窗口窄时整页缩小，不重排成两列），S6 只剩四块内容（`home.toml` 换成样张四块，等 VW8 的 `progress` / `waiting` 来源和 VW4 的画廊）、"每块显示什么点开改"、页面改名〕 | kb-app 主页页面文件、`views`；kb-scene `components/view/` 用到的画法；`[ui.home]` | VW2 后 |
| S7 `vread`（已做，见 1.24） | RD4、RD6（RD5 只换字体规则） | 书架（书脊一排、悬停抽出、点了转成封面朝前——vello 是二维的，转身用横向缩放 + 错切近似透视，不上三维）、阅读页沿用沉浸外壳 + 一半 / 铺满、顶栏三枚圆钮、"摘"方钮、书上朱红细线（几何线、首尾收细，不走画笔）+ 四角裁切线、摘录卡、回跳 | RD4 / RD6 原范围；`[reader.*]` `[ui.reader]` | S1 后 |
| S8 `vme`（已做，见 1.16） | 新（roadmap 没有） | 个人页：记录卡（总数、连续、本月、一年格子只用墨色深浅、各区域分段条）、AI 卡（本月花费、按天的柱，数据来自 T1 的用量记录）；备份与同步卡主人先不做 | kb-app 新 `me_page`；kb-command 只读出数（按天张数、按天用量）若没有就加 | B3 后；备份那块等 B 包 |
| P12a `vrecall` 闪卡数据 | P12 | 卡包（用户建、子卡包、换色；收集盒是固定一包）、"做成闪卡"标记、三档评分到 FSRS 的对法、AI 出的待收卡，写进 recall.md 再动代码 | kb-domain `recall`、kb-command `review*` 和新命令、`docs/design/recall.md` | 随时（不等界面） |
| P12b `vdecks` | P12 | 闪卡首页（主人 2026-11-26 定稿）：顶行今天（到期总数、分段条、开始）；左栏卡包画成文件夹（封面照片，没有就卡包色渐变 + 线图）；悬停那包，右栏换成它的卡飞出来浮着；点文件夹 = 开始复习这一包（没到期就打开），封面左上小圆钮 = 进卡包；打开卡包 FLIP、网格、3D 翻面（横向缩放近似）、筛选 / 排序、拖卡到卡包、多选、搜索、AI 出的卡。数见 ui-redesign.md「闪卡规矩」 | kb-app 新 `recall_page/`；`[ui.recall*]` | P12a、C 后 〔首页已做，落地和没做的见 1.14〕 |
| P12c `vreview` | P12 | 复习：沉浸外壳、进度点；返回回到进来的那页（卡包页或首页）；揭开默认翻面（折角、绕竖轴换成上问下答），撕封纸是设置里的另一种（封纸是唯一带纸纹的面，复用平铺纹理）；四种题型（选择、填空判完自动评分，作答自评；数据 P12d 已合）；拖卡评分、三颗评分钮、换卡 ‹ ›、飞走落堆、结束三堆 | kb-app `recall_page/` 的复习文件；`[recall.seal]` `[motion]` 闪卡几项 | P12b 后 〔已做，见 1.19〕 |
| S10a `vplan` 四象限 + 目标带（已做，见 1.20） | P14、VW4（matrix）、VW6（目标树的数据） | 顶行两档开关；目标带（长期卡里内嵌中期块，颜色一路往下传）；坐标面一块浅槽（1.12）、两根轴、卡按 u / v 放、拖动连续不吸附、拖到中期块挂目标 | kb-app 规划页文件；kb-scene `components/view/matrix`；`[ui.plan*]` | VW2 后；数据见冲突第 10 条 |
| S10b `vweek` 周历（已做，见 1.26） | VW5（calendar 的周视图） | 一屏一周、整点线、今天列 `today`、现在线、事件块（`@event` 底 + 细条）、矮了并行、重叠错开、拖动吸 15 分钟、拖底边改结束、待安排拖进格子 | kb-scene `components/view/calendar`；`[ui.week*]` | S10a 后 |

### 4.4 先后

V1 → V2 ∥ V3 → C → V4 → B1 → B2 ∥ B3 ∥ B4a → B4b → B4c（B3 已在 C 后先合）。V0、P12a 随时。屏：S4、S5 在 C 后就能开；S1 等 E3 合入和 B3；S2a → S2b；S3 等 IN3 和 EX1；S6、S10a 等 VW2；S7 等 S1；P12b → P12c。每合一包照老规矩出离屏截图：每个缩放档、两种窗口，对照样张同名截图（`node lab/shoot-v3.mjs`）。

## 5. 冲突和待主人定

判法：样子和交互以 ui-redesign.md 为准；数据和命令以现有设计为准，除非主人的规矩已经改了（例如收集盒"AI 只摆有把握的"）。每条写明要改哪份文档（V0 做）。

1. **导航**：editor.md「侧边导航」是左边一条窄图标栏（白板、会话、搜索、收集盒、阅读、回忆、自建页面、设置）。j 是顶部胶囊条六项（主页 / 白板 / 日程 / 闪卡 / 阅读 / 收集盒）+ 右上四枚（搜索、＋、设置、我），没有"会话"（对话栏自己就是）。j 赢。改 editor.md「侧边导航」、extending.md 的页面行说明（页面表不变，只是画在胶囊条里）。**待主人定**：自建页面（views.md「页面」）放在哪个入口。 〔V0 已同步，自建页面入口仍待主人定〕
2. **编辑页**：editor.md 是双击原地放大、铺满 / 一半、杂志版心偏左、手写大标题 46、宋体正文、每页一处红、右上画笔工具条、右边宽页边给笔迹。j 是沉浸：其余全退下、纸居中宽 720、文楷 30 / 20 / 17、没有红、纸外只有返回 + 路径、"⋯"、状态行。j 赢，"一半"只留给阅读页。改 editor.md「编辑页」「主题段」。画笔工具放哪已定（纸下、可拖，E5 已做，见 1.29）；纸边仍待定：720 宽的纸边还留不留给页边笔迹（页边 84 写长批注会被截，纸宽待主人定）。 〔V0 已同步，两处待主人定未动〕
3. **红色**：visual-language.md、editor.md、views.md 都有"每屏一处红"（views.md 还有一张"每种画法红在哪"的表），restyle-build.md 有"每卡至多一处红、红面积 ≤ 0.5%"的待定问题。j 界面近乎无色，颜色只来自内容和区域色，唯一的红是书上的摘录线。j 赢。删 views.md「样子」那张表、editor.md 的红；`check-theme.ps1` 的红色规矩由 V1 删；roadmap「待主人定」里定稿视觉那条作废。 〔V0 已同步 visual-language / editor / views / restyle-build；check-theme 归 V1，roadmap 归协调者〕
4. **字体**：visual-language.md 是手写标题（PB Hand）+ 宋体正文（PB Serif）+ 雅黑控件。j 全部霞鹜文楷 400 / 500。j 赢。改 visual-language.md「字体」（整页标作已被取代）、editor.md 设置页字体小节的"自带两份"。 〔V0 已同步〕
5. **远看档位**：visual.md 5.3、space.md 规则 3 / 7 是标签级 / 卡片级 + 字太小时画淡墨条（`[lod] greek / tiny`）+ 收起的框按屏上大小分目录卡 / 微缩 / 摊开。j 是三档：缩小原样 → 只剩居中标题（屏上至少 12 px，不画淡墨条）→ 区域合成一叠带封面。j 赢样子；"按屏上大小切档、带回差"这条机制留着（样张的 0.5 / 0.3 换算成屏上字号）。改 visual.md 5.3、space.md 规则 3、7。 〔V0 已同步〕
6. **选中的样子**：现在 `[state.selected]` 是四角裁切线 + 上浮。j 是墨色 1.5 px 选中框、屏上粗细不变，锁住换淡墨 + 小锁。j 赢。书上框过的区域仍是四角裁切线（j 自己的阅读规矩），不冲突。改 visual.md 状态那段。 〔V0 已同步〕
7. **拖空白处**：现在左键拖空白 = 框选，右键 / 中键拖 = 平移。j 是左键拖空白 = 平移，Shift 拖 = 框选。j 赢（B4a）。右键在 j 里是菜单，所以右键拖平移去掉、中键拖保留。改 space.md / canvas 交互说明里写到框选的地方。 〔V0 已同步，space.md 加了手势一条〕
8. **收集盒**：inbox.md §3 是单独的"记录页"（Ctrl+Alt+N、写完落进右下一叠）；j 是右上"＋"开一张沉浸空白纸，关掉进收集盒——并成一个（S1），快捷键打开同一张纸。§4 是收集盒页滑到一半、左边露白板来拖；j 是白板上从底下升起的托盘（S2b），收集盒页自己不拖。草稿卡在 inbox.md 是虚线框；j 的卡无描边。j 赢样子；查询、`place`、"只摆有把握的"这些数据规矩不变。改 inbox.md §3、§4，§8 第 1 问已被主人回答（删）。 〔V0 已同步〕
9. **主页**：views.md 的主页是"页面区域"上用户自己摆的组件（`home.toml`）。j 是固定四张纸、一个摆放函数。不算真冲突：四块仍是视图组件，只是摆放先由主题数决定，用户自己搭页面往后放。改 views.md「页面」加一句。**待主人定**（roadmap 里攒着的）：打开软件先看到主页还是白板。 〔V0 已同步，打开先看哪个仍待主人定〕
10. **日程 / 四象限的数据**：views.md 的四象限按字段分四格（`importance`、紧急手动标还是按截止日期算，待定），默认规划页是目标树 + 本周日历 + 四象限 + 今天待办拼在一页。j 是"位置就是优先级"：每张卡存连续的紧急 u、重要 v（0–1），象限由位置决定；规划页两档切换（四象限 / 本周），目标带三层。主人的新规矩改了数据：u / v 存成两个普通属性（建议 `urgency`、`importance`，0–1 小数，`set_property` 可撤销），"紧急手动还是自动"那个待定问题随之作废（手动，靠拖）。周历事件要有结束时间：属性加 `end`（和 `due` 同一种日期带时刻）。改 views.md「存什么」「样子」、properties.md 登记两个键和 `end`。 〔V0 已同步〕
11. **阅读**：reading.md 书架是"书卡平铺"，摘录线走画笔（`[pencil.brush]`）。j 是书脊一排 + 转身，摘录线是几何细线首尾收细、朱红 `#D4472A`。j 赢。reading.md 的三个待定问题被 j 回答了：读书时其余都退下（沉浸）、朱红下划线、竖着连续滚。改 reading.md §2，删 roadmap「待主人定」里阅读那条。 〔V0 已同步 reading.md；roadmap 那条归协调者〕
12. **闪卡**：recall.md 的自评是四档（again / hard / good / easy），j 是三颗钮（忘了 / 模糊 / 记得）——对成 again / hard / good，不给 easy（技术取舍，P12a 写进 recall.md）。j 的卡包、子卡包、"做成闪卡"、AI 出的待收卡在 recall.md 里没有数据设计，P12a 补。roadmap P12 写侧边栏"回忆"，j 叫"闪卡"。 〔V0 已同步 recall.md，卡包数据 P12a 补〕
13. **设置**：editor.md 的小节是字体 / 纸 / 画笔 / AI，标题下一笔红；"纸"选 `styles/*.toml`（ink、blueprint、bauhaus）。j 是字体 / 外观 / 画笔 / AI / 备份与同步 / 导出，没有红；外观是三张小桌面（冷灰 / 暖灰 / 暖纸）+ 便签色。画笔颜色 editor.md 说是六类色板的墨色，j 是墨 + 七个区域色。j 赢。旧三份风格退役进 `retired/`，`styles/` 换成三份桌面。改 editor.md「设置页」「画笔种类和颜色」、ink.md 的颜色名单。 〔V0 已同步〕
14. **对话栏**：editor.md 说聊天是桌面上的一列字（用户的话是白纸片，AI 写在桌面上）。j 是浮动面板（面板色 + e2）、右侧冷灰气泡、AI 纯文字、可收起到零宽。j 赢。改 editor.md「侧边导航」末段、chat-ai.md 若写了样子。选取模式的"做成白板""放进收集盒"要先核有没有现成命令（多半复用聊天建白板的那条路），缺的 B3 里加。**待主人定**（ui-redesign.md 已记）：完整对话页的入口和样子。 〔V0 已同步，完整对话页仍待主人定〕
15. **卡片构图**：restyle-build.md 2.2 的一套皮肤（右上大数字、粗墨问号、粗墨横线、手写一句、背卡歪着、行号栏）都是纸面编辑风格。j 只定了卡的材料、卡面三种（浮条里）、标题装饰（card.html 六种）。B1 先把现有皮肤的颜色、字、线换成 j 的令牌，构图保留；明显属于旧风格的（粗墨横线、红问号、手写一句）退役。**待主人定**：card.html 里卡面四种（纯白 / 卡纸 / 淡色底 / 深色）而白板浮条只给三种（纯白 / 淡色底 / 便签），标题装饰六种从哪里选——是不是都进"⋯ › 样式"。 〔V0 只给 restyle-build.md 加了作废提示；构图和卡面待主人定，B1 做〕 〔2026-11-26 定稿已回答：卡面五种、标题装饰四种（无 / 荧光笔 / 下划线 / 页签）、边框三档，都在浮条一级钮里，B1 画、B4b 接〕
16. **连线两头**：roadmap 待定"小圆点还是箭头""干净细线还是钢笔线"。j 是干净细线、两头小圆点，被回答了。删 roadmap 那两条。 〔未做：只涉及 roadmap，归协调者〕
17. **色板名和红**：主题的六类色板（fog…rose）+ 一档点睛红，和 j 的七个 OKLCH 区域色不是一套。按 1.6 换成七色 + 别名，数据不动。改 visual.md 5.2b 调色盘。 〔V0 已同步〕
18. **动效**：`[motion]` 现有时长（110 / 160 / 220 / 420）和曲线 vs j 的三档时长、三条曲线，子白板 320 + 260 vs 现在飞进框 420。j 赢（V1、B4c）。改 visual.md 5.7。 〔V0 已同步〕
19. **搜索**：editor.md「全局搜索」写大号宋体、Shift+回车飞到白板。j 没写 Shift+回车。字体按 j；Shift+回车是命令层的东西，留着。 〔V0 已同步〕
20. **个人页、主页的数据来源**：个人页要"按天张数""按天 AI 用量""设备列表"——前两个有数据（`created`、T1 用量表），设备列表要等同步（S 包）。**待主人定**（ui-redesign.md 已记）：一年格子用墨色深浅还是区域色。 〔无文档要改，仍待主人定〕

### 主人 2026-11-26 定

- 打开软件先看主页。
- 沉浸编辑页的画笔工具条放在纸的下面，可以拖动挪位置。
- 个人页一年格子用墨色深浅（协调者推荐：颜色留给区域）。
- 主页就是第一张自建页面：默认照样张摆四块；可以加块、删块、拖动换位、拉角改大小（自动对齐），每块显示什么可以点开改。另外的自建页面从主页最下面一行"我的页面"进，同一套做法。导航不加项。（S6 照此做，用 VW 的页面机制。）
- ~~卡片样式：选中卡后浮条上是调色板（七个区域色 + "跟框走"）；"⋯"里放标题装饰和卡面样式。~~ **已被同日定稿取代**：两级浮条，卡面、边框、标题、字号各一颗钮（见 4.2 B4b、ui-redesign.md「白板编辑规矩」）。颜色仍是七个区域色 + 跟框走，卡面五种都可选。
- 收集盒里可以有白板：每本书一块读书白板，建在收集盒里；收集盒卡 = 白板缩略 + 书名 + 摘录张数，点开回这本书的阅读页；照建议或从托盘拖上板后变成区域里的文件夹卡（ui-redesign.md 收集盒规矩「白板」、阅读规矩「书的白板」）。S2a / S2b / S7 的数据层要让收集盒的一项可以是白板，不只是笔记（reading.md、inbox.md 第 1 节已记）。阅读页右边可换别的白板；阅读页和沉浸编辑页左下角小圆钮叫出 AI。
- 完整对话页先不做；聊天栏的"选几轮做成白板"已够用，主人以后想要再说。

### 定稿后补答（样张窗口转主人，2026-11-26）

- 连续曲率角用在所有圆角面：卡、纸、文件夹、面板、菜单、浮条、浅槽、方钮；胶囊和圆仍是正圆。超椭圆 k ≈ 2（1 = 圆弧），半径照 ui-redesign.md 不变；主人以后调再转。归 V4。
- 设置"外观"三张桌面：**暖白（默认）/ 冷灰 / 深色**。冷灰 = 旧冷色一套（89ec3a5 之前的 material.css）；深色 = `lab/v3-look-dark.css`（暖炭底、中心柔光，纸面自己换回象牙纸 token，卡包色降明度保彩度）。主题要能整套换：桌面、面、内嵌、墨、影色。V4 把这九个 token 做成可整套换的三份（`styles/` 三个文件，走 `[look] style`）；S5 只做选择界面。
- 主人 2026-11-26 要：把画笔小纸做完整——粗细滑杆（色点下面）、透明度、橡皮擦大小、收藏常用的笔 / 颜色，换 j 样子；默认笔和颜色进设置页"画笔"一节（S5）。新包 `vpen`，S1 合后开（S1 把笔条放到纸下面）。〔vpen 已做（2026-11-26）：粗细 / 透明度滑杆、橡皮擦大小、收藏、调色板（主人追加：当前色一格，点开就地展开调色板 + 自选色），样子和存法见 ink.md「工具条」；默认笔和颜色归 S5〕
- 主人 2026-11-26 要：选颜色的地方用**调色板**（不是一排几颗色点）：当前色一枚，点开就地展开一格一格的预设色（七个区域色源 + 墨 / 中性，各几档明度）和自定义取色、最近用过的色。做成 kb-ui 一个可复用部件（vpen 先做给画笔，B4b 浮条的卡 / 区域颜色复用）。
- 主人 2026-11-26 定规划页摆法：**上面两栏 = 长期目标 | 中期目标，下面 = 四象限，短期目标（和待办）挂在四象限里**。一层挂一层：中期挂长期、短期挂中期（复用包含关系）。点一个长期目标，中期那栏只亮它下面的；点一个中期目标，四象限里只亮挂在它下面的；四象限里的卡带它所属中期的色签；把四象限里的卡拖到中期那栏的某张上 = 挂上去。取代 S10a 原来的"目标带（长期卡里内嵌中期块）"。
- 主人 2026-11-26 定：**圆角调大一点**（k=2 连续角在 r16 上看着像 8–10，比样张方）：各圆角 token 按观感放大到和样张一样圆，k 不变，归 PX4，出截图对样张。**便利贴颜色用户自己调**：新建默认便签黄，浮条调色板（vpen 的 palette）可换任意色，也可选"跟区域"；归 B4b。
- 主人 2026-11-26 改：**区域不要凹下去的浅槽，换成微微浮起的大卡纸**（比桌面略浅、留一丝区域色、很淡很低的影，比卡低一档，没有内影和槽外亮线）。取代 1.12 / 2.10 里区域那条浅槽；B2（vfar）顺手改，四象限坐标面在 PX4 跟着换。
- 主人 2026-11-26 要：白板上一个**直接新建便签**的按钮（一点就在视口中心或光标处落一张便利贴卡面、区域色或便签黄的卡，马上可打字），不用先建卡再换卡面。归 B4b；按钮放哪、快捷键由样张窗口定。
