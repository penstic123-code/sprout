# Knowledge Engine 实施方案

状态：方案，未开工。读者：AI 编码代理、产品负责人。
负责人只需要看第 0 节和第 9 节里标了「负责人确认」的地方。

## 0. 一页结论

- 左边聊天，右边白板。一个全局知识空间，缩小是点，放大原地变成卡片。
- 正文是 Markdown 文件，只存一份；位置、笔迹、会话、操作日志在一个 SQLite 文件里。两者都在你电脑上的知识库文件夹里。
- 外观全部写在一个主题文件里，改了立刻生效，不用重新编译。
- 用户、AI、命令行、MCP 走同一套命令，每一步都能撤销、能查是谁改的。
- 隐私：只有发给模型的对话和 AI 读取的卡片会离开电脑，去往 Anthropic 官方 API。没有遥测。API 密钥存在 Windows 凭据管理器，不写进文件。
- 先做三个小实验（版本组合、中文输入法、高分屏文字），通过了再开工。
- 最小可用闭环分 4 个阶段（P1–P4），之后 4 个阶段扩展。

## 1. 技术选型

版本取自 crates.io，查询日期 2026-11-24（`https://crates.io/api/v1/crates/<名字>`）。窗口、GPU、绘制、排版、输入框这几行已由实验 8.1 实测锁定，见表后说明。

| 用途 | 选定 | 版本 | 说明 |
|---|---|---|---|
| 窗口、输入 | winit | 0.30.13 | 0.31 还是 beta，不用 |
| GPU | wgpu | 30.0.2 | Windows 上 Vulkan 优先，DX12 兜底 |
| 白板绘制（形状、连线、笔迹、文字） | vello + kurbo | 0.12.0 / 0.13.1 | 矢量绘制，任意缩放都清晰；kurbo 用 vello 转出的 `vello::kurbo`，不单独引 |
| 白板文字排版 | parley | 0.13.0 | 排好的字形交给 vello 画 |
| 界面控件（聊天栏、按钮、菜单、列表、面板） | 自绘：`kb-ui` + taffy 排版，经同一个 vello 画出 | taffy 0.9（P1 包②时核实） | 与白板同一套主题、同一套动效 |
| 文字输入框（只有它） | egui + egui-wgpu + egui-winit | 0.37.0 | 需要 Rust 1.95 以上；外观由主题 `[input]` 设成看不出是 egui；P4 接聊天时才加进 workspace |
| Markdown 解析 | pulldown-cmark | 0.13.6 | |
| 数据库、全文搜索 | rusqlite（bundled，FTS5） | 0.43.0 | |
| 图、空间索引 | petgraph / rstar | 0.8.3 / 0.14.0 | |
| 异步、并行 | tokio / rayon | 1.54 / 1.12 | tokio 只管网络 |
| 文件监听 | notify | 9.0.0 | |
| 快照发布 | arc-swap | 1.9.5 | |
| MCP | rmcp | 3.11.0 | P7 才接 |
| 模型 HTTP | reqwest | 0.13.5 | 直接调 Claude Messages API（流式 + 工具），不引入第三方 SDK |

三个决定：

1. **白板只用 vello，不用 glyphon / cosmic-text。** 少一套文字栈。glyphon 0.12 同样基于 wgpu 30，留作文字清晰度不过关时的退路（见 8.3）。
2. **除了打字的框，界面全部自绘。** egui 的长处是输入法和文本编辑，短处是外观像开发工具、动效少，所以只用它的输入框：聊天输入框，以及编辑卡片时盖在卡片上的输入框。全程序只有一条输入法路径。按钮、菜单、气泡、面板都由 `kb-ui` 画，和白板一样读主题、走同一套动效，整个软件只有一种风格、一个调法。
3. **版本锁死在 workspace 根 `Cargo.toml`。** 已核实 vello 0.12、glyphon 0.12、egui-wgpu 0.37 都要求 wgpu ^30，egui-winit 0.37 要求 winit ^0.30.13，可以共用一个设备。vello 约每 6–8 周发一个不兼容版本，升级时整组一起升，且只有 `kb-render` 一个 crate 碰 vello。

实验 8.1 已实测（2026-11-24，`spikes/`，Cargo.lock 锁定上表全部版本，均为精确版本 `=x.y.z`）：

