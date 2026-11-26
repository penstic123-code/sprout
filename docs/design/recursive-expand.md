# 递归展开（施工设计）

主人 2026-11-25 看 Heptabase 后定：框在屏幕上够大就摊开，一层层往里递归；远看是区域、框名、微缩卡；只有框在屏幕上很小时才收成目录卡。这条替换 [space.md](space.md) 规则 3 的"只两层"和 [space-build.md](space-build.md)「两层裁剪」第 2、3 条；其余规则（进框换坐标系、收起和展开占同一块地、合并线的样子）不变。施工的包负责把这两处改成指向本文。包和状态在 [roadmap.md](../roadmap.md)。所有数字进主题，不写在这里。

## 现在的限制（读自 a967d23）

- `board.rs` 的第一步写死两段：当前空间按视口查出第一层，第一层里展开的框再查一次第二层，第二层的框一律收起。所以"写作"放大也不展开（roadmap 记的现象）。
- 展开门槛看"框里的字看不看得清"（`[frame] readable`，里面是框的看 `tall` + `Space::least`），不看框在屏幕上多大。
- `Shown` 只有"当前空间 + 第一层展开的框"，`Place::map` 用的是 `SpaceView::up`（里面调 kb-layout `up`） 加一次展开插值，写死一层。
- 连线按后台算好的（空间, 子项, 子项）合并，不知道哪些框展开了。两条遗留小事都出在这里。

## 选定的做法

### 1. 一次遍历代替两段（新文件 kb-scene/src/walk.rs）

挑"这一帧画什么"是规则，从 `board.rs` 拿出来单放一个文件；`board.rs` 只照结果画。

- 输入：`SpaceView`（包 16 改名后的后台缓存）、当前空间、视口、主题 `[frame]`、上一帧的展开集合和每个框的展开进度（kb-motion）。输出：`picks`（要画的卡、收起的框、纸形）和 `opened`（展开的框，按从外往里的顺序）。
- 从当前空间出发，一个按"框在屏幕上的面积"排的优先队列（`BinaryHeap`）：
  1. 弹出最大的那个框（当前空间本身最先），把视口换算进它的局部坐标查 R 树，得到它里面看得见的子项。
  2. 子项是卡：进 `picks`。子项是框：按短边屏幕像素分三档（负责人 2026-11-25 定，[space.md](space.md) 规则 3、7），每道门槛各带回差 `[frame] hysteresis`（上一帧在门槛上面的减，下面的加）：
     - 不小于 `[frame] open`：摊开，入队，里面的框照此往下。
     - 不小于 `[frame] peek`（比 open 小）：真微缩，同样入队、同一个换算摆里面的子项（连线、笔迹、组件都因为它的空间在 `Shown` 里照画），只是 `Xf::open = false`，里面的框不再往里开（画成名字跟着纸缩的目录卡，`Pick::small`）；框身是目录卡那张纸（`frame::peek`），不是框底。
     - 两档都要这一帧已挑的个数加上它里面看得见的子项不超过 `[frame] budget`，否则收起、之后不再展开别的框；再小也是收起。收起的进 `picks` 画目录卡。
  3. 进度走 kb-motion `[motion] unfold`，每个框一条轨道两个分量 [露出里面, 框身摊开]：第一个没到 1 时同时画目录卡（淡出）和里面的东西（淡入、从中心散开）；第二个是微缩的纸和框底之间的交叉淡入淡出（`Walk::body`，和 `opened` 同下标），里面的卡不动。
- 队列排序先看"上一帧是否露出里面"（摊开或微缩）、再看面积。子框在屏幕上一定比父框小（比例 < 1），所以父框总在子框之前出队，框底从外往里画，不用另排。已展开的排前面，卡数刚好压在上限上时，被收起的总是最小、最新的那几个，不来回闪。
- 超过上限后不再展开任何框（不跳过一个去试更小的），结果只随缩放单调变。
- 每个展开的框的级别（标签级 / 卡片级）照旧按自己的有效缩放带回差，`levels` 表不变，只是框可以在任何一层。
- 进入照旧只看当前空间里直接展开的框盖不盖满视口；退出不变。进入以后，原来的第二层就成了第一层，递归照旧往下走。

