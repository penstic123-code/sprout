自动生成，勿手改（scripts/gen-code-map.ps1）。

# 代码地图

## kb-app

Knowledge Engine 程序入口。

内部依赖：kb-domain、kb-theme、kb-scene、kb-render、kb-store、kb-command

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/demo.rs` | 129 | 第一次打开空知识库时写进一套演示笔记（assets/demo/notes.txt，格式见文件开头）。 |
| `src/fake.rs` | 150 | 假数据：2000 个节点分在六个区域（六种色板），每个区域一个中心主题（圆）、一圈导图节点（胶囊）， |
| `src/focus.rs` | 23 | 视口一开始对准哪里：规则，不画东西。 |
| `src/main.rs` | 43 | Knowledge Engine 程序入口。 |
| `src/shots.rs` | 85 | 离屏截图：不开窗口，把白板在几个缩放级别、两种窗口尺寸下画成 PNG， |
| `src/surface.rs` | 53 | 窗口的画布：一个 wgpu 设备、一个 surface。vello 画到中间纹理，再拷到 surface 上屏 |
| `src/themes.rs` | 33 | 主题文件在哪、怎么重新加载。层：内置默认 → 磁盘上的 default.toml（开发时改它也立即生效）→ 用户 theme.toml。 |
| `src/vault.rs` | 22 | 打开知识库：命令行给的文件夹，或默认的演示知识库；空的就写进演示笔记。 |
| `src/window.rs` | 148 | 窗口和事件：滚轮以鼠标为中心缩放，拖动平移，鼠标位置给白板做悬停；主题文件变了就重新加载。 |

## kb-cli

命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。

内部依赖：kb-domain、kb-store、kb-command

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/main.rs` | 46 | 命令行：`kb <知识库文件夹> [命令 [名=值 ...]]`，走和界面、AI 同一套命令层（plan.md 4）。 |
| `tests/concurrent.rs` | 79 | 并发写（plan.md 第 10 节）：8 个线程同时发带 expected_revision 的命令， |
| `tests/undo.rs` | 122 | 撤销（plan.md 第 10 节）：随机命令序列逐条执行再逐条撤销，最终状态等于初始状态； |

## kb-command

命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。

内部依赖：kb-domain

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/command.rs` | 40 | 命令的形状（plan.md 4.1、6）：意图进，一组 Change 出，不写入。 |
| `src/commands/batch.rs` | 41 | （缺说明） |
| `src/commands/connect.rs` | 65 | （缺说明） |
| `src/commands/create.rs` | 47 | （缺说明） |
| `src/commands/mod.rs` | 31 | 命令注册表：加一个命令 = 新建一个文件 + 在这张表里加一行（plan.md 6）。 |
| `src/commands/move_.rs` | 30 | （缺说明） |
| `src/commands/patch.rs` | 74 | （缺说明） |
| `src/commands/place.rs` | 48 | （缺说明） |
| `src/commands/read.rs` | 31 | （缺说明） |
| `src/commands/search.rs` | 34 | （缺说明） |
| `src/commands/style.rs` | 38 | （缺说明） |
| `src/commands/undo.rs` | 39 | （缺说明） |
| `src/ids.rs` | 9 | （缺说明） |
| `src/lib.rs` | 98 | 命令层（plan.md 4）：命令注册表、操作的组装与提交。只通过 `kb_domain::Store` 读写，不认识 kb-store。 |
| `src/notes.rs` | 30 | 命令共用的小查找：按 id 或标题找节点，取出整篇笔记，往笔记里加关系。 |

## kb-domain

类型和纯规则。不依赖任何内部 crate，不碰 GPU、数据库、异步（plan.md 2.1、2.2）。

内部依赖：无

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/block.rs` | 14 | 消息内容块（plan.md 7）。新块类型加在这里。 |
| `src/change.rs` | 40 | Change：原子改动，封闭、很少（plan.md 4.1）。撤销、审计、崩溃恢复只在这一层。 |
| `src/id.rs` | 59 | 身份：ULID（128 位）。节点、实例、区域都用它；文本形式是 26 位 Crockford base32， |
| `src/instance.rs` | 21 | 视觉实例：一个节点在白板上的一次出现（plan.md 3.3 `instance` 表）。 |
| `src/lib.rs` | 24 | 类型和纯规则。不依赖任何内部 crate，不碰 GPU、数据库、异步（plan.md 2.1、2.2）。 |
| `src/link.rs` | 62 | 正文里的双链 `[[标题]]`（plan.md 3.2）：找出来、改名时改写。纯文本规则。 |
| `src/node.rs` | 23 | 节点：一篇 Markdown 笔记在内存里的样子（plan.md 3.2）。 |
| `src/note.rs` | 15 | 笔记：一个 Markdown 文件的完整内容（plan.md 3.2）。 |
| `src/region.rs` | 15 | 区域：全局空间里的一块，一块白板就是一个区域（plan.md 3.4）。 |
| `src/relation.rs` | 37 | 四种关系（plan.md 3.2）。各存一处：引用在正文，语义和包含在 frontmatter，空间父级在 SQLite。 |
| `src/snapshot.rs` | 15 | 快照：某个版本的完整只读状态，画面只读它（plan.md 5.4）。 |
| `src/store.rs` | 74 | 存储接口（plan.md 2.2）：命令层只认这个 trait，由 kb-app / kb-cli 在启动时接上 kb-store。 |

