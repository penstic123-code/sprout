# 视图和规划（P13–P16 设计）

主页看板（P13）、日常管理和规划（P14）、表格组件（P15）、数据库视图（P16）合成一套。按属性查卡的那一层已经有了，见 [properties.md](properties.md)；这里只写在它上面加的东西。施工入口在 [roadmap.md](../roadmap.md)。

## 一个模型：一组卡 × 一种画法

**视图 = 一条查询 + 一种画法**。查询就是 properties.md 的 `query`（存好的写名字，如 `today`；也可以把条件直接写在视图里）。画法八种：

| 画法 `show` | 按什么摆 | 拖动 / 点 = 改什么 |
|---|---|---|
| `list` 列表 | 排序 | 勾方框 → `done` |
| `table` 表格 | 一行一张卡，列 = 属性 | 改格子 → 那个属性 |
| `board` 看板 | 按 `group` 分列 | 拖到别的列 → `group` 那个属性 |
| `gallery` 画廊 | 排序，卡片小样 | 只点开 |
| `matrix` 四象限 | 位置就是优先级：两个 0–1 小数 `urgency` × `importance`，象限由位置决定 | 拖到哪 → 两个属性一起写成落点的值 |
| `timeline` 时间线 | 横轴日期：`start`–`due` 一段，只有 `due` 是一个点 | 拖整段 → 两头一起挪；拖一头 → 那一头 |
| `calendar` 日历（月 / 周 / 日） | 落在 `due` 那天；周、日里有时刻的落在时刻上，有 `start` 的画成一段 | 同时间线 |
| `tree` 目标树 | 包含关系（`children`） | 拖到另一张卡上 → 换父 |

- **不为哪个画法另存数据**。卡的属性只在 Markdown（数据主人见下文）；视图只存"查什么、怎么画"。所有改动都是已有的 `set_property`（几个属性合成一个 `batch`），进操作日志，一次撤销。四象限、日历、看板只是同一份结果换画法，切换画法只改视图里的 `show` 一个字段。
- **默认字段名一套**，写在命令层设置 `[view.fields]`（`assets/commands/defaults.toml`），每个视图可以改成自己的名字（例如用户在 Obsidian 里习惯写 `deadline`）：

| 字段 | 类型 | 意思 |
|---|---|---|
| `due` | 日期，可带时刻 | 截止 / 发生的时候 |
| `start` | 日期，可带时刻 | 开始（可没有） |
| `done` | 是非 | 做完了 |
| `urgency` / `importance` | 0–1 小数 | 紧急 / 重要，靠拖卡手动定，不按截止日期算（主人 2026-11-26，旧"紧急手动还是自动"的待定作废） |
| `end` | 日期，可带时刻 | 结束（周历事件要，和 `due` 同一种日期） |
| `horizon` | `long` / `mid` / `short` | 目标的远近：长期、中期、短期 |

