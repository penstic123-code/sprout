//! 每日整理的实时进度（界面状态行的整理钮读它）：整理自己不知道谁在看，只在做到哪一步、做了哪一类事时调一下回调。
//! 一类事 = 一个带工具的调用（聊天事件流里的 `ToolCall`，批量里的每条命令各算一个）；不数结果（成败以操作日志和报告为准），只让界面看到"在动"。

use kb_domain::Id;
use serde_json::Value;

/// 两步（顺序见 organize.rs 头注释）：开头写概念、找隐藏联系算在第一步里。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Connect,
    Tidy,
}

/// 做了哪一类事（转正 = `patch`：整理提示里改 status 用它）。合并、取代、提主题都只是"待确认"（`[organize] confirm`，不执行），合成一类。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Link,
    Excerpt,
    Confirm,
    Propose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    Step(Step),
    Did(Act),
}

impl Act {
    fn of(command: &str) -> Option<Act> {
        Some(match command {
            "suggest" => Act::Link,
            "excerpt" => Act::Excerpt,
            "patch" => Act::Confirm,
            "merge" | "supersede" | "propose_topic" => Act::Propose,
            _ => return None,
        })
    }

    /// 一次工具调用做了哪几类事：`batch` 看里面每条命令（input 是模型给的 JSON 文本）。
    pub fn of_call(name: &str, input: &str) -> Vec<Act> {
        if name != "batch" {
            return Self::of(name).into_iter().collect();
        }
        let v: Value = serde_json::from_str(input).unwrap_or(Value::Null);
        v["commands"].as_array().into_iter().flatten().filter_map(|c| Self::of(c["name"].as_str()?)).collect()
    }
}

/// 一轮整理动过的卡，分成界面行要跳去的几组（报告里带回，`organize.rs` 的 `count` 算）。
#[derive(Debug, Default)]
pub struct Touched {
    /// 草稿转正的卡。
    pub confirmed: Vec<Id>,
    /// 新提议了关系的卡。
    pub linked: Vec<Id>,
}
