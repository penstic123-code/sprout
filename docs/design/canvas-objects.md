# 画布对象加强：框的样式、自由文字、照片、音视频（设计，待施工）

主人 2026-11-25 的三条：框能选样式和背景；文字、图片脱离卡片直接放在画布上；音频、视频也能插入画布。施工入口在 [roadmap.md](../roadmap.md)「画布对象加强」。功能和皮肤、分层覆盖、调色盘见 [visual.md](visual.md) 5.2–5.2b；纸的规则见 [visual-language.md](visual-language.md)；框和两层显示见 [space.md](space.md)、[space-build.md](space-build.md)。

## 比较过的做法（新对象算哪一类）

| 做法 | 好处 | 代价 |
|---|---|---|
| A. 都是笔记：一篇 Markdown + 一个实例，功能 `text` / `photo` / `audio` / `video`，各配一套皮肤 | 实例已有的全部现成：尺寸、样式覆盖、空间父级（进框、跟框走）、调色盘、LOD、裁剪、命中、撤销；正文进全文和向量检索，AI 照常读到 | 每个对象多一个文件；整理会把它们当普通卡看待 |
| B. 都是组件（`component` 表加 kind） | 不产生文件 | `Component` 没有尺寸和样式覆盖，要补成第二个 `Instance`；不在检索里，要另开一条索引；浮条、包含关系都不认组件 |
| C. 新表、新 `Change` | 字段随意 | 违反"新东西不改表结构、不加 Change"（[extending.md](extending.md)），每条通道都要再接一遍 |

**选 A。** 画布上的对象本来就是"功能 + 皮肤"，而实例是唯一已经会进框、会缩放、会换皮肤的东西；自由文字和照片是主人记下的东西，按"先记录、每天整理"的原则就该是笔记、能被搜到。多出来的文件是普通 Markdown，在别的编辑器里也读得懂。笔迹（[ink.md](ink.md)）不合适：它没有文字和文件引用，也不进检索。

## 数据

- **功能**写在 frontmatter 的 `kind`（[data.md](data.md) 3.2），默认皮肤写在主题 `[kind.<名>] skin`，用户能在卡页脚的功能名或浮条「更多 › 类型」里换（只列 `[float_bar] kinds`，不含照片、录音等要靠文件的功能），和别的卡一样。
- 功能的默认样子就是它的默认皮肤：question、idea、index（定义）、formula、source 各有一套，写卡面（`card.face`）和功能记号（`mark = { deco, size, at }`，贴纸取 `[deco.*]`）。用户在浮条上挑的卡面、边框、标题装饰写在实例覆盖里，总是盖过皮肤的默认；换皮肤时记号跟着皮肤换。
- **自由文字** `kind: text`：正文就是那段文字；`title` 取第一行（截短），只为文件名和链接用，皮肤不画标题槽。
- **照片** `kind: photo`、**音视频** `kind: audio` / `video`：正文一行 Markdown 图片行，目标是 `../files/` 下的文件名，下面可以再写几行字（说明、感想）。音视频也用图片行的写法，路径规则只有 `kb_domain::image::path` 一份（`image.rs` 改名为新模块 media，按扩展名分出图片 / 音频 / 视频）。说明文字就是 Markdown 的替代文字（alt）。
- **文件夹**：`<vault>/files/`，和 `notes/` 并排，和导入管线同一个附件文件夹（[inbox.md](inbox.md) 5.2）。放进来的文件一律**复制**（不动原文件），保留原名，重名加后缀；同一文件（内容哈希相同）再放一次复用已有那份。粘贴来的截图命名 `粘贴 <日期 时分>.png`。撤销只删笔记和实例，`files/` 里的文件留着（原始材料不删）。
- **实例尺寸**：放进来时写 `instance.size`，照片、视频按画面比例（只读文件头，`image` crate 的尺寸读取 / 系统缩略图的尺寸），自由文字只定宽、高由文字算。
- **检索和 AI**：都是笔记，正文和说明自动进全文和向量检索，AI 的 `read` 读得到。照片、视频画面的内容由每日整理补一句描述写进替代文字（发给模型看图，见文末问题 3）；录音的转写以后再说，写进正文即可，不加新存储。
- **派生数据**（视频封面帧、时长、录音波形）可以重建，放 `.kb/cache/media/<内容哈希>.*`，不进 SQLite、不进 Markdown。