- **待办**就是 properties.md 说的有 `due` 的卡；**目标**是有 `horizon` 的卡。两者都只是存好的查询（`[views.today]` 已有，加 `[views.goals]` = `horizon exists`），不是新的卡种类。
- **目标层级复用包含关系**：长期目标 `children` 里放中期，中期里放短期和待办。`horizon` 只说"这是哪一级"，谁收谁只看 `children`，不另造层级。目标树的根 = 查询结果里没有父级也在结果里的卡，往下沿 `children` 展开（展开到的卡不再过筛选，所以待办自然挂在目标下面）；每个目标旁边的"3/5"是它下面所有带 `done` 的卡做完了几张，在出数时一起算。
  - **哪一级 = 属性 `horizon`，不按包含的深度算**（VW6 定）：深度会因为主题、枢纽也收着这张卡而变，换父后还得重算；属性在 Obsidian 里看得见、改得了，换父也不丢。没写 `horizon` 的父级（主题、枢纽）不算目标层级。落点：`Hit::Parent` 的页面侧由 kb-app `plan_page/` 处理；"出数填 `Row.goal`" VW6 已完成。
  - **日程页就地增删改**（主人 2026-11-27）：顶行一颗＋（`[ui.user_page_plus]`，在两档开关左边，悬停名"加一项"）点开小选单（`pop_menu`）问加到哪一块（现在看得见的块名一列），点块里的空处只取消选中、收起手上的编辑，新建只走这颗＋（一张浮着的小纸，`crates/kb-app/src/plan_page/edit.rs`；回车存并接着写下一项，Esc、点到外面也存，空字不存）。新项的属性 = 这块的 `Feed::fresh`（查询的 `eq` / `has` 值，加设置 `[view.fresh]` 给"只要求有"的键补的默认，四象限两根轴一起补）（不按点的位置写；`drop_in` 的落点只在拖卡时认：四象限写重要 / 紧急、周历写日期时刻）。四象限卡和待安排行左边一个圈，点一下写 `done`（做完的淡着划线、还摆在原处，再点写回；`plan.toml` 因此不再筛 `done ne true`）；双击卡 = 打开它（和白板一样，主人 2026-12-01）；目标栏的卡点一下仍是点亮一串，改名走右键菜单（改名 / 打开 / 删除，`crates/kb-app/src/user_page/touch.rs`）；空着的已有项按退格 = 删。写都经命令线程（`create`、`patch`、`delete`、`set_property`），没加新命令。周历同一时间的事件并排分列（平分那天的宽度）；待安排拖走一行，下面的行收拢；目标卡标题放不下折两行不截断；四象限轴头字在 `[matrix]`（字、字号倍数）。欠：周历事件没有圈（要勾先在四象限或待安排里勾）。
  - **所属目标**（`Row::goal`，色签和点亮筛选用）：沿目标父级往上最近的长期或中期目标，短期那层跳过——四象限里挂在短期下的待办带的是中期的色签，中期带长期的，长期没有。
  - **颜色**：目标自己写了 `color`（区域色名，同卡包）就用；没写用上层目标的，一路往下传；到顶都没写，按顶层那张的 id 从命令层设置 `[view] goal_colors` 取一个（不写回卡上）。目标行自己的那份（哪一级、颜色、进度）在 `Row::level`。
  - **换父** = 命令 `reparent { node, to, from? }`：断开旧的目标父级（写了 `horizon` 的直接父级；写了 `from` 就只断那一条）、挂到 `to` 下，一次操作一次撤销；主题、枢纽收它的那条不动。不能挂到自己或自己下面的卡下面。
  - 出数在 kb-command：`query.rs` 的 `Containment`（两个方向的邻接表，一次扫完关系）、`expand`、`tally`；`crates/kb-command/src/goals.rs` 认级、找所属目标、取颜色；`view_rows.rs` 每行填 `goal`、`level`，`tree` 画法再填 `parent`。
- **另外几种来源**，产出同样的行，画法按 `Source::fits` 配（卡：除 `bars` `proposals` 外都能；进度：列表、表格、条；待确认：列表、提议；卡包和在读：只配条）。`decks`、`reading` 见下面「主页面板」。`progress`（所有进度组件：标题、轨道、状态、done/total，只读，点它聚焦那个组件）、`waiting`（待确认的整理提议：命令线程已经在维护的 `kb_ai::waiting` 那一份，点确认 / 拒绝走 `accept` / `decline`，只有用户本人能点）。视图数据里 `source` 不写就是卡。waiting 的行 id 是消息 id、`Row.index` 是第几块，点钮发 accept / decline；summary 里 waiting 视图的张数目前恒为 0。

## 存什么

### 视图是一种组件

一个组件种类 `view`，数据在 `component` 表（[data.md](data.md) 3.3），规则在 kb-domain 新模块 `view`：

```text
{ "title": "本周", "source": "cards", "query": { "view": "today" } 或 { "within": …, "filter": […], "sort": […], "group": … },
  "show": "calendar", "span": "week", "fields": { "due": "deadline" }, "columns": ["due", "tags"] }
```

