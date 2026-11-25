//! 快照：某个版本的完整只读状态，画面只读它（architecture.md 第 4 节）。

use std::collections::{BTreeMap, HashMap};

use crate::{link, Bend, Change, Component, Id, Stroke, Instance, Node, Note, Props, Region, Relation, RelationKind};

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// 全局序号（design/data.md）。
    pub rev: u64,
    pub nodes: HashMap<Id, Node>,
    /// 按 id 排序。
    pub instances: Vec<Instance>,
    pub regions: HashMap<Id, Region>,
    pub relations: Vec<Relation>,
    /// 组件和笔迹按 id 排（id 按时间递增，所以也是画的先后）。
    pub components: BTreeMap<Id, Component>,
    pub strokes: BTreeMap<Id, Stroke>,
    /// 笔记的属性（design/properties.md）；没有属性的笔记不在表里。
    pub props: HashMap<Id, Props>,
    /// 线的手动弯法（design/line-bend.md），按 `Bend::id()`；没弯过的线不在表里。
    pub bends: HashMap<Id, Bend>,
}

impl Snapshot {
    /// 快照里的整篇笔记：节点、它发出的语义和包含关系（语义在前，包含在后，和文件里一致）、属性。
    /// 命令层和存储层改一篇笔记前都从这里取"改前"，所以属性不会在别的改动里丢掉。
    pub fn note(&self, id: Id) -> Option<Note> {
        let node = self.nodes.get(&id)?.clone();
        let mine = self.relations.iter().filter(|r| r.from == id);
        let semantic = mine.clone().filter(|r| matches!(r.kind, RelationKind::Semantic(_)));
        let contains = mine.filter(|r| r.kind == RelationKind::Contains);
        Some(Note { node, relations: semantic.chain(contains).cloned().collect(), props: self.props.get(&id).cloned().unwrap_or_default() })
    }

    /// 把一条改动并进快照（纯内存）。命令层的 batch 靠它让后面的命令看到前面的结果；
    /// kb-store 并实例和区域时也走这里，所以两边对"改动落到快照上"只有一种理解。
    /// 双链按标题解析，规则和 kb-store 一样：恰好一篇同名笔记才连上。
    pub fn apply(&mut self, ch: &Change) {
        match ch {
            Change::Note { before, after } => {
                if let Some(id) = before.as_ref().or(after.as_ref()).map(|n| n.node.id) {
                    self.nodes.remove(&id);
                    self.props.remove(&id);
                    self.relations.retain(|r| r.from != id);
                }
                if let Some(n) = after {
                    let id = n.node.id;
                    for t in link::titles(&n.node.body) {
                        let mut same = self.nodes.values().filter(|x| x.title == t).map(|x| x.id);
                        if let (Some(to), None) = (same.next(), same.next())
                            && !self.relations.iter().any(|r| r.from == id && r.to == to && r.kind == RelationKind::Reference)
                        {
                            self.relations.push(Relation::new(id, to, RelationKind::Reference));
                        }
                    }
                    self.relations.extend(n.relations.iter().cloned());
                    self.nodes.insert(id, n.node.clone());
                    if !n.props.is_empty() {
                        self.props.insert(id, n.props.clone());
                    }
                }
            }
            Change::Instance { before, after } => {
                let id = before.as_ref().or(after.as_ref()).expect("改前改后至少有一个").id;
                self.instances.retain(|i| i.id != id);
                if let Some(i) = after {
                    let at = self.instances.partition_point(|x| x.id < i.id);
                    self.instances.insert(at, i.clone());
                }
            }
            Change::Region { before, after } => {
                if let Some(b) = before {
                    self.regions.remove(&b.id);
                }
                if let Some(r) = after {
                    self.regions.insert(r.id, r.clone());
                }
            }
            Change::Component { before, after } => {
                if let Some(b) = before {
                    self.components.remove(&b.id);
                }
                if let Some(c) = after {
                    self.components.insert(c.id, c.clone());
                }
            }
            Change::Stroke { before, after } => {
                if let Some(b) = before {
                    self.strokes.remove(&b.id);
                }
                if let Some(s) = after {
                    self.strokes.insert(s.id, s.clone());
                }
            }
            Change::Bend { before, after } => {
                if let Some(b) = before {
                    self.bends.remove(&b.id());
                }
                if let Some(b) = after {
                    self.bends.insert(b.id(), b.clone());
                }
            }
            // 会话、消息和复习记录不进快照。
            Change::Session { .. } | Change::Message { .. } | Change::Review { .. } => {}
        }
    }
}