做法出处：这是"按屏幕误差往下细化，带一个总量上限"的通用做法。地形的 ROAM（Duchaineau 等，IEEE Visualization 1997，按优先级分裂、合并的队列）和 Cesium 3D Tiles（`maximumScreenSpaceError` 加内存上限，大的先细化）都是这样做的。我们的"误差"就是框在屏幕上的大小，上限按个数算。

### 2. `Shown` 任意层（`kb-scene/src/space.rs`）

- `Open` 不再带 `at` 和 `p` 让 `Place` 现算，改成直接带好算出来的换算：`pos`（局部点 → 当前空间：平移 + 等比，已含展开插值）、`size`（局部一个单位在当前空间里多大，不含插值，卡在散开时不缩）、`alpha`（从外到里各层进度的乘积）、`parent`（外面那个展开的框在表里的下标，根是 None）。
- 子框的换算由父框的换算算一次：框的中心 c = 父框的 `pos` 作用在框的位置上（加拖动位移），`size` = 父框的 `size` × 几何比例，`pos` = q ↦ c + `size` · p ·（q − origin）。几何比例和 origin 取包 16 的 kb-layout `up`，不另写公式。
- `Place` 只剩"套用这个换算"：`map`、`affine`、`scale`、`alpha` 都直接读 `Open` 里的值。`ShownKey` 不变（当前空间 + 展开的框 id，按出队顺序）。
- 现在第二层的卡用"框中心 + 插值位移"来定位，这是同一个换算的一层特例，不留两套。

- 实际字段（RX1 已合）：`Open` 是 `item, frame, space, parent, lvl, xf`；`Xf { s, t, size, alpha, open }`，q ↦ q·s + t，已含展开插值；`open` = 这一帧算不算展开。默认 `[frame] open = 160`、`peek = 80`、`hysteresis = 12`、`budget = 400`（open 试过 96、72：小纸叠名字溢出互相压；微缩里的框名字因此跟着纸缩，不按 `name_min`）。

### 3. 笔迹和组件

- 后台按空间分好笔迹：`Space` 加 `strokes: Vec<Id>`，同 `components` 的做法。`ink::Layer` 不再为每个展开的框扫一遍全部笔迹（现在是"展开框数 × 笔迹数"）。
- `ink::Layer` 的组改成按空间缓存：展开集合变了，还看得见的空间留着它的组（只换 `affine`），只给新出现的空间建组、建索引。框一层层展开时，笔迹不用整份重建。
- 组件已经按空间分好，只把"当前空间 + 第一层"换成 `shown.spaces()` 的全部；画法不变。

### 4. 连线、手动弯线、合并线

**换代表（解决遗留一）**：一条关系画在哪两样东西之间，取两头各自"往上找到的第一个这一帧摊开可见的代表"：沿父级往上（包 16 的 `ancestors`），第一个所在空间在 `shown` 里的实例就是代表。这和复合图里展开、收起子图时把边"提到收起的那个父节点上"是同一个做法，出处是 cytoscape.js-expand-collapse 的 meta-edge。

- 新文件 kb-scene/src/lift.rs：输入 `SpaceView` + 展开集合，输出这一组展开状态下要画的线。缓存键 =（后台缓存 key，`ShownKey`），展开集合变了才重算，平移不重算。
  - 两头都没展开的合并线照旧用后台的 `Link`。
  - 一头或两头展开了：把它的 `rels` 按两头的代表重新分组。一组里的关系两头正好都是这两个代表本身，画真实的线（按关系类型的线型）；否则画一条合并线（同一支笔，条数只加深墨色）。
  - 每个代表最粗的前 `[space] lines` 条只在 lift.rs 排（后台不再排 `top`），展开不展开同一条规则。
  - 遗留一因此消失：框 X 展开、Y 收起时，X–Y 的直接关系代表就是 X、Y 本身，单独画成真实的线；X 里面卡的关系各自从卡连到 Y。两个都收起时仍并成一条，保持主人定的"框之间只一条"。
