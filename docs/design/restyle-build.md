# 施工方案：整体视觉换成定稿

> **2026-11-26**：外观已改按 [ui-redesign.md](ui-redesign.md) 重做，施工见 [restyle-v3.md](restyle-v3.md)。本页"每卡至多一处红"、手写 / 宋体字体层、纸面编辑风构图作废（构图哪些留、哪些退役见 restyle-v3.md 第 5 节第 15 条）；token 分层、设置接法等机制仍可参考。

目标样子写在 [visual-language.md](visual-language.md)（材质、颜色、字体、档位、构图、打磨清单）；本页只写怎么从现状换过去：主题 token 怎么改、哪些画法要改、怎么验收、怎么拆包。进度和包的状态只记在 [roadmap.md](../roadmap.md)。

样张：`refs/directions/chosen.html`（= a13）。换算：**世界单位 = 样张 px × 0.775**（样张卡宽 284 ↔ 白板卡宽 220）。保留现有卡宽和全部世界单位的布局常数（`[layout]`、`[tree]`、`[edge] stub`、`[frame]`……），只按这个比例换样子：卡片不变大，已存的白板位置不会互相压住。

## 1. 主题 token

### 1.1 新的 `[tokens]`（草案，R1 照抄进 `assets/theme/default.toml`）

```toml
[tokens]
# 一种桌面、一种纸、一种墨，一点红（visual-language.md「颜色」）。颜色只在这里出现一次。
desk     = "#F8F7F4"
card     = "#FFFEFB"
ink      = "#0F0D0B"
ink2     = "#2F2821"
ink3     = "#2F282180"   # 只给界面：提示字、禁用（ink2 × o_half）
hair     = "#0F0D0B38"   # 细分隔线：ink × o_hair
red      = "#E4261C"
red_soft = "#EE8572"     # 只在插画里
thick    = "#CFC8BA"     # 纸的厚度（下沿切口）
ring     = "#2D200C0F"   # 纸外缘：shade × o_trace
grain    = "#0F0D0B09"   # 纸纹：墨 × 0.035，由亮度规则算出（visual-language.md「材质」，V10），不照样张的 7%
clear    = "#0F0D0B00"
mark     = "#FFE36E"     # 画笔：荧光笔
wash     = "#C6DDF7"     # 画笔：水彩

# 字号阶（白板，世界单位）
t_meta    = 9.5
t_body    = 12.5
t_lead    = 16
t_title   = 22
t_display = 32
t_numeral = 50
# 字号阶（界面，逻辑像素）
u_meta  = 12
u_ctrl  = 13
u_body  = 15
u_head  = 20
u_title = 32
# 行高
lh_tight = 1.15
lh_title = 1.25
lh_meta  = 1.3
lh_body  = 1.75
lh_row   = 2.6

# 间距阶（4 网格；白板是世界单位，界面是逻辑像素）
s1 = 4
s2 = 8
s3 = 12
s4 = 16
s5 = 24
s6 = 32
s7 = 48
s8 = 64

# 透明度阶
o_trace = 0.07
o_faded = 0.12
o_hair  = 0.22
o_dim   = 0.35
o_half  = 0.5
o_full  = 1

# 影子阶：每一层一个表（sh_rest = thick + contact + ambient + 纸外缘，是这几层的合称，不是一个 token）
sh_none    = { blur = 0,   dy = 0,    spread = 0,    color = "$clear" }
sh_thick   = { blur = 0,   dy = 2.3,  spread = 0,    color = "$thick" }
sh_contact = { blur = 3.1, dy = 3.9,  spread = 0,    color = "#2D200C33" }
sh_ambient = { blur = 14,  dy = 7.75, spread = -3.1, color = "#2D200C24" }
sh_lift    = { blur = 8.5, dy = 7,    spread = 0,    color = "#2D200C33" }
sh_float   = { blur = 18,  dy = 10,   spread = -4,   color = "#2D200C24" }

# 线宽阶
w_hair = 0.75
w_line = 1.5
w_rule = 4
# 圆角阶
r_paper = 1.2
r_ui    = 2
r_round = 999

# 字体（字体设置会在这两个前面插入用户选的字体，见第 5 节）
font_title = "'PB Hand', 'LXGW WenKai', 'KaiTi', serif"
font_serif = "'PB Serif', 'Source Han Serif SC', 'Noto Serif SC', 'SimSun', serif"
font_mono  = "'JetBrains Mono', Consolas, 'Microsoft YaHei UI', monospace"
font_body  = "'Microsoft YaHei UI', 'PingFang SC', 'Noto Sans SC', sans-serif"
font_hand  = "$font_title"
font_note  = "$font_title"
```