`span`（日历的月 / 周 / 日、时间线的默认跨度）、`columns`（表格显示哪些列，不写就是结果里出现的全部）都可省。日历现在看的是哪个月、表格滚到哪，是界面状态，不存。日历的 `span` 是 month / week / day，不写 = 周；kb-scene `view/calendar` 管周和日，`month`、`timeline` 各一个文件，时间线用 `due`–`end`。**日期窗口**：没有翻页钮。按住画面空处横着拖过 `[week] turn` 松手翻一个窗口（向左 = 下一个，向右 = 上一个；画面不跟手，松手才换）；卡和拉长把手照旧是拖它自己，没拖的单击照旧（日程页点空处取消选中）。画法报整块画面 `Hit::Pager`，认法只有 `components::pager_at` + `view::turn`，页面和白板共用。标题行右边是窗口名；翻开了别的窗口时它垫一块底、指针是手，点它回到今天（`Hit::Nav`）。翻页都走 kb-app `Views::step`，翻到哪不存。主页上挪块靠标题行（画面空处拖是翻页）；白板上画面空处拖不再平移白板（也不拖选中的整个区域），标题行和视图外照旧。主页、自建页的标题行右边给 ⋯ 钮留位（`BuildCx::reserve`）。窗口按页长换算成日子（kb-command `view_window.rs`），出数时给查询加 `due ge/le` 窗口两头；远近沿用 `readable`（`[lod]` middle）。

命令 `update_view { component?, title?, source?, query?, show?, span?, fields?, columns?, region?, page?, pos? }`：不写 `component` 就新建，照 `update_progress` 的样子；一次 `Change::Component`，可撤销，AI 能用（"给我建一个按标签分列的看板"）。AI 每轮读的概要（`view` 模块的 `summary`）一行：标题、画法、几张卡。

### 表格组件（P15）是另一种组件，画法共用

`sheet`：格子是组件自己的数据，不是卡（kb-domain 新模块 `sheet`）：`{ title, cols: [{ key, label }], rows: [{ key, cells: { 列: 原文 } }] }`。格子的值按 properties.md 同一条"类型按值认"。命令 `update_sheet { component?, set?: [{ row, col, value }], add_rows?, add_cols?, remove? }`，AI 能整批填。画的时候和 `view` 的 `table` 用同一个画法文件——表格怎么画只有一份，数据两种来源。表格组件不加主题键，样式和默认大小取 `view_table`；格子点击落点 `Hit::Cell`，加行加列 `Hit::Add(组件, 是否加列)`；点格子单行输入（回车 / Tab / 失焦 / Esc 都写回），边上 ＋ 加行加列，页面有"填表"块。欠：白板上没有加表格 / 视图的入口、列头不能点着改、Tab 不跳下一格、日程页不开格子编辑。

### 页面是不进地图的区域

**多页已归档（主人 2026-12-01，用处不大）**：界面上不再能新建别的页面、切到别的页面、给页面改名、删页面（主页页底的“我的页面 / 新页面”和页名改名、删页钮都拿掉了），代码在 git 标签 `archive/user-pages`。用户只有主页和固定的日程页；库里已有的别的页面区域留在数据里、界面进不去，不迁移。命令层的 `update_page`（含 `name`、新建）和 `delete { pages }` 没动，AI 工具和命令行照旧能用，下文讲这层。

页面就是一个区域（`region` 表一行），多一个 `page` 标记；它上面的组件照常是组件表里的行，`pos` 是页面坐标。所以页面上的摆放、移动、撤销、历史回放（`read_canvas` 读页面）、聊天里的预览全是现成的，不加表、不加 Change。

- 导航 = 固定入口（白板、聊天、搜索、回忆……）+ 每个页面一行，都是 [editor.md](editor.md) 那张页面表（kb-app `pages`）里的行：自建页面的行由快照里带 `page` 标记的区域生成，不另建一张表。注意两种"页面"：编辑页、设置页、阅读页这类是代码里的固定页面；这里说的是用户自建、存成区域的页面，代码里叫 `user_page`，免得和编辑页的 `page_view`、kb-scene `page/` 撞名。
- 页面区域不画进地图，整理和白板概要都跳过它；`kb-scene` 建空间时按 `page` 标记滤掉，只这一处。
- 页面上只放组件和笔迹，不放卡的实例：卡经视图出现在页面上。这样页面不碰"空间父级 = 包含关系"那条不变式（`kb-command/src/nest.rs`）。
- **排版**：页面宽度是主题 `[user_page] width` 个单位，铺满白板那一侧、竖着滚；组件拖动松手吸到 `[user_page] grid` 的格子上，压到别的组件就把它往下推（`kb-layout/src/place.rs` 已有的 `push_apart`）。拖角改大小。组件的大小加一个可选字段 `Component::size`（不写 = 主题里这种组件的默认大小），白板上同样能改。
- **移动组件**：`move` 扩成也收组件 id（加可选 `size`），拖卡、拖组件只有一个入口。画布对象的四角缩放也要 `move` 的 `size`（[canvas-objects.md](canvas-objects.md)「交互」）：是同一处改动，VW1 和 CO2 谁先施工谁一起做。
- **页面命令** `update_page { page?, name?, template? }`：新建、改名；删页面走 `delete { pages }`（只归用户，连同上面的组件和笔迹，一次撤销）。`template` 从 `assets/pages/<名>.toml` 照着建出组件（`at`、`size` 是格子数，建的时候换成页面坐标）：