- `board.rs` 的连线段：从"`touched` 里属于 `lit` 空间的子项"改为遍历 `lift` 的结果，两头都画出来才画，这一点不变。悬停拆线（`real_of`）原样保留，它本来就是"往上找画出来的"。
- 手动弯线：弯法按两头中心的弦存（[line-bend.md](line-bend.md)），两头变成任何一层的代表都照算，不用改。只有代表是那条关系的真实两端时才有把手；被并进合并线时没有把手，同现在。

**绕开纸叠（解决遗留二）**：

- 成熟做法查过两类：
  - 正交连线避障：libavoid（Wybrow、Marriott、Stuckey，"Orthogonal Connector Routing"，Graph Drawing 2009；Inkscape 和 Dunnart 在用），在障碍的可见图上找最短路。
  - 样条避障：MSAGL（Dwyer、Nachmanson，"Fast Edge-Routing for Large Graphs"，Graph Drawing 2009）。
  - 两者都要建可见图、跑最短路，对我们太重。
- 我们的条件更简单：合并线和稀疏关系线只连同一空间的两个兄弟；障碍就是同一空间的其余兄弟，而且收起、展开占同一块地，障碍位置只随快照变。所以取最简单的一种，**一个拐点**：
  - `route.rs` 加纯函数 `detour(a, b, 障碍, gap) -> Option<Point>`。两头中心连线被某个兄弟挡住时，把弦的中点沿法向推到障碍外面再空出 gap，两侧各试一次，取推得少、而且过这一点的二次曲线不碰任何障碍的那侧（曲线就是 `route::bent` 用的那条）。两侧都不行就不绕，照旧压在纸下。
  - 在后台 `connect` 里给每条 `Link` 和同空间的语义 `Line` 算一次，存成局部坐标的 `via`。查障碍用这个空间已有的 R 树。gap 放主题 `[edge.bundle] clear`（局部单位）。每帧零开销。
  - 画的时候，`via` 经 `Place::map` 换到当前空间，当作 bend 点交给 `edge::bundle` / `edge::paint`：合并线把现在的固定弯 `bow` 换成过这一点的曲线。手动弯过的线以手动为准，不用 `via`。
  - 换了代表的线（一头在展开的框里）用它所在那对兄弟的 `via`；框里面那一小段不另绕。

### 5. 门槛和动画

- 主题 `[frame]`：删 `readable`、`tall`，加 `open`（框短边多少屏幕像素就摊开）和 `budget`（屏幕上同时画的卡、目录卡、纸形最多几样），回差沿用 `hysteresis`。`Space::nested`、`Space::least` 跟着删。`kb-app/src/shots.rs` 里按 `readable` / `tall` 反推缩放的两行改按 `open`。默认值在离屏截图里看样后定（各缩放级、两种窗口尺寸）。
- 动画：展开、收起照旧是 kb-motion `[motion] unfold`，每个框一条进度。嵌套的淡入是各层进度相乘，位移由第 2 节的换算一层层带下去，不加新的过渡，场景里不插值。

## 性能

**要量什么**：界面线程每帧的最大值和 P99（门槛同 `scripts/perf-gate.ps1`）。每帧另记几个数：`picks` 个数、展开框个数、绘制原语个数、GPU 列（perf 包已加）。分别看遍历、`lift` 重算和笔迹组新建这三段各占多少。

**在哪量**：`kb-app/src/bench.rs` 加一个场景"深层摊开"。用 `fake::snapshot` 的四层库，从最里层卡片级用键盘缩放（同 roadmap 性能包要加的"缩到全景再放回来"）一路缩到根空间全景，再放回来。然后在卡数刚好压在 `budget` 上的那一级平移 120 帧。两种窗口尺寸，`WGPU_POWER_PREF=high` / `low` 各一次。最差情况就是这一段：全景时所有框都够大、全部摊开，只靠 `budget` 封顶。

**慢时的退路**（按顺序，量到哪条不过才做哪条，都是主题里的数）：