## kb-motion

动效：任何样式数值变化都按主题里的时长和缓动过渡（plan.md 5.7）。

内部依赖：kb-theme

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/ease.rs` | 19 | 缓动曲线：进度 0–1 → 0–1。 |
| `src/lib.rs` | 7 | 动效：任何样式数值变化都按主题里的时长和缓动过渡（plan.md 5.7）。 |
| `src/table.rs` | 66 | 小状态表：每个可见元素一个稳定 key，记着它正从哪个值走向哪个值。 |

## kb-render

DrawList → vello → wgpu 纹理（plan.md 5.4）。不认识节点、关系、主题。

内部依赖：kb-scene

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/device.rs` | 22 | wgpu 实例和无窗口设备。只开 Vulkan 和 DX12（plan.md 第 1 节、实验 8.1）： |
| `src/encode.rs` | 49 | 图元 → vello 场景，一种图元一段。 |
| `src/lib.rs` | 9 | DrawList → vello → wgpu 纹理（plan.md 5.4）。不认识节点、关系、主题。 |
| `src/readback.rs` | 72 | 离屏截图：建一张可读回的纹理，画完后拷回内存存成 PNG。 |
| `src/renderer.rs` | 36 | 一个 vello 渲染器：把一帧的 DrawList 画到一张存储纹理上（Rgba8Unorm）。 |
| `src/text.rs` | 79 | 文字：parley 排版，排好的字形交给 vello。排版结果按（文字、字体、字号……）缓存， |

## kb-scene

快照 + 视口 + 主题 → 绘制清单（plan.md 5.4）。这里不出现颜色、尺寸、时长的字面量，

