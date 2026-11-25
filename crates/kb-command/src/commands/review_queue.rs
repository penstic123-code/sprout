//! review_queue：现在该复习哪些卡（只读，roadmap P12，design/recall.md）。只给标题：闪卡页先只露标题，揭开时再 `read`。
//! 哪些笔记算闪卡：有正文、不是主题卡、没被合并或取代。到期的按到期先后，新卡按建卡先后（id 是 ULID）。

use std::collections::HashMap;

use kb_domain::{Node, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{clock::now, command::*};

use super::propose_topic::KIND as TOPIC_KIND;

pub struct ReviewQueue;

#[derive(Deserialize)]
struct Args {
    limit: Option<usize>,
}

fn is_card(n: &Node) -> bool {
    n.kind != TOPIC_KIND && matches!(n.status, Status::Draft | Status::Confirmed) && !n.body.trim().is_empty()
}

impl Command for ReviewQueue {
    fn name(&self) -> &'static str {
        "review_queue"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("现在该复习的闪卡：到期的卡和还没复习过的新卡，只给标题。", &[("limit", integer("到期卡最多几张，可省略"))], &[])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let s = &cx.settings.recall;
        let last: HashMap<_, _> = cx.store.last_reviews().map_err(|e| e.to_string())?.into_iter().map(|r| (r.node, r)).collect();
        let t = now();
        let mut due: Vec<_> = last.values().filter(|r| r.due <= t && cx.snap.nodes.get(&r.node).is_some_and(is_card)).collect();
        due.sort_by_key(|r| (r.due, r.node));
        let mut fresh: Vec<&Node> = cx.snap.nodes.values().filter(|n| is_card(n) && !last.contains_key(&n.id)).collect();
        fresh.sort_by_key(|n| n.id);
        let card = |id| json!({ "node": id, "title": cx.snap.nodes[&id].title });
        Ok(Plan::read(json!({
            "due": due.iter().take(a.limit.unwrap_or(s.queue)).map(|r| card(r.node)).collect::<Vec<_>>(),
            "new": fresh.iter().take(s.new_per_queue).map(|n| card(n.id)).collect::<Vec<_>>(),
            "due_total": due.len(),
            "new_total": fresh.len(),
        })))
    }
}
