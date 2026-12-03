//! 子白板自己的颜色（design/ui-redesign.md「区域色」）：嵌在别的框里的框，没有自己的色板时不跟着外面一个色。
//! 规矩只在这里一份：沿设置 `[space] tints` 的顺序取第一个"外面那个框的色、同一个框里别的子白板的色"都没用过的；
//! 都用过了就取兄弟里用得最少的，永远不取外面那个框的色。取到的写成框实例自己的 `tint`（和浮条调色盘写的同一处），
//! 所以稳定、主人随时能改；已经有自己 `tint` 的框（主人挑的）一律不动。
//! `Engine::plan` 每次规划完调 `follow`（界面、AI、CLI、MCP 都走这里）；`backfill` 给旧库补一遍（命令 `tint_boards`）。

use std::collections::{HashMap, HashSet};

use kb_domain::{board::is_board, Change, Id, Instance, Node, Snapshot};

use crate::settings::SpaceSettings;

/// 样式覆盖文本里写的 `tint`（命令层不认识主题，只认这一项）。
fn own_tint(style: Option<&str>) -> Option<String> {
    let table: toml::Table = style?.parse().ok()?;
    table.get("tint")?.as_str().map(String::from)
}

/// 把 `tint` 写进样式覆盖文本：放在最前面，免得落进后面某个 `[表]` 里。
fn with_tint(style: Option<&str>, tint: &str) -> String {
    format!("tint = \"{tint}\"\n{}", style.unwrap_or_default())
}

/// 取色：见模块说明。色板为空，或只剩外面那个框的色时没得取。
fn pick<'a>(palette: &'a [String], parent: Option<&str>, siblings: &[String]) -> Option<&'a String> {
    let free = palette.iter().filter(|c| Some(c.as_str()) != parent);
    free.clone().find(|c| !siblings.contains(c)).or_else(|| free.min_by_key(|c| siblings.iter().filter(|s| s == c).count()))
}

/// 规划完以后的实例状态（改动盖在快照上，不复制整库）。
struct After<'a> {
    snap: &'a Snapshot,
    inst: HashMap<Id, &'a Instance>,
    kids: HashMap<Id, Vec<Id>>,
    notes: HashMap<Id, &'a Node>,
    /// 这一趟给框取到的色。
    given: HashMap<Id, String>,
}

impl<'a> After<'a> {
    fn new(snap: &'a Snapshot, changes: &'a [Change]) -> Self {
        let mut inst: HashMap<Id, &Instance> = snap.instances.iter().map(|i| (i.id, i)).collect();
        let mut notes: HashMap<Id, &Node> = HashMap::new();
        for c in changes {
            match c {
                Change::Instance { before, after } => {
                    if let Some(b) = before {
                        inst.remove(&b.id);
                    }
                    if let Some(a) = after {
                        inst.insert(a.id, a);
                    }
                }
                Change::Note { after: Some(n), .. } => _ = notes.insert(n.node.id, &n.node),
                _ => {}
            }
        }
        let mut kids: HashMap<Id, Vec<Id>> = HashMap::new();
        for i in inst.values() {
            if let Some(p) = i.parent {
                kids.entry(p).or_default().push(i.id);
            }
        }
        After { snap, inst, kids, notes, given: HashMap::new() }
    }

    fn is_frame(&self, i: &Instance) -> bool {
        let node = self.notes.get(&i.node).copied().or_else(|| self.snap.nodes.get(&i.node));
        self.kids.contains_key(&i.id) || node.is_some_and(is_board)
    }

    /// 框现在画成什么色：自己的；根空间的框没有就用所在区域的；嵌着的没有自己的就是没有（画面不再借外面的）。
    fn tint(&self, i: &Instance) -> Option<String> {
        self.given.get(&i.id).cloned().or_else(|| own_tint(i.style.as_deref())).or_else(|| match i.parent {
            None => own_tint(self.snap.regions.get(&i.region)?.style.as_deref()),
            Some(_) => None,
        })
    }

