//! 快照：某个版本的完整只读状态，画面只读它（architecture.md 第 4 节）。

use std::collections::{BTreeMap, HashMap};

use crate::{link, Bend, Change, Component, Id, Stroke, Instance, Node, Note, Props, Region, Relation, RelationKind, RelationStatus};

/// 系统页的模板名：版面固定、由导航直接进（日程 = plan），不算用户的页面，不进主页的"我的页面"。
pub const SYSTEM_PAGES: &[&str] = &["plan"];

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    /// 全局序号（design/data.md）。
    pub rev: u64,
    pub nodes: HashMap<Id, Node>,
    /// 按 id 排序（`apply` 插入时保持；`instance()` 的二分靠它）。
    pub instances: Vec<Instance>,
    pub regions: HashMap<Id, Region>,
    pub relations: Vec<Relation>,
    /// 组件和笔迹按 id 排（id 按时间递增，所以也是画的先后）。
    pub components: BTreeMap<Id, Component>,
    pub strokes: BTreeMap<Id, Stroke>,
    /// 笔记的属性（design/properties.md）；没有属性的笔记不在表里。
    pub props: HashMap<Id, Props>,
    /// 笔记最后一次被改时的全局序号（`updated` 键，design/properties.md）；只比大小。没有记录的笔记（操作已归档）不在表里。
    pub updated: HashMap<Id, u64>,
    /// 线的手动弯法（design/line-bend.md），按 `Bend::id()`；没弯过的线不在表里。
    pub bends: HashMap<Id, Bend>,
}

impl Snapshot {
    /// 按 id 找实例：`instances` 按 id 排序，二分。
    pub fn instance(&self, id: Id) -> Option<&Instance> {
        self.instances.binary_search_by_key(&id, |i| i.id).ok().map(|k| &self.instances[k])
    }

