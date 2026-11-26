//! 卡包和闪卡标记的键与读法（design/recall.md「卡包」）。全在笔记属性里，不加表：
//! 闪卡 = `flashcard: true`（`suggested` 是 AI 出的待收卡），卡包 = `kind: deck` 的笔记，
//! 卡和子卡包都用 `deck: <卡包 id>` 指向所在的包。为什么不用包含关系：它和白板的框绑着，卡包不该牵动白板。

use std::collections::{HashMap, HashSet};

use crate::{prop, Id, Node, Snapshot};

/// 卡包笔记的 kind。
pub const KIND: &str = "deck";
/// 闪卡标记的属性名。
pub const MARK: &str = "flashcard";
/// 所在卡包的属性名（卡和子卡包共用）。
pub const DECK: &str = "deck";
/// 卡包颜色的属性名（区域色名）。
pub const COLOR: &str = "color";
/// AI 出的卡指向来源笔记的语义关系。
pub const SOURCE: &str = "card_of";
const SUGGESTED: &str = "suggested";

/// 闪卡标记：是闪卡，或 AI 出的、等用户收下的卡。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Card,
    Suggested,
}

impl Mark {
    /// 写进属性的原文。
    pub fn raw(self) -> String {
        prop::text_raw(match self {
            Mark::Card => "true",
            Mark::Suggested => SUGGESTED,
        })
    }
}

/// 一个属性的原文。
pub fn raw<'a>(props: &'a [(String, String)], key: &str) -> Option<&'a str> {
    props.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn props<'a>(snap: &'a Snapshot, id: Id) -> &'a [(String, String)] {
    snap.props.get(&id).map_or(&[], |p| p.as_slice())
}

/// 这张卡的闪卡标记；卡包笔记、已退场的卡没有。
pub fn mark(snap: &Snapshot, n: &Node) -> Option<Mark> {
    if n.kind == KIND || n.status.retired() {
        return None;
    }
    match prop::value(raw(props(snap, n.id), MARK)?) {
        prop::Value::Bool(true) => Some(Mark::Card),
        prop::Value::Text(t) if t == SUGGESTED => Some(Mark::Suggested),
        _ => None,
    }
}

/// `deck` 属性写的 id（不管它指向的是不是卡包）。
fn deck_ref(snap: &Snapshot, id: Id) -> Option<Id> {
    match prop::value(raw(props(snap, id), DECK)?) {
        prop::Value::Text(t) => t.parse().ok(),
        _ => None,
    }
}

pub struct Deck {
    pub id: Id,
    pub title: String,
    /// 上一层；顶层是 None。读的时候已经去掉了指向不存在 / 不是卡包的，和成环的。
    pub parent: Option<Id>,
    /// 自己写的颜色；生效颜色用 `Decks::color`。
    pub color: Option<String>,
}

/// 全部卡包，按 id 排（就是建包的先后）。
pub struct Decks {
    pub list: Vec<Deck>,
    at: HashMap<Id, usize>,
}

impl Decks {
    pub fn read(snap: &Snapshot) -> Decks {
        let mut list: Vec<Deck> = snap
            .nodes
            .values()
            .filter(|n| n.kind == KIND && !n.status.retired())
            .map(|n| Deck {
                id: n.id,
                title: n.title.clone(),
                parent: deck_ref(snap, n.id),
                color: raw(props(snap, n.id), COLOR).map(|r| r.trim().trim_matches('"').to_string()).filter(|c| !c.is_empty()),
            })
            .collect();
        list.sort_by_key(|d| d.id);
        let at: HashMap<Id, usize> = list.iter().enumerate().map(|(k, d)| (d.id, k)).collect();
        // 手改文件可能写出不存在的上一层或环：往上走不到顶层的卡包一律当顶层（命令本身造不出环）。
        let parents: Vec<Option<Id>> = list.iter().map(|d| d.parent.filter(|p| at.contains_key(p))).collect();
        for k in 0..list.len() {
            let mut seen = HashSet::new();
            let mut cur = parents[k];
            while let Some(p) = cur {
                if !seen.insert(p) || p == list[k].id {
                    break;
                }
                cur = parents[at[&p]];
            }
            list[k].parent = if cur.is_none() { parents[k] } else { None };
        }
        Decks { list, at }
    }

    pub fn get(&self, id: Id) -> Option<&Deck> {
        self.at.get(&id).map(|&k| &self.list[k])
    }

    /// 卡（或卡包）所在的包；None = 收集盒（卡）或顶层（卡包）。
    pub fn home(&self, snap: &Snapshot, id: Id) -> Option<Id> {
        match self.get(id) {
            Some(d) => d.parent,
            None => deck_ref(snap, id).filter(|d| self.at.contains_key(d)),
        }
    }

    /// 生效颜色：自己写的，没写就往上找。
    pub fn color(&self, id: Id) -> Option<&str> {
        let d = self.get(id)?;
        d.color.as_deref().or_else(|| d.parent.and_then(|p| self.color(p)))
    }

    /// 这个包和它下面所有层的包。
    pub fn under(&self, id: Id) -> HashSet<Id> {
        let mut out = HashSet::from([id]);
        let mut grew = true;
        while grew {
            grew = false;
            for d in &self.list {
                if d.parent.is_some_and(|p| out.contains(&p)) && out.insert(d.id) {
                    grew = true;
                }
            }
        }
        out
    }
}

/// 全部闪卡（含待收卡）和它们的标记，按 id 排。
pub fn cards(snap: &Snapshot) -> Vec<(Id, Mark)> {
    let mut out: Vec<(Id, Mark)> = snap.nodes.values().filter_map(|n| mark(snap, n).map(|m| (n.id, m))).collect();
    out.sort_by_key(|c| c.0);
    out
}
