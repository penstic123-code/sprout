//! 消息内容块（plan.md 7）。新块类型加在这里。
//! 反序列化时遇到不认识的 `type`（例如 3D 版或更新版本写入的块），原样保留为 `Block::Other(Value)`，
//! 写回时原样输出，绝不让整条会话读不出来。

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::Id;

#[derive(Clone, PartialEq, Debug)]
pub enum Block {
    Text { text: String },
    /// 聊天里嵌入的白板：区域 id + 当时的版本号。
    CanvasRef { canvas_id: Id, rev: u64 },
    /// 聊天里嵌入的组件（进度、关系白板……）：组件 id + 当时的版本 + 它的 kind（排版要先知道高度，不等数据取回来）。
    /// 旧库里存的是 `progress_ref`（只有进度组件，没有 kind）。
    ComponentRef { component_id: Id, rev: u64, kind: String },
    /// 模型调用的工具。`input` 是参数的 JSON 文本。
    ToolUse { id: String, name: String, input: String },
    /// 模型的思考块（含签名），界面不显示；下一轮要原样带回去，provider 才不会拒绝。`raw` 是整块的 JSON 文本。
    Thinking { raw: String },
    /// 工具的结果，放在下一条 user 消息里，`id` 对应 `ToolUse` 的 id。版本冲突也原样放这里（`is_error`）。
    ToolResult { id: String, output: String, is_error: bool },
    /// 整理留给用户确认的大改动（design/organize.md 结构变化）：一条命令和它的参数（JSON 文本），
    /// `label` 是给人看的一句话。用户点确认时由 `accept` 命令执行，同一次操作里把 `accepted` 记成 true；
    /// 点拒绝由 `decline` 命令把 `declined` 记成 true（不执行命令；整理不再提同一条）。
    Proposal { tool: String, input: String, label: String, accepted: bool, declined: bool },
    /// 用户发话时附在这条消息最前面的白板概要（design/tokens.md 第 1 节）：只给模型看，界面不画。
    /// 存下来原样重发，请求的前缀才不变（提示缓存、保留思考都靠它）。
    Context { text: String },
    /// 长对话的压缩摘要（design/tokens.md 第 2 节）：折叠了 seq 不大于 `upto` 的消息，由例行活模型写，单独存成一条追加的消息。
    /// 只给模型看：请求从它起、只带 `upto` 之后的消息；旧消息照存不删，界面照常显示，这一块不画。
    Compact { upto: u64, text: String },
    /// AI 演示板的一步（非命令工具 `demo_step` 插在调用的位置，design/ai-demo.md「步骤片」）：演示板（枢纽卡的节点 id）、
    /// 这一步的标题、讲到的卡（节点 id，按落下的先后）、AI 报的这次一共几步（没报是 None；界面把没讲到的画成空心片）。
    /// 卡角小号、指点、步骤片都从这些块现算，板上不另存。目标白板是普通白板时 `board` 是那块板的区域或框实例 id（kb-domain `board::space` 认）。
    DemoStep { board: Id, title: String, cards: Vec<Id>, total: Option<u32> },
    /// 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」）：`ids` 是当时选中的实例 / 区域（界面在那句话下面画小片，
    /// 可以空）；`text` 只给模型看：选中的内容，末尾一句目标白板（星芒钮，每条都带）。
    Picks { ids: Vec<Id>, text: String },
    /// 这一轮是经本机 CLI（Claude Code / Codex）说的：哪一个（`cli`，设置里的写法 claude_code / codex）、它那边的会话 id
    /// （下一句续聊用），和那个会话开始前的最后一条消息序号（它只记得之后的话，白板概要按这个算）。放在回答里；不画，也不发给模型接口。
    /// 旧库里叫 claude_session、没有 cli：照读，当作 Claude Code。
    CliSession { cli: String, session: String, since: u64 },
    /// 每日整理跑完留在"整理"会话里的结果小卡：整轮立即执行的操作 id（从旧到新，撤销整轮就是把它们交给 `Revert`）、
    /// 新增几张（草稿转正）、关联几条（新提议的关系）、这轮动过的卡（节点 id，点开跳过去）。
    Organized { ops: Vec<String>, added: u32, linked: u32, cards: Vec<Id> },
    /// 不认识的内容块（新版本或其他端写入）：原样保留 JSON，读写往返不丢数据。
    Other(Value),
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownBlock {
    Text { text: String },
    CanvasRef { canvas_id: Id, rev: u64 },
    #[serde(alias = "progress_ref")]
    ComponentRef { component_id: Id, rev: u64, #[serde(default = "progress_kind")] kind: String },
    ToolUse { id: String, name: String, input: String },
    Thinking { raw: String },
    ToolResult { id: String, output: String, is_error: bool },
    Proposal { tool: String, input: String, label: String, #[serde(default)] accepted: bool, #[serde(default)] declined: bool },
    Context { text: String },
    Compact { upto: u64, text: String },
    DemoStep { board: Id, title: String, cards: Vec<Id>, #[serde(default, skip_serializing_if = "Option::is_none")] total: Option<u32> },
    Picks { ids: Vec<Id>, text: String },
    #[serde(alias = "claude_session")]
    CliSession { #[serde(default = "claude_code")] cli: String, session: String, since: u64 },
    Organized { ops: Vec<String>, added: u32, linked: u32, cards: Vec<Id> },
}

#[derive(Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum KnownBlockRef<'a> {
    Text { text: &'a str },
    CanvasRef { canvas_id: Id, rev: u64 },
    ComponentRef { component_id: Id, rev: u64, kind: &'a str },
    ToolUse { id: &'a str, name: &'a str, input: &'a str },
    Thinking { raw: &'a str },
    ToolResult { id: &'a str, output: &'a str, is_error: bool },
    Proposal { tool: &'a str, input: &'a str, label: &'a str, accepted: bool, declined: bool },
    Context { text: &'a str },
    Compact { upto: u64, text: &'a str },
    DemoStep { board: Id, title: &'a str, cards: &'a [Id], #[serde(skip_serializing_if = "Option::is_none")] total: Option<u32> },
    Picks { ids: &'a [Id], text: &'a str },
    CliSession { cli: &'a str, session: &'a str, since: u64 },
    Organized { ops: &'a [String], added: u32, linked: u32, cards: &'a [Id] },
}

impl Serialize for Block {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Block::Text { text } => KnownBlockRef::Text { text }.serialize(s),
            Block::CanvasRef { canvas_id, rev } => KnownBlockRef::CanvasRef { canvas_id: *canvas_id, rev: *rev }.serialize(s),
            Block::ComponentRef { component_id, rev, kind } => KnownBlockRef::ComponentRef { component_id: *component_id, rev: *rev, kind }.serialize(s),
            Block::ToolUse { id, name, input } => KnownBlockRef::ToolUse { id, name, input }.serialize(s),
            Block::Thinking { raw } => KnownBlockRef::Thinking { raw }.serialize(s),
            Block::ToolResult { id, output, is_error } => KnownBlockRef::ToolResult { id, output, is_error: *is_error }.serialize(s),
            Block::Proposal { tool, input, label, accepted, declined } => {
                KnownBlockRef::Proposal { tool, input, label, accepted: *accepted, declined: *declined }.serialize(s)
            }
            Block::Context { text } => KnownBlockRef::Context { text }.serialize(s),
            Block::Compact { upto, text } => KnownBlockRef::Compact { upto: *upto, text }.serialize(s),
            Block::DemoStep { board, title, cards, total } => KnownBlockRef::DemoStep { board: *board, title, cards, total: *total }.serialize(s),
            Block::Picks { ids, text } => KnownBlockRef::Picks { ids, text }.serialize(s),
            Block::CliSession { cli, session, since } => KnownBlockRef::CliSession { cli, session, since: *since }.serialize(s),
            Block::Organized { ops, added, linked, cards } => KnownBlockRef::Organized { ops, added: *added, linked: *linked, cards }.serialize(s),
            Block::Other(v) => v.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Block {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(d)?;
        match serde_json::from_value::<KnownBlock>(raw.clone()) {
            Ok(KnownBlock::Text { text }) => Ok(Block::Text { text }),
            Ok(KnownBlock::CanvasRef { canvas_id, rev }) => Ok(Block::CanvasRef { canvas_id, rev }),
            Ok(KnownBlock::ComponentRef { component_id, rev, kind }) => Ok(Block::ComponentRef { component_id, rev, kind }),
            Ok(KnownBlock::ToolUse { id, name, input }) => Ok(Block::ToolUse { id, name, input }),
            Ok(KnownBlock::Thinking { raw }) => Ok(Block::Thinking { raw }),
            Ok(KnownBlock::ToolResult { id, output, is_error }) => Ok(Block::ToolResult { id, output, is_error }),
            Ok(KnownBlock::Proposal { tool, input, label, accepted, declined }) => Ok(Block::Proposal { tool, input, label, accepted, declined }),
            Ok(KnownBlock::Context { text }) => Ok(Block::Context { text }),
            Ok(KnownBlock::Compact { upto, text }) => Ok(Block::Compact { upto, text }),
            Ok(KnownBlock::DemoStep { board, title, cards, total }) => Ok(Block::DemoStep { board, title, cards, total }),
            Ok(KnownBlock::Picks { ids, text }) => Ok(Block::Picks { ids, text }),
            Ok(KnownBlock::CliSession { cli, session, since }) => Ok(Block::CliSession { cli, session, since }),
            Ok(KnownBlock::Organized { ops, added, linked, cards }) => Ok(Block::Organized { ops, added, linked, cards }),
            Err(_) => Ok(Block::Other(raw)),
        }
    }
}

fn progress_kind() -> String {
    crate::progress::KIND.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_block_type_roundtrips_without_breaking_session() {
        let raw = r#"[{"type":"text","text":"你好"},{"type":"spatial_desk_3d","camera":[1,2,3],"tag":"v2"}]"#;
        let blocks: Vec<Block> = serde_json::from_str(raw).expect("未知块不应阻断会话反序列化");
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0], Block::Text { text: "你好".into() });
        assert!(matches!(&blocks[1], Block::Other(v) if v["type"] == "spatial_desk_3d" && v["tag"] == "v2"));
        let back: Vec<Value> = serde_json::from_str(&serde_json::to_string(&blocks).unwrap()).unwrap();
        assert_eq!(back[1]["type"], "spatial_desk_3d");
        assert_eq!(back[1]["camera"], serde_json::json!([1, 2, 3]));
    }
}

/// 旧库的 claude_session 没写是哪个 CLI：那时只有 Claude Code。
fn claude_code() -> String {
    "claude_code".into()
}
