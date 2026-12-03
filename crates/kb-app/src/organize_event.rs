//! 每日整理推给界面的进度和结果（`Reply::Organize`，聊天栏状态行的整理钮读它，chat/organize.rs）。
//! 整理线程（organize_timer.rs）发：开始 / 换步、做了一类事、跑完（结果或失败原因）。界面只显示，不回头问。

use kb_ai::{Act, OrganizeReport, OrganizeStep, Progress, Status};
use kb_domain::Id;

#[derive(Clone, Debug)]
pub enum Event {
    Step(OrganizeStep),
    Did(Act),
    Done(Result<Summary, String>),
}

/// 一轮整理的结果：数，和结果行点了跳去的那张卡（各取第一张）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub added: usize,
    pub linked: usize,
    pub held: usize,
    pub added_card: Option<Id>,
    pub linked_card: Option<Id>,
}

impl From<Progress> for Event {
    fn from(p: Progress) -> Self {
        match p {
            Progress::Step(s) => Event::Step(s),
            Progress::Did(a) => Event::Did(a),
        }
    }
}

impl Event {
    /// 报告 → 结果。说完（含用户停止、工具调用到上限）是结果；没连上、没密钥、超时这些是失败，原因照 `Status` 的话。已做的操作不管成败都留着（一次撤销）。
    pub fn summary(r: OrganizeReport) -> Result<Summary, String> {
        match r.status {
            Status::Finished | Status::Cancelled | Status::ToolLimit => Ok(Summary {
                added: r.confirmed,
                linked: r.suggested,
                held: r.held,
                added_card: r.touched.confirmed.first().copied(),
                linked_card: r.touched.linked.first().copied(),
            }),
            s => Err(s.to_string()),
        }
    }
}
