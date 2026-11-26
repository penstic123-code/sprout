//! 进度组件的数据和纯规则（roadmap P5 包 ②）：学习或任务的状态、可选的明确分母、每次更新的证据。
//! 存在 Component::data 里（kind = "progress"）。画法在 kb-scene components/progress.rs，命令在 kb-command update_progress.rs。

use serde::{Deserialize, Serialize};

use crate::{prop::Value, view::Row, Id};

pub const KIND: &str = "progress";

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Track {
    Learning,
    Task,
}

/// 两条轨道各自的状态。学习：未开始 → 已介绍 → 存在疑问 / 练习中 → 已验证；任务：待办 → 进行中 / 阻塞 → 完成 / 取消。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NotStarted,
    Introduced,
    Questioning,
    Practicing,
    Verified,
    Todo,
    Doing,
    Blocked,
    Done,
    Cancelled,
}

pub const STATES: [State; 10] =
    [State::NotStarted, State::Introduced, State::Questioning, State::Practicing, State::Verified, State::Todo, State::Doing, State::Blocked, State::Done, State::Cancelled];

impl State {
    pub fn track(self) -> Track {
        match self {
            State::NotStarted | State::Introduced | State::Questioning | State::Practicing | State::Verified => Track::Learning,
            _ => Track::Task,
        }
    }

    /// 序列化名，也是主题 [component.progress.state.<名>] 的键和命令参数的取值。
    pub fn key(self) -> &'static str {
        match self {
            State::NotStarted => "not_started",
            State::Introduced => "introduced",
            State::Questioning => "questioning",
            State::Practicing => "practicing",
            State::Verified => "verified",
            State::Todo => "todo",
            State::Doing => "doing",
            State::Blocked => "blocked",
            State::Done => "done",
            State::Cancelled => "cancelled",
        }
    }

    /// 界面上显示的词。
    pub fn word(self) -> &'static str {
        match self {
            State::NotStarted => "未开始",
            State::Introduced => "已介绍",
            State::Questioning => "存在疑问",
            State::Practicing => "练习中",
            State::Verified => "已验证",
            State::Todo => "待办",
            State::Doing => "进行中",
            State::Blocked => "阻塞",
            State::Done => "完成",
            State::Cancelled => "取消",
        }
    }
}

/// 证据从哪来。AI 讲过（message）不等于掌握：只有用户自评或问答结果能把学习推到"已验证"。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Proof {
    SelfReport,
    Quiz,
    Message,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub kind: Proof,
    pub note: String,
    /// 对应的聊天消息（有就记）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<Id>,
    /// 这次更新后的状态，留作历史。
    pub state: State,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Progress {
    pub title: String,
    pub track: Track,
    pub state: State,
    /// 明确的分子分母（例如 5 节里学完 2 节）。没有就不画百分比：未知进度不猜。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u32>,
    /// 每次更新一条，从旧到新。
    #[serde(default)]
    pub evidence: Vec<Evidence>,
}

impl Progress {
    /// 只有分母明确（大于 0）才有比例。
    pub fn fraction(&self) -> Option<f32> {
        match (self.done, self.total) {
            (Some(d), Some(t)) if t > 0 => Some(d.min(t) as f32 / t as f32),
            _ => None,
        }
    }

    /// 视图里的一行（`progress` 来源，design/views.md）：`id` 是进度组件的 id；props 里 state（界面词）、track（键），有明确分子分母才有 done、total。
    pub fn row(&self, id: Id) -> Row {
        let mut props = vec![("state".to_string(), Value::Text(self.state.word().into())), ("track".to_string(), Value::Text(if self.track == Track::Learning { "learning" } else { "task" }.into()))];
        if let (Some(d), Some(t)) = (self.done, self.total) {
            props.push(("done".into(), Value::Number(d.to_string())));
            props.push(("total".into(), Value::Number(t.to_string())));
        }
        Row { id, title: self.title.clone(), props, ..Row::default() }
    }

    /// AI 每轮读的一行概要。
    pub fn summary(&self) -> String {
        let count = match (self.done, self.total) {
            (Some(d), Some(t)) => format!(" {d}/{t}"),
            _ => String::new(),
        };
        format!("「{}」{}{count}", self.title, self.state.word())
    }
}

/// 一次更新合不合规矩：状态要属于这条轨道；"已验证"必须有用户自评或问答结果作证据。
pub fn check(track: Track, state: State, proof: Proof) -> Result<(), String> {
    if state.track() != track {
        return Err(format!("状态 {} 不属于这条进度的轨道", state.key()));
    }
    if state == State::Verified && proof == Proof::Message {
        return Err("讲过不等于掌握：只有用户自评（self_report）或问答结果（quiz）能推到 verified".into());
    }
    Ok(())
}