```toml
# assets/pages/plan.toml —— 默认"规划"页
name = "规划"
[[component]]
kind = "view"
at = [0, 0]      # 格子坐标
size = [6, 8]    # 几格宽、几格高
data = { title = "目标", show = "tree", query = { view = "goals", filter = [{ key = "horizon", op = "eq", value = "long" }] } }
[[component]]
kind = "view"
at = [6, 0]
size = [6, 5]
data = { title = "本周", show = "calendar", span = "week", query = { filter = [{ key = "due", op = "exists" }] } }
# 四象限（没做完的待办）、今天的待办（view = "today"，list）……
```

- **默认页是数据，不是代码**：第一次点侧边栏的"规划"/"主页"，库里还没有对应 `template` 的页面，就跑一次 `update_page { template }` 建出来；之后它就是用户的普通页面，随便改、删。"恢复默认"= 再建一次。
- **日程是版面固定的系统页**，模板（`assets/pages/plan.toml`）是它上面块的唯一来源：打开库时命令层把页面和模板对齐（缺的块补上、块的位置大小回到模板的，id 和块里的数据不动；按标题加画法认块），这是系统写入，不进撤销栈；再对齐什么都不改。主页用户能改，不对齐。
- **主页**（`assets/pages/home.toml`）：j 的主页默认三张纸、一个摆放函数，三块仍是下面这些视图组件，只是摆放先由主题数决定，用户自己搭页面往后放（[ui-redesign.md](ui-redesign.md)「主页规矩」）。打开软件先看主页还是白板，待主人定，见 [restyle-v3.md](restyle-v3.md) 第 5 节。
- 主页默认内容只放三块（主人 2026-12-01）：今天（`today` × `todo`，数据 `plain = true`：行首不画圈，卡片不像待办清单）、待确认的提议（`waiting` × `list`）、最近的笔记（全部卡按 `updated` 倒序 × `gallery`，限几张）；学习进度（`progress` × `bars`）、热力图、闪卡待复习等放在“加一块”里（`blocks.toml`）。

主页面板（主人 2026-11-29 定）。页底"加一块"和块 ⋯ 菜单的"切换内容…"是同一个居中弹窗（kb-app `user_page/picker.rs`）：左边种类（只读 `assets/pages/blocks.toml`，加和换同一份清单），右边用真实数据大图预览，确认钮加上或换掉；Esc、点纸外关。换 = `update_page` 一个 batch 里拿掉旧块、原位原大小加新块，撤销一步回来。块 ⋯ 菜单只有"切换内容…"和"拿掉"。

- 可选：最近卡片、今天待办、本月日历、热力图、手填表格、闪卡待复习、最近在读。不做收集盒面板；清单里没有"全部卡片"（卡有上千张，翻不过来），已经摆着的照画。
- **热力图** = 画法 `heatmap`：不出行，出 `Feed::heat`；格子排法只有 kb-scene `components/view/heat.rs` 一份，个人页记录卡共用。
- **闪卡待复习**、**最近在读** = 画法 `bars` 配来源 `decks`、`reading`。原料不在快照里，同待确认提议一样由 kb-app 递给出数函数（`Given`，读回答和排行在 `crates/kb-app/src/panel_rows.rs`）：卡包数是现有命令 `decks` 的回答，只列有到期卡的顶层包和未分类（含子包的数，加起来就是今天到期总数），块名后不写数；在读是读到哪那张表（[reading.md](reading.md) 第 3 节），最近读的在前，只写书名（页码留给打开那本书时用，行上不写）。页上有这两种块或弹窗开着才要原料；回到页面、库或日期变了重新要。点卡包行直接复习那一包（`Hit::Study`），点书行打开那本书、回到那一页（`Hit::Book`）。