影子表 token 里的 `"$thick"` 嵌套引用由 kb-theme 的 token 展开处理（表、数组里的引用已支持）。`spread` 是新字段（第 2.1 节），R1 先写进去时 kb-theme 若拒绝未知字段，就等 R2 的字段提交合进来再写这一项。

### 1.2 旧 token → 新 token

| 旧 | 新 | 怎么换 |
|---|---|---|
| `paper` `#EEEEEB`（其实是桌面） | `desk` `#F8F7F4` | 改名，消掉"paper 是桌面"的误会；三份风格里的 `paper` 同改 |
| `card` `#FCFAF4` | `card` `#FFFEFB` | 改值 |
| `card2` `#F5F2E8` | 删 | 空图位、行号栏 → `$desk`；引文纸、纸叠后几张、`[frame] stack back` → `$card` |
| `code_bg` `code_side` | 删 | → `$desk` |
| `paper_edge` `#1A19171F` | `ring` `#2D200C0F` | `[node.card] edge = { color = "$ring", width = "$w_hair" }` |
| `ink` `#1A1917` | `ink` `#0F0D0B` | 改值 |
| `ink2` `#4A4743` | `ink2` `#2F2821` | 改值 |
| `ink3` `#8C8882` | 卡片上 → `$ink2`；界面 → `ink3` `#2F282180` | 卡上的元信息、做完的清单项、批注都改 ink2 |
| `ink4` `#CFCCC5` | `hair` `#0F0D0B38` | `ui_line` 及所有细线 → `$hair` |
| `red` `#D92B21` | `red` `#E4261C` | 改值 |
| `blue` | 删 | `[kind.source]` 的蓝色宋体标题去掉（回到手写墨）；`ui_link` → `$ink2` |
| `r_s` 6、`r_card` 12、`r_l` 18 | `r_ui` 2 | 控件、浮层；`[component.*] radius` → `$r_paper`（组件也是纸） |
| `r_pill` | `r_round` | 改名 |
| `r_paper` 1 | `r_paper` 1.2 | 改值 |
| `w_hair` 1.3、`w_line` 2、`w_bold` 3 | `w_hair` 0.75、`w_line` 1.5、`w_rule` 4 | `w_bold` 改名 |
| `ui_fill` `ui_card` `ui_bubble` | `$card` | 删这三个 token，引用处直接写 `$card` |
| `ui_side` | `$desk` | 删 |
| `ui_soft`（悬停底） | `$desk` | 纸上的悬停是露出一块桌面色 |
| `ui_line` `ui_accent` `ui_send` `ui_link` | `$hair` `$ink` `$ink` `$ink2` | 删这四个 token |
| `ui_shadow` | `sh_float` | 浮层影子整个换成 token |
| 散写的影子 `{ blur, dy, color = "#1A1917.." }` | `sh_contact` / `sh_ambient` / `sh_lift` / `sh_float` / `sh_none` | 见 1.3 |
| 散写的 `#1A1917xx` 透明墨（连线、橡皮、框） | `$ink` / `$ink2` / `$hair` + 字段 `alpha` / `opacity` 取 `o_*` | V3：十六进制只在 `[tokens]` `[palette.*]` |
| 散写的字号、行高、间距、透明度 | `t_*` `u_*` `lh_*` `s*` `o_*` | 就近落阶（visual-language.md「档位」） |

