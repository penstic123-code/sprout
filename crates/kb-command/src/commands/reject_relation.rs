//! reject_relation：用户拒绝一条建议关系（suggested → rejected）。留在 frontmatter 里不画，正文没变就不再提议。可撤销。

use kb_domain::RelationStatus;
use serde_json::Value;

use crate::{command::*, notes::*};

pub struct RejectRelation;

impl Command for RejectRelation {
    fn name(&self) -> &'static str {
        "reject_relation"
    }

    fn traits(&self) -> Traits {
        Traits { user_only: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("拒绝一条 AI 提议的关系（只在用户明确要求时用）。", &edge_props(), &["from", "to", "type"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        restate(cx, &args, RelationStatus::Rejected)
    }
}
