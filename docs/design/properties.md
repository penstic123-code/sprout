# 属性和查询

卡片的属性、按属性查一组卡。P14 日常管理（待办 + "今天"）和 P16 数据库视图（表格 / 看板 / 画廊）共用这一层。

## 属性就是 frontmatter 的普通字段

不加新语法。frontmatter 里软件自己认的字段（`id kind status merged_into superseded_by title aliases relations children`，表在 kb-domain `node::RESERVED_KEYS`）之外，每个顶层字段都是一个属性：

```yaml
---
id: 01JD...
kind: note
status: draft
title: 交房租
due: 2026-11-30
done: false
tags: [生活, 钱]
---
```

- 读：kb-store `md_props.rs` 把 frontmatter 切成顶层字段（md.rs 认的字段也用这一个切法，按 `RESERVED_KEYS` 分派，关系行只在 `relations:` 下认），挑出不认的顶层字段，存**原文**（冒号后面的文字，连同下面缩进的、`- ` 开头的续行和中间的空行）进 `Note::props`，按文件里的先后。md.rs 读时用它切字段，写时把属性在 `aliases` 之后原样写回。原文一字不改，所以别的编辑器手写的多行列表、嵌套表、注释都不丢。
- 存：属性不画，所以在 `Note` 里、不在 `Node` 里；快照里是 `Snapshot::props`（笔记 id → 属性，没有属性的不在表里），和关系一样由 `Snapshot::apply` 跟着 `Change::Note` 更新。改一篇笔记前取"改前"一律走 `Snapshot::note(id)`，所以别的命令（改名、连线、合并）不会顺手把属性丢掉。
- 不改 SQLite：属性只在 Markdown 和内存快照里，查询扫快照（十万卡也只是一次线性扫描，不需要索引）。`node_index` 不动，派生表版本不变。

## 类型按值认

类型不存，读的时候按原文的样子认（kb-command `props.rs` 的 `value`），规则和别的编辑器看 YAML 差不多：

| 原文 | 类型 |
|---|---|
| `true` / `false` | bool |
| 普通写法的整数或小数（`12`、`-3`、`3.5`；`007`、`1e5` 不算），输出时照原文 | number |
| `YYYY-MM-DD`，后面可跟 `T` 或空格加 `HH:MM` | date：有时刻存成 `YYYY-MM-DDTHH:MM`，没有就只留日期十个字。条件只写日期时按那一天比。认法在 kb-domain `prop.rs` |
| `[甲, 乙]`、`["甲", "乙"]`，或下一行起的 `- 甲` | list |
| 其余，以及加了引号的一切 | text |

日期按字面比就是按时间比，所以比较不用解析日历。写回时文字能原样读回就不加引号，否则（像语法、带换行）写成 JSON 引号；列表写成单行 JSON 数组，和 `aliases` 一样。

## 查询

kb-command `query.rs`：一组卡 → 筛选 → 排序 → 可选分组，纯函数，只读快照。

- **一组卡**：`within` 写一张枢纽卡（id 或标题）就是它的成员（`children`）；不写就是所有没退场（merged / superseded 之外）的卡。
- **筛选** `filter`：`[{ key, op, value }]`，都满足才留下。`op` 是 `eq ne lt le gt ge has exists missing`；`value` 和 frontmatter 一样写，按同样的规则认类型，`today` 换成今天。只有同类才比（日期和文字按字面比）；`ne` 时缺这个属性也算，所以"没做完"是 `done ne true`，不用给每张卡写 `done: false`。`has` 是列表里有这一项或文字里含这段。
- **排序** `sort`：`[{ key, desc }]`，依次比较；缺这个属性的排最后；最后按标题。
- **分组** `group`：看板的列，按这个属性的值分；列表值的卡在每一项的列里都出现；缺值的一组在最后。
- 卡本身的键也能当 key 用，见下一节。

### 卡本身的键（虚拟字段）

不在 frontmatter 里、由 `query.rs` 从快照现算的键，只登记在这一处；收集盒（[inbox.md](inbox.md)）、视图（[views.md](views.md)）都链到这里，不各自定义。用户的 frontmatter 里写了同名字段时，以这里为准（同 `RESERVED_KEYS` 的规矩）。

| 键 | 类型 | 从哪来 | 谁要 |
|---|---|---|---|
| `title`、`kind`、`status` | text | 卡本身的字段 | 已有 |
| `created` | date（只有日期） | ULID 里的时间戳，按本机时区取日期；不存 | 收集盒"时间"分组、视图"最近"；已做 |
| `updated` | number | 快照里这张卡最后一次被改的版本号（越大越新）；只排序、比大小，不和日期比 | 视图"最近的笔记"；已做：kb-store `updated_index.rs`（派生表，随 op_log 重算），快照 `Snapshot::updated`，query 键 `updated` |
| `boards` | list | 这张卡的实例所在白板的名字；没摆就缺值 | 收集盒；已做 |
| `topics` | list | 直接包含它的 `kind: topic` 卡的标题；不在任何主题里就缺值 | 收集盒"主题"分组；已做 |

