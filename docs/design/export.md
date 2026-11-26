# 导出（EX1 设计）

施工状态见 [roadmap.md](../roadmap.md)。主人 2026-11-25 要的：导出一个干净的 Markdown 文件夹（附件跟着走、双链不断），每块白板存成 JSON Canvas（[jsoncanvas.org](https://jsoncanvas.org/spec/1.0/) 1.0，Obsidian 能开：卡的位置、框、连线）。界面在设置页最后一节（[ui-redesign.md](ui-redesign.md)「导入导出规矩」），这里只管后端。导入是反方向，见 [inbox.md](inbox.md) 第 5 节；两边的形状一样（`run` / `spawn` / `Cancel` / `Event::Progress` / `Report`）。

## 1. 原则

- **只读知识库**：导出读快照（`Store::snapshot`）和 `files/` 里的附件，往库外的目标文件夹写。目标文件夹在知识库里面就拒绝；目标文件夹必须不存在或是空的（不和上一次导出的旧文件混在一起，也不会覆盖别人的东西）。
- 导出的文件夹本身就能当一个 Obsidian 库打开，也能用 `kb import <导出的文件夹>` 整个导回来（往返：id、正文、双链、附件、属性都回来；`boards/` 的 `.canvas` 导入时跳过，根下的 `notes/`、`files/` 不当主题，见 inbox.md 5.4）。

## 2. 文件夹

```
<目标>/
  notes/<标题>.md        每张活着的卡一篇（已合并、已取代的不导）
  files/<名>             被导出的笔记引用到的附件，原名
  boards/<白板名>.canvas  每块白板一份
```

和知识库同一种布局：笔记里的附件链接本来就写成 `../files/<名>`，原样有效，不用改。

## 3. 笔记

- **文件名** = 库里真实的文件名（`Store::file_stems`，存储按标题 + 谁先写下分的 `标题`、`标题 2`……），导出不自己重算：按旧 id 导入的同名卡，后写的 id 反而小，重算会和库里对不上。名字对全库取一次，和这次导哪些卡无关。
- **frontmatter 留什么**：`id`、`aliases`、用户的属性（原文照抄）。去掉 `kind`、`status`、`title`、`relations`、`children`、`merged_into`、`superseded_by`。
  - 留 `id`：导回本软件时 kb-import 认 ULID 的 `id`（库里没有就照用），卡的身份、白板上的位置、聊天里的引用都还对得上；在 Obsidian 里它只是一行普通属性，不碍事。
  - 去掉的那些是软件内部的状态和关系：导回时 kb-import 本来就把它们当撞名字段改成 `ob_…`，留着只会变成垃圾属性；Obsidian 也不认。标题就是文件名。主题的成员关系（`children`）和 AI 的语义关系不进笔记，空间上的结构由白板的框和连线带走。
- **双链**：正文里每个 `[[目标]]` 按本库的规则解析（文件名 → 唯一标题 → 不解析，规则是 kb-domain `link::resolve`，存储和导出共用），解析到的卡导出后的文件名和写的不一样才改写目标那一段，`#小节`、`|别名` 不动；解析不了的原样留着。名字规则和存储一样，所以绝大多数双链一个字都不变。
- **附件**：正文里所有指向 `files/` 的链接和图片（`kb_domain::markdown::refs` + `media::path`），文件从 `<库>/files/` 复制到 `<目标>/files/`，同一份只复制一次。找不到的记进 `Report::missing`，链接照样留着。
- 只导白板（`--boards` 不带 `--notes`）时，白板上摆着的卡的笔记仍然导出：不然画布里的卡全指向不存在的文件。规则只有一条：导出的笔记 = 全部（选了笔记）∪ 白板上的（选了白板）。

## 4. 白板 → JSON Canvas

| 本软件 | JSON Canvas |
|---|---|
| 区域（白板） | 一个 `boards/<名>.canvas`（名字按 `file_stem`，重名加后缀） |
| 卡的实例 | `file` 节点，`file` = `notes/<文件名>.md`（相对导出根，Obsidian 把它当库打开时正好对上） |
| 框（有子项的实例，枢纽卡展开） | `group` 节点，`label` = 卡的标题；里面的子项在它的矩形里 |
| 关系（已确认的引用、语义关系） | 边：`fromNode` / `toNode` 是两头的实例；语义关系的类型、批注（`note`，批注优先）写进 `label`；不写 `fromSide` / `toSide`，让 Obsidian 自己挑 |
| 包含关系 | 不画线：放进框就是"属于"（[space.md](space.md) 规则 4） |
| 建议的、拒绝的关系 | 不导（等确认的提议，不是用户的东西） |
| 线的手动弯法 | 丢掉（JSON Canvas 只有端点的边） |
| 笔迹、贴纸 | 丢掉：JSON Canvas 没有自由线条 |
| 组件（进度、关系白板、视图） | 丢掉：它们是现算的小部件，画布里没有对应物 |

- **颜色**：实例覆盖里调色盘写的色板名（覆盖文本的 `tint` 键；旧名按主题 `[palette_alias]` 指回七色）→ `[export] colors` 里的 Canvas 预设色（`"1"`–`"6"`）。用预设不用十六进制：Obsidian 按它自己的亮暗主题配色，和画布里别的东西协调。没涂色的不写。
- **顺序**：JSON Canvas 先写的在下面。按空间从外往里写：框在前，框里的子项紧跟在后。
- **坐标**：JSON Canvas 是一个平的坐标系，整数像素、`x`/`y` 是左上角；本软件每个框是自己的坐标系，从外面看缩小 `[space] scale`（[space-build.md](space-build.md)）。照搬缩放的话框里的卡在 Obsidian 里只有原来的几分之一大，字没法看。所以导出把框"摊开"：
  - 卡保持原大（`kb_layout::space::Spaces` 算出的大小：自定尺寸或一个槽）；
  - 框的大小 = 里面子项摊开后的外接框 + 留白（`[space] pad` × 框的留白档）；
  - 每个空间里的局部坐标统一乘一个倍数 k = 这个空间里"子项摊开后的大小 / 子项在白板上的大小"的最大值（不小于 1）。原来不重叠的子项，中心距离放大 k 倍、半宽最多放大 k 倍，所以摊开后仍不重叠，相对位置也不变；
  - 从里往外一层层算，根空间同样乘它的 k。只有这一条规则，不另做布局。
  - 代价：有深框的白板摊开后比原来稀；可以接受（Obsidian 是无限画布，卡读得清更要紧）。
- 收起的框照样摊开成 group（JSON Canvas 没有收起）。

## 5. 线程、进度、取消

和导入同一个形状（kb-import `export` 模块）：

- `export::run(&Job, &Cancel, on)` 在调用方线程上跑（命令行 `kb <库> export <目录> [--notes] [--boards]`，两个都不写 = 都导）；`export::spawn(job, on)` 起一条 `kb-export` 线程，返回同一个 `Handle`（`cancel` / `join`）。
- 单元 = 一篇笔记或一块白板；先数总数，`Event::Progress { done, total }` 开始报一次 0，之后每 `[export] chunk` 个单元报一次，最后一个必报；`spawn` 的最后一个事件是 `Event::Finished(Result<Report, String>)`。界面三态（按钮 → 进度 + × → "已导出 · 刚才" + 打开文件夹）只读这些事件，`Report::dir` 就是要打开的文件夹。
- × = `Cancel`：停在当前单元之后；写了一半的导出文件夹留在原处（在库外，用户删掉即可），`Report::cancelled` 为真。
- 不碰命令线程、不写库：导出不产生 `Change`、不进操作日志。

## 6. 设置

`assets/reader/defaults.toml` 的 `[export]`（和 `[import]` 同一个文件），知识库 `settings.toml` 逐项覆盖：`chunk`（几个单元报一次进度）、`colors`（色板名 → Canvas 预设色）。框的几何（`slot`、`scale`、`pad`、`pads`）不另存，调用方把命令设置 `[space]` 的 `Geometry` 交进来。

## 7. 碰到的别的系统

| 系统 | 改什么 |
|---|---|
| kb-layout | `Geometry::pad_for`：框的留白一处算，白板和导出共用 |
| kb-import | 加 `export/` 模块；导入不把来源根下的 `notes/`、`files/` 当主题卡（inbox.md 5.4）；依赖加 kb-layout（框的大小只有一份算法）、toml（读覆盖文本的 `tint`）；`scripts/check-deps.ps1` 放行 kb-import → kb-layout |
| kb-cli | `export` 子命令 |
| kb-app 设置页 | S3（[ui-redesign.md](ui-redesign.md)）接 `export::spawn`，本包不做 |