1. 小纸走便宜纸形：纸在屏幕上小于 `[lod] bare` 像素时，`far` 只画底色一块，不画两层模糊影、纸边钢笔线、倾斜和淡墨条。
2. 远看去掉两层模糊影：标签级的纸只留接触影或一块都不留，由 `[lod] bare` 同一个数管，不另设。
3. `budget` 调小。
4. `lift` 重算挪到后台（同聚焦的临时排布：键是展开集合，做好之前照画上一份）。只在量到"开合那一帧"超门槛时才做。

## 碰到的别的系统

不改存储，不加命令。

| 数据 | 谁写、什么时候 | 谁读、什么时候 | 存哪 |
|---|---|---|---|
| `SpaceView`：加每个空间的 `strokes`，`Link` / `Line` 加 `via`；删 `nested`、`least` | 后台线程，换快照或主题时 | 界面线程每帧只读 | 不存 |
| 展开集合、展开进度、各框级别 | 界面线程每帧（walk.rs） | 同一帧的画、笔迹、`lift` | 不存 |
| `lift` 的线 | 界面线程，展开集合或后台缓存变了时 | 每帧画线 | 不存 |
| 笔迹组 | 界面线程，有新空间看得见时 | 每帧画笔迹、橡皮擦 | 不存 |
| 进入 / 退出、相机路径 | 不变（kb-app `camera.rs`） | | 不存 |

时点：后台重建的键仍是（主题版本、快照版本），缩放不触发重建。所有随缩放变的东西都在界面线程，而且只和看得见的东西成正比。树状图、聚焦仍从 `Ui.focus` 来，压在递归上面画，不受影响。

## 拆包建议

包名带 `RX` 前缀，免得和 restyle-build.md 的 R1–R7、reading.md 的 RD1–RD6 撞名。

先后：性能包（bench 加键盘缩放场景、量出基线）→ 包 16 → 包 18 → RX1 → RX2 →（量过不达标才做）RX3。

- RX1 依赖 16，因为它要用 kb-layout 的 `up` / `ancestors` 和 `SpaceView` 的新名字。先改名再重写 `space.rs`，冲突最少。
- 包 18 已合（cba55ed）：`Board::frame` 已收 `here`，RX1 直接从 here 取当前空间。

**RX1 递归遍历**（Opus）
- 内容：walk.rs；`Open` / `Place` / `Shown` 任意层；`[frame] open`、`budget`，删 `readable`、`tall`；`Space` 加 `strokes`、删 `nested` / `least`；笔迹按空间缓存；组件走全部 `shown.spaces()`；bench 加"深层摊开"场景；改 space.md 规则 3 和 space-build.md「两层裁剪」，指向本文。
- 文件：`kb-scene/src/{walk.rs（新）, space.rs, board.rs, lib.rs, ink/mod.rs}`；`kb-theme/src/theme.rs`；`assets/theme/default.toml` 和 `styles/*`；`kb-app/src/{shots.rs, bench.rs}`；`docs/design/{space.md, space-build.md}`。
- 这一包里连线先保持现状：只对 `shown` 里的空间画，代表照旧按 `real_of`。

**RX2 换代表和绕开**（Opus）
- 内容：lift.rs；`board.rs` 连线段改读它；`route::detour`；后台 `connect` 算 `via`；`edge::bundle` / `paint` 接 `via`；`[edge.bundle] clear`；roadmap 里两条遗留小事划掉。
- 文件：`kb-scene/src/{lift.rs（新）, space.rs（connect）, route.rs, edge.rs, board.rs（连线段）}`；`kb-theme`（`[edge.bundle]`）；`assets/theme/*`。

**RX3 便宜纸形**（Sonnet，量过不达标才开）
- 内容：`[lod] bare`，`far` 和 `sheet::paint` 的省略分支。
- 和 restyle-build.md R2 的"远看省掉看不见的层"（厚度、影子小于半个像素不画）是同一方向：R2 合入后先量，那条已够就不开 RX3；要开也只加 `[lod] bare` 这一个数，改在 R2 写好的同一个省略分支里，不另写一套。
- 文件：`kb-scene/src/{board.rs（far）, sheet.rs}`；`kb-theme`；`assets/theme/*`。
