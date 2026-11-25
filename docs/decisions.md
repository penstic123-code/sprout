# 决定记录

每条：日期、决定、理由。新决定加在末尾。设计细节在 [design/](design/)，这里只记"选了什么、为什么"。

## 2026-11-24 混合存储
正文是 Markdown 文件，只存一份；位置、笔迹、会话、操作日志在一个 SQLite 文件里。理由：正文在 Obsidian 等别的编辑器里也能读写，坐标、日志这类程序自己的数据需要事务和崩溃恢复。细节见 [design/data.md](design/data.md)。

## 2026-11-24 文件名用标题，身份用 id
文件名 = 标题，身份 = frontmatter 的 ULID。理由：文件夹里一眼认得出，双链别的编辑器也看得懂；SQLite、关系、日志、聊天引用只认 id，改名不影响它们。

## 2026-11-24 界面自绘，只有输入框用 egui
按钮、菜单、气泡、面板由 `kb-ui` 自绘，和白板同一套主题、同一套动效。egui 只管输入框。理由：egui 的长处是输入法和文本编辑，短处是外观像开发工具、动效少；全程序一条输入法路径、一种风格。

## 2026-11-24 白板文字只用 vello
不用 glyphon / cosmic-text。理由：少一套文字栈；实验 8.3 负责人看过清晰度可以。glyphon 留作退路。

## 2026-11-24 形状标准，手绘感只来自铅笔笔触
几何必须准确，手绘感由主题 `[pencil]`（遍数、抖动、线宽变化、出头）产生，全为 0 即干净直线。理由：形状规则和手绘风格分开，换风格只改数据。见 [design/visual.md](design/visual.md)。

## 2026-11-24 功能和皮肤分开
对象 = 功能（kind）+ 皮肤（skin），皮肤全是主题数据，任何功能能穿任何皮肤。理由：加功能不碰外观，换风格不碰功能。

## 2026-11-24 GPU 后端 Vulkan 优先，不用 OpenGL
wgpu 只开 Vulkan 和 DX12。理由：OpenGL 在 AMD 780M 核显上崩溃；DX12 下 vello 着色器用 FXC 编译，每次启动约 8 秒，Vulkan 交给驱动缓存（数据见 [review/2026-11-24-p1p2.md](review/2026-11-24-p1p2.md) 条 32）。不用 `static-dxc`：它编译时要从 GitHub 下载预编译库。

## 2026-11-24 只用官方 crates.io，不用国内镜像
理由：版本和来源可核实；网络出口在国外。版本锁在根 `Cargo.toml`。

## 2026-11-24 只做本地提交，不推送
理由：负责人没有要求远程仓库；多个代理并行时各自只 add 自己的文件。

## 2026-11-24 风格先在网页实验室里试，和 Rust 共用同一种 TOML
`lab/` 里的网页实验室读和 `assets/theme/*.toml` 同一种主题文件；"内置主题 + 用户覆盖"规则两边一致。理由：调外观不用编译，试好的风格直接成为 Rust 的主题数据。实验室多出的字段见 [roadmap.md](roadmap.md) 待办。

## 2026-11-24 文档每种信息只放一处
方案拆成 architecture / design / roadmap / decisions，代码地图由脚本生成，`scripts/check-docs.ps1` 查链接。理由：一份巨大方案里状态和设计混在一起，改一处漏一处。

## 2026-11-24 本地向量用 candle，不用 ONNX Runtime
candle 是纯 Rust，从 crates.io 就能编过，不用另外打包运行库；ort 当时还是 rc 版，运行库要从第三方地址下载并随程序带上。tokenizers 关掉默认特性，只开 fancy-regex，不编译 C 库。

## 2026-11-24 主题只有一份
`assets/theme/default.toml` 是唯一的主题文件，风格叠在上面（`assets/theme/styles/`），网页实验室直接读这一份。理由：两份同步总会走样。

## 2026-11-24 社区发现自己写；主题锁定 = 已确认的主题卡
新 crate kb-graph 里写了精简的 Louvain（局部移动 + 聚合），最后把每个社区拆成连通块，这是 Leiden 相对 Louvain 的关键保证；不做随机细化，所以结果确定。主题卡（topic）发布成 confirmed 就算锁定，整理不再动它，不另加 locked 字段。理由：少一条规则，结果可复现。

