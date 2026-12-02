# 文档总目录

Knowledge Engine：左边 AI 聊天，右边空间白板知识库。读者：AI 编码代理、以后的贡献者。每种信息只在下表一个文件里，别处用链接，不复制。

| 要找什么 | 在哪 |
|---|---|
| crate 划分、依赖方向、线程、渲染数据流、技术选型和锁定版本、测试 | [architecture.md](architecture.md) |
| 每个 crate 和文件做什么 | [code-map.md](code-map.md)（脚本生成，勿手改） |
| 系统图：crate 依赖、Change 由谁构造、命令注册表、SQLite 表谁读谁写、主题段谁读、线程和通道、注册表条目 | [system-map.md](system-map.md)（脚本生成，勿手改；`scripts/gen-system-map.ps1`） |
| 归属图：每份数据和执行时点的唯一主人、未裁决的欠账、并行开发撞车判据 | [ownership.md](ownership.md) |
| 接手的人先看：从哪开始、分支和目录、怎么编译验证、不能做的事 | [handoff.md](handoff.md) |
| 阶段、包、状态、结果、待办和欠账（唯一施工入口） | [roadmap.md](roadmap.md) |
| 给试用者的安装和使用说明（打包时作使用说明） | [tester-guide.md](tester-guide.md) |
| 为什么这么定 | [decisions.md](decisions.md) |
| 知识库文件夹、Markdown、四种关系、SQLite、白板历史 | [design/data.md](design/data.md) |
| Change、写入流程、撤销、并发冲突 | [design/commands.md](design/commands.md) |
| 主题、分层覆盖、功能和皮肤、语义缩放、地图层级、动效、铅笔笔触 | [design/visual.md](design/visual.md) |
| 视觉语言：纸质编辑设计、颜色、字体字号、两类线、纸卡片的材质和构图、封面 | [design/visual-language.md](design/visual-language.md) |
| 主人 2026-11-25 的新视觉参考图（卡片 + 重黑手绘字 + 轻盈） | [design/refs/owner-2026-11-25/README.md](design/refs/owner-2026-11-25/README.md) |
| 界面重做交接（网页样张阶段：在哪看、版本史、主人规矩、下一步） | [design/ui-redesign.md](design/ui-redesign.md) |
| 界面设计的经验教训（给主人看：基本概念、重量感、踩过的坑） | [design/ui-lessons.md](design/ui-lessons.md) |
| 派包简报的固定规矩（环境、worktree、交回清单） | [package-rules.md](package-rules.md) |
| 把样张 j 搬进程序的施工方案（令牌进主题、渲染能力、字体、拆包、和旧设计的冲突） | [design/restyle-v3.md](design/restyle-v3.md) |
| 旧的纸面风格施工方案（样子已被 restyle-v3.md 取代，第 5 节字体设置照用） | [design/restyle-build.md](design/restyle-build.md) |
| 手绘：画笔、形状辅助、贴纸、AI 画画 | [design/ink.md](design/ink.md) |
| 加组件、命令、布局、模型要改哪些文件；四个 trait | [design/extending.md](design/extending.md) |
| 聊天和 AI | [design/chat-ai.md](design/chat-ai.md) |
| AI 演示板、读选中、聊天栏拖宽 | [design/ai-demo.md](design/ai-demo.md) |
| 省 token：提示缓存、长对话压缩、工具结果统一出口和短编号、按任务选模型、要点和用量统计 | [design/tokens.md](design/tokens.md) |
| 检索（RAG） | [design/retrieval.md](design/retrieval.md) |
| 自动整理 | [design/organize.md](design/organize.md) |
| 卡片属性（frontmatter 普通字段）、按属性查询、存好的查询（今天） | [design/properties.md](design/properties.md) |
| 视图和规划：一条查询 × 一种画法（列表、表格、看板、画廊、四象限、时间线、日历、目标树）、页面由组件摆成、主页和规划页 | [design/views.md](design/views.md) |
| 手动弯线：把手、存法（布局表 bend）、弦上的坐标规则 | [design/line-bend.md](design/line-bend.md) |
| 画布对象：框的样式和背景（含无背景）、自由文字、照片、音视频 | [design/canvas-objects.md](design/canvas-objects.md) |
| 〔另一个产品，paperdesk 分支〕3D 纸桌面：设计和状态只在那个分支的 docs 里，本页只放指向 | [design/paper-desk.md](design/paper-desk.md) |
| macOS 版：在 GitHub 上编和打包、各处怎么分平台、只能在真 Mac 上看的 | [design/macos.md](design/macos.md) |
| 嵌套空间和枢纽 | [design/space.md](design/space.md)；施工方案 [design/space-build.md](design/space-build.md) |
| 递归展开：框够大就一层层摊开、屏幕上卡数上限、连线换代表和绕开纸叠 | [design/recursive-expand.md](design/recursive-expand.md) |
| 地图行为（唯一依据，施工设计）：区域的远看和画几层、区域名、连线、导航和返回、传送门、小窗、上下层、让开和 AI 自动排、多张地图、性能 | [design/map.md](design/map.md) |
| 导航和编辑页 | [design/editor.md](design/editor.md) |
| 记录页、收集盒（没摆上白板的卡）、导入管线（Obsidian / Markdown / 图片 / PDF、取文字、进检索） | [design/inbox.md](design/inbox.md) |
| 导出：干净的 Markdown 文件夹（附件、双链）+ 每块白板一份 JSON Canvas | [design/export.md](design/export.md) |
| 第一次打开、开哪个库、新建 / 打开 / 切换库、记住上次开的库 | [design/library.md](design/library.md) |
| 教程库：边做边学的白板，内容数据、生成命令 `kb <空文件夹> tutorial`、截图 | [design/tutorial.md](design/tutorial.md) |
| 备份、多设备同步（加密操作日志段经同步盘中转）、手机快速记录 | [design/sync.md](design/sync.md) |
| 闪卡复习：记忆曲线、复习记录、写回进度 | [design/recall.md](design/recall.md) |
| 阅读和摘录：PDF、EPUB 阅读页，摘录卡的出处和回跳；导入见 inbox.md | [design/reading.md](design/reading.md) |
| 机械规则脚本（依赖方向、文档检查、代码地图、性能门槛、打包） | `scripts/`（用法写在各脚本文件头）；规则入口见根目录 `CLAUDE.md` |
| 网页实验室（调外观、看枢纽数据）：`node lab/serve.mjs` | `lab/`；和 Rust 共用 `assets/theme/` 的主题文件 |
| 已定但还没施工的架构（kb-text） | [architecture.md](architecture.md) 第 6 节 |
| P0 实验和结果 | [design/spikes.md](design/spikes.md) |
| 批量审查 | [review/](review/) |