- parley 0.13 和 vello 0.12 用同一个 skrifa 0.49、同一个 peniko 0.6.1、同一个 `FontData`（linebender_resource_handle），parley 排好的字形直接交给 vello，不用换 parley 版本，也不用退到 glyphon。唯一的接缝：parley 的 `NormalizedCoord` 是 i16 的包装，vello 要裸 i16，`kb-render` 里转一下（可变字体才有，平时为空）。
- wgpu、winit、peniko、kurbo 各只有一个版本。skrifa 还有第二个版本 0.44，来自 egui 0.37 的 epaint（它自带文字栈，不是可选依赖）。它只在 egui 内部用，不和我们的类型交互，代价是多一点体积，接受。
- wgpu 只开 Vulkan 和 DX12 两个后端，不用 wgpu 的"全部后端"默认值：它会顺带初始化 OpenGL，在 AMD 780M 核显上直接崩溃。Vulkan 优先：DX12 下 vello 的着色器用 FXC 编译，每次启动约 8 秒；Vulkan 交给驱动编译，驱动有磁盘缓存。静态 DXC（`static-dxc`）编译时要从 GitHub 下载预编译库，不走 crates.io，不用。环境变量 `WGPU_BACKEND=dx12` 可换回。
- parley 不开 `complex-scripts` 特性：中文按字断行，本来就是中文排版的规矩，不需要词典。
- egui 输入框要设 `ime_composition.legacy_visuals = false`，否则 Windows 上拼音显示成选区而不是下划线；egui 自带字体没有汉字，要加载系统微软雅黑。

## 2. 模块边界

### 2.1 crate 划分

| crate | 只做一件事 | 依赖 |
|---|---|---|
| `kb-domain` | 类型和纯规则：节点、四种关系、视觉实例、区域、笔迹、组件数据、消息内容块、`Change`（原子改动）及其逆操作、快照类型、存储接口（trait） | 只有 serde |
| `kb-theme` | 读主题文件，分层合并，算出最终样式 | 无内部依赖 |
| `kb-store` | Markdown 读写、SQLite、单一写入线程、操作日志、重建索引、文件监听 | domain |
| `kb-command` | 命令注册表；命令 → 一组 `Change`；版本检查、撤销、发布快照 | domain |
| `kb-layout` | 布局算法注册表（纯函数：节点和边进，坐标出） | domain |
| `kb-scene` | 快照 + 视口 + 主题 → 绘制清单（`DrawList`）；LOD 规则；皮肤装饰；铅笔笔触；组件注册表；命中检测 | domain、theme、motion |
| `kb-ui` | 自绘控件（按钮、菜单、列表、面板、聊天气泡）：taffy 排版、命中检测、状态（悬停 / 按下 / 选中 / 聚焦 / 禁用）→ `DrawList` | theme、scene 的 `DrawList` 类型 |
| `kb-motion` | 动效：任何样式数值变化时按主题里的时长、缓动或弹簧过渡；纯函数 + 小状态表 | theme |
| `kb-render` | `DrawList` → vello → wgpu 纹理 | 只依赖 scene 的 `DrawList` 类型 |
| `kb-ai` | 模型接入注册表、会话循环、把命令注册表转成工具定义、`embed` | domain、command |
| `kb-app`（bin） | 窗口、事件循环、egui 输入框、把以上各部分接起来 | 全部 |
| `kb-cli`（bin） | 命令行 → 命令层 | command、store |
| `kb-mcp`（bin） | MCP 工具 → 命令层 | command、store |

### 2.2 依赖方向

```
                    kb-domain            kb-theme ── kb-motion
                   /   |    \    \        /     \
            kb-store   |  kb-layout  kb-scene   kb-ui   (都产出 DrawList)
                   kb-command             \     /
                    /      \             kb-render (只认 DrawList)
                kb-ai       \               |
                    \        \              |
                     +------- kb-app -------+
                              |
                    kb-cli / kb-mcp (command + store)
```

硬规则（用 `cargo deny` 或一个检查脚本在 CI 里卡住）：

- `kb-domain` 不依赖任何内部 crate，不出现 wgpu、vello、egui、rusqlite、tokio。
- `kb-render` 不认识节点、关系、主题，只认识 `DrawList`。
- `kb-scene`、`kb-ui` 不出现任何颜色、尺寸、时长的字面量，全部来自 `kb-theme`。
- `kb-scene` 和 `kb-ui` 不自己做插值，过渡一律交给 `kb-motion`。
- `kb-command` 通过 `kb-domain` 里的存储接口写数据，不直接依赖 `kb-store`；由 `kb-app` 在启动时接线。

## 3. 数据

### 3.1 知识库文件夹

```
<vault>/
  notes/<标题>.md       正文；文件名是标题，身份是 frontmatter 里的 id（ULID）
  .kb/kb.sqlite         坐标、实例、区域、笔迹、组件、会话、操作日志、索引
  .kb/theme.toml        用户的外观覆盖（可以没有）
  .kb/settings.toml     模型、每日整理时间等设置
```

### 3.2 Markdown

```yaml
---
id: 01JD...
kind: note
status: draft          # draft | confirmed，"发布"只改这一行
title: 语义缩放
relations:             # 语义关系
  - { type: supports, to: 01JC... }
children: [01JE..., 01JF...]   # 包含（多父 DAG，写入时查环）
---
正文。引用写成普通双链 [[另一篇的标题]]。
```

文件名和 id 两个都要：