## 一个组件，两个地方

白板和页面用同一个组件实现、同一个 `kb-scene` 出图，差别只在相机：白板随缩放，页面固定比例（窗口宽 ÷ `[user_page] width`）。为此组件接口改三处（[extending.md](extending.md)）：

- `size(data, theme)`：大小可以看数据（不同画法默认大小不同，主题 `[component.view.<画法>] size`）。
- `BuildCx` 多一个 `feed`：后台算好的行（见「性能」），只读；没有 feed 的组件照旧。
- `paint` 同时报的点按处不只是"这里是哪张卡"，还有"放到这里改成什么"：`Hit::Card(id)`、`Hit::Set(id, Vec<(字段, 值)>)`（点它就写那张卡，列表的方框）和 `Hit::Drop(Vec<(字段, 值)>)`（kb-scene `components/mod.rs`）。哪一格、哪一天、哪一列对应什么值，由画法按自己的版面报出来；kb-app 把落点翻译成 `batch(set_property…)` 或换父（`Hit::Parent(卡)` → `reparent`，见「目标层级」）。拖动时卡跟着手，松手到新快照回来前按落点画（同白板拖卡的乐观状态，[architecture.md](../architecture.md) 第 3 节）。
- 区域色签：kb-command 出 `Chip.region`，kb-app `views.rs` 用 `Theme::region_tint` 填 `Chip.tint`，画法只调 `family(tint).solid`。

画法放 kb-scene 新目录 `components/view/`，一种画法一个文件，目录的 `mod` 里一张表按 `show` 分派（同组件注册表的做法）。

## 样子

样子以 [ui-redesign.md](ui-redesign.md) 为准（每个视图一张纸，主页见「主页规矩」，规划页见「日程规矩」，位置就是优先级、规划页两档切换：四象限 / 本周）。界面近乎无色，不再有"每种画法红在哪"，颜色只来自内容和区域色。

**远近**：按屏幕上的字号和格子像素判断，不按缩放倍数（同 [space.md](space.md) 规则 7），阈值在主题 `[component.view.lod]`；档位的样子按 ui-redesign.md「远看规矩」，不再画淡墨条。页面上比例固定，换窗口大小时同样适用。

- 日历：格子放得下标题 → 一行一张小纸条，满了最后一行"还有 N 张"；放不下字 → 每张卡缩成一条淡墨短横，一天里横多就是事多；再小 → 一天只剩一块墨晕，浓淡 = 张数，只留月格和日期；最小 → 整张只剩标题，像收起的卡。
- 时间线：刻度跟着"一天多少像素"换级：日 → 周 → 月 → 季 → 年，同一时刻只有一级刻度和一级字；条目从"带标题的纸条"到"细墨条"到"沿轴的一条浓淡带"。
- 表格、看板、画廊：字看不清时只留标题和列头。

## 性能

一万张卡时，界面线程不跑查询（[architecture.md](../architecture.md) 第 3 节不卡顿规则）。

- 出数在 kb-app 后台（`background.rs` 的 `Keyed`，同树状图）：key = （组件 id、视图数据哈希、快照号、今天、日历窗口）。只算屏幕上 / 当前页面上看得见的视图，多个视图用 rayon 并行。卡来源 = `kb_command::query::run`（一遍线性扫描）；`progress` 扫快照里的组件；`waiting` 用命令线程已有的那份。日历、时间线把看得见的日期窗口加成两条筛选（`ge` / `le`），只取窗口里的卡。
- 结果是 `Arc<Feed>`（kb-domain 新模块 `view`：行 = id、标题、认好类型的属性；加列、分组、总数），界面只取、只画看得见的部分：表格按滚动位置只画露出来的行，看板、画廊每列最多 `[view] column_max` 张，其余写"还有 N 张"。算好之前照旧画上一份（第一次画只有纸和标题）。
- 为此 properties.md 的类型 `Value` 和"按值认类型"挪进 kb-domain（kb-domain 新模块 `prop`），kb-scene 才认得行里的值；`query::run` 留在 kb-command。
- `scripts/perf-gate.ps1` 加一段：一万张卡的库，打开默认"规划"页，滚动、拖一张卡换一天。

