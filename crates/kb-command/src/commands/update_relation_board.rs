//! update_relation_board：建一块关系白板组件，或在已有的上面加节点、加关系、删除、换布局（roadmap P6 包 ②）。
//! 数据规则在 kb-domain relation_board.rs；这里只组装 Change。走操作日志，可撤销。

use kb_domain::{
    relation_board::{self, Item, Link, RelationBoard},
    Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use super::component::{open_or_new, save, At};
use crate::command::*;

pub struct UpdateRelationBoard;

#[derive(Deserialize)]
struct NodeArg {
    label: Option<String>,
    card: Option<Id>,
}

#[derive(Deserialize)]
struct LinkArg {
    from: String,
    to: String,
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Args {
    component: Option<Id>,
    title: Option<String>,
    region: Option<String>,
    pos: Option<[f64; 2]>,
    parent: Option<String>,
    layout: Option<String>,
    #[serde(default)]
    add_nodes: Vec<NodeArg>,
    #[serde(default)]
    add_links: Vec<LinkArg>,
    #[serde(default)]
    remove_nodes: Vec<String>,
    #[serde(default)]
    remove_links: Vec<LinkArg>,
}

impl Command for UpdateRelationBoard {
    fn name(&self) -> &'static str {
        "update_relation_board"
    }

    fn schema(&self) -> Value {
        let node = obj("card 或 label 至少一个", &[("card", id("已有卡片")), ("label", string("短标签，有 card 时默认用卡片标题"))], &[]);
        let link = obj("", &[("from", string("节点短名（n1）或标签")), ("to", string("节点短名或标签")), ("kind", string("简短英文词，如 supports、contradicts、causes、depends_on、example_of；删除时可省略"))], &["from", "to"]);
        obj_placed(
            "讲几个概念的联系时建或改关系白板。节点、关系可一次给齐，起点终点写节点短名或标签（本次新加的也算）。",
            &[
                ("component", id("要改的组件 id，不填新建")),
                ("title", string("新建时：主题")),
                ("layout", one_of("force 力导向，radial 放射（第一个节点居中）", &relation_board::LAYOUTS)),
                ("add_nodes", array("同标签或同卡片的不重复加", node)),
                ("add_links", array("要加的关系", link.clone())),
                ("remove_nodes", array("节点短名或标签，连带删它的关系", json!({ "type": "string" }))),
                ("remove_links", array("kind 不写删两节点间全部", link)),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let at = At { region: a.region.as_deref(), pos: a.pos, parent: a.parent.as_deref() };
        let make = || Ok(RelationBoard { title: a.title.clone().ok_or("新建关系白板要给 title")?, layout: relation_board::LAYOUTS[0].into(), nodes: Vec::new(), links: Vec::new() });
        let (before, comp, mut rb) = open_or_new(cx, relation_board::KIND, "关系白板组件", a.component, at, make)?;
        if let Some(t) = a.title.filter(|_| before.is_some()) {
            rb.title = t;
        }
        if let Some(l) = a.layout {
            rb.layout = l;
        }
        let mut added = Vec::new();
        for n in a.add_nodes {
            let card = n.card.map(|id| cx.snap.nodes.get(&id).ok_or_else(|| format!("找不到卡片：{id}"))).transpose()?;
            let label = n.label.or_else(|| card.map(|c| c.title.clone())).ok_or("节点要给 card 或 label")?;
            let same = rb.nodes.iter().find(|i| (card.is_some() && i.card == n.card) || (card.is_none() && i.label == label));
            let key = match same {
                Some(i) => i.key.clone(),
                None => {
                    let key = rb.next_key();
                    rb.nodes.push(Item { key: key.clone(), label: label.clone(), card: n.card });
                    key
                }
            };
            added.push(json!({ "key": key, "label": label }));
        }
        let key_of = |rb: &RelationBoard, name: &str| rb.find(name).map(|i| i.key.clone()).ok_or_else(|| format!("关系白板里没有节点：{name}"));
        for l in a.add_links {
            let (from, to) = (key_of(&rb, &l.from)?, key_of(&rb, &l.to)?);
            let kind = l.kind.ok_or("加关系要给 kind")?;
            let link = Link { from, to, kind };
            if !rb.links.contains(&link) {
                rb.links.push(link);
            }
        }
        for l in a.remove_links {
            let (from, to) = (key_of(&rb, &l.from)?, key_of(&rb, &l.to)?);
            rb.links.retain(|x| !(x.from == from && x.to == to && l.kind.as_ref().is_none_or(|k| k == &x.kind)));
        }
        for name in a.remove_nodes {
            let key = key_of(&rb, &name)?;
            rb.nodes.retain(|n| n.key != key);
            rb.links.retain(|l| l.from != key && l.to != key);
        }
        let id = comp.id;
        Ok(Plan::write(vec![save(before, comp, &rb)?], json!({ "component": id, "nodes": added })))
    }
}