- 文件名 = 标题，在文件夹和 Obsidian 里一眼认得出；正文里的双链也写标题，别的编辑器能看懂。
- 身份 = frontmatter 的 `id`。SQLite、关系、操作日志、聊天里的引用只认 id，所以文件改名不影响它们。
- 在软件里改标题 = 一次 `patch`：文件改名，所有指向它的 `[[旧标题]]` 改成 `[[新标题]]`，合成一个操作，可以一次撤销。
- 在软件外改名：`notify` 看到后靠 frontmatter 里的 id 认出是同一篇，更新索引；指向旧标题的双链按上一条同样改掉。
- 标题重名：文件名自动加后缀（`标题 2.md`），双链按"路径 → 唯一标题 → 让用户选"解析，不自动猜。
- 文件名里不能用的字符（`\ / : * ? " < > |`）替换成全角字符。

四种关系各存一处，不重复：

| 关系 | 存在哪 | 形状 |
|---|---|---|
| 引用（双链） | 正文里的 `[[id]]` | 任意图 |
| 语义关系 | frontmatter `relations` | 带类型的有向边 |
| 包含 | frontmatter `children` | 多父 DAG |
| 空间父级 | SQLite `instance.parent` | 树 |

### 3.3 SQLite

| 表 | 内容 | 可重建 |
|---|---|---|
| `instance` | 视觉实例：节点 id、所在区域、空间父级、坐标、尺寸、样式覆盖 | 否 |
| `region` | 区域（一块白板就是一个区域）：边界、样式覆盖 | 否 |
| `stroke` | 手绘笔迹 | 否 |
| `component` | 组件数据：`kind` + JSON（进度、关系白板都在这） | 否 |
| `session` / `message` / `block` | 会话、消息、有序内容块 | 否 |
| `op_log` | 操作日志：operation_id、谁、哪个会话、正向改动、逆向改动、状态 | 否 |
| `node_index` / `edge_index` / `fts` | 从 Markdown 解析出的索引 | 是 |

`component` 用通用表，新加组件不改表结构。

### 3.4 白板、会话、历史版本

- 白板 = 全局空间里的一个区域，`canvas_id` 就是区域 id。每个会话记一个活跃白板。
- 每次操作让全局序号加一，同时记下被改对象的新版本号。
- 聊天里的 `CanvasRef` 只存 `{ canvas_id, rev }`。要看历史时，从当前状态沿操作日志倒着应用逆向改动，直到 `rev`，结果放内存缓存。不存整张快照。
- 侧边栏始终画最新版。

## 4. 命令层

### 4.1 两层结构

```
命令（可扩展）  create / patch / connect / place / move / style / draw / focus /
               update_progress / search / read / preview / batch / verify / undo
      ↓ plan(快照, 参数) → Vec<Change>
Change（封闭、很少）  Note / Instance / Region（P2 已做）；Stroke / Component / Block 用到时再加。
                     每个 Change 同时带"改前"和"改后"（新建、删除就是一边为空），逆操作 = 两边对调
```

- 撤销、审计、崩溃恢复只在 `Change` 这一层实现。每个 `Change` 自带逆操作。
- 命令只负责把意图翻译成一组 `Change`。所以新命令自动拥有撤销、日志、CLI、MCP、AI 工具。
- `batch` 把多个命令的 `Change` 合成一次操作，要么全成要么全不成。
- `preview` 和 `verify` 只执行 `plan`，不写入。

### 4.2 一次写入的流程

1. 调用方带 `operation_id`、`expected_revision`、`actor`（user / ai / cli / mcp）、`session_id`。
2. 写入线程核对版本。不一致就返回冲突和对象当前概要，不写。
3. 在一个 SQLite 事务里写 `op_log`（状态 pending，含完整的正向和逆向改动）和 SQLite 侧的改动。
4. 写 Markdown：临时文件 + 重命名。
5. 标记操作完成，更新索引，发布新快照。

启动时发现 pending 操作就重做第 4、5 步（重做是幂等的）。重复的 `operation_id` 直接返回上次结果。

撤销是一次新的操作：应用目标操作的逆向改动。如果之后有别的操作改过同一对象，返回冲突，不强撤。

用户在别的编辑器里改了 Markdown：`notify` 发现后作为 `external_edit` 走同一条写入路径。自己写的文件靠内容哈希忽略。

### 4.3 并发

| 线程 | 做什么 | 不许做什么 |
|---|---|---|
| UI / 渲染线程 | 事件、egui、组装 `DrawList`、提交 GPU | 读写磁盘、等锁、等网络 |
| 写入线程（一个） | 独占 SQLite 写连接和 Markdown 写入，从通道收命令 | — |
| Tokio | 模型流式请求、MCP | 直接写库 |
| Rayon | 布局、索引重建、历史回放；输入是不可变快照 | 直接写库 |

- 快照是 `ArcSwap<Arc<WorldSnapshot>>`，按区域分块，写入时只复制被改的区域。
- 拖动卡片时位置只存在 UI 的临时状态里，松手才发一条 `move`。
- 搜索用只读连接（WAL 下不挡写入）。
- 布局算完的坐标通过 `batch(move…)` 提交，带算的时候的版本号；期间被改过就丢弃重算。

