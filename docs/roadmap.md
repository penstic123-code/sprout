# 路线图和状态（主线 `main` 唯一施工入口）

本文件记录 `main`（2D 空间白板主线）的总体进度、近期改动、当前未完事项与待主人裁决项。设计细节在 [design/](design/)，架构与依赖边界在 [architecture.md](architecture.md)，重要取舍在 [decisions.md](decisions.md)，派包固定规矩在 [package-rules.md](package-rules.md)。

> **分支说明**：`paperdesk`（3D 纸桌面版）与 `main` 自 `d05fc979` 起作为两条独立产品线并行演进，只在 `paperdesk` 分支施工，不反向覆盖 `main`；3D 版设计见 [design/paper-desk.md](design/paper-desk.md)。

## 1. 阶段状态总览

| 阶段 / 模块 | 状态 | 备注 |
|---|---|---|
| P0–P2 实验、骨架、混合存储与命令层 | 已合 | Markdown + SQLite 单一写入线程、操作日志、撤销重做、崩溃恢复 |
| P3–P5 画布交互、聊天 AI、历史回放、手绘 | 已合 | 画笔 / 贴纸 / 橡皮擦 / 套索、白板预览卡、进度卡、手动弯线 |
| P6–P7b 关系白板、混合检索、每日整理、MCP、隐藏联系 | 已合 | 本地 candle 向量 + FTS5、社区发现、隐藏联系 `parallels`、命名管道 `kb-bridge` |
| P8 性能与崩溃防护 | 进行中 | 崩溃日志落盘 `.kb/logs/crash-*.log` 已加；最新一批改动待空闲机器重跑 `scripts/perf-gate.ps1` |
| P9–P10 嵌套空间、递归展开与直角连线 | 已合 | `instance.parent` 局部坐标系、递归展开、直角避让线、白板只扩不缩与平滑展开 |
| P11 导航、聚焦看、沉浸编辑页、全局搜索、设置页 | 已合 | `kb-text` 所见即所得 Markdown 编辑、聚焦看与编辑页共用三键画笔条、滚动位置条、[design/editor.md](design/editor.md) |
| P11b–P11c 目录页、收集盒、白板托盘与导入导出 | 已合 | 收集盒双向拖放（含 `unplace`）、Obsidian / PDF / 图片 OCR / ChatGPT & Claude 对话导出导入、[design/inbox.md](design/inbox.md)、[design/export.md](design/export.md) |
| P12 闪卡复习 | 已合 | FSRS-5 排期、多题型识别、复习弹窗与学习进度，[design/recall.md](design/recall.md) |
| P13–P16 主页看板、日程规划、表格组件、数据库视图 | 已合 | 列表 / 表格 / 看板 / 画廊 / 四象限 / 日历 / 时间线 / 目标树、主页四块与自建页，[design/views.md](design/views.md) |
| 阅读与摘录 | 已合 | PDFium 渲染与取字、EPUB 排版、摘录卡与原位回跳（含导入对话按轮回跳），[design/reading.md](design/reading.md) |
| 视觉重做（样张 j）与全库审查修复（包 1–20 / 批审 9–10） | 已合 | 纸面编辑视觉语言 [design/visual-language.md](design/visual-language.md)、[design/restyle-v3.md](design/restyle-v3.md)；历史审查归档见 [review/2026-11-25-topdown.md](review/2026-11-25-topdown.md)、[review/2026-11-26-batch9.md](review/2026-11-26-batch9.md)、[review/2026-11-26-batch10.md](review/2026-11-26-batch10.md) |
| AI 演示板与聊天交互 | 已合 | 演示板、目标白板星芒菜单、选中小片、一轮一撤销、「AI 改了 N 张」撤回、AI 落卡 / 挪卡动画，[design/ai-demo.md](design/ai-demo.md) |
| P17–P18 备份同步、手机快速记录 | 未开始 | 主人 2026-11-26 定暂不做；设计见 [design/sync.md](design/sync.md) |
| macOS / Linux 移植 | 未开始 | 待做完 Windows 主线后排期 |

## 2. 近期主线修复与收口（2026-11-27 ~ 11-28）