    fn depth(&self, i: &Instance) -> usize {
        // 万一数据里有环，走到走不动就停。
        std::iter::successors(i.parent.and_then(|p| self.inst.get(&p)), |p| p.parent.and_then(|q| self.inst.get(&q))).take(self.inst.len()).count()
    }

    /// 给这些嵌着的框各取一个色（外层先取，里层看得到外层新取的；同层按位置再按 id，结果稳定），返回取到的 实例 → 色。
    fn assign(&mut self, mut todo: Vec<Id>, palette: &[String]) -> HashMap<Id, String> {
        todo.sort_by(|x, y| {
            let (a, b) = (self.inst[x], self.inst[y]);
            self.depth(a).cmp(&self.depth(b)).then(a.parent.cmp(&b.parent)).then(a.pos[1].total_cmp(&b.pos[1])).then(a.pos[0].total_cmp(&b.pos[0])).then(a.id.cmp(&b.id))
        });
        let mut out = HashMap::new();
        for id in todo {
            let Some(parent) = self.inst[&id].parent.and_then(|p| self.inst.get(&p)) else { continue };
            let used: Vec<String> = self.kids[&parent.id].iter().filter(|k| **k != id).filter_map(|k| self.inst.get(k)).filter(|s| self.is_frame(s)).filter_map(|s| self.tint(s)).collect();
            let Some(tint) = pick(palette, self.tint(parent).as_deref(), &used).cloned() else { continue };
            self.given.insert(id, tint.clone());
            out.insert(id, tint);
        }
        out
    }
}

/// 把取到的色写进改动：这个实例这一趟已经有改动的改它的 after，没有的补一条。
fn write(snap: &Snapshot, changes: &mut Vec<Change>, given: HashMap<Id, String>) {
    let mut given: Vec<(Id, String)> = given.into_iter().collect();
    given.sort();
    for (id, tint) in given {
        let hit = changes.iter_mut().find_map(|c| match c {
            Change::Instance { after: Some(a), .. } if a.id == id => Some(a),
            _ => None,
        });
        match hit {
            Some(a) => a.style = Some(with_tint(a.style.as_deref(), &tint)),
            None => {
                let Some(before) = snap.instance(id) else { continue };
                let after = Instance { style: Some(with_tint(before.style.as_deref(), &tint)), ..before.clone() };
                changes.push(Change::Instance { before: Some(before.clone()), after: Some(after) });
            }
        }
    }
}

/// 这一趟新嵌进框里的框（新建在框里、拖进框里、换了父级），加上因此成了框的嵌着的卡：没有自己的色就取一个。
pub fn follow(snap: &Snapshot, changes: &mut Vec<Change>, cfg: &SpaceSettings) {
    let moved: HashSet<Id> = changes
        .iter()
        .filter_map(|c| match c {
            Change::Instance { before, after: Some(a) } if a.parent.is_some() && before.as_ref().is_none_or(|b| b.parent != a.parent) => Some(a.id),
            _ => None,
        })
        .collect();
    if moved.is_empty() {
        return;
    }
    let mut now = After::new(snap, changes);
    let holders = moved.iter().filter_map(|id| now.inst.get(id)?.parent);
    let todo: Vec<Id> = moved
        .iter()
        .copied()
        .chain(holders)
        .collect::<HashSet<Id>>()
        .into_iter()
        .filter(|id| now.inst.get(id).is_some_and(|i| i.parent.is_some() && now.is_frame(i) && own_tint(i.style.as_deref()).is_none()))
        .collect();
    let given = now.assign(todo, &cfg.tints);
    write(snap, changes, given);
}

/// 旧库补一遍：每个嵌着、没有自己色的框取一个（命令 `tint_boards`，每个库只跑一次）。
pub fn backfill(snap: &Snapshot, cfg: &SpaceSettings) -> Vec<Change> {
    let mut now = After::new(snap, &[]);
    let todo: Vec<Id> = now.inst.values().filter(|i| i.parent.is_some() && now.is_frame(i) && own_tint(i.style.as_deref()).is_none()).map(|i| i.id).collect();
    let given = now.assign(todo, &cfg.tints);
    let mut changes = Vec::new();
    write(snap, &mut changes, given);
    changes
}