检查：`powershell -File scripts\check-docs.ps1`（链接 + 代码地图是否过期）。重新生成代码地图：`powershell -File scripts\gen-code-map.ps1`。

## 一页结论

- 左边 AI 聊天，右边空间白板。一张大地图，远近分档过渡，区域永远在原位（细则见 [design/map.md](design/map.md)，M1–M9 已合入 `main`）。
- 正文是 Markdown 文件，只存一份；位置、笔迹、会话、操作日志在一个 SQLite 文件里。两者都在你电脑上的知识库文件夹里。
- 外观全部写在一个主题文件里（`assets/theme/default.toml`），改了立刻生效，不用重新编译。
- 用户、AI、命令行、MCP 走同一套命令，每一步都能撤销、能查是谁改的；同一时刻一个知识库只有一个主人进程（`kb-bridge` 命名管道转发）。
- 隐私：只有发给模型的对话和 AI 读取的卡片会离开电脑，去往模型官方 API。没有遥测。API 密钥存在 Windows 凭据管理器，不写进文件。
- 分支关系：`main` 为 2D 平面白板主线，`paperdesk` 为独立的 3D 纸桌面产品线，二者独立演进、不反向覆盖。

负责人只需要看上面这页，以及 [roadmap.md](roadmap.md) 里的当前状态与待确认事项。

## 旧方案章节号对照

原 `plan.md` 已拆分。代码注释和旧文字里的「plan.md N」按下表找：

| 原章节 | 现在 |
|---|---|
| 0 | 本页「一页结论」 |
| 1 技术选型、2 模块边界 | architecture.md 第 1、2 节 |
| 3 数据 | design/data.md |
| 4.1、4.2 命令层 | design/commands.md |
| 4.3 并发 | architecture.md 第 3 节 |
| 5.1–5.3、5.5–5.7 | design/visual.md |
| 5.4 渲染数据流 | architecture.md 第 4 节 |
| 6 扩展点 | design/extending.md |
| 7 聊天和 AI | design/chat-ai.md |
| 8.1–8.3 实验 | design/spikes.md |
| 8.4 视觉方向 | design/visual-language.md |
| 9 路线（P1–P8） | roadmap.md；P6b、P7b 的设计在 design/retrieval.md、design/organize.md |
| 10 测试 | architecture.md 第 5 节 |
| 11 第一版不做 | roadmap.md 末尾 |
