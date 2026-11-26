//! usage_days：最近几天的模型用量（只读，个人页的 AI 卡，design/tokens.md 第 7 节）。
//! 每天、每种活、每个模型一行：请求数、四项 token、花费（美元，按 `[usage]` 的价目折；价目里没有的模型是 null）。
//! 用量表不进快照，所以读存储（`reads_store`）。

use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct UsageDays;

#[derive(Deserialize)]
struct Args {
    days: Option<u32>,
}

/// 不写 days 时给最近一个月。
const DAYS: u32 = 31;

impl Command for UsageDays {
    fn name(&self) -> &'static str {
        "usage_days"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "最近几天的模型用量：每天、每种活（chat、routine……）、每个模型一行，给请求数、token 和花费（美元）。",
            &[("days", integer("最近多少天（含今天），默认 31"))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let rows = cx.store.usage_days(a.days.unwrap_or(DAYS).max(1)).map_err(|e| e.to_string())?;
        let price = &cx.settings.usage;
        Ok(Plan::read(json!({
            "days": rows.iter().map(|u| json!({
                "day": u.day,
                "task": u.task,
                "model": u.model,
                "requests": u.requests,
                "input": u.tokens.input,
                "cache_write": u.tokens.cache_write,
                "cache_read": u.tokens.cache_read,
                "output": u.tokens.output,
                "cost": price.cost(&u.model, &u.tokens),
            })).collect::<Vec<_>>(),
        })))
    }
}
