//! confirm_relation：用户确认一条建议关系（suggested → confirmed），来源记录留着。走操作日志，可撤销。

use kb_domain::RelationStatus;
use serde_json::Value;

use crate::{command::*, notes::*};

pub struct ConfirmRelation;

impl Command for ConfirmRelation {
    fn name(&self) -> &'static str {
        "confirm_relation"
    }

    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("确认一条 AI 提议的关系（只在用户明确要求时用）。", &edge_props(), &["from", "to", "type"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        restate(cx, &args, RelationStatus::Confirmed)
    }
}