### 登记的普通属性

存在 frontmatter、用 `set_property` 写（可撤销）的键，视图用到的在 [views.md](views.md)「存什么」的字段表里登记，这里只记新增的三个：`urgency`、`importance`（0–1 小数，位置就是优先级，拖卡写回）和 `end`（结束时刻，日期带时刻，同 `due`）。目标的 `horizon`（`long` / `mid` / `short`，哪一级）在 views.md 字段表；目标也认 `color`（同卡包那个键，区域色名，没写沿上层目标取），规则在 views.md「目标层级」。闪卡用的 `flashcard`、`deck`、`color` 三个键在 [recall.md](recall.md)「卡包」登记。

日期带时刻（`YYYY-MM-DDTHH:MM`，周、日视图要）由 views.md 包 VW1 加进上面"类型按值认"的 date 一行，比较照旧按字面。

### 导入来源 `imported`

导入建的内容卡带一个 `imported` 属性，值是一段 JSON 文字（引号包着，和别的文字属性一样写）。键名、字段、读写只在 kb-domain `origin.rs`；填的人是 kb-import `provenance.rs`，看的人是目录视图的"导入的资料"（[space.md](space.md)）。它就是普通属性：跟着 Markdown 走，删库重建还在，撤销导入时一起撤。

| 字段 | 是什么 |
|---|---|
| `batch` | 哪一次导入（ULID）；一次导入里所有卡相同。投递口一个文件算一次 |
| `at` | 那次导入的本机时间 |
| `from` | `folder`、`file`、`chat`（AI 对话导出）、`drop`（投递口） |
| `root` | 拖进来的最外层名字：文件夹名或文件名 |
| `place` | 只有文件夹有：它在电脑上位置的指纹（完整路径转小写后的 64 位哈希，写成 16 个十六进制字）。同一个文件夹再导归到一起，不同位置的同名文件夹分开。指纹不是加密：路径本身读不出来，但能猜到路径的人可以自己算一遍来比对（主人 2026-11-30 接受） |
| `path` | 在最外层里面的相对路径（带文件名）；对话是导出文件的路径 |
| `date` | 对话开始的日期（导出里有才写） |

绝对路径和用户名不进笔记。

`imported` 和摘录出处 `excerpt_at`（[reading.md](reading.md)）是内部属性（哪些算只在 kb-domain `prop::internal`）：表格等视图自动出的列和 `query` 的 `columns` 里没有它；`query`、`read` 给的 `props`、笔记文件和导出里照样有。

## 命令

两个命令，在 `commands/` 下，各自声明 JSON Schema，所以自动成为 AI 工具、MCP 工具、CLI 命令。

- `query { view?, within?, filter?, sort?, group?, today?, limit? }`（只读）：返回 `total`、`cards: [{ id, title, props }]`（`props` 是认好类型的值）、`columns: [{ key, type }]`（结果里出现的属性，类型取第一次见到的）、分组时 `groups: [{ value, cards: [id] }]`。表格读 `columns` + `cards`，看板读 `groups`，画廊只读 `cards`：三种视图是同一个结果换画法，画法在界面层，不在这里。`today` 不写就用本机日期（规则里不读时钟，只在命令里取一次）。
- `set_property { node, key, value? | items? }`：`value` 按 frontmatter 写法（`2026-11-30`、`true`、`3`、文字），`items` 是列表；都不写就删掉这个属性。新属性加在最后，已有的原地改。是一次 `Change::Note`，进操作日志，`undo { op }` 撤销；保留字段名不能用。
- `read` 的结果多一个 `props`。
- `merge` 时被并掉的卡有、留下的卡没有的属性归留下的卡；两边都有的留下的卡说了算。

## 存好的查询；"今天"就是一条

`query { view: "today" }` 从命令层设置的 `[views.<名>]` 取一条存好的查询，再把调用时写的参数加上去（`filter` 追加，`within`、`sort`、`group` 覆盖）。默认在 `assets/commands/defaults.toml`，知识库的 `settings.toml` 可以加自己的：

```toml
[views.today]
filter = [{ key = "due", op = "le", value = "today" }, { key = "done", op = "ne", value = "true" }]
sort = [{ key = "due" }]
```

已做的存好的查询：`[views.today]`、`[views.inbox]`、`[views.goals]`。

P14 因此不需要新的数据层：待办卡就是有 `due` 的卡，勾掉是 `set_property { key: "done", value: "true" }`，"今天"页面和主页看板的今日待办都读 `query { view: "today" }`。P16 的一个数据库视图同样只是一条查询（加上用哪种画法），存法以后和页面一起定。