## 5. 视觉：一份主题数据决定所有外观

### 5.1 主题文件

内置 `assets/theme/default.toml`（编进程序），用户的 `<vault>/.kb/theme.toml` 盖在上面。两个文件都被监听。下面是最初的示意；P1 实际的字段以 `assets/theme/default.toml` 为准（多了 `[view]`、`[pencil]`、`[palette.*]`、`[skin.*]`，`[kind.*]` 只有 `name` 和 `skin`，色板格子用 `"@bg"` / `"@line"` / `"@mid"` 引用）。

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

[component.progress]          # 组件自己的外观也在这里
track = "#00000014"
bar   = "$accent"
height = 6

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

### 5.2 分层覆盖

所有层用同一个结构 `StylePatch`（每个字段都可以不填），同一个合并函数，后者盖前者：

```
全局默认 [node.<lod>]
  → 区域      region.style     （SQLite，由 style 命令写入）
  → 节点类型  [kind.<kind>.<lod>]
  → 实例      instance.style   （SQLite，由 style 命令写入）
```

区域和实例的覆盖只能填 `StylePatch` 里已有的字段，值可以写 `$token`。合并结果按（主题版本、区域、类型、实例覆盖哈希、LOD 级别）缓存。

### 5.2a 功能和皮肤分开

画布上的每个对象 = **一个功能** + **一套皮肤**，两者独立：

- **功能（kind）**：内容是什么、能做什么。决定数据格式、内容槽（标题、正文、清单项、图片、来源、公式……）、交互（勾选、展开）、给 AI 的概要。例如 note、concept、question、todo、quote、definition、image、formula、topic、group、progress。功能写在 `kb-domain` 和组件注册表里。
- **皮肤（skin）**：长什么样。决定形状（标准几何）、装饰（胶带、打孔线、丝带、页眉色带、叠放的背卡）、内容槽在卡片里的排法，以及在三级缩放下的样子。皮肤**全部是主题数据**：`[skin.<名>]`。只有出现一种新装饰图元时，才在 `kb-scene/src/skins/` 加一个文件。
- 任何功能都能穿任何皮肤。皮肤声明自己能放哪些内容槽；功能的内容槽放不下时，按皮肤规定的顺序截断，不报错。
- 选皮肤也走 5.2 的分层：主题里每个功能有默认皮肤 `[kind.<名>] skin = "..."` → 区域 → 实例（`style` 命令写 `skin`）。同一个功能在不同区域、不同风格里可以穿不同皮肤。
- 风格（一整份主题）= 一组皮肤加调色、字体、笔触。换风格不改任何功能。

### 5.3 语义缩放：一个形状，三组参数

点、标签、卡片不是三种东西，是同一个圆角矩形在三组参数之间插值。`Style` 里的每个字段（尺寸、圆角、颜色、文字透明度）都能插值，所以点变卡片就是一次数值过渡，在原地发生。

- 规则在 `kb-scene/src/lod.rs`，是纯函数：（屏幕缩放、阈值、上一级）→ 级别（带回差）。级别一变，目标样式就变，过渡由 `kb-motion` 按 `[motion] lod` 的时长做，没有单独的混合比例。
- 尺寸字段 `fixed`（0–1）决定尺寸单位：1 = 屏幕像素（点、标签不随缩放变），0 = 世界单位（卡片）；它本身也插值，所以标签长成卡片是连续的。
- 阈值、过渡时长、缓动全部来自主题。

### 5.4 渲染器只读数据

```
快照 ─┐
视口 ─┼→ kb-scene ──→ DrawList ──→ kb-render ──→ 纹理 ──→ egui 外壳叠在上面
主题 ─┘
```

`DrawList` 只有八种图元：圆角矩形、路径、文字段、阴影（发光是彩色阴影）、图片、裁剪、透明度层、背景模糊。填充可以是纯色或渐变。每个图元带着算好的颜色和几何。白板和界面控件都产出 `DrawList`，同一个渲染器画。

- 换皮肤 = 图元参数变了，图元种类不变。vello 只有一套管线，不为皮肤建管线。
- P1 实际只用到五种：实心圆角矩形、圆角矩形描边、折线、多环多边形（铅笔笔触）、阴影，加文字段；其余按需再加。
- 背景模糊 vello 不直接提供，`kb-render` 用一次缩小 + 模糊的 wgpu 后处理实现；P1 先只做前七种，模糊放 P4 包①。
- 以后要更特别的效果（纸张纹理、噪点、手绘抖动），在 `kb-render/src/effects/` 加一个 WGSL 效果文件，主题里用 `effect = "<名>"` 引用；不改 `DrawList` 的其他图元。
- 聊天里嵌入的白板预览用同一个 `kb-scene` + `kb-render`，只是换了视口和快照版本，画到一张小纹理上，按（区域、版本、主题版本、尺寸）缓存。

