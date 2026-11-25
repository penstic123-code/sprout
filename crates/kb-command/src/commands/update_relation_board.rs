//! update_relation_board：建一块关系白板组件，或在已有的上面加节点、加关系、删除、换布局（roadmap P6 包 ②）。
//! 数据规则在 kb-domain relation_board.rs；这里只组装 Change。走操作日志，可撤销。

use kb_domain::{
    relation_board::{self, Item, Link, RelationBoard},
    Change, Component, Id,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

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
        let node = obj("一个节点：引用已有的卡（card），或只给一个短标签（label）", &[("card", string("已有卡片的 id")), ("label", string("短标签；引用卡片时可省略，默认用卡片标题"))], &[]);
        let link = obj("一条关系", &[("from", string("起点：节点的短名（n1）或标签")), ("to", string("终点：节点的短名或标签")), ("kind", string("关系类型，简短英文词，如 supports、contradicts、causes、depends_on、example_of；删除时可省略"))], &["from", "to"]);
        obj(
            "在对话里讲几个概念之间的联系时，建一块关系白板，或更新已有的一块。节点和关系可以一次给齐，关系里的起点终点写节点的短名或标签（本次新加的节点也算）。",
            &[
                ("component", string("要更新的关系白板组件 id；不填就新建")),
                ("title", string("新建时：这块关系白板讲什么")),
                ("region", string("新建时：放在哪块白板（区域 id 或名字）")),
                ("pos", pair("新建时：中心位置 [x, y]，可省略；放进框时是框里的局部坐标")),
                ("parent", string("新建时：放进哪个框（框的实例 id），要同时给 pos；不写放在根空间。更新时不改所在的空间")),
                ("layout", one_of("布局：force 力导向，radial 放射（第一个节点在中心）", &relation_board::LAYOUTS)),
                ("add_nodes", array("要加的节点；已有同标签或同卡片的节点不重复加", node)),
                ("add_links", array("要加的关系", link.clone())),
                ("remove_nodes", array("要删的节点（短名或标签），连着它的关系一起删", json!({ "type": "string" }))),
                ("remove_links", array("要删的关系（kind 不写就删这两个节点之间的全部）", link)),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let before = match a.component {
            Some(id) => Some(cx.snap.components.get(&id).filter(|c| c.kind == relation_board::KIND).ok_or("找不到这个关系白板组件")?.clone()),
            None => None,
        };
        let (mut comp, mut rb) = match &before {
            Some(c) => (c.clone(), serde_json::from_str::<RelationBoard>(&c.data).map_err(|e| format!("关系白板数据坏了：{e}"))?),
            None => {
                let want = a.region.as_deref().ok_or("新建关系白板要给 region")?;
                let region = cx.snap.regions.values().find(|r| r.name == want || r.id.to_string() == want).ok_or_else(|| format!("找不到白板：{want}"))?;
                let rb = RelationBoard { title: a.title.clone().ok_or("新建关系白板要给 title")?, layout: relation_board::LAYOUTS[0].into(), nodes: Vec::new(), links: Vec::new() };
                // 放进框要写清放在框里哪里；框的白板就是组件的白板。
                let frame = a.parent.as_deref().map(|p| super::frame(cx.snap, p, None)).transpose()?.flatten();
                if a.parent.is_some() && a.pos.is_none() {
                    return Err("放进框要同时给 pos".into());
                }
                // 没给位置就放在区域的左上角：用户之后自己拖。
                let pos = a.pos.unwrap_or([region.bounds[0], region.bounds[1]]);
                (Component { id: new_id(), kind: relation_board::KIND.into(), region: frame.map_or(region.id, |f| f.region), parent: frame.map(|f| f.id), pos, data: String::new() }, rb)
            }
        };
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
        comp.data = serde_json::to_string(&rb).map_err(|e| e.to_string())?;
        let id = comp.id;
        Ok(Plan::write(vec![Change::Component { before, after: Some(comp) }], json!({ "component": id, "nodes": added })))
    }
}
