//! "导入的资料"那一枝（纯函数，不画东西；design/space.md「第三种视图」）：带来源记录的卡 → 一棵文件夹树。
//! 文件夹照来源原样一层层展开，连拖进来的最外层；不同位置的同名文件夹分开（按位置指纹）。单个文件直接归在根下；
//! AI 对话按每次导入分一组，组里按对话日期排；投递口收的归一组。只看卡上的记录，和卡放没放上白板无关。
//! 快照每换一版重建一次；记录的解析按原文缓存着，几千张时只有改过的那几张重解。

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, Snapshot, origin};

pub const TITLE: &str = "导入的资料";
const CHATS: &str = "AI 对话";
const DROPS: &str = "投递口";
/// 根那一格的键。
pub const ROOT: u64 = 0;

#[derive(Debug, Default)]
pub struct Folder {
    pub key: u64,
    pub name: String,
    /// 树行右端的淡字：同名的几个最外层写导入日期，对话组写导入时间。
    pub note: String,
    /// 直接在这一层的卡。
    pub cards: Vec<Id>,
    pub kids: Vec<Folder>,
}

/// 卡 → 解过的来源记录（连原文一起记，原文没变就不重解）。
#[derive(Default)]
pub struct Cache(HashMap<Id, (String, Arc<origin::Origin>)>);

impl Cache {
    fn of(&mut self, id: Id, raw: &str) -> Option<Arc<origin::Origin>> {
        if let Some((have, o)) = self.0.get(&id)
            && have == raw
        {
            return Some(o.clone());
        }
        let o = Arc::new(origin::Origin::parse(raw)?);
        self.0.insert(id, (raw.to_string(), o.clone()));
        Some(o)
    }
}

/// 搭树时用：子层按（排序用的名字, 键）排好。
#[derive(Default)]
struct Node {
    name: String,
    at: String,
    cards: Vec<(String, Id)>,
    kids: BTreeMap<(String, u64), Node>,
}

impl Node {
    fn child(&mut self, key: u64, name: &str, at: &str) -> &mut Node {
        let n = self.kids.entry((name.to_lowercase(), key)).or_default();
        if n.name.is_empty() {
            n.name = name.to_string();
        }
        if n.at.is_empty() || at < n.at.as_str() {
            n.at = at.to_string();
        }
        n
    }

    fn done(mut self, key: u64) -> Folder {
        self.cards.sort();
        let cards = self.cards.into_iter().map(|c| c.1).collect();
        Folder { key, name: self.name, note: String::new(), cards, kids: self.kids.into_iter().map(|((_, k), n)| n.done(k)).collect() }
    }
}

fn hash(parts: &[&str]) -> u64 {
    // 根占 0。
    kb_domain::fnv64(&parts.join("\0")).max(1)
}

/// "2026-11-30T14:05" → "11-30 14:05"。
fn short(at: &str) -> String {
    at.get(5..).unwrap_or(at).replace('T', " ")
}

/// 没有任何导入过的卡是 None（树里就不出这个根）。
pub fn build(snap: &Snapshot, cache: &mut Cache) -> Option<Folder> {
    let mut root = Node { name: TITLE.into(), ..Node::default() };
    // 对话组按导入时间排、投递口一组，都排在文件夹后面。
    let (mut chats, mut drops) = (Node::default(), Node::default());
    for (&id, props) in &snap.props {
        let Some(raw) = kb_domain::prop::get(props, origin::KEY) else { continue };
        if snap.nodes.get(&id).is_none_or(|n| n.status.retired()) {
            continue;
        }
        let Some(o) = cache.of(id, raw) else { continue };
        let file = o.path.to_lowercase();
        match o.from {
            origin::From::File => root.cards.push((file, id)),
            origin::From::Drop => drops.cards.push((format!("{}{file}", o.at), id)),
            origin::From::Chat => {
                // 排序键：导入时间在前，同一时刻的两批按批次分开。
                let key = hash(&["chat", &o.batch]);
                let group = chats.child(key, &format!("{}\u{1}{}", o.at, o.batch), &o.at);
                // 同一天的按 id（按对话开始时间生成）。
                group.cards.push((format!("{}\u{1}{id}", o.date.as_deref().unwrap_or("")), id));
            }
            origin::From::Folder => {
                let mut prefix = format!("folder\0{}\0{}", o.place, o.root);
                let mut node = root.child(hash(&[&prefix]), &o.root, &o.at);
                for name in o.folders() {
                    prefix.push('\0');
                    prefix.push_str(name);
                    node = node.child(hash(&[&prefix]), name, &o.at);
                }
                let name = o.path.rsplit('/').next().unwrap_or(&o.path).to_lowercase();
                node.cards.push((name, id));
            }
        }
    }
    if root.cards.is_empty() && root.kids.is_empty() && chats.kids.is_empty() && drops.cards.is_empty() {
        return None;
    }
    let tops: Vec<(String, u64, String)> = root.kids.iter().map(|((low, k), n)| (low.clone(), *k, n.at.clone())).collect();
    let mut out = root.done(ROOT);
    for f in &mut out.kids {
        if tops.iter().filter(|t| t.0 == f.name.to_lowercase()).count() > 1 {
            f.note = tops.iter().find(|t| t.1 == f.key).map(|t| short(&t.2)).unwrap_or_default();
        }
    }
    for ((_, key), mut group) in chats.kids {
        group.name = CHATS.into();
        let note = short(&group.at);
        out.kids.push(Folder { note, ..group.done(key) });
    }
    if !drops.cards.is_empty() {
        drops.name = DROPS.into();
        out.kids.push(drops.done(hash(&["drop"])));
    }
    Some(out)
}