### 5.5 热重载

文件变了 → 解析并校验 → 通过就把新主题（版本号加一）用 ArcSwap 发布，下一帧生效。P1 实现：`kb-theme/src/watch.rs` 每 200 ms 比较一次修改时间（编辑器"写临时文件再改名"也可靠），变了就唤醒主线程重新加载；只有主线程读主题，暂不需要 ArcSwap。校验失败就继续用旧主题，状态栏角落亮一个小标记，细节写日志。界面上不弹说明文字。

### 5.6 调外观的工作方式

负责人说想要的感觉，代理只改 `theme.toml`，程序开着就能看到变化。只有要新增一种**字段**时才动代码：`kb-theme` 加字段，`kb-scene` / `kb-ui` 用它。

### 5.7 动效

- 每个可见元素有一个稳定 key（节点实例 id、控件路径）。每帧算出目标样式，`kb-motion` 把当前值按主题里的过渡推向目标；没有变化的元素不占时间。
- 状态切换（悬停、选中……）、LOD 切换、位置变化、出现消失都是"目标样式变了"，没有单独的动画代码。
- 有动画在跑才持续重绘，静止时不刷新。
- 系统设置了"减少动态效果"时，所有时长按 0 处理。

## 6. 扩展点：加新东西动哪些文件

四个 trait，四个注册表。注册表就是 `mod.rs` 里的一张表，加一行。

| 要加的东西 | 新建文件 | 改一行的地方 | 数据 |
|---|---|---|---|
| 一种组件 | `kb-scene/src/components/<名>.rs` | `components/mod.rs` | 主题里加 `[component.<名>]` |
| 一个工具命令 | `kb-command/src/commands/<名>.rs` | `commands/mod.rs` | — |
| 一种布局 | `kb-layout/src/<名>.rs` | `kb-layout/src/lib.rs` | — |
| 一个模型接入 | `kb-ai/src/providers/<名>.rs` | `providers/mod.rs` | `settings.toml` 加 `[model.<名>]` |
| 一种节点类型 / 关系类型 | 不建文件 | 不改代码 | 主题里加 `[kind.<名>]` / `[edge.<名>]` |
| 一套皮肤 | 不建文件 | 不改代码 | 换 `theme.toml` |

```rust
trait Component {            // 组件
    fn kind(&self) -> &str;
    fn schema(&self) -> Schema;                        // 数据格式，也给 AI 看
    fn build(&self, data: &Value, cx: &BuildCx) -> DrawList;
    fn hit(&self, data: &Value, at: Point) -> Option<Action>;   // 返回一条命令
    fn summary(&self, data: &Value) -> String;         // AI 每轮读的概要
}
trait Command {              // 工具命令
    fn name(&self) -> &str;
    fn schema(&self) -> Schema;                        // 自动变成 AI 工具、MCP 工具、CLI 参数
    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan>;   // Cx = 快照 + 存储接口（撤销要查日志）；Plan = 一组 Change + 给调用方的输出 + 可选的 undoes
}
trait Layout {               // 布局
    fn name(&self) -> &str;
    fn run(&self, input: &LayoutInput) -> Vec<(InstanceId, Point)>;
}
trait ModelProvider {        // 模型接入
    fn name(&self) -> &str;
    fn stream(&self, req: TurnRequest) -> BoxStream<TurnEvent>;  // 文字增量、工具调用、结束
}
```

组件的数据放通用的 `component` 表，改动走已有的 `PutComponent`，所以新组件不碰存储、不碰命令核心、不碰渲染器。第一版只有 `relation_board` 和 `progress` 两个。

模型名、接口地址、每轮的最大输出都写在 `settings.toml`，不写死在代码里。

## 7. 聊天和 AI

- 消息是有序内容块：`TextBlock`、`CanvasRef { canvas_id, rev }`、`ProgressRef { component_id, rev }`。新块类型以后加在 `kb-domain/src/block.rs`。
- 每一轮：系统提示 + 活跃白板概要（区域内卡片的 id、标题、关系，以及各组件的 `summary`）+ 工具定义（由命令注册表生成）。提示里写明优先 `patch` 已有卡片。
- 流式过程中：文字增量追加到当前 `TextBlock`；工具调用以 `actor = ai` 走命令层，结果回给模型；`embed(canvas_id)` 在当前位置插入一个 `CanvasRef`，版本号取当时的最新值。
- 版本冲突原样作为工具结果返回，模型重新读再改。
- AI 新建的正文默认 `status: draft`。
- 每日整理（P7）：一个没有界面的会话，用同一套工具，列出草稿，决定哪些 `SetStatus → confirmed`、连到哪里。整轮是一个 `batch`，可以一次撤销。触发时间写在 `settings.toml`。

## 8. 先验证的三个实验（P0）

每个实验是 `spikes/` 下一个独立的小程序，不进主代码。三个都通过才开 P1。