### 1.3 主要段落换成什么

| 段 | 改成 |
|---|---|
| `[global]` | `background = "$desk"` |
| `[node.card]` | `size = [220, 200]`（标题 22 后正文四行要的高）、`radius = "$r_paper"`、`padding = "$s5"`、`fill = "$card"`、`grain = "$grain"`、`grain_size = 198`、`edge = { color = "$ring", width = "$w_hair" }`、`thick = "$sh_thick"`、`shadow = "$sh_contact"`、`shadow2 = "$sh_ambient"`、`title = { size = "$t_title", line_height = "$lh_title", color = "$ink", stroke = 0.43, font = "$font_title" }`、`body = { size = "$t_body", line_height = "$lh_body", color = "$ink2", font = "$font_serif" }`、`tag = { size = "$t_meta", line_height = "$lh_meta", color = "$ink2", font = "$font_mono" }`、`tag_dot` 删、`strike = { color = "$ink", width = "$w_line" }`、`rule = { color = "$ink", width = "$w_rule" }` |
| `[node.label]` | 字号 `$t_title`（一到两行），其余同上 |
| `[state.hover]` `[state.selected]` | `shadow2 = "$sh_lift"`；`mark` 线宽 `$w_hair`、颜色 `$ink` |
| `[state.faded]` | `opacity = "$o_faded"` |
| `[edge.*]` | 确认的关系 `color = "$ink"`、`width = "$w_line"`、`arrow = 0`、`dot = 3`；`reference` `example` 用 `$ink2` 虚线；`contradicts` `$red`；`contains` `spatial_parent` `$hair`；`[edge.status.suggested] alpha = "$o_half"` |
| `[frame] stack` | `back = "$card"`、`turns = [-2.6, 1.6]`、`offsets = [[-2.3, 3.9], [3.9, 3.1]]`（样张 (−3,5)、(5,4) × 0.775）、名字 `$t_display` 手写、`rule` `$w_line` 墨、`entry` `$t_body` 行高 2.4、`sep = { color = "$hair", width = "$w_hair" }`、`more` 宋体 600 `$t_meta` 红 |
| `[ui.*]` | 字号 `u_*`、间距 `s*`、圆角 `$r_ui`、线 `$hair`/`$w_hair`；浮层 `shadow = "$sh_float"`、`fill = "$card"`；`[ui.chat] fill = "$desk"`、`stroke = { color = "$hair", width = "$w_hair", sides = "right" }`；界面里的 `accent = "$red"`（侧边栏）改 `$ink` |
| `[paint]` | `sample = ["卡片", "一行字"]`；`[ui.skin_chip] size = [56, 40]`、`[ui.paint_chip] size = [20, 20]`、`[ui.paint_bar] fill = "$desk"` |

## 2. 画法要改的地方

### 2.1 纸：厚度、影子、纸纹（kb-theme、kb-scene `sheet.rs`、kb-render）

- **kb-theme 新字段**（`style.rs`，都参与插值，默认 0 = 没有）：
  - `ShadowStyle.spread`：影子矩形先往外扩 `spread × k`（负数收进去），再模糊。样张的环境影 `-4px` 就靠它。
  - `NodeStyle.thick: ShadowStyle`：纸的厚度，只用 `dy`（往正下方露多少）和 `color`。
  - `NodeStyle.grain_size`：纸纹一块平铺占多少样式单位（样张 256 px → 198）。
  - `NodeStyle.rule: StrokeStyle`：粗墨横线（R3 的装饰用；字段在这里一起加，免得两包同改 `style.rs`）。
  - `TextStyle.stroke`：字形描边加粗（样式单位，0.43），只给手写标题。