内部依赖：kb-domain、kb-theme、kb-motion

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/board.rs` | 149 | 白板这一帧：快照 + 视口 + 主题 → 绘制清单。 |
| `src/draw.rs` | 52 | 绘制清单：渲染器唯一认识的东西。坐标全是屏幕物理像素，颜色是算好的 sRGB 0–1。 |
| `src/edge.rs` | 20 | 连线：两个节点中心之间的一条线，压在节点下面（节点有底色，盖住线头）。 |
| `src/hit.rs` | 7 | 命中检测：屏幕点落在哪个节点上。按上一帧画出来的位置算，后画的在上面。 |
| `src/lib.rs` | 19 | 快照 + 视口 + 主题 → 绘制清单（plan.md 5.4）。这里不出现颜色、尺寸、时长的字面量， |
| `src/lod.rs` | 43 | 语义缩放的级别规则（plan.md 5.3）：纯函数，（缩放、阈值、上一级）→ 这一级。 |
| `src/node.rs` | 131 | 一个节点：当前样式（已经过渡好的）→ 图元。点、标签、卡片都走这同一段代码， |
| `src/noise.rs` | 32 | 一维平滑噪声：整数格点上取随机值，中间用平滑曲线连接。同一个种子永远给出同一条曲线， |
| `src/outline.rs` | 80 | 把标准形状的轮廓沿线取样：每个点带位置、朝外的法线、走过的长度。 |
| `src/pencil.rs` | 55 | 铅笔笔触：把一条取好样的标准轮廓画成 1–3 遍细线。每遍有固定的小错位和更淡的颜色， |
| `src/shape.rs` | 23 | 四种卡片形状的规则（形状本身写在主题 [kind.<名>] shape 里）。 |
| `src/skins/mod.rs` | 15 | 皮肤的装饰图元（plan.md 5.2a）：一种装饰一个文件。皮肤本身是主题数据， |
| `src/skins/tape.rs` | 14 | 胶带：一条半透明的小矩形，横跨上边中间（便签皮肤用）。 |
| `src/viewport.rs` | 38 | 视口：平移 + 缩放。世界单位 = 100% 缩放下的逻辑像素；屏幕是物理像素。 |

## kb-store

Markdown 读写、SQLite、单一写入线程、操作日志、重建索引（plan.md 2.1）。

内部依赖：kb-domain

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/core.rs` | 309 | 写入核心（plan.md 4.2）：独占 SQLite 写连接和 Markdown 写入，单线程使用。 |
| `src/err.rs` | 9 | （缺说明） |
| `src/feed.rs` | 36 | 快照的发布处（plan.md 4.3）：最新快照放在 ArcSwap 里，读的人不等锁； |
| `src/filename.rs` | 28 | 笔记文件名 = 标题（plan.md 3.2）：换掉不能用的字符，重名加后缀。 |
| `src/index.rs` | 67 | 从笔记解析出的索引：node_index、edge_index、fts。可清空重建。 |
| `src/lib.rs` | 17 | Markdown 读写、SQLite、单一写入线程、操作日志、重建索引（plan.md 2.1）。 |
| `src/md.rs` | 71 | Markdown 文件和 `Note` 互转（plan.md 3.2）。格式固定，写出再读入、再写出，字节不变。 |
| `src/op_log.rs` | 72 | `op_log` 表的读写：操作日志（plan.md 3.3、4.2）。 |
| `src/schema.rs` | 27 | SQLite 表（plan.md 3.3）。component / stroke / session 等表等用到它们的阶段再加：新表只是一句 CREATE。 |
| `src/sql_state.rs` | 54 | 实例和区域在 SQLite 里的读写（plan.md 3.3）。笔记不在这里：它们的唯一存放处是 Markdown 文件。 |
| `src/vault.rs` | 87 | 对外的存储：一个写入线程 + 一条只读连接 + 快照（plan.md 4.3）。 |
| `tests/common/mod.rs` | 58 | （缺说明） |
| `tests/crash.rs` | 66 | 崩溃恢复（plan.md 第 10 节）：在写入流程的每一步之间中断，重启后 pending 操作被重做， |
| `tests/roundtrip.rs` | 80 | 数据往返（plan.md 第 10 节）：写入 → 清空索引 → 重建 → 逐项相等；Markdown 写出再读入，字节不变。 |

## kb-theme

主题：读主题文件，分层合并，算出最终样式（plan.md 5.1、5.2）。

内部依赖：无

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/color.rs` | 56 | 颜色：主题里写 "#rrggbb" 或 "#rrggbbaa"；"@bg" / "@line" / "@mid" 指当前节点色板里的一格。 |
| `src/field.rs` | 70 | 样式字段的两个通用操作，所有样式结构都靠它们，字段只在 style.rs 里列一次： |
| `src/lib.rs` | 16 | 主题：读主题文件，分层合并，算出最终样式（plan.md 5.1、5.2）。 |
| `src/load.rs` | 79 | 加载：内置默认主题在最下面，用户文件一层层盖上去，合并成一棵 TOML 树后再换 token、转类型。 |
| `src/style.rs` | 91 | 节点样式的字段表。加一个外观字段只改这里（plan.md 5.6）： |
| `src/theme.rs` | 248 | 主题的结构（plan.md 5.1）和"算出最终样式"（plan.md 5.2）。 |
| `src/watch.rs` | 24 | 热重载的"看文件"：后台线程定时比较修改时间，变了就回调（plan.md 5.5）。 |
| `tests/merge.rs` | 52 | 主题合并：用户层盖内置层、token 替换、色板引用、层顺序（区域 → 类型 → 实例 → 状态）。 |

## kb-ui

（缺说明）

内部依赖：kb-theme、kb-motion、kb-scene

| 文件 | 行数 | 说明 |
|---|---|---|
| `src/lib.rs` | 1 | （缺说明） |