## 2026-11-25 框内坐标存在 instance.parent，命令层一处同步包含关系
每个框一个局部坐标系，存在早就有的 `instance.parent`；"属于哪个框"：留在现框（只要它仍是已确认容器），否则取第一个已确认容器；拖出到根空间则删掉全部已确认容器关系；两者在 `Engine::plan` 之后由 `nest::follow` 同步，同一次操作。代价：follow 和推开兄弟会顺带改到别的卡、拖进框会改枢纽卡的笔记，以后撤更早的操作更频繁地被"对象已被后来的操作改过"拒掉（后来的操作碰过同一对象就拒）。接受：撤销冲突是安全的失败（不会撤坏），换来位置和归属永远一致、所有入口只有一条规则。方案见 [design/space-build.md](design/space-build.md)。

## 2026-11-25 文字排版和编辑放哪（已定：新建 kb-text）
冲突：editor.md 要 kb-ui 用 parley 做所见即所得；architecture 决定 2 是"输入框只用 egui"；check-deps 把 kb-ui 列为纯逻辑 crate、parley 列为重依赖。现在 parley 只在 kb-render（量字），白板卡片的折行在 kb-scene 按字类估宽。
推荐：新建叶子 crate `kb-text`，只放 parley 的排版和编辑状态（纯 CPU，不碰 GPU、不碰窗口）：段落排版、命中测试、光标和选区。kb-render 用它出字形和量字（现在的 Measurer 挪过去），kb-ui 用它画编辑页的光标和选区，egui 只留输入法事件。check-deps 把 kb-text 列为 kb-ui、kb-render 可依赖的叶子，parley 只许出现在 kb-text。白板卡片的折行先保留估宽（每帧要快），编辑页用真排版；卡片放大成页面时在动画末尾换成真排版，字形淡入。以后估宽不够准，再让卡片折行也改用 kb-text 的缓存结果。
比较过：① parley 直接进 kb-ui（最省，但 kb-ui 就不再是纯逻辑层，量字也有两份）；② 编辑全交给 egui（做不出所见即所得，和卡片的纸、字体对不上）；③ 放进 kb-render（kb-ui 要反向依赖渲染器）。kb-text 只多一个 crate，排版就只有一份。

## 2026-11-25 Markdown 块模型
决定：kb-domain 里新加一个模块，统一解析 Markdown 的块（段落、标题、列表、引用、代码、图片行），用 pulldown-cmark（关掉默认特性），并把它加进 kb-domain 的依赖白名单。检索分块、卡片内容槽、聊天、双链都从这个模块取，编辑页的笔迹段落锚点也用它。
理由：现在有四套手写的读法，各自对“段落”的理解不一样，编辑页的锚点需要一份统一的定义。

## 2026-11-25 命令权限
决定：accept、decline、review、confirm_relation、reject_relation、undo、redo 只有用户本人能用（Actor::User / Cli），聊天 AI、整理 AI、MCP 都不能调，包括夹在 batch 里调。这些权限标记在 Command 上，是唯一的来源。kb-ai 的 tools_exclude 和 kb-mcp 的 EXCLUDE 改成从 Command 标记推出来，不再各自维护一份名单。

## 2026-11-25 区域和嵌套空间
决定：区域只是根空间里顶层的分组名，框里不再分区域；框里新建的东西沿用框所在的区域。写进 design/space.md。

## 2026-11-25 手动弯线存在布局里
决定：线的弯法存进 SQLite 新表 `bend`，键是由关系两头和类型算出的固定 id，记在两头中心的弦上（沿弦、离弦），每项限在 4 个弦长内（`Bend::fits`，挡住存不回来的非有限数）；不进 Relation、不写 Markdown。命令 `bend` 和 `move` 一样 AI 可调。
理由：弯法是画法，不是关系内容；写进 Markdown 会让每次拖线都改写笔记文件；挂在实例上则一条关系多个实例时说不清。

## 2026-11-25 视觉定稿
决定：整体视觉按 `design/refs/directions/chosen.html`（白纸浓墨，厚度只往下，真扫描纸纹，手写标题 + 宋体正文，一种纸一种墨）。纸色、皮肤、构图可以不同，材质和画风必须一样。别的风格以后做成可切换的主题。
理由：负责人逐版看样后定（A → A2 → A3 → a8 厚度 → a13 亮度）。
