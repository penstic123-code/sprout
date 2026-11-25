//! propose_topic：整理发现的一个稳定集群写成 `topic` 卡（草稿），用包含关系连到成员（design/organize.md 涌现主题）。
//! 写 `topic` 是改已有的草稿主题：只换成员和概要，名字和 id 不变。用户把主题发布成 confirmed 就是锁定，这里不再动它。
//! 新主题放在成员最多的那个空间里、成员上方（`[topic] gap`）。整理会话里只记成"待确认"。
//! `topic` 写一张普通卡，是"连接多的卡自己当枢纽"（design/space.md 枢纽怎么来）：只给它加上到成员的包含关系，别的不动。

use std::collections::HashMap;

use kb_domain::{Change, Id, Instance, Node, Note, Relation, RelationKind, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::*};

pub struct ProposeTopic;

/// 主题卡的 kind（主题里 `[kind.topic]` 的外观；整理认它找已有主题）。
pub const KIND: &str = "topic";

#[derive(Deserialize)]
struct Args {
    topic: Option<String>,
    title: Option<String>,
    summary: Option<String>,
    members: Vec<String>,
    /// 这些成员是从哪个草稿主题拆出来的：接受后它们从那个主题里拿出来。
    split_of: Option<String>,
}

impl Command for ProposeTopic {
    fn name(&self) -> &'static str {
        "propose_topic"
    }

    fn schema(&self) -> Value {
        obj(
            "把一组相关的卡归成一个主题（topic 卡，草稿），主题包含这些卡。不写 topic 是新建（要写 title 和 summary）；写 topic 是改已有草稿主题的成员和概要，名字不变；topic 写一张普通卡，是让它自己当枢纽、收下这些卡。已确认的主题是用户锁定的，不能改。",
            &[
                ("topic", string("已有主题的 id，或当枢纽的那张卡；新建时不写")),
                ("title", string("新主题的名字，几个字")),
                ("summary", string("一段概要，写进主题卡正文")),
                ("members", array("成员卡片 id 或标题", string("卡片 id 或标题"))),
                ("split_of", string("拆分时：成员原来所在的草稿主题的 id；这些成员会从它那里拿出来")),
            ],
            &["members"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let members = a.members.iter().map(|m| node_id(cx.snap, m)).collect::<Result<Vec<_>, _>>()?;
        if members.is_empty() || members.iter().any(|m| cx.snap.nodes[m].status.retired()) {
            return Err("成员不能为空，也不能有被合并或取代的卡".into());
        }
        let contains = |from: Id| members.iter().map(move |&m| Relation::new(from, m, RelationKind::Contains));
        let mut changes = Vec::new();
        let from = a.split_of.as_deref().map(|t| node_id(cx.snap, t)).transpose()?;
        let (id, title) = match a.topic {
            Some(t) => {
                let id = node_id(cx.snap, &t)?;
                if cx.snap.nodes[&id].status.retired() {
                    return Err("不能用被合并或取代的卡当主题".into());
                }
                let before = note_of(cx.snap, id);
                if before.node.kind != KIND {
                    // 中心卡当枢纽：加上还没有的包含关系。
                    let mut after = before.clone();
                    after.relations.extend(contains(id).filter(|r| !before.relations.iter().any(|b| b.same_edge(r.from, r.to, &r.kind))));
                    let title = before.node.title.clone();
                    changes.push(Change::Note { before: Some(before), after: Some(tidy(after)) });
                    changes.extend(detach(cx, from, id, &members));
                    if makes_cycle(cx.snap, &changes, id) {
                        return Err("包含关系会成环".into());
                    }
                    return Ok(Plan::write(changes, json!({ "id": id, "summary": format!("「{title}」收下 {} 张卡", members.len()) })));
                }
                if before.node.status != Status::Draft {
                    return Err("只能改草稿主题；已确认的主题是用户锁定的".into());
                }
                let mut after = before.clone();
                if let Some(summary) = a.summary {
                    after.node.body = summary;
                }
                after.relations.retain(|r| r.kind != RelationKind::Contains);
                after.relations.extend(contains(id));
                let title = before.node.title.clone();
                changes.push(Change::Note { before: Some(before), after: Some(tidy(after)) });
                changes.extend(detach(cx, from, id, &members));
                if makes_cycle(cx.snap, &changes, id) {
                    return Err("包含关系会成环".into());
                }
                (id, title)
            }
            None => {
                let title = a.title.filter(|t| !t.trim().is_empty()).ok_or("新主题要写 title")?;
                let body = a.summary.ok_or("新主题要写 summary")?;
                let id = new_id();
                let node = Node { id, kind: KIND.into(), status: Status::Draft, title: title.clone(), body, aliases: vec![] };
                changes.push(Change::Note { before: None, after: Some(tidy(Note { node, relations: contains(id).collect(), props: vec![] })) });
                changes.extend(place(cx, id, &members));
                changes.extend(detach(cx, from, id, &members));
                (id, title)
            }
        };
        Ok(Plan::write(changes, json!({ "id": id, "summary": format!("主题「{title}」：{} 张卡", members.len()) })))
    }
}

/// 拆分：`from` 是仍为草稿的主题（不是 `id` 自己）就把这些成员从它的包含关系里拿掉，免得卡同时属于两个主题；
/// 已确认的主题是用户的，不动。
fn detach(cx: &Cx, from: Option<Id>, id: Id, members: &[Id]) -> Option<Change> {
    let from = from.filter(|f| *f != id && cx.snap.nodes[f].kind == KIND && cx.snap.nodes[f].status == Status::Draft)?;
    let before = note_of(cx.snap, from);
    let mut after = before.clone();
    after.relations.retain(|r| !(r.kind == RelationKind::Contains && members.contains(&r.to)));
    Some(Change::Note { before: Some(before), after: Some(tidy(after)) })
}

/// 成员实例最多的那个空间（同一块白板、同一个框），放在这些成员的水平中点、最上面那张再往上 `gap`；位置是那个空间的局部坐标。
/// 成员都不在白板上就不放。
fn place(cx: &Cx, id: Id, members: &[Id]) -> Option<Change> {
    let on: Vec<&Instance> = cx.snap.instances.iter().filter(|i| members.contains(&i.node)).collect();
    let mut count: HashMap<(Id, Option<Id>), usize> = HashMap::new();
    on.iter().for_each(|i| *count.entry((i.region, i.parent)).or_default() += 1);
    let (region, parent) = count.into_iter().max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))?.0;
    let here: Vec<&&Instance> = on.iter().filter(|i| i.region == region && i.parent == parent).collect();
    let x = here.iter().map(|i| i.pos[0]).sum::<f64>() / here.len() as f64;
    let y = here.iter().map(|i| i.pos[1]).fold(f64::INFINITY, f64::min) - cx.settings.topic.gap;
    Some(Change::Instance { before: None, after: Some(Instance { id: new_id(), node: id, region, parent, pos: [x, y], size: None, style: None, pad: None }) })
}