- **`sheet.rs` 的层**（从下到上）：环境影 → 接触影 → 厚度 → 纸 → 纸纹 → 纸外缘。厚度是一个 `Prim::Fill`，矩形 = 纸往下平移 `thick.dy × k`，不新增图元；影子 `blur` 为 0 时同样出 `Prim::Fill`。纸外缘照旧走 `edge`（现在是暖褐 6%）。
- **远看省掉看不见的层**（同时回应 roadmap 性能疑点"远看每张纸两层模糊影"）：`thick.dy × k < 0.5` 不画厚度；影子 `blur × k < 0.75` 且 `dy × k < 0.5` 不画。只是不出看不见的东西，不另设门槛。
- **纸纹**：`Painter::grain` 的放大倍数 = `min(k × grain_size / 512, grain_max)`（512 是 `paper-fiber.png` 的边长；512 写成 `tiles.rs` 公开的常量，不在 kb-scene 散写）。颜色 `$grain`（墨 3.5%）：画法和样张的"正片叠底"等价（按纹理浓度压暗），浓度减半是为了满足"纸比桌面亮"的亮度规则（visual-language.md「材质」）。
- **手写加粗**：`draw::Text.stroke` 是排版单位（和 size 一样乘 scale）；kb-render 把字形轮廓往外扩 stroke/2（圆角接头，vello `font_embolden`，扩好的字形有缓存），只填一遍，外形和描一圈相同。量字不变（描边不改排版宽度）。
- 删掉 `tag_dot`（类别色点）的画法和字段；`[palette.*] line` 只留给风格和地名。

### 2.2 卡片构图（kb-scene `skins/`、`slots.rs`、kb-theme `Decor`）

照 visual-language.md「纸卡片」的构图表，一种装饰一个文件：

| 改动 | 文件 |
|---|---|
| 底部元信息行 → **页脚**：去掉功能名和色点；有日期（或来源的网址）时画一条 `hair` 细线（左右到内边距）+ 一行等宽 `t_meta`；没有就不占地方 | `slots.rs` `caption` 改名 `foot` |
| 清单方框改**几何**：`w_line` 描边的正方形（边长 = 正文字号 × 1.18，样张 19 / 16.5）；做完的方框实心 `ink`，里面一个纸色的勾（干净线）；做完的字 ink2 + 一条 `strike`；行高 `lh_row`、行间 `hair` | `slots.rs` 清单那段；`[doodle.checkbox]` 只留勾的路径 |
| tally.rs → numeral.rs：右上角做完的数 `t_numeral` 宋体 600 红 + "/ 全部" `t_lead` 墨，底线对齐 | 新文件替旧文件 |
| watermark.rs → qmark.rs：一笔粗墨问号（画的线，路径在主题 `[doodle.question]`，样张的 path 照抄），问号的点是 `accent` 实心圆；占右边，左边留给标题和正文（`area` 钩子让出右侧） | 新文件替旧文件 |
| 新 rule.rs：粗墨横线 `rule`，三个位置一个文件——`rule_title`（标题下：待办、来源）、`rule_foot`（页脚上、标题上：封面，右端一小段 `accent` 短横）、`rule_stub`（左下一小段：问题，长 = `band`） | 新文件；`Decor` 加三项 |
| brushline.rs 并进新 say.rs：想法卡正文只有一句且一行放得下 → 这一句手写 `t_title` 红字居中，离纸底 `s7`（claims 正文）；否则照旧标题下一笔红笔 | 新文件替旧文件 |
| `quote_mark.rs`：引号 `band` 100、红、宋体 600；正文 `t_display` 宋体 600 `lh_tight`；正文第二段（空行后）当译句，手写 `t_lead`；出处宋体 600 右下 | 改 |
| `backs.rs`（皮肤 stack 的背卡）：背卡改成整张纸走 `sheet::paint`（有厚度、影子），按 `[frame] stack` 的 `turns` `offsets` 歪着错开，不再是右上错开的描边框 | 改；和 2.3 的目录卡同一组数 |
| `gutter.rs`、`band.rs`：颜色换 token（行号栏 `$desk`、栏目条 `$ink`），画法不变 | 只改主题 |
| 演示数据：`kb-app --shots board` 的 paper 场景 的白板换成样张那八样（番茄想法、咖啡封面、要不要背范文、本周练习、Omit needless words、风格的要素、写作目录卡、一条连线），内容照样张的字 | `kb-app/src/paper_shots.rs` |

