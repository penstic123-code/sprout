//! 会话事件：界面和命令行都只读这个流。出错、取消、超时、断网、密钥错误也是事件（状态），不 panic、不卡住调用方。

use std::fmt;

use kb_domain::Id;

use crate::Local;

#[derive(Clone, PartialEq, Debug)]
pub enum Status {
    /// 模型说完了。
    Finished,
    Cancelled,
    NoKey,
    BadKey,
    Offline,
    Timeout,
    /// 达到本轮工具调用上限。
    ToolLimit,
    /// 输出被 max_output_tokens 截断。
    Truncated,
    /// 被安全分类器拒绝。
    Refused,
    /// 以下三种只出在本机 CLI 那两条路（带着是哪一个）：没装、没登录、订阅额度用完。
    NoCli(Local),
    CliLogin(Local),
    CliLimit(Local),
    /// 选的本机 CLI 还在后台检查（装没装、登没登录），这时不发，也不退到别的连接。
    Checking,
    Failed(String),
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Finished => f.write_str("完成"),
            Self::Cancelled => f.write_str("已取消"),
            Self::NoKey => f.write_str("没有密钥"),
            Self::BadKey => f.write_str("密钥无效"),
            Self::Offline => f.write_str("离线"),
            Self::Timeout => f.write_str("超时"),
            Self::ToolLimit => f.write_str("工具调用达上限"),
            Self::Truncated => f.write_str("输出被截断"),
            Self::Refused => f.write_str("被拒绝"),
            Self::NoCli(c) => write!(f, "没找到 {}", c.name()),
            Self::CliLogin(c) => write!(f, "{} 未登录", c.name()),
            Self::CliLimit(c) => write!(f, "{} 额度用完", c.name()),
            Self::Checking => f.write_str("正在检查连接"),
            Self::Failed(m) => write!(f, "失败：{m}"),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum SessionEvent {
    /// 文字增量，追加到当前 TextBlock。
    Text(String),
    ToolCall { id: String, name: String, input: String },
    ToolResult { id: String, output: String, is_error: bool },
    /// `embed` 在消息当前位置插入了一块白板。
    Canvas { canvas_id: Id, rev: u64 },
    /// `update_progress`、`update_relation_board` 成功后在消息当前位置插入那个组件当时的样子。
    Component { component_id: Id, rev: u64, kind: String },
    /// `demo_step` 在演示板上摆好了这一步，在消息当前位置插入步骤块（design/ai-demo.md）。
    DemoStep { board: Id, title: String, cards: Vec<Id>, total: Option<u32> },
    /// 这一轮改了白板的操作 id（按发生顺序），在 Done 之前发一次；界面把它们记成"一次动作"，一键撤销。
    Action(Vec<String>),
    /// 最后一个事件，必有且只有一个。
    Done(Status),
}
