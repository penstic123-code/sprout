//! 闪卡复习的数据和记忆曲线（roadmap P12，design/recall.md）。
//! 调度用 FSRS-5（open-spaced-repetition，MIT），公式照 fsrs4anki wiki「The Algorithm」；参数（19 个权重、目标记忆率、最长间隔）是设置，不写在这里。
//! 一次复习一条 `Review`，里面直接存复习后的记忆状态：当前状态 = 这张卡最新的那条，撤销就是删掉那条，上一条自然成为当前。

use serde::{Deserialize, Serialize};

use crate::Id;

/// 用户自评。数值 1–4 是 FSRS 公式里的 G。闪卡页只有三档（忘了 / 模糊 / 记得 = again / hard / good），
/// `review` 命令也只收这三档；`Easy` 留着只为读得懂老记录、公式完整（design/recall.md「状态和评分」）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl Grade {
    fn g(self) -> f64 {
        match self {
            Grade::Again => 1.0,
            Grade::Hard => 2.0,
            Grade::Good => 3.0,
            Grade::Easy => 4.0,
        }
    }
}

/// 一次复习，存在 `review` 表里（只在库里，没有 Markdown）。时间都是 Unix 秒。
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Review {
    pub id: Id,
    pub node: Id,
    /// 笔记里的哪张卡（card.rs 的卡片 id）；空 = 整篇一张卡，老记录也读成这个。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub card: String,
    pub at: i64,
    pub grade: Grade,
    /// 复习后的稳定度（天）：记忆率掉到 90% 要多少天。
    pub stability: f64,
    /// 复习后的难度，1–10。
    pub difficulty: f64,
    /// 下次复习时间。
    pub due: i64,
}

/// FSRS 参数，来自设置 `[recall]`。
#[derive(Clone, Debug, Deserialize)]
pub struct Params {
    pub weights: [f64; 19],
    /// 目标记忆率：到期那天还记得的概率。
    pub retention: f64,
    pub max_interval_days: f64,
}

const DECAY: f64 = -0.5;
/// 让 R(S, S) = 0.9 的常数：0.9^(1/DECAY) - 1 = 19/81。是公式的一部分，不是可调参数。
const FACTOR: f64 = 19.0 / 81.0;
const DAY: f64 = 86_400.0;

/// 过了 `days` 天后还记得的概率（遗忘曲线）。
pub fn retrievability(days: f64, stability: f64) -> f64 {
    (1.0 + FACTOR * days / stability).powf(DECAY)
}

/// 新的一次复习：`last` 是这张卡上一次（没有就是新卡）。
pub fn schedule(p: &Params, last: Option<&Review>, id: Id, node: Id, card: String, grade: Grade, now: i64) -> Review {
    let w = &p.weights;
    let g = grade.g();
    let init_d = |g: f64| (w[4] - (w[5] * (g - 1.0)).exp() + 1.0).clamp(1.0, 10.0);
    let (stability, difficulty) = match last {
        None => (w[grade as usize], init_d(g)),
        Some(r) => {
            let (s, d) = (r.stability, r.difficulty);
            let days = ((now - r.at) as f64 / DAY).max(0.0);
            let next_d = d - w[6] * (g - 3.0) * (10.0 - d) / 9.0;
            let d2 = (w[7] * init_d(4.0) + (1.0 - w[7]) * next_d).clamp(1.0, 10.0);
            let s2 = if days < 1.0 {
                // 同一天里再复习：短期公式。
                s * (w[17] * (g - 3.0 + w[18])).exp()
            } else {
                let rr = retrievability(days, s);
                if grade == Grade::Again {
                    let long = w[11] * d.powf(-w[12]) * ((s + 1.0).powf(w[13]) - 1.0) * (w[14] * (1.0 - rr)).exp();
                    long.min(s / (w[17] * w[18]).exp())
                } else {
                    let hard = if grade == Grade::Hard { w[15] } else { 1.0 };
                    let easy = if grade == Grade::Easy { w[16] } else { 1.0 };
                    s * (1.0 + w[8].exp() * (11.0 - d) * s.powf(-w[9]) * ((w[10] * (1.0 - rr)).exp() - 1.0) * hard * easy)
                }
            };
            (s2, d2)
        }
    };
    let stability = stability.max(0.01);
    // 到期时记忆率正好掉到目标值的那天；按整天排，至少一天。
    let days = (stability / FACTOR * (p.retention.powf(1.0 / DECAY) - 1.0)).round().clamp(1.0, p.max_interval_days);
    Review { id, node, card, at: now, grade, stability, difficulty, due: now + (days * DAY) as i64 }
}

/// 复习结果写回学习进度时的状态：忘了是"存在疑问"；稳定度够长（设置 verified_days）才算"已验证"；其余是"练习中"。
/// 证据是用户自评，所以按 progress.rs 的规矩可以推到 verified。
pub fn progress_state(r: &Review, verified_days: f64) -> crate::progress::State {
    use crate::progress::State;
    match r.grade {
        Grade::Again => State::Questioning,
        _ if r.stability >= verified_days => State::Verified,
        _ => State::Practicing,
    }
}

/// 闪卡的状态（闪卡页的状态点和筛选）。"到期"是另一维，看最新一条的 `due`。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    New,
    Learning,
    Remembered,
}

/// 由最新一条复习定：没复习过 = 新；稳定度到 `remembered_days`（设置 verified_days，和学习进度"已验证"同一个数）= 记住了。
pub fn state(last: Option<&Review>, remembered_days: f64) -> State {
    match last {
        None => State::New,
        Some(r) if r.stability >= remembered_days => State::Remembered,
        Some(_) => State::Learning,
    }
}
