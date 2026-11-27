//! 消息内容块（plan.md 7）。新块类型加在这里。

use serde::{Deserialize, Serialize};

use crate::Id;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text { text: String },
    /// 聊天里嵌入的白板：区域 id + 当时的版本号。
    CanvasRef { canvas_id: Id, rev: u64 },
    /// 聊天里嵌入的组件（进度、关系白板……）：组件 id + 当时的版本 + 它的 kind（排版要先知道高度，不等数据取回来）。
    /// 旧库里存的是 `progress_ref`（只有进度组件，没有 kind）。
    #[serde(alias = "progress_ref")]
    ComponentRef { component_id: Id, rev: u64, #[serde(default = "progress_kind")] kind: String },
    /// 模型调用的工具。`input` 是参数的 JSON 文本（domain 不依赖 serde_json）。
    ToolUse { id: String, name: String, input: String },
    /// 模型的思考块（含签名），界面不显示；下一轮要原样带回去，provider 才不会拒绝。`raw` 是整块的 JSON 文本。
    Thinking { raw: String },
    /// 工具的结果，放在下一条 user 消息里，`id` 对应 `ToolUse` 的 id。版本冲突也原样放这里（`is_error`）。
    ToolResult { id: String, output: String, is_error: bool },
    /// 整理留给用户确认的大改动（design/organize.md 结构变化）：一条命令和它的参数（JSON 文本），
    /// `label` 是给人看的一句话。用户点确认时由 `accept` 命令执行，同一次操作里把 `accepted` 记成 true；
    /// 点拒绝由 `decline` 命令把 `declined` 记成 true（不执行命令；整理不再提同一条）。
    Proposal { tool: String, input: String, label: String, #[serde(default)] accepted: bool, #[serde(default)] declined: bool },
    /// 用户发话时附在这条消息最前面的白板概要（design/tokens.md 第 1 节）：只给模型看，界面不画。
    /// 存下来原样重发，请求的前缀才不变（提示缓存、保留思考都靠它）。
    Context { text: String },
    /// 长对话的压缩摘要（design/tokens.md 第 2 节）：折叠了 seq 不大于 `upto` 的消息，由例行活模型写，单独存成一条追加的消息。
    /// 只给模型看：请求从它起、只带 `upto` 之后的消息；旧消息照存不删，界面照常显示，这一块不画。
    Compact { upto: u64, text: String },
    /// AI 演示板的一步（非命令工具 `demo_step` 插在调用的位置，design/ai-demo.md「步骤片」）：演示板（枢纽卡的节点 id）、
    /// 这一步的标题、讲到的卡（节点 id，按落下的先后）、AI 报的这次一共几步（没报是 None；界面把没讲到的画成空心片）。
    /// 卡角小号、指点、步骤片都从这些块现算，板上不另存。目标白板是普通白板时 `board` 是那块板的区域或框实例 id（kb-domain `board::space` 认）。
    DemoStep { board: Id, title: String, cards: Vec<Id>, #[serde(default, skip_serializing_if = "Option::is_none")] total: Option<u32> },
    /// 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」）：`ids` 是当时选中的实例 / 区域（界面在那句话下面画小片，
    /// 可以空）；`text` 只给模型看：选中的内容，末尾一句目标白板（星芒钮，每条都带）。
    Picks { ids: Vec<Id>, text: String },
}

fn progress_kind() -> String {
    crate::progress::KIND.into()
}