    /// 全部成员边（父, 子）：已确认的包含关系，不含自己包自己，子节点在且没被合并或取代。"成员"只有这一种读法。
    pub fn member_edges(&self) -> impl Iterator<Item = (Id, Id)> + '_ {
        self.relations
            .iter()
            .filter(|r| r.kind == RelationKind::Contains && r.status == RelationStatus::Confirmed && r.from != r.to)
            .filter(|r| self.nodes.get(&r.to).is_some_and(|n| !n.status.retired()))
            .map(|r| (r.from, r.to))
    }

    /// 枢纽的成员（一个枢纽；整张图都要读时用 `member_edges`，免得每个枢纽扫一遍关系）。
    pub fn members(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.member_edges().filter(move |e| e.0 == id).map(|e| e.1)
    }

    /// 照模板 `template` 建的第一张页面（主页 = "home"，日程 = "plan"）；系统页也找得到。
    pub fn page_from(&self, template: &str) -> Option<&Region> {
        self.templated().filter(|r| r.page.as_deref() == Some(template)).min_by_key(|r| r.id)
    }

    fn templated(&self) -> impl Iterator<Item = &Region> {
        self.regions.values().filter(|r| r.page.is_some())
    }

    /// 直接包含它的卡（`members` 反过来；目标层级往上找所属目标、换父时断开旧父都用它）。
    pub fn parents(&self, id: Id) -> impl Iterator<Item = Id> + '_ {
        self.member_edges().filter(move |e| e.1 == id).map(|e| e.0)
    }

    /// 按名字或 id 字符串找白板：先认 id，再认名字。
    pub fn region_named(&self, s: &str) -> Option<&Region> {
        s.parse::<Id>().ok().and_then(|id| self.regions.get(&id)).or_else(|| self.regions.values().find(|r| r.name == s))
    }

    /// 空间 `space`（框的实例，None = 根空间）里的点 `p` 落在哪块白板。建卡、画笔迹、发消息认的都是这一份。
    /// 在框里就是框所在的白板（框里的局部坐标和区域边界不是一套）；在根空间是边界包含 `p` 的最小区域，
    /// 都不包含就取离 `p` 最近的根空间的卡所在的区域，再没有卡就随便一块。
    pub fn region_at(&self, space: Option<Id>, p: [f64; 2]) -> Option<Id> {
        if let Some(frame) = space {
            return self.instance(frame).map(|i| i.region);
        }
        let area = |b: &[f64; 4]| (b[2] - b[0]) * (b[3] - b[1]);
        let d2 = |q: [f64; 2]| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
        // 页面不在白板的空间里：点永远不落进页面；收集盒的架子也不是白板（shelf.rs），落点不认它。
        let boards = || self.regions.values().filter(|r| r.page.is_none() && r.id != crate::shelf::ID);
        let inside = boards().filter(|r| p[0] >= r.bounds[0] && p[0] <= r.bounds[2] && p[1] >= r.bounds[1] && p[1] <= r.bounds[3]);
        inside
            .min_by(|a, b| area(&a.bounds).total_cmp(&area(&b.bounds)))
            .map(|r| r.id)
            .or_else(|| self.instances.iter().filter(|i| i.parent.is_none() && !crate::shelf::holds(i)).min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region))
            .or_else(|| boards().next().map(|r| r.id))
    }

    /// 快照里的整篇笔记：节点、它发出的语义和包含关系（语义在前，包含在后，和文件里一致）、属性。
    /// 命令层和存储层改一篇笔记前都从这里取"改前"，所以属性不会在别的改动里丢掉。
    pub fn note(&self, id: Id) -> Option<Note> {
        let node = self.nodes.get(&id)?.clone();
        let mine = self.relations.iter().filter(|r| r.from == id);
        let semantic = mine.clone().filter(|r| matches!(r.kind, RelationKind::Semantic(_)));
        let contains = mine.filter(|r| r.kind == RelationKind::Contains);
        Some(Note { node, relations: semantic.chain(contains).cloned().collect(), props: self.props.get(&id).cloned().unwrap_or_default() })
    }

    /// 删掉一篇笔记要的全部改动：笔记本身、它在白板上的实例；被删实例里的子实例、笔迹、组件挂到被删实例的父级，
    /// 位置用被删实例的位置（kb-domain 不依赖 kb-layout，不换算坐标）。只给 kb-store 在软件外删文件用；命令层的删除走 kb-command `notes::remove`（交 `nest::follow` 换算坐标，check-rules R16）。
    pub fn removal(&self, id: Id) -> Vec<Change> {
        let mut changes = vec![Change::Note { before: self.note(id), after: None }];
        let (dead, alive): (Vec<_>, Vec<_>) = self.instances.iter().cloned().partition(|i| i.node == id);
        for i in alive {
            if let Some(d) = dead.iter().find(|d| i.parent == Some(d.id)) {
                changes.push(Change::Instance { before: Some(i.clone()), after: Some(Instance { parent: d.parent, pos: d.pos, ..i }) });
            }
        }
        for d in &dead {
            changes.extend(self.strokes.values().filter(|s| s.parent == Some(d.id)).map(|s| Change::Stroke { before: Some(s.clone()), after: Some(Stroke { parent: d.parent, ..s.clone() }) }));
            changes.extend(self.components.values().filter(|c| c.parent == Some(d.id)).map(|c| Change::Component { before: Some(c.clone()), after: Some(Component { parent: d.parent, ..c.clone() }) }));
        }
        changes.extend(dead.into_iter().map(|i| Change::Instance { before: Some(i), after: None }));
        changes
    }

    /// 标题 -> 用了这个标题的全部笔记（重名时不止一个）。要按标题查很多次时先建一份，别每次线性扫 `nodes`。
    pub fn by_title(&self) -> HashMap<&str, Vec<Id>> {
        let mut out: HashMap<&str, Vec<Id>> = HashMap::new();
        for n in self.nodes.values() {
            out.entry(n.title.as_str()).or_default().push(n.id);
        }
        out
    }

    /// 把一条改动并进快照（纯内存）。命令层的 batch 靠它让后面的命令看到前面的结果；
    /// kb-store 并实例和区域时也走这里，所以两边对"改动落到快照上"只有一种理解。
    /// 双链走和 kb-store 同一条 `link::resolve`；快照里没有文件名，只有标题这一路：恰好一篇同名笔记才连上。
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
                    let titles = link::titles(&n.node.body);
                    if !titles.is_empty() {
                        let by_title = self.by_title();
                        let found: Vec<Id> = titles.into_iter().filter_map(|t| link::resolve(None, by_title.get(t).map_or(&[], Vec::as_slice))).collect();
                        for to in found {
                            if !self.relations.iter().any(|r| r.from == id && r.to == to && r.kind == RelationKind::Reference) {
                                self.relations.push(Relation::new(id, to, RelationKind::Reference));
                            }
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