## 碰到的别的系统

- **数据主人**：卡的属性 → Markdown frontmatter（视图只读，写走 `set_property`）。目标层级 → `children`。视图、表格组件、页面的摆放 → SQLite（`component`、`region`）。进度 → 进度组件自己。待确认提议 → "整理"会话。外面的编辑器改了 `due:`，照常经文件监听进快照，视图下一次出数就变。
- **包含关系和白板联动**：目标树里换父改的是 `children`，`nest.rs` 会照不变式把这张卡在白板上挪进新父的框。这是对的（"在哪个框里 = 属于谁"只有一份），设计上接受。
- **时点**："今天"只在两处读本机钟：命令（已有）和后台出数。过了零点：整理定时器每 30 秒醒一次（`organize_timer.rs`；它要并进命令线程的 `recv_timeout`，[ownership.md](../ownership.md) 第 2 节第 3 条，并过去以后由命令线程做），顺带看日期变没变，变了就换出数的 key。一周从哪天开始是设置 `[view] week_start`（默认周一）。用本地时区，不存时区。
- **日期带时刻**：周、日视图要时刻，所以日期类型要能带 `HH:MM`（已登记在 [properties.md](properties.md)「卡本身的键」末尾，VW1 施工）。
- **"最近的笔记"要一个时间**：用 query 的 `created`、`updated` 两个卡本身的键，定义登记在 [properties.md](properties.md)「卡本身的键」（和收集盒的 `boards`、`topics` 同一张表）。
- **权限**：确认、拒绝提议在视图里也只有用户本人能点（[commands.md](commands.md) 4.3）；AI 能建视图、建页面、改属性、填表格。
- **历史回放**：`read_canvas` 读到的过去的页面，视图按那个时刻的快照出数。

## 拆包建议

包名带 `VW` 前缀，免得和收集盒的包撞名。