- **照片**先用封面皮肤（加了 `grow`、`far_image`），实例尺寸按 `kb_scene::fit` 算。**自由文字**皮肤 `bare`，字体由主题变量 `font_text` 决定（默认宋体）；底色全透明就是没有纸（sheet.rs）。

## 框的样式和背景

框就是枢纽卡展开的样子（[space.md](space.md) 规则 1），所以框的样式写在**这张枢纽卡的实例覆盖**上，`style` 命令写、浮条改、一次撤销，和卡片换纸色同一条路。

- **框的皮肤**：主题 `[frame.look.<名>]`，每段只写和 `[frame]` 不同的字段（边线 `stroke` / `dash` / `hand`、名字 `label` 和它的位置 `tab`，加一个 `rule`：名字下或压在名字上的一道几何墨线）。默认几种：细线（现在的样子）、粗栏线（名字压在一道粗墨线上，定稿样张图片卡下沿那种）、纸签（名字写在框角一小块纸上）、无线（只有底色）。实例覆盖新加一个字段 `frame = "<名>"`（`NodePatch` 的唯一新字段），没写用 `[frame]` 本身。
- **背景 = 纸色、无背景**：都用已有字段。纸色同卡片：`tint` + `fill = "@bg"`，**无背景**写 `fill` = 主题的透明 token（如 `$clear`）：框只剩边线和名字，看得见底下的桌面，贴面影不画（没有纸）。它是背景里的一格，不是另一种框。
- **留白**：框里内容到边的距离。它改框的大小，属于几何：框的外框由 kb-layout `space.rs` 现算，命令层看不到主题，所以留白不能放在样式覆盖里。实例加一列 `pad`（一档的序号，空 = 标准），几档的倍数在命令设置 `[space] pads`；`style` 命令加一个 `pad` 参数一起写。浮条里没有留白入口（拖区域的边就是留白）；AI / MCP 可用 `set_pad` / `style` 命令改。
- **合并**：kb-theme 加一个 `Theme::frame_for(&NodePatch) -> Frame`（`[frame]` → 皮肤 `[frame.look]` → 实例覆盖），按（主题版本、覆盖哈希）缓存，和节点样式同一套缓存；kb-scene `frame.rs` 从此读合并后的 `Frame`，不再直接读 `theme.frame`。
- **收起成目录卡跟着变**：索引卡本来就是这张卡自己的纸（`sheet.rs`），纸色、纹理自然一致；名字下那条细墨线换成框皮肤的 `rule`，名字字样取框皮肤的 `label`。**无背景的框收起时**也不出纸：只画和展开时同一道边线，名字、细墨线、子项标题直接写在桌面上，后面不叠纸、不画影子。远看（标签级、纸形）时同样只剩边线和名字，子项照常变淡墨条（`[lod] tiny`）。
- **实例覆盖新增键**：`text`（字号档）、`glyph`（封面线图）；`tint` 可写 "#rrggbb"。
- **封面线图**：挑过封面线图的框，展开时线图画在区域名前（[frame] tab.glyph），收起（地图档）时画在封面上。
- **材质和纸样卡面**：框能选五种真实的面（白板、黑板、方格纸、横线纸、软木），就是五种框皮肤 `[frame.look.whiteboard / blackboard / grid / lined / cork]`，和托盘、线框、无框在浮条「风格」里一起选，实例覆盖 `frame = "<名>"`。子白板一级浮条去掉独立「颜色」钮，改为在「风格」面板下方按样式动态展开颜色行：托盘、线框、方格纸、横线纸支持区域色板与自选色（方格、横线默认 `$face`，选色后走 `@tray`）；黑板自带三档经典深色（`shades`：墨绿 / 炭黑 / 深蓝）；白板、软木、无框保持固定材质不显示颜色行。纹样只有一份：kb-theme `SurfaceStyle`（方格 grid、点阵 dots、横线 lines + 起点 top、抬头线 head、页边线 margin、颗粒 grain、托盘 tray、木框 rim、深色面上的墨 chalk）；框皮肤和卡面 `[face.*]` 都写 `surface`，kb-scene `surface.rs` 一个函数画。长度单位由宿主定：框是样式单位，卡是这张卡一行正文的行高（从内边距量起），所以卡面的线正好压在每行字下面。深色面（黑板）上没挑颜色的笔迹、连线、自由文字换成 chalk 粉笔白，从样式缓存读，浮条悬停预览当帧生效；卡是纸，不变。