pub fn find(f: &Folder, key: u64) -> Option<&Folder> {
    if f.key == key { Some(f) } else { f.kids.iter().find_map(|k| find(k, key)) }
}

/// 选中的这一层和它下面的，按树的顺序，各一节：（键, 节头：从选中层往下的路径, 卡）。没有直接的卡的层不出节。
pub fn sections(at: &Folder) -> Vec<(u64, String, &[Id])> {
    fn walk<'a>(f: &'a Folder, title: String, below: &str, out: &mut Vec<(u64, String, &'a [Id])>) {
        if !f.cards.is_empty() {
            out.push((f.key, title, &f.cards));
        }
        for k in &f.kids {
            let name = if k.note.is_empty() { k.name.clone() } else { format!("{} {}", k.name, k.note) };
            let path = if below.is_empty() { name } else { format!("{below} / {name}") };
            walk(k, path.clone(), &path, out);
        }
    }
    let mut out = Vec::new();
    walk(at, at.name.clone(), "", &mut out);
    out
}

/// 装得下这些卡的最深一层：从根到它的键（给"查看"：展开沿路各层、选中最后一个）。一张都认不到就停在根。
pub fn holding(root: &Folder, cards: &[Id]) -> Vec<u64> {
    let want: HashSet<Id> = cards.iter().copied().collect();
    // 每层往下一共装着几张要找的。
    fn count(f: &Folder, want: &HashSet<Id>, out: &mut HashMap<u64, usize>) -> usize {
        let n = f.cards.iter().filter(|c| want.contains(c)).count() + f.kids.iter().map(|k| count(k, want, out)).sum::<usize>();
        out.insert(f.key, n);
        n
    }
    let mut under = HashMap::new();
    let total = count(root, &want, &mut under);
    let mut path = vec![root.key];
    let mut at = root;
    while total > 0
        && let Some(next) = at.kids.iter().find(|k| under[&k.key] == total)
    {
        path.push(next.key);
        at = next;
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Node as Card, Status, origin::{From, Origin}};

    fn put(snap: &mut Snapshot, n: u128, from: From, root: &str, place: &str, path: &str, batch: &str, date: Option<&str>) {
        snap.nodes.insert(Id(n), Card { id: Id(n), kind: "note".into(), status: Status::Confirmed, title: format!("{n}"), body: String::new(), aliases: vec![] });
        let o = Origin { batch: batch.into(), at: format!("2026-11-30T14:0{batch}"), from, root: root.into(), place: place.into(), path: path.into(), date: date.map(Into::into) };
        snap.props.insert(Id(n), vec![(origin::KEY.into(), o.raw())]);
    }

    #[test]
    fn folders_keep_their_shape_and_same_names_at_different_places_stay_apart() {
        let mut snap = Snapshot::default();
        assert!(build(&snap, &mut Cache::default()).is_none());
        put(&mut snap, 1, From::Folder, "笔记", "aa", "只有子夹/更深/甲.md", "1", None);
        put(&mut snap, 2, From::Folder, "笔记", "bb", "乙.md", "2", None);
        put(&mut snap, 3, From::Folder, "笔记", "aa", "丙.md", "3", None);
        put(&mut snap, 4, From::Chat, "c.json", "", "c.json", "4", Some("2025-02-01"));
        put(&mut snap, 5, From::Chat, "c.json", "", "c.json", "4", Some("2024-01-01"));
        put(&mut snap, 6, From::File, "单.md", "", "单.md", "5", None);
        let t = build(&snap, &mut Cache::default()).unwrap();
        let shape: Vec<(String, Vec<u128>)> = sections(&t).into_iter().map(|(_, n, c)| (n, c.iter().map(|i| i.0).collect())).collect();
        let want: Vec<(&str, Vec<u128>)> = vec![
            ("导入的资料", vec![6]),
            ("笔记 11-30 14:01", vec![3]),
            ("笔记 11-30 14:01 / 只有子夹 / 更深", vec![1]),
            ("笔记 11-30 14:02", vec![2]),
            ("AI 对话 11-30 14:04", vec![5, 4]),
        ];
        // 两个"笔记"按指纹分开；先后按指纹算出的键，不要求。
        let mut got = shape.clone();
        got.sort();
        let mut want: Vec<(String, Vec<u128>)> = want.into_iter().map(|(a, b)| (a.to_string(), b)).collect();
        want.sort();
        assert_eq!(got, want);
        let deepest = holding(&t, &[Id(1)]);
        assert_eq!(find(&t, *deepest.last().unwrap()).unwrap().name, "更深");
        assert_eq!(holding(&t, &[Id(1), Id(2)]), [ROOT]);
    }
}
