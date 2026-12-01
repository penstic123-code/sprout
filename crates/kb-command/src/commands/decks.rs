//! decks（只读）：闪卡首页和卡包一叠要的数（design/recall.md「卡包命令」）。
//! 每个卡包的张数、到期、新 / 学习中 / 记住了、待收都**含子卡包**；收集盒有卡或待收卡才给。
//! 数的是卡，不是笔记：一篇笔记几张卡由 kb-domain card.rs 定（`flashcards::all` 已经按卡展开）。

use std::collections::HashMap;

use kb_domain::{
    deck::{Decks, Mark},
    recall::State,
    Id,
};
use serde_json::{json, Value};

use crate::{clock::now, command::*, flashcards};

pub struct DecksCmd;

/// 一包的数。
#[derive(Default)]
struct Count {
    total: usize,
    due: usize,
    new: usize,
    learning: usize,
    remembered: usize,
    suggested: usize,
}

impl Count {
    fn add(&mut self, c: &flashcards::Card, t: i64) {
        if c.mark == Mark::Suggested {
            self.suggested += 1;
            return;
        }
        self.total += 1;
        self.due += usize::from(c.due.is_some_and(|d| d <= t));
        match c.state {
            State::New => self.new += 1,
            State::Learning => self.learning += 1,
            State::Remembered => self.remembered += 1,
        }
    }

    fn json(&self) -> Value {
        json!({ "total": self.total, "due": self.due, "new": self.new, "learning": self.learning, "remembered": self.remembered, "suggested": self.suggested })
    }
}

impl Command for DecksCmd {
    fn name(&self) -> &'static str {
        "decks"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("闪卡卡包列表和每包的数：张数、到期、新 / 学习中 / 记住了、待收（都含子卡包），以及收集盒。", &[], &[])
    }

    fn plan(&self, cx: &Cx, _args: Value) -> Result<Plan, String> {
        let decks = Decks::read(cx.snap);
        let t = now();
        let mut per: HashMap<Id, Count> = HashMap::new();
        let (mut inbox, mut all) = (Count::default(), Count::default());
        for c in flashcards::all(cx, &decks)? {
            all.add(&c, t);
            // 一张卡算进它所在的包和上面每一层。
            let mut at = c.home;
            if at.is_none() {
                inbox.add(&c, t);
            }
            while let Some(d) = at {
                per.entry(d).or_default().add(&c, t);
                at = decks.get(d).and_then(|d| d.parent);
            }
        }
        let list: Vec<Value> = decks
            .list
            .iter()
            .map(|d| {
                let mut v = per.get(&d.id).map_or_else(|| Count::default().json(), Count::json);
                v["id"] = json!(d.id);
                v["title"] = json!(d.title);
                v["color"] = json!(decks.color(d.id));
                v["parent"] = json!(d.parent);
                if let Some(kb_domain::prop::Value::Text(cover)) = kb_domain::prop::of(cx.snap, d.id, "cover")
                    && !cover.is_empty()
                {
                    v["cover"] = json!(cover);
                }
                v
            })
            .collect();
        // 「未分类」一直给（没有卡也给），页面不必自己兜底；名字和颜色也在这里定。
        let inbox = {
            let mut v = inbox.json();
            v["title"] = json!("未分类");
            v["color"] = json!(cx.settings.recall.inbox_color);
            v
        };
        Ok(Plan::read(json!({ "decks": list, "inbox": inbox, "due_total": all.due, "new_total": all.new })))
    }
}