- **连线与选区**：支持单击选中连线、浮条命名 / 删线、弯线把手与平滑选中高亮；去除按钮悬停阴影闪烁与装饰预览抖动。
- **白板几何与色彩稳定**：白板严格只扩大不缩小（`hold_still` 取并集，移出不缩、边缘放卡不反向弹飞）并配 `frame_rects` 平滑渐变展开；卡片取消类型切换改为浮条「装饰」；卡片与白板颜色独立，拖入 / 拖出不再导致白板或兄弟卡片变色。
- **创建与收集盒**：底部工具条「新建白板」改为点击放置工具（建完自动切回选取）；修复子白板内建卡 / 建文字与选中手势冲突；白板卡片可拖回收集盒（`unplace`）；收集盒补齐全屏 / 返回白板图标；去除多余「23 张」角标与左上冗余图标。
- **远看与放大编辑**：统一各级白板封面与卡片远看走 `glance`（沿用白板原色与材质，支持选本地图 / 板内图 / 荧光笔 / 下划线），调晚 LOD 切换门槛并修复有图卡片 LOD 过渡闪烁；全 LOD 级别均可双击放大卡片且白板原卡留在原地；聚焦看与编辑页去掉多余「打字」钮，默认直接 Markdown 编辑，工具条仅留「画笔 / 橡皮擦 / 附件」（点画笔或橡皮擦自动弹调色浮窗、落笔自动收起、再点关闭）。
- **页面与细节**：日程页长期 / 中期目标默认自动排版并去掉垫底白框；四象限点圆点划线完成、去掉拖圆点残影；去掉聊天栏边缘拖拽黑线与胶囊把手装饰（只留鼠标形状变化）；接入全局崩溃日志落盘 `.kb/logs/crash-*.log`。

## 3. 常用构建与验证规矩

```powershell
$env:RUSTUP_HOME="C:\rust\rustup"
$env:CARGO_HOME="C:\rust\cargo"
$env:CARGO_TARGET_DIR="Z:\rust\target\main"
$env:PATH="C:\rust\cargo\bin;$env:PATH"
```

- 改动后验证：`cargo test` → `scripts/gen-code-map.ps1` → `scripts/gen-system-map.ps1` → `scripts/check.ps1`（必须打「全部通过」）→ `cargo build -p kb-app`。
- 离屏截图：`kb-app <演示库副本> --shots <组> <目录>`（永不碰真库；`spikes/spatial-desk/` 永不提交）。
- 主人固定偏好：修根因不打补丁；屏幕上不放说明句；用户亲手放的位置自动规则永远不挪；只用中文沟通样子、手感与隐私。

## 4. 已知待验证与技术欠账

### 待验证（真窗口 / 实测）
- **AI 演示板**：真窗口走一轮完整 `--fake` 演示（检查演示板内紫点描图纸是否需要铺底、主白板卡多时对准视野的缩放、演示中用户手动新建卡的动画行为）。
- **对话导入**：用真实 ChatGPT / Claude 导出 JSON 实测导入；从白板双击对话摘录卡直接回跳对应轮次待补。
- **日程与主页**：日程页四象限之间拖动、日历事件勾选圆圈；无日期知识库下主页默认四块的空状态表现。
- **性能与测试**：空闲机器重跑 `scripts/perf-gate.ps1`；核查 `books::tests::pdf_page_reaches_the_image_cache` 历史失败原因；核显上改窗口尺寸偶发顿挫。
- **导出兼容**：Obsidian 实测打开导出目录后的 `../files/` 相对链接与 `.canvas` 组标签位置。

### 暂缓的技术欠账
- **存储与并发**：快照写入后仍整份克隆发布；强杀遗留 `*.md.tmp` 清理；frontmatter `aliases` 多行 YAML 读取；`batch` 合并与 `nest` 叠加视图可进一步收口。
- **检索与整理**：附件块文字常驻检索线程内存；1 小时提示缓存档需同步 `[usage] write_rate`；`fake_organize` 依赖 `model_text` 排法。
- **主题与设置**：用户手写 `theme.toml` 含过期键导致加载失败时，尚未在界面提示具体行号；`[layout]` 数值从主题迁入设置。

## 5. 待主人裁决（攒着一起问）

- **画布对象**（[design/canvas-objects.md](design/canvas-objects.md)）：自由文字默认宋体还是手写体；照片和视频是否允许发给模型写一句描述（涉及隐私，默认不发）。
- **递归展开**（[design/recursive-expand.md](design/recursive-expand.md)）：多层展开时框名每层都写还是只写外层。
- **省 token**（[design/tokens.md](design/tokens.md)）：聊天默认模型档位；卡片要点只在每日整理生成还是改卡即重写。
- **收集盒**（[design/inbox.md](design/inbox.md)）：每日整理是否自动把卡摆上白板（推荐不摆）；本地 OCR 认不出时是否允许发给模型识图（推荐默认不发）。
- **同步与页面**（[design/sync.md](design/sync.md)、[design/views.md](design/views.md)）：同步方案选型与冲突策略；自建页面排版是否默认吸附网格。

## 6. 第一版不做

多人协作、主线内置 3D（3D 版在 `paperdesk` 分支独立演进）、动态插件 ABI、移动端和 Web、多家会员登录、历史快照检查点、多模型同时接入（扩展点已预留）。
