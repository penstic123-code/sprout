# 聊天和 AI

- 消息是有序内容块：`TextBlock`、`CanvasRef { canvas_id, rev }`、`ProgressRef { component_id, rev }`。新块类型以后加在 `kb-domain/src/block.rs`。
- 每一轮：系统提示 + 活跃白板概要（区域内卡片的 id、标题、关系，以及各组件的 `summary`）+ 工具定义（由命令注册表生成）。提示里写明优先 `patch` 已有卡片。
- 流式过程中：文字增量追加到当前 `TextBlock`；工具调用以 `actor = ai` 走命令层，结果回给模型；`embed(canvas_id)` 在当前位置插入一个 `CanvasRef`，版本号取当时的最新值。
- 版本冲突原样作为工具结果返回，模型重新读再改。
- AI 新建的正文默认 `status: draft`。
- 每日整理（P7）：一个没有界面的会话，用同一套工具，列出草稿，决定哪些 `SetStatus → confirmed`、连到哪里。整轮是一个 `batch`，可以一次撤销。触发时间写在 `settings.toml`。
