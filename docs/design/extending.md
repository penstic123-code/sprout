# 扩展点

加新东西要改哪些文件。

四个 trait，四个注册表。注册表就是 `mod.rs` 里的一张表，加一行。

| 要加的东西 | 新建文件 | 改一行的地方 | 数据 |
|---|---|---|---|
| 一种组件 | `kb-scene/src/components/<名>.rs` | `components/mod.rs` | 主题里加 `[component.<名>]` |
| 一个工具命令 | `kb-command/src/commands/<名>.rs` | `commands/mod.rs` | — |
| 一种布局 | `kb-layout/src/<名>.rs` | `kb-layout/src/lib.rs` | — |
| 一个模型接入 | `kb-ai/src/providers/<名>.rs` | `providers/mod.rs` | `settings.toml` 加 `[model.<名>]` |
| 一种节点类型 / 关系类型 | 不建文件 | 不改代码 | 主题里加 `[kind.<名>]` / `[edge.<名>]` |
| 一套皮肤 | 不建文件 | 不改代码 | 换 `theme.toml` |

```rust
trait Component {            // 组件
    fn kind(&self) -> &str;
    fn schema(&self) -> Schema;                        // 数据格式，也给 AI 看
    fn build(&self, data: &Value, cx: &BuildCx) -> DrawList;
    fn hit(&self, data: &Value, at: Point) -> Option<Action>;   // 返回一条命令
    fn summary(&self, data: &Value) -> String;         // AI 每轮读的概要
}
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

组件的数据放通用的 `component` 表，改动走已有的 `PutComponent`，所以新组件不碰存储、不碰命令核心、不碰渲染器。第一版只有 `relation_board` 和 `progress` 两个。

模型名、接口地址、每轮的最大输出都写在 `settings.toml`，不写死在代码里。