### 2.3 目录卡（kb-scene `frame.rs` 收起的纸叠）

- 后面两张纸是同一种纸（`$card`），各自按 `turns` 歪、按 `offsets` 错开，**每张都走 `sheet::paint`**（厚度、影子），纸纹可以不铺。
- 最上面一张：名字 `t_display` 手写、张数宋体 600 右对齐同一底线；名字下一道 `w_line` 墨线；条目 `t_body` 行高 2.4，条目之间 `sep` 细线；末行"还有 N 张"宋体 600 红。
- `FrameStack` 加 `turns`、`offsets`、`sep` 三个字段（kb-theme `theme.rs`），删 `turn`、`spread`、`offset` 和 `backs`（张数 = `turns` 的项数；已在 R2 字段提交里加好）。

### 2.4 连线（kb-scene `edge.rs`）

- 关系弧线改**几何线**（干净笔，不走 `[pencil.brush]`）：样张是一道光滑的弧。合并线同样。
- `EdgeStyle.dot`：两端实心圆点半径（屏幕像素，样张 4 → 3）；`arrow` 字段保留给风格，默认 0。
- 颜色按 1.3 表。批注 `note_*` 字号 `$t_meta`、颜色 `$ink2`、字体 `$font_serif`。

### 2.5 控件、聊天栏（kb-ui、kb-app）

- 绝大部分只改主题（1.3 表的 `[ui.*]` 一行）。要动代码的只有两处，各自先确认现有字段够不够：
  - 聊天栏和白板之间的 `hair` 竖线：`[ui.chat] stroke` 带 `sides = "right"`（`[ui.input]` 已有 `sides = "bottom"` 的先例），聊天栏底的画法要认这个字段。
  - 用户的消息气泡改纸：`fill = "$card"` + `edge = { color = "$ring" }`；气泡画法若不画 `edge`，补上（和纸卡同一个 `edge` 字段）。
- 界面不出红：侧边栏 `accent`、进度组件的绿色 `accent = "#5FAF7A"` 改墨（进度是白板组件，红留给"存在疑问 / 阻塞"那一档）。

### 2.6 调色盘皮肤小样（roadmap 遗留：偏小偏淡）

原因：小样 40 × 28，一张 220 宽的卡缩进去 k ≈ 0.13，标题 17 → 2.2 px、正文 1.6 px，只剩浅灰的雾；底和纸色块都是浅灰，纸托不出来。改法（R5）：

- `[ui.skin_chip] size = [56, 40]`、`[ui.paint_chip] size = [20, 20]`（4 网格）。
- `[paint] sample = ["卡片", "一行字"]`：标题短，缩小后是一个看得出的墨块；新标题 22 + 加粗也更黑。
- `[ui.paint_bar] fill = "$desk"`：白纸小样放在桌面色的底上，靠厚度和纸外缘托出来；小样里 k 很小，厚度会被"小于 0.5 px 不画"省掉——小样渲染（`miniature.rs`）按 `max(k, 1/dpr)` 给厚度和纸外缘保底一像素，只在小样里这么做。
- 验收：1× 截图里每个小样的标题是一块看得出的深墨（不是灰），纸边一圈可见。

## 3. 截图验收

- **样张截图**（参照物）：不开窗口，无头浏览器截一张：
  `chrome.exe --headless=new --disable-gpu --allow-file-access-from-files --hide-scrollbars --window-size=1400,840 --screenshot=shots/restyle/ref/chosen.png file:///<仓库>/docs/design/refs/directions/chosen.html`
  （样张里的字体用 `file:///` 绝对路径指向主仓库的 `assets/fonts/`，在工作树里也能截。）
