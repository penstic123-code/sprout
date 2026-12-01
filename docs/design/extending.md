# 扩展点

加新东西要改哪些文件。

四个 trait，四个注册表。注册表就是 `mod.rs` 里的一张表，加一行。

| 要加的东西 | 新建文件 | 改一行的地方 | 数据 |
|---|---|---|---|
| 一种组件 | `kb-scene/src/components/<名>.rs` | `components/mod.rs` | 主题里加 `[component.<名>]` |
| 一个工具命令 | `kb-command/src/commands/<名>.rs` | `commands/mod.rs` | — |
| 一种布局 | `kb-layout/src/<名>.rs` | `kb-layout/src/lib.rs` | — |
| 一个模型接入 | `kb-ai/src/providers/<名>.rs` | `providers/mod.rs` | `settings.toml` 加 `[model.<名>]` |
| 一个页面 | `kb-app/src/<名>_page.rs` | `kb-app/src/page.rs` 的 `pages()` 列表加一项、`rows()` 表加一行（名字、图标、`Opens::Page(i)`） | — |
| 一层叠在白板上的 kb-ui | `kb-app/src/layers.rs` 的 `Layer` 常量（数大的在上） | — | — |
| 一种节点类型 / 关系类型 | 不建文件 | 不改代码 | 主题里加 `[kind.<名>]` / `[edge.<名>]` |
| 一种画笔 / 贴纸 | 不建文件 | 不改代码 | 主题里加 `[brush.<名>]` / `[deco.<名>]`（见 [ink.md](ink.md)） |
| 一套皮肤 | 不建文件 | 不改代码 | 换 `theme.toml` |

命令里装 id 的参数（卡片、实例、区域、消息、笔迹…）一律用 `schema::id()` / `ids()` 声明，不用 `string()`：模型写的 `#n` 短编号按这个标记换回长 id（`model_text::decode`）。

页面：实现 `kb-app/src/page.rs` 的 `Page`（`event` / `frame` / `wants_board` / `open` / `leave`：外壳换走这一页前调，把没发出去的写入交出来），再加进 `pages()` 列表，并在 `rows()` 表里加一行。导航由外壳持有（`page::Nav`；样子是顶部胶囊条加右上四枚小钮，见 [ui-redesign.md](ui-redesign.md)「导航和对话栏」；`Row.corner` 决定进胶囊还是右上圆钮），入口只从 `rows()` 来（图标用 kb-ui 的 `Icon`，打开什么用 `Opens`）：页面在 `layers::run` 里传 `cx.nav`，把 `cx.nav.clicked(&events)` 放进 `cx.open`，不自己画导航、不自己切页面；`Opens::Page` 由外壳切，其余交给当前页面的 `open`。命令线程的回复由外壳按 `page::owner` 送到管它的页面（不论此刻开着哪一页），主题、快照变了每页都收到；`Reply::Failed` 外壳直接放进全局状态条（`nav.notice`）。页面专属状态放自己的 `*_page.rs`；共用的（快照、主题、`[space]`、`Outbox`、窗口的 `Live`）从 `Cx` 借，不自己存。
要画 kb-ui 的页面持有一份 `UiState`，每帧经 `layers::run` 建唯一的 `Ui`，各层用 `ui.layer(层, ..)` 摆、`ui.claim` 登记占的地方。

```rust
trait Component: Sync {      // 组件（kb-scene components/mod.rs）
    fn size(&self, theme: &Theme) -> [f32; 2];         // 占多大：主题 [component.<名>] 的 size
    fn paint(&self, cx: &BuildCx, out: &mut Vec<Prim>, hits: &mut Vec<(Rect, Hit)>);   // 画一帧，同时报点按处；数据在 parse 时已解析
}
// 数据格式和改它的命令在 kb-command（例如 update_progress 的 schema，AI 看的就是它）；
// AI 每轮读的概要在 kb-domain 那种组件的规则里（例如 progress.rs 的 summary），因为命令层不依赖 kb-scene。
// 每种组件一个 `parse(data) -> Option<Arc<dyn Component>>`，登记进 `ALL` 表；paint 报的点按处（屏幕矩形 + `Hit`），kb-scene 的 Board 每帧收集，kb-app 的点击据此聚焦。
trait Command {              // 工具命令
    fn name(&self) -> &str;
    fn schema(&self) -> Value;                         // JSON Schema，自动变成 AI 工具、MCP 工具、CLI 帮助
    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan>;   // Cx = 快照 + 存储接口（撤销要查日志）；Plan = 一组 Change + 给调用方的输出 + 可选的 undoes
}
// Command::schema() 是 JSON Schema（type 为 object，顶层 description 是命令用途），
// 用 kb-command `schema.rs` 的 obj / string / integer / one_of / array / pair 助手在命令自己的文件里声明。
// Engine 执行前和 batch 每一步都按它校验；只支持 object、string、integer、number、boolean、array、enum、required。
trait Layout {               // 布局
    fn name(&self) -> &str;
    fn run(&self, input: &LayoutInput) -> Vec<(InstanceId, Point)>;
}
trait ModelProvider {        // 模型接入
    fn name(&self) -> &str;
    fn stream(&self, req: TurnRequest) -> BoxStream<TurnEvent>;  // 文字增量、工具调用、结束
}
```

组件的数据放通用的 `component` 表，改动走已有的 `Change::Component`，所以新组件不碰存储、不碰命令核心、不碰渲染器。现在有 `progress`（P5）和 `relation_board`（P6）。组件里引用了白板上的卡的地方由 `Component::paint` 同时报出来，点它就聚焦那张卡。新组件的规则（数据结构、概要）放 `kb-domain/src/<名>.rs`，改它的命令放 `kb-command/src/commands/`。

模型名、接口地址、每轮的最大输出都写在 `settings.toml`，不写死在代码里。