## 三种新对象的样子

都遵守纸质编辑设计的七条，数值进主题。

| 功能 | 皮肤 | 卡片级 | 标签级 | 远看 |
|---|---|---|---|---|
| 自由文字 | `bare`：没有纸（`fill` 透明、无纸边、无影、不歪），只有正文槽；字体默认宋体正文（问题 1） | 文字直接写在桌面或框里 | 文字太小时原地换淡墨条（同索引卡子项的规则） | 不画 |
| 照片 | `print`：冲印照片——白边就是内边距，图铺满，不写标题，正文有字才在白边下方写一行宋体小字；按 id 微歪 | 图 | 仍画图（最小的一档解码），比 `[lod]` 里一个屏幕尺寸更小时换成 `desk` 色空图位（`card2` 已退役，[visual-language.md](visual-language.md)） | 带白边的纸形 |
| 视频 | `print` 同上，图是封面帧；底部一行元信息"视频 · 03:12"（功能名 + 时长，不画播放图标） | 封面 + 元信息 | 封面 | 纸形 |
| 录音 | `wave`：一张小纸，手写标题（说明或文件名），中间一条画的线（`[pencil.brush]`）描出波形，元信息"录音 · 03:12"；播放时一个朱红小点沿波形走（这张卡唯一的红） | 全部 | 标题 + 波形缩成一笔 | 纸形 |

只多一个装饰文件：kb-scene 的 skins 下新文件 wave（波形）。`print` 只是皮肤数据（`slots = ["image", "body"]`）。注意：`print` 和定稿里已退役的"拍立得 → 封面"很像（[visual-language.md](visual-language.md)「纸卡片」），照片用 `print` 还是直接用封面皮肤，随第 2 条问题一起请主人定。照片在标签级画图是皮肤上的一个数据开关（如 `far_image = true`），不改通用规则。

## 交互