### 8.1 版本组合

- 做什么：一个 winit 窗口，一个 wgpu 设备。vello 画 5000 个圆角矩形加 parley 排的中英文字到纹理，再用 vello 画一个自绘侧栏，egui 只在侧栏底部画一个去掉默认外观的输入框。支持拖动、缩放、改窗口大小。
- 通过：`cargo tree -d` 里 wgpu、winit、peniko、skrifa 各只有一个版本；DX12 和 Vulkan 都没有校验错误；集成显卡上平移缩放 60 帧；改窗口大小不闪不崩。
- 不通过：parley 版本对不上就换成与 vello 0.12 配套的 parley 版本；仍不行则白板文字改用 glyphon 0.12。
- 结果（2026-11-24，AMD Radeon 780M 核显）：通过。DX12（开调试层）和 Vulkan（无 Khronos 校验层，只有 wgpu 自身校验）各跑 400 帧，0 个校验错误；release 下平移缩放平均 452 帧、95% 帧 3.6 ms；自动改 6 次窗口大小不崩。skrifa 多出的 0.44 来自 egui，见第 1 节。改窗口时闪不闪要人看。

### 8.2 Windows 中文输入法

- 做什么：在 8.1 的窗口里放 egui 多行输入框，再放一个盖在白板卡片上的输入框。用微软拼音、搜狗、微信输入法各测一遍。
- 通过：候选窗跟着光标走（包括卡片上的输入框、缩放后的白板、125% 和 150% 缩放的屏幕）；输入中的拼音有下划线显示；不丢字、不重字；中英切换、Shift、Esc、退格在输入中表现正常；窗口失焦再回来仍能输入。
- 不通过：在 `kb-app/src/ime.rs` 里自己把 winit 的 `Ime::Preedit / Commit` 和 `set_ime_cursor_area` 接到 egui，不用 egui-winit 的默认处理。再不行，输入时用系统原生输入框盖在上面。
- 结果（2026-11-24）：负责人亲测可以，通过。

### 8.3 高分屏文字清晰度

- 做什么：vello 画 12、13、15 号的中文和英文，在 100%、125%、150%、200% 四档系统缩放下，以及缩放动画过程中各截图。旁边放同字号的 glyphon 结果和记事本截图对照。
- 通过：「负责人确认」截图，小字号中文不发虚、笔画不糊，缩放过程中不抖。
- 不通过：卡片级别的文字改由 glyphon 在 vello 之后单独画一遍。只改 `kb-render`，`DrawList` 不变。
- 结果（2026-11-24）：负责人看过可以，通过；白板文字用 vello。

### 8.4 视觉方向（负责人已定大方向）

手绘、多色、柔和、低饱和。共用调色：纸底 #F4EFE6，文字 #3E3A35，次要文字 #6B645B；六色（浅底 / 线色 / 中间色）雾蓝 #DCE4EA #8FA6B8 #CAD6DF、鼠尾草 #E1E8DB #9BAE92 #D3DDCB、陶土 #F0E0D5 #C99A7E #E9CFBF、淡紫 #E6E0EC #A99BB8 #D9D0E3、燕麦 #F1E8D0 #CDB57E #EADBB5、灰粉 #F0DFE0 #C9A0A4 #E8CDCF。卡片类型标签在卡片底部。**形状必须标准**（几何准确），手绘感只来自铅笔笔触：主题 `[pencil]` 的 `passes`（1–3 遍细线叠加）、`jitter`（≤0.5 屏幕像素的细小抖动）、`width_var`（线宽 ±15%）、`overshoot`（拐角出头），种子取元素 id，全为 0 即干净直线。卡片形状是皮肤数据 `[skin.<名>] shape = card | note | pill | circle`（见 5.2a），以后再加种类只改数据或加一个形状。具体变体（线条 / 水彩 / 方格本 / 便签）待负责人选，都只是主题数据，P1 先按"线条·中等"做默认主题。

## 9. 分阶段路线

每个阶段拆成几个包，一个包一个代理，包与包之间只通过第 2 节的 crate 边界打交道。P1–P4 是最小可用闭环。

### P1 骨架和画布

