//! suggest：提议一条关系。关系还没有"状态"字段（P7b ①），所以先用类型名前缀 `suggested_` 标出"AI 提议、等用户确认"；
//! 等关系有了 status，这里改成写 `status: suggested` 即可，调用方（整理的提示词、工具定义）不变。

use serde_json::Value;

use crate::{command::*, commands::connect::Connect};

pub struct Suggest;

/// 提议关系的类型名前缀。
pub const PREFIX: &str = "suggested_";

impl Command for Suggest {
    fn name(&self) -> &'static str {
        "suggest"
    }

    fn schema(&self) -> Value {
        obj("提议两张卡之间有一条关系（等用户确认，不是定论）。type 是关系名，如 supports、example_of。", &[("from", string("起点卡片 id 或标题")), ("to", string("终点卡片 id 或标题")), ("type", string("关系名"))], &["from", "to", "type"])
    }

    fn plan(&self, cx: &Cx, mut args: Value) -> Result<Plan, String> {
        let kind = args["type"].as_str().ok_or("缺少 type")?.to_string();
        if kind == "child" {
            return Err("包含关系不用提议，直接 connect".into());
        }
        args["type"] = Value::String(format!("{PREFIX}{kind}"));
        Connect.plan(cx, args)
    }
}