- **程序截图**：`kb-app <库> --shots board shots/restyle/<包名>/`（图在 `board/paper/`），四个缩放 × 两种窗口，dpr 1：
  - 缩放 0.3（远看：微缩、目录卡、厚度被省掉的样子）、0.62（标签 / 卡片换级处）、1.0、**1.29（= 样张 100%，和 `chosen.png` 并排比）**；
  - 窗口 1400 × 840（= 样张画布）、1920 × 1080（paper_shots 用自己的这两个尺寸，dpr 1，不用 shots.rs 的 SIZES）。
  - 再加整窗截图（`shots/full/` 那套，带聊天栏和调色盘）两种窗口各一张。
- **对的数**（1.29 那张）：桌面角 `rgb(248,247,244)` ± 2；空白纸面平均亮度约 250、**必须比桌面亮至少 2**（样张是 244，比桌面暗，这一条故意不照样张）；编辑页整页纸同样量一次；纸下沿那一行 ≈ `rgb(207,199,186)` ± 8，其下 12 px 内渐回桌面色；纸的左右上沿没有厚度色；整屏红像素 ≤ 0.5%（样张 0.32%）。V9 脚本出来后由脚本报。
- **人看**：按 visual-language.md「打磨检查清单」六条逐条过，每条写一句结论进包的交回。
- 性能：R2 合入前跑一次 `scripts/perf-gate.ps1`（每张纸多一个 Fill、环境影多一个 spread），按 no-stutter 看最大帧和 P99。

## 4. 风格文件

`styles/ink.toml`、`blueprint.toml`、`bauhaus.toml` 跟着 token 改名（`paper` → `desk`、删掉的 token 换成新名），只改 token 的值和它们自己的 `[pencil.brush]`；散写的数换成阶（V1–V6 同样管它们）。`retired/` 不动。

## 5. 字体设置

主人要"设置里能选标题字体和正文字体"。字体本来就是主题数据，接法分三段（R6 已合 ef07eca，做了前两段；还差：聊天栏、面包屑、提案条三处 `Measure` 仍按默认构造，没拿用户字体，量的和画的在加了字体文件时会对不上；列出字体族名、设置变了重建字体上下文。这些随 E7 设置页一起做）：

1. **设置**：应用设置默认值里加一张表（和 `[store]` 同一套 `kb_settings::load` 分层，知识库的 `settings.toml` 覆盖）：
   ```toml
   [fonts]
   title = ""          # 空 = 用主题的 font_title
   body  = ""          # 空 = 用主题的 font_serif
   files = []          # 自己加的字体文件，相对 <知识库>/.kb/fonts/
   size  = 1.0         # 字号倍数，乘在字号阶 t_* 上（设置页三档 0.9 / 1.0 / 1.15）
   ```
2. **加载和生效**：
   - kb-render `fonts::context(extra)`：自带的三份 + `files` 读到的字节一起注册；画字（`TextCache`）和量字（`Measurer`）两个上下文必须拿同一份列表，否则量的和画的对不上。注册时取回字体族名，给设置页列出来。
   - kb-app `themes.rs`：在磁盘 default.toml 之后、用户 `theme.toml` 之前插一层由设置生成的小覆盖：`[tokens] font_title = "'<选的>', <原来的列表>"`（`body` 同理改 `font_serif`）。选的字体放最前、原列表留在后面补缺字。用户 `theme.toml` 仍然能盖过它。
   - 设置变了：重建两个字体上下文、主题版本加一；排版缓存的键里本来就有字体串，不用另外清。
   - 这一层是"由设置生成的主题覆盖"的唯一一处：设置页的风格选择（`[look] style`，[editor.md](editor.md)「设置页」）也从这里进，程序不写任何主题文件。
3. **设置页**（P11）：标题字体、正文字体两个列表，每项用它自己的字写名字；"加字体文件"把文件复制进 `<知识库>/.kb/fonts/` 并写 `files`。字体只在本机，不上网。

## 6. 拆包建议