- 包：① workspace + `kb-domain` 类型；② `kb-theme` 读取、合并、热重载 + `kb-motion`；③ `kb-scene` 的 LOD 和节点绘制清单；④ `kb-render` + `kb-app` 窗口、平移缩放。
- 交付：打开窗口，看到 2000 个假节点；滚轮缩放、拖动平移；点 ↔ 标签 ↔ 卡片原地过渡；悬停卡片有状态变化。
- 退出：改 `theme.toml` 的颜色、渐变、圆角、阈值、动画时长、状态样子，一秒内生效；依赖方向检查通过；「负责人确认」三级缩放的样子和手感。
- 结果（2026-11-24）：做完，待负责人确认。双击 `bin\kb-app.exe`；改旁边的 `bin\theme.toml`（或 `assets\theme\default.toml`）保存后约 0.2 秒生效，写错继续用旧的。截图 `shots\p1\`（`kb-app --shots <目录>` 重新生成：两种窗口 × 六个缩放、两段级别过渡的中间帧、悬停、铅笔/干净线条对照）。依赖检查 `scripts\check-deps.ps1` 通过。渐变填充没做（P4 和毛玻璃一起）；系统"减少动态效果"的读取没接（`Motion::reduced` 已留好）。启动慢的问题已在 P2 集成时解决（Vulkan 优先，见第 1 节）。

### P2 存储和命令

- 包：① Markdown 读写 + 索引重建；② SQLite 表 + 写入线程 + 操作日志；③ `Change` 及逆操作 + 快照发布；④ 命令 `create / patch / place / move / connect / read / search / batch / undo` + `kb-cli`。
- 交付：命令行能建卡、改卡、放到白板、连关系、撤销；画布显示真实数据。
- 退出：第 10 节的四个测试通过；删掉索引表后能从 Markdown 重建出一样的结果。
- 结果（2026-11-24）：四个测试通过（数据往返、崩溃恢复在 `kb-store/tests`；撤销、并发写在 `kb-cli/tests`，因为 kb-command 不能依赖 kb-store，只有 kb-cli 同时接着两边）。与方案的出入：① `expected_revision` 是全局序号（不是单个对象的版本），命令不指定时用 plan 时看到的版本；② 双链按标题解析，标题重名的不解析（不自动猜），同名笔记晚于链接建立时要等重建才连上；③ 双链扫描在 `kb-domain/src/link.rs`（手写，不引 pulldown-cmark），改名要用它；④ `notify` 文件监听没做（不在 P2 的包里），启动时总是整库重扫重建索引；⑤ `place` 在区域不存在时顺带建区域；⑥ 同一次操作（`batch`）里不要两次改同一个对象。
- 集成（2026-11-24，审查见 `docs/review/2026-11-24-p1p2.md`）：画布显示真实数据。`kb-app [知识库文件夹]`，不写就用 `%APPDATA%\knowledge-engine\demo-vault`；空库第一次打开时经命令层写入 198 张中文学习笔记（`assets/demo/notes.txt`，六个区域、包含关系、双链、语义关系）。快照经 `kb_store::Feed` 发布，界面订阅后重画；写入线程空闲时每秒核对 meta 表的全局序号，kb-cli 等别的进程写入后画布约一秒内跟上。假数据只留给性能测试（`kb-app --fake`）。新增 `style` 命令（给实例或区域写样式覆盖）。存储：外键（推迟到提交时检查）、`busy_timeout`、`BEGIN IMMEDIATE`、`instance` 按区域索引、预编译语句、fts 按 rowid 删除；同一次操作里互相链接的笔记不论先后都能连上。截图 `shots\integration\`。

### P3 画布上动手

- 包：① 选中、拖动、框选（命中检测 + rstar）；② 双击建卡、卡片上的 egui 输入框编辑；③ 撤销 / 重做快捷键；④ `kb-ui` 基础控件：按钮、图标按钮、菜单、列表、面板、滚动。
- 交付：不用命令行也能建卡、写字、移动、撤销。
- 退出：界面上的每个动作在 `op_log` 里都有一条记录；拖动 500 张卡片不掉帧；中文输入通过 8.2 的全部条件。

### P4 聊天和模型（闭环完成）

- 包：① 聊天侧栏，用 `kb-ui` 自绘（内容块、流式显示、Markdown 渲染、背景模糊）；② `ModelProvider` + Claude 接入 + 密钥存取；③ 会话循环、工具定义生成、活跃白板概要；④ `embed` + 聊天内白板预览纹理。
- 交付：和 AI 说话，AI 建卡、改卡、连线，白板实时变化；消息里嵌着白板；AI 的每一步可以撤销。
- 退出：连续 20 轮对话中 AI 优先改已有卡片而不是重复新建；AI 的操作全部带 `actor = ai` 和会话 id；断网、密钥错误时界面给出状态而不卡死；「负责人确认」整体观感。

### P5 历史回放、进度、手绘

- 包：① 操作日志倒放 + 缓存，聊天里的旧白板显示当时的样子；② `progress` 组件 + `update_progress` + `ProgressRef`；③ `draw` 命令 + 笔迹绘制。
- 退出：翻到 100 条操作之前的嵌入白板，半秒内显示且内容正确；笔迹可撤销。

### P6 关系白板

- 包：① 四种关系的连线样式（全在主题里）；② `relation_board` 组件；③ 一种布局（力导向）+ `Layout` 注册表；④ 搜索框 + `focus`。
- 退出：加第二种布局只新建一个文件加一行注册；多位置显示同一节点时，改一处正文各处同步。

### P6b 检索（RAG）

P4 的 AI 先用已有的检索：FTS5 全文 + 双链 / 关系邻居 + 活跃白板概要，够用。P6b 再加语义检索：
- 包：① 新 crate `kb-retrieval`：`Embedder` trait + 本地模型（ONNX Runtime 跑 bge-small-zh 一类小模型，数据不出电脑），按块哈希增量算向量，存 SQLite 表 `embedding`（node_id、block、hash、model、向量），模型一换就整表重建；② 近邻检索（一万节点内直接暴力余弦，超过再换 HNSW）；③ 混合检索：全文 + 向量用 RRF 合并 → 沿关系扩展一层 → 按 token 预算截断，带来源 id；④ `search` 命令改用混合检索，AI 和搜索框自动受益；"可能相关"的候选只当建议显示（inferred），不写成关系。
- 退出：中文同义提问能找到没有共同字词的卡片；改一张卡只重算它的块；换模型后结果仍然对应当前正文。

### P7 草稿、每日整理、MCP

- 包：① 草稿和正式的不同外观（主题里的 `[status.draft]` 覆盖）；② 每日整理会话 + 定时；③ `kb-mcp`。
- 退出：整理一轮可以一次撤销；外部 MCP 客户端能用和 AI 完全相同的工具。

### P7b 自动整理：连接、涌现、去重、过时

原则：原始记录永远保留；AI 的整理都是一次 `batch`，可以一次撤销；用户确认过的东西 AI 不会自动推翻。

- **自动连接**：卡片新建或修改后，取向量近邻 top-20 加上全文命中，作为候选。AI 只对候选判断关系类型和理由，写成 `status: suggested` 的关系（带证据片段、模型、置信度）。白板上画成淡虚线，用户点一下就确认（confirmed）或拒绝（rejected）。被拒绝的不再提议，除非正文变了。不做全库两两比较。
- **涌现主题**：每日整理时，在确认边、引用边和高置信建议边上跑社区发现（Leiden）。新出现的稳定集群由 AI 命名、写一段概要，作为 `topic` 节点（draft）提出来，并建包含关系。用"和旧集群重叠多少"来匹配，名字和 id 尽量不变；阈值带迟滞，避免反复拆分合并；用户锁定的分组不动。
- **去重**：标题、向量都高度相似的卡片，由 AI 判断是不是同一件事。是就合并：保留一张为主，把另一张的独有内容并进来，另一张变成 `status: merged`，加上 `merged_into` 指过去，所有双链和实例都重定向。文件保留，可以恢复。
- **过时**：新卡片和旧卡片矛盾、或者明显替代旧卡片时，旧卡片标 `status: superseded`，加上 `superseded_by`。白板上淡化显示，不删除。
- **结构变化**：整理产出的只是一组命令（connect / group / patch / SetStatus / move）。布局只做增量：新卡片放到所属集群附近，旧卡片尽量不动，位移按最小改动来算。整轮先出预览，低风险的自动应用（当前会话的草稿），大改动（合并、改结构）等用户确认。
- 包：① 候选生成 + `suggested` 关系与确认交互；② 社区发现 + 主题命名 + 稳定匹配；③ 去重合并和过时标记（新 status 值和重定向）；④ 每日整理把以上串起来，出预览和摘要。
- 退出：整理一轮可以一次撤销；同一批数据连续整理两次，第二次几乎没有改动（结构稳定）；被拒绝的建议不再出现。

### P8 打磨和打包

- 包：① 一万节点下的视口裁剪和性能；② 崩溃恢复演练、数据库损坏时从 Markdown 重建；③ Windows 安装包；④ 数据库：op_log 归档（旧操作压缩成快照点，撤销历史保留可配置的条数），中文全文检索从逐字改成单字 + 双字组合以提高相关性，定期 checkpoint 和 `VACUUM`，用十万节点假数据量一次写入、查询、启动时间。
- 退出：一万节点 60 帧；强杀进程 50 次后数据无损。

## 10. 测试

只留四类，都在 `kb-store` / `kb-command` 的集成测试里。P2 结束时写好，之后每个阶段收尾跑一次。

| 测试 | 内容 |
|---|---|
| 数据往返 | 随机生成节点、四种关系、实例 → 写入 → 清空索引 → 重建 → 与原数据逐项相等；Markdown 写出再读入，文件字节不变 |
| 撤销 | 随机命令序列逐条执行再逐条撤销，最终状态等于初始状态；对象被后续操作改过时撤销返回冲突 |
| 并发写 | 8 个线程同时发带 `expected_revision` 的命令，结果等同于某个串行顺序，过期版本全部被拒，没有丢失的更新 |
| 崩溃恢复 | 在写入流程的每一步之间强制中断，重启后 pending 操作被重做，Markdown 与 SQLite 一致 |

外观不写自动化测试，靠 P1、P4 的负责人确认。

## 11. 第一版不做

多人协作、3D、动态插件 ABI、移动端和 Web、多家会员登录、历史快照检查点、第二个模型接入。扩展点已经留好，做的时候不改核心。