- **插入**：从资源管理器拖进来（winit 的 `DroppedFile`），或粘贴（剪贴板里是图片数据或文件列表）：落在鼠标处，鼠标在框里就进那个框；多个文件依次排开。自由文字用白板底部工具条（`toolbar.rs`）的"文字"：点一下落一个空的自由文字（落在白板露出来的正中，镜头不动）并直接打字（同卡片上的编辑框）。
- **命令**：新命令 `attach { file, pos?, region?, parent?, caption?, into? }`：把文件复制进 `files/`、建笔记、放实例，一个 batch、一次撤销；AI、MCP、命令行同样能用。不给 `pos` 就只建卡不摆，卡进收集盒——导入管线导单张图片、音视频就是批量调这个（[inbox.md](inbox.md) 5.3），不另写建卡。`into { note, after_block }` 是往已有笔记里插一行图片，不建新卡（编辑页、记录页插图，[editor.md](editor.md)「插入图片」）。`attach` 是全程序唯一的"文件变卡 / 文件进笔记"命令。复制文件不是 `Change`：先复制（按哈希，重复做无害），再提交改动，所以崩溃在中间只多一个没人引用的文件。复制经存储接口新加的 `Store::import_file`（收文件路径或字节），命令层仍不直接碰磁盘；它是往 `files/` 放文件的唯一入口，导入管线、摘录截图也调它。自由文字用已有的 `create` + `place`。
- **选中、移动、进框、跟框走、换皮肤、撤销**：和卡片完全一样（都是实例）。
- **缩放尺寸**：只选中一张卡时出手柄（B4a：卡八个、照片视频只四角锁比例、自由文字只改宽字重新折行；区域和文件夹的大小跟着里面的卡，不出手柄），拖着时卡按新尺寸边拉边画；手柄、吸附、最小尺寸、小签见 [ui-redesign.md](ui-redesign.md)「白板编辑规矩」，数在主题 `[edit]`。写 `instance.size`：`move` 加一个可选 `size`（现在只有位置）。视图设计也要给 `move` 加 `size` 并让它收组件 id（[views.md](views.md)「页面」）：同一处改动，谁先施工谁一起做，另一包只用。
- **播放**：选中后单击（或双击）开始 / 暂停。
  - 录音在程序里放：**rodio 0.23**（纯 Rust，WASAPI 输出，解码用 symphonia 0.6；mp3、m4a/AAC、wav、flac、ogg），自己一条线程（kb-app 新文件 player，全程序唯一的音频输出，登记见 [architecture.md](../architecture.md) 第 3 节），只把播放进度交给界面；同一时间只放一条。解不开的格式交给系统播放器。
  - 视频第一版**交给系统默认播放器**：`opener` 0.9（Windows 上就是 ShellExecute），零编解码依赖。
  - 封面帧和时长取系统现成的：Windows Shell 缩略图 `IShellItemImageFactory` 和属性 `System.Media.Duration`（`windows` crate 0.62），格式支持跟着系统走；录音波形用 symphonia 解一遍算峰值。都在后台线程做，存进 `.kb/cache/media/`。
  - 以后要在画布里直接播视频：首选 Windows Media Foundation 的 `IMFSourceReader` 解出帧交给已有的位图图元；不选 libmpv（它的渲染接口要 OpenGL，本机不能用 OpenGL）、不选 ffmpeg-next / gstreamer（要随程序带一整套原生库）。
  - 出处：版本取自 crates.io（2026-11-25 查 `https://crates.io/api/v1/crates/<名字>`）；rodio `github.com/RustAudio/rodio`，symphonia `github.com/pdeljanov/Symphonia`，`IShellItemImageFactory` 和 Media Foundation 在 learn.microsoft.com，mpv 渲染接口 `mpv/render_gl.h`。

- **粘贴**：在命令线程上读剪贴板：图片编成 PNG 先经 `import_file` 放进 `files/`，回到界面后和拖进来的文件走同一个入口（kb-app `drop_in.rs`）；照片尺寸由界面量（只读文件头 + `fit.rs`），几个文件在落点所在空间往右排开，间距 `[space] pad`，一次撤销。
- **attach** 加可选参数 `size`，由界面按文件头画面比例算好传进来；工具条"图片"钮开系统选文件框（`image_pick.rs`，和沉浸新纸共用），也可拖入和粘贴。

## 性能（一万个对象）

- 新对象都是实例，走已有的后台裁剪（`cull.rs`）、样式合并缓存、位图解码线程（kb-render `images.rs`），界面线程上没有新的和数量成正比的活。框的合并样式按覆盖哈希缓存，一万个框也只算不同的那几种。
- 封面帧、时长、波形：kb-app `background.rs` 加一处"媒体探测"，只为进过视野的文件做，结果存缓存文件并放进 ArcSwap 的一张小表，白板画的时候查表，没好之前画空图位和没有波形的纸。远看时照片只要最小的一档解码，且受 `images.rs` 已有的缓存上限管着。
- 音频播放、系统播放器调用都不在界面线程。复制大视频在命令线程上做（等同一次写入），界面先画一个空图位占着。

## 碰到的别的系统