**主题文件谁改**：`default.toml` 按段分给包，同一波里两个包不改同一段；每包在自己的工作树（`C:\rust\wt\<包名>`）里做，协调者合并时只会碰到不同段的修改。kb-theme 的新字段由 R2 一次加齐（`style.rs`），别的包只用；`theme.rs` 里 R3 改 `Decor`、R4 改 `FrameStack`、`EdgeStyle`，是不同的块。

| 包 | 模型 | 做什么 | 文件范围 | `default.toml` 能改的段 | 先后 |
|---|---|---|---|---|---|
| R1 `rtokens` | Sonnet | 1.1 的 `[tokens]` 照抄；全文件按 1.2 换引用、散数落阶（已有字段范围内）；三份风格跟着改名 | `assets/theme/default.toml`、`assets/theme/styles/*.toml` | 全部（这一波只有它） | 第一波，单独 |
| R2 `rpaper` | Opus | 2.1：kb-theme 新字段（先单独提交一次给 R3 起分支）、`sheet.rs` 层次、远看省层、纸纹倍数、手写加粗、删色点；perf-gate | `kb-theme/src/style.rs`、`kb-scene/src/{sheet,painter,draw}.rs`、`kb-render/src/{encode,text,tiles}.rs` | `[global]` `[node.*]` `[state.*]` | 第二波，最先开 |
| R3 `rcards` | Opus | 2.2：页脚、几何清单、numeral / qmark / rule / say、引文、背卡、`paper_shots` 换样张八样 | `kb-scene/src/skins/*`、`kb-scene/src/slots.rs`、`kb-theme/src/theme.rs`（`Decor`）、`kb-app/src/paper_shots.rs` | `[skin.*]` `[kind.*]` `[doodle.*]` | 第二波，从 R2 的字段提交起分支 |
| R4 `rlines` | Sonnet | 2.3 目录卡、2.4 连线 | `kb-scene/src/{frame,edge}.rs`、`kb-theme/src/theme.rs`（`FrameStack`、`EdgeStyle`） | `[frame*]` `[edge*]` | 第二波，和 R2 并行（目录卡的纸要 R2 的厚度，先按现有 `sheet::paint` 接，合并后自然带上） |
| R5 `rui` | Sonnet | 2.5 控件和聊天栏、2.6 皮肤小样 | `kb-ui/src/*`（只在 2.5 两处需要时）、`kb-app/src/paint_bar.rs`、`kb-scene/src/miniature.rs` | `[ui.*]` `[paint]` `[component.*]` `[motion.page]` | 第二波并行 |
| R7 `rcheck` | Sonnet | `scripts/check-theme.ps1`（V1–V8、V10）、`scripts/check-shots.ps1`（V9）、接进 `check.ps1`；先全是黄，第二波合完改红并写基线 | `scripts/*` | 不改 | 第二波并行 |
| R6 `rfonts` | Sonnet | 第 5 节前两段 | `kb-settings` 默认值、`kb-render/src/{fonts,text}.rs`、`kb-app/src/themes.rs` 和启动处 | 不改 | 第三波（R2 改过 `text.rs`，等它合了再开） |
| 打磨一轮 | Opus 看图 | 按第 3 节出全套截图，按打磨清单挑问题，拆成小包 | — | 按问题分段 | 第三波，R2–R5 合完 |

每包交回：第 3 节的截图目录、六条清单的一句话结论、`scripts/check.ps1` 结果；文档只改自己那块的事实（例如 R5 改 visual.md「5.2b 调色盘」里小样的尺寸，R6 在 visual.md 5.1 层的顺序里加"字体设置"一层）。

> R2 已合（2dd17f0）：偏移和模糊都不到半个像素的层（影子、厚度）不画，模糊不到半个像素的画成实心矩形，厚度是 blur 为 0 的同一种层（`sheet.rs` 的 `under`）；`TextStyle.stroke` 已加，`draw::Text.stroke` 和 kb-render 描边并进 R3。
