//! 命令 bend：给一条关系的线写或清掉手动弯法（design/line-bend.md）。只是布局，和 move 一样 AI 也能调。

use kb_domain::{Bend as Shape, Change, RelationKind};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::node_id};

pub struct Bend;

#[derive(Deserialize)]
struct Args {
    from: String,
    to: String,
    r#type: String,
    /// [沿弦, 离弦]，按两头卡片中心连成的弦记；不写 = 回到自动走线。
    at: Option<[f32; 2]>,
}

impl Command for Bend {
    fn name(&self) -> &'static str {
        "bend"
    }

    fn schema(&self) -> Value {
        obj(
            "让一条关系的线弯过一点，或回到自动走线。点按两头卡片中心连成的弦记：[沿弦比例, 离弦比例]，[0.5, 0.2] 是从中点往弦的一侧偏出弦长的五分之一。",
            &[("from", id("起点卡片 id 或标题")), ("to", id("终点卡片 id 或标题")), ("type", string("语义关系的类型，如 supports")), ("at", pair(&format!("[沿弦, 离弦]，每项绝对值不超过 {}；不写就是回到自动走线", kb_domain::bend::REACH)))],
            &["from", "to", "type"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let (from, to) = (node_id(cx.snap, &a.from)?, node_id(cx.snap, &a.to)?);
        if a.at.is_some_and(|at| !Shape::fits(at)) {
            return Err(format!("at 两项都要是有限数，绝对值不超过 {}", kb_domain::bend::REACH));
        }
        let kind = RelationKind::Semantic(a.r#type);
        // 只弯画得出来的线：被拒绝的关系不画，弯它没有意义。
        if !cx.snap.relations.iter().any(|r| r.same_edge(from, to, &kind) && r.live()) {
            return Err("这两张卡之间没有这种关系".into());
        }
        let before = cx.snap.bends.get(&Shape::id_of(from, to, &kind)).cloned();
        // 同一行可能还记着别的版本的字段（paperdesk 的线型线色）：只换弯法，那些留着。
        let after = Shape::edit(before.as_ref(), from, to, kind, a.at);
        let changes = if before == after { Vec::new() } else { vec![Change::Bend { before, after }] };
        Ok(Plan::write(changes, json!({ "from": from, "to": to })))
    }
}