| 系统 | 主人 | 怎么碰 | 什么时候 |
|---|---|---|---|
| Markdown 和 `files/` | kb-store（写入线程） | 新笔记照旧；`import_file` 复制文件 | 命令执行时 |
| 实例表 | kb-store | 加 `pad` 一列（迁移：老库为空） | 打开库时迁移 |
| 主题 | kb-theme | `[frame.look.*]`、`[skin.bare/print/wave]`、`[kind.text/photo/audio/video]`、透明 token；`NodePatch.frame`；`Theme::frame_for` | 热重载 |
| 框的几何 | kb-layout `space.rs` | 读 `instance.pad` × `[space] pads` | 每次快照重建 |
| 检索 | kb-retrieval | 不改：都是笔记 | 照旧后台增量 |
| 每日整理 | kb-ai | 新笔记照常参加；给照片、视频补替代文字描述（问题 3 定了才做） | 每天一次 |
| 包含关系 | kb-command `nest.rs` | 拖进框照旧写 `children`，照片、文字的标题出现在目录卡的子项里 | 每次规划后 |
| 解码、缓存 | kb-render `images.rs`、kb-app `background.rs` | 封面帧是缓存目录里的普通图片路径 | 进视野时 |

## 拆包建议

包名带 `CO` 前缀，免得和别的设计的包撞名。

1. **CO1 框的样式和背景**（先做，主人最先提）：kb-theme（`NodePatch.frame`、`frame_for`、`[frame.look.*]`、透明 token、`[paint] frames / pads`）、kb-scene `frame.rs` / `sheet.rs`（读合并后的框样式、无背景的画法、收起跟着变）、kb-domain `instance.rs` + kb-store `schema.rs`（`pad` 列）、kb-layout `space.rs`、kb-command `style.rs`（`pad` 参数）、kb-app `float_bar/`（原 paint_bar）、`assets/theme/default.toml`、`assets/commands/defaults.toml`。
2. **CO2 自由文字和照片**：kb-domain 新模块 media（由 `image.rs` 改名扩展）、`store.rs`（`import_file`），kb-store 实现，kb-command 新命令文件 attach、`move_.rs`（`size`），kb-scene 皮肤数据 `bare` / `print` 和照片远看规则（`slots.rs`、`node.rs` 或 `looks.rs`），kb-app 拖入、粘贴、文字工具（`window.rs`、`toolbar.rs`（原 ink_bar.rs）、`interact.rs`）、四角缩放。剪贴板需要一个新依赖（`arboard`），施工时查版本写进 architecture.md 的选型表。
3. **CO3 音视频**：kb-scene skins 下新文件 wave，kb-app 新文件 media_probe（后台探测、缓存）和 player（rodio 线程、系统播放器），`background.rs` 接线；依赖 rodio、opener、windows（Shell 部分），写进选型表。依赖 CO2 的 `attach` 和新模块 media。 已做（CO3）：视频第一版只交系统播放器，不做封面帧、时长；探测范围是快照里所有录音笔记（后台、有缓存，键是 files/ 下的相对路径）；双击录音卡放 / 暂停，双击视频卡打开。

CO1 和 CO2 可并行（只共用主题文件，各开工作树）；CO3 在 CO2 之后。CO1 改的 kb-theme `theme.rs`、kb-scene `frame.rs` / `sheet.rs`、`paint_bar`（已拆成 float_bar/） 和 restyle-build.md 的 R2、R4、R5 重叠，排在定稿视觉第二波之后。照片画面描述进整理，等主人答了问题 3 再单开一个小包。

## 要主人定的（看起来怎样）

1. 自由文字默认用宋体（像排版里的说明文字）还是手写体（像随手写在纸上）？
2. 框的皮肤先做哪几种：细线、粗栏线、纸签、无线，够不够、要不要别的？
3. 照片、视频要不要每天发给模型看一眼、写一句描述，好让搜索和 AI 认得画面内容？（会把图片发到 Anthropic；不发就只能按说明文字和文件名找。）