| 包 | 内容 | 文件范围（"新"= 要新建的模块，不带扩展名） |
|---|---|---|
| VW1 数据层 | 类型认法挪进 kb-domain；日期带时刻；卡本身的键 `created`、`updated`（和 inbox.md IN1 的 `boards`、`topics` 同改 `query.rs`，IN1 先合或并进来）；视图数据、行、概要；`update_view`；`connect` 加 `remove`；`Component::size`；`move` 收组件；`[view.fields]`、`[views.goals]`。已做（ca5becf）：认法进 kb-domain、日期带时刻、`created`、视图数据 / 行 / 概要、`update_view`、`connect remove`、`Component::size`、`move` 收组件、`[view.fields]`、`[views.goals]`；`updated` 另由包 upd 做完（959738e）；未做：`update_view` 的 `page`（VW3）、`progress` / `waiting` 来源（VW8） | 新：kb-domain `prop`、`view`，kb-command `commands/update_view`；改：kb-domain `component.rs`，kb-command `props.rs` `query.rs` `commands/move_.rs` `commands/connect.rs` `commands/mod.rs`，`assets/commands/defaults.toml` |
| VW2 出数 + 组件骨架 | 后台出数；`BuildCx::feed`；`paint` 报落点；画法分派；`list`、`table` 两种画法；落点 → `batch`；性能门槛加一段。已做：后台出数（kb-app `views.rs`，`Keyed`，key = 快照号 + 今天；出的是快照里全部视图组件，不只看得见的，页面来了 VW3 再收窄；没用 rayon，视图少、一条线程够）；`Feed`（kb-domain `view`：行、列、字段名对照、`drop`）由 kb-command `view_feed` 出；`BuildCx::feed`、`Ui::views`；`Component::size(data, theme)`，组件存了 `size` 就用存的；`Hit` 三种：`Card`、`Set(卡, 属性)`（点方框 / 是非格直接写那张卡，设计里没有、列表勾 done 要它）、`Drop(属性)`；列表、表格整张纸的 `Drop` = 查询里能写回的 `eq` 条件（拖进"area = 工作"的表就写上 area）；松手落在 `Drop` 上 → `Request::SetProps` → 一个 `batch(set_property…)`，卡回原处；字小于 `[lod] tiny` 只画纸和标题（`[component.view.lod]` 留给 VW5）；主题是 `[component.view]` + `[component.view_<画法>]`（沿用组件的 `<kind>_<状态>` 覆盖）；性能一段在 `bench.rs` 的 `views_pan`（列表 + 表格平移、中途改一张卡的 due）。未做：视图里的行拖起来（VW4 起，按画法）；表格滚动 | 新：kb-app `views`，kb-scene `components/view/`；改：kb-app `background.rs`，kb-scene `components/mod.rs`，`scripts/perf-gate.ps1`，主题 `[component.view]` |
| VW3 页面 | `Region` 的 `page` 标记（region 表加一列）；`update_page` 和模板；侧边栏的页面行；页面相机（固定比例、竖滚）；吸格、往下推、拖角改大小；地图滤掉页面。已做：`region.page` 列（版本键 region 2），存的是模板名（空串 = 空白页），第一次点"主页"按它认出"还没有照 home 建的页"；`update_page { page?, name?, template?, add?, drop? }`（加块、拿掉块也归它，挪块、改大小仍走 `move`，页面松手是一个 batch 的 move）；模板和"加一块"的几种是 `assets/pages/home.toml`、`blocks.toml`，换算在 `crates/kb-command/src/page_template.rs`；页面在 kb-app `user_page/`（摆放 `place.rs` 一个函数，吸格和往下推 `crates/kb-app/src/user_page/arrange.rs`，推的规则 kb-layout `place.rs` 的 `push_down`）；`Snapshot::region_at` 和 kb-scene `space.rs` 跳过页面，`place` 拒绝把卡放上页面，`board_summary` 不挑页面；离屏截图 `--fake --shots home`。和上面不同：没有侧边栏页面行（主人定导航不加项，主页最下面一行"我的页面"进别的页，导航的"主页"开主页，开机先看主页，`page::START`）；页面盖在白板页面里（`Opens::Home`，同闪卡页，聊天面板留着），不是单独的 `Page`；格子 `[page] width / grid / min` 在命令层设置（`assets/commands/defaults.toml`）不在主题，因为命令要把模板的格子换成页面坐标；`update_view` 没加 `page`（`region` 本来就认页面，页面上加块走 `update_page add`）；视图出数没按"当前页面看得见的"收窄（仍是快照里全部视图）。未做：页面上的笔迹 | 新：kb-command `commands/update_page`，kb-app `user_page`，`assets/pages/`；改：kb-domain `region.rs`，kb-store `schema.rs`，kb-layout `place.rs`，kb-scene `space.rs`，kb-app `pages`（页面表） |
| VW4 看板、画廊、四象限 | 三种画法。已做：`board`（按查询 `group` 分列，列先后 = 值第一次出现的先后，列表值每项一列，没写的在最后一列"—"且不收卡；拖到别的列 → `Hit::Drop` 写那一列的值）、`gallery`（最窄 `[component.view_tile] size[0]` 排几列，有图铺 band 高的图）、`matrix`（整张是浅槽 `$sink` + `[elev.sink]`；卡中心 = 内区 + (u, 1−v) × 内区，内区四边让出半张最宽的卡，没写 u / v 的落在轴交点；相撞的卡按重要从高到低竖着推开；放不下的按面积截，写"还有 N 张"）；小卡一份（`card.rs`：目标色细条 + 标题 + 目标小签 + 时间），看板、四象限共用。**和上面不同**：`Hit` 加一种 `Plane(固定属性, [u 键, v 键], 内区)`，落点按比例算成两位小数（四象限连续、不吸附），`Board::drop_at` 改成按落点出值；视图里的行能拖了（kb-app `interact.rs` 的 `Gesture::Row`：按在组件里引用的卡上，拖过 4 像素就是拖，松手按卡中心算落点写属性，没拖就是原来的点开聚焦；拖动中经 `Ui::lift` → `BuildCx::lift` 画法把那张卡画在手底下、浮起 `[component.view_lift]`；松手到新快照回来之间卡回原处，不做乐观位置）；`Row` 加 `cover`（只给画廊出）、`goal`（所属目标：id、标题、色板），`Feed` 加 `group`、`focus`（点亮筛选：只亮那个目标本身和 `goal` 是它的行，其余乘 `[component.view_dim] opacity`；长期→中期、中期→四象限同一条规则）；`[view.fields]` 的 `important` / `urgent` 换成 `urgency` / `importance`，加 `end`。`goal`、`focus` 现在没人填（VW6 / S10a），离屏截图里手写。 | 新：kb-scene `components/view/` 下 board、gallery、matrix；主题 |
| VW5 日历、时间线 | 月 / 周 / 日、时间线；远近规则；日期窗口。已做：月历、日历、时间线、周历，窗口可翻页（拖画面空处，S10b 的周历同此）。欠：时间线条两头不能拖、卡丢到月格 / 日列只写日期丢了时刻、时间线只按 `due` 过滤、块菜单"怎么排"选日历只给周视图 | 新：kb-scene `components/view/` 下 calendar、timeline；改：kb-app `views`，主题 `[component.view.lod]` |
| VW6 目标树 | 沿 `children` 展开、目标进度；排布复用 `kb-layout/src/tree.rs`；拖动换父。已做：级别用 `horizon` 属性、所属目标 / 颜色 / 进度的规则见上文「目标层级」；`Snapshot::parents`；`reparent` 命令；`Row` 加 `parent`、`level`（`Horizon`、颜色、done/total）；`tree` 画法（`crates/kb-scene/src/components/view/tree.rs`：一层一列、父子折线、节点用 card.rs 的小卡，不画所属目标的小签、第二行写进度；主题 `[component.view_tree]`）；小卡的细条改成"卡是目标用自己的颜色，否则用所属目标的"，第二行多进度；`Hit::Parent(卡)`：视图骨架给目标树的每个节点、别的画法里长期和中期目标的卡都垫一个（短期不收，免得四象限里拖卡撞上别的卡就挂上去），kb-app 松手先认它（`Board::parent_at`）→ `Request::Reparent` → `reparent`（行拖动和白板上拖卡都认）；点亮筛选的入口 kb-app `Views::set_focus(视图, 目标)`，界面状态不存库，盖进 `Feed::focus`。**和上文不同**：换父是专门的 `reparent`，不是界面拼 `connect` + `remove`（一次撤销、旧父由命令按快照认）。未做：目标树里拖卡不知道自己在树里挂在哪个父下，只断目标父级——树里查的是非目标卡时换父会多一个父（目标树之外少见，`from` 留给知道来处的调用方） | 新：kb-scene `components/view/` 下 tree，kb-command `goals`、`commands/reparent`；改：kb-command `query.rs`（展开、合计） |
| VW7 表格组件（P15） | 表格数据、`update_sheet`、复用 `table` 画法 | 新：kb-domain `sheet`，kb-command `commands/update_sheet`，kb-scene `components/` 下 sheet |
| VW8 主页和规划页 | 已做：`progress`、`waiting` 来源（`Source`，行在 kb-command `view_rows.rs`，waiting 的原料由 kb-app 递，`Pending`）；三种新画法 `todo`、`proposals`、`bars`（kb-scene `components/view/`）；`View.limit`；`home.toml` 定稿为样张四块；`plan.toml` 定稿三块（目标栏用 `has` 不用 `eq`，免得整张纸变成写 horizon 的落点；四象限收 `importance exists` 且 `done ne true`）。VW8b 已做：块 ⋯ 菜单（`user_page/menu.rs`，见上面「主页面板」）、自建页改名（已归档）、进度行点了聚焦、待确认行淡出。后续修正：日程页长期 / 中期目标卡自动排版（新建居左上、去掉多余白色垫底框）、四象限点圆点划线标记完成（不直接消失）并去掉拖圆点时的多余残影。未做：提议行动作小字、'最近'相对时间。 | 改：kb-app `views`，kb-domain `progress.rs`（出行），`assets/pages/` |

先后：VW1 → VW2 → VW3、VW4、VW7 并行 → VW5、VW6、VW8 并行。VW3、VW4 做完先出离屏样张（四个缩放 × 两种窗口，页面两种窗口）给主人看样子，再做 VW5。VW2 和 VW5 各过一次性能门槛。
