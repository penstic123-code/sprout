//! inbox：收集盒页要的一份（只读，design/inbox.md 第 1、2 节，ui-redesign.md「收集盒规矩」）。
//! 卡 = 存好的查询 `views.inbox` 按 `group`（created 时间 / topics 主题）分好组；每张带角注要的种类、记录时间、正文头几行、
//! 附件名，和建议的去处（卡上的属性 `dest`，写区域名或 id；整理拿不准时写，界面画成空心色签，点一下按 `at` 照办 `place`）。
//! 白板也能在收集盒里（主人 2026-11-26）：一块区域上全是草稿卡 = 还没整理过的材料（聊天"做成白板"、读书白板），算在收集盒；
//! 里面有一张转正了（整理看过或用户确认）就离开。不加状态字段：认法只看卡已有的 `status`。

use std::collections::{HashMap, HashSet};

use kb_domain::{excerpt, markdown, media, prop, Id, RelationKind, Snapshot, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, query};

pub struct Inbox;

/// 建议去处的属性名（登记在 design/inbox.md 第 1 节）。
pub const DEST: &str = "dest";

#[derive(Deserialize)]
struct Args {
    /// created（默认）或 topics。
    group: Option<String>,
}

impl Command for Inbox {
    fn name(&self) -> &'static str {
        "inbox"
    }

    fn schema(&self) -> Value {
        obj(
            "收集盒：没摆上白板的卡按天（created）或按主题（topics）分组，每张带种类、记录时间、正文头几行、附件名（只有附件卡给）、建议去处；另列还在收集盒里的白板（区域上全是草稿）。",
            &[("group", one_of("分组：created 按天（默认），topics 按主题", &["created", "topics"]))],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let group = a.group.unwrap_or_else(|| "created".into());
        let over = kb_domain::prop::Query { group: Some(group), ..Default::default() };
        let q = query::resolve(cx.settings, Some("inbox"), over)?;
        let rows = query::run(cx.snap, &q, &crate::clock::today())?;
        // 闪卡与卡包归闪卡页独立管理，不进入收集盒。
        let keep = |id: &Id| {
            cx.snap
                .nodes
                .get(id)
                .is_some_and(|n| n.kind != kb_domain::deck::KIND && kb_domain::deck::mark(cx.snap, n).is_none())
        };
        let cards: Vec<Id> = rows.cards.into_iter().filter(keep).collect();
        let chars = cx.settings.inbox.text_chars;
        let items: Vec<Value> = cards.iter().map(|id| item(cx, *id, chars)).collect();
        let groups: Vec<Value> = rows
            .groups
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(v, ids)| {
                let ids: Vec<Id> = ids.into_iter().filter(keep).collect();
                (!ids.is_empty()).then(|| json!({ "value": v, "items": ids }))
            })
            .collect();
        Ok(Plan::read(json!({ "waiting": cards.len(), "items": items, "groups": groups, "boards": boards(cx.snap, &cx.settings.space.default_board) })))
    }
}

/// 一张卡：id、标题、种类、记录时间（Unix 秒，ULID 里的）、卡面摘要和附件名（card_face）、建议去处。
fn item(cx: &Cx, id: Id, chars: usize) -> Value {
    let n = &cx.snap.nodes[&id];
    let (text, file) = card_face(&n.body, chars);
    let dest = prop::of(cx.snap, id, DEST).map(|v| v.words().concat()).and_then(|d| d.parse::<Id>().ok().and_then(|i| cx.snap.regions.get(&i)).or_else(|| cx.snap.region_named(&d))).map(|r| json!({ "region": r.id, "name": r.name, "at": spot(cx, r.id) }));
    json!({ "id": id, "title": n.title, "kind": n.kind, "status": n.status.word(), "ts": ts(id), "text": text, "file": file, "dest": dest })
}

/// 一张卡面上的正文摘要（最多 chars 个字）和附件名；收集盒（`inbox` 命令）、目录视图、白板托盘（kb-app）都用它。
/// 什么样的卡算附件卡只在这里定：正文除了指向 `files/` 的链接和图片再没有自己的字，才给附件名（第一个），按附件画；
/// 有自己的字（对话、引着附件的笔记）就只给摘要、不给附件名。附件行不进摘要，夹在话里的链接只留显示文字，标题只留字。
pub fn card_face(body: &str, chars: usize) -> (String, Option<String>) {
    let lines = markdown::lead_lines(body, chars, |l| media::own_words(l).is_some());
    let text: String = lines.iter().filter_map(|l| media::own_words(l)).collect::<Vec<_>>().join(" ").chars().take(chars).collect();
    let file = if text.is_empty() { media::links(body).into_iter().next().map(|(_, name)| name) } else { None };
    (text, file)
}

#[cfg(test)]
mod tests {
    use super::card_face;

    #[test]
    fn only_a_card_without_its_own_words_is_an_attachment_card() {
        // 导入的对话卡：末尾链着原导出文件，卡面是对话摘要。
        let chat = "## 1 · 我\n\n种什么花好？\n\n[conversations.json](<../files/conversations.json>)\n";
        assert_eq!(card_face(chat, 120), ("1 · 我 种什么花好？".into(), None));
        // 话里夹着附件链接：只留显示文字。
        let note = "数据见 [表](<../files/土壤 记录 (三月).pdf>) 第二页。\n";
        assert_eq!(card_face(note, 120), ("数据见 表 第二页。".into(), None));
        // 只有附件：文件名带空格、括号也是整个。
        let only = "[土壤](<../files/土壤 记录 (三月).pdf>)\n";
        assert_eq!(card_face(only, 120), (String::new(), Some("土壤 记录 (三月).pdf".into())));
        assert_eq!(card_face("![](<../files/阳台 照片 (1).png>)\n", 120), (String::new(), Some("阳台 照片 (1).png".into())));
    }
}

/// 照建议放过去时的落点（excerpt 的 board 也用它）：区域根空间里离已有卡的中心最近的空位（spot.rs，`[space] slot` 当卡的大小）。
pub(super) fn spot(cx: &Cx, region: Id) -> [f64; 2] {
    crate::spot::room_in(cx.snap, &cx.settings.space, region, None, None, cx.settings.space.slot, &cx.busy()).pos
}

/// 收集盒里的白板：区域上有卡、而且全是草稿（主白板不算收集盒白板）；加上没保留的演示板（带 frame）。新的在前（区域 id 里的时间）。first：开它时镜头对准的那张；book：读书白板的书卡（别的白板是 null）。
fn boards(snap: &Snapshot, default_board: &str) -> Vec<Value> {
    let mut on: HashMap<Id, Vec<Id>> = HashMap::new();
    for i in snap.instances.iter().filter(|i| kb_domain::board::on_map(snap, i)) {
        on.entry(i.region).or_default().push(i.node);
    }
    let book_of: HashMap<Id, Id> = snap.relations.iter().filter(|x| x.live() && x.kind == RelationKind::Semantic(excerpt::RELATION.into())).map(|x| (x.from, x.to)).collect();
    let mut out: Vec<(Id, Value)> = on
        .into_iter()
        .filter_map(|(r, nodes)| {
            let region = snap.regions.get(&r)?;
            // 架子不是一块白板，它上面的每个框各算一块（下面）。
            if region.name == default_board || r == kb_domain::shelf::ID {
                return None;
            }
            let notes: HashSet<Id> = nodes.iter().copied().filter(|n| snap.nodes.contains_key(n)).collect();
            let draft = !notes.is_empty() && notes.iter().all(|n| snap.nodes[n].status == Status::Draft);
            // 读书白板：卡是同一本书的摘录（`excerpt_of`），带上书卡 id，收集盒点开它回这本书的阅读页（reading.md 第 2 节）。
            let book = nodes.iter().find_map(|n| book_of.get(n)).copied();
            draft.then(|| (r, json!({ "region": r, "name": region.name, "count": notes.len(), "first": nodes[0], "ts": ts(r), "book": book })))
        })
        .collect();
    // AI 演示板（design/ai-demo.md）：没保留的一块一条，不管里面是不是草稿；frame 是它的框实例，点开单独打开。
    for node in snap.nodes.values().filter(|n| kb_domain::demo::is_demo(n)) {
        let Some(f) = snap.instances.iter().find(|i| i.node == node.id) else { continue };
        let inside: Vec<Id> = snap.instances.iter().filter(|i| i.parent == Some(f.id)).map(|i| i.node).collect();
        let first = inside.first().copied().unwrap_or(node.id);
        out.push((node.id, json!({ "region": f.region, "name": node.title, "count": inside.len(), "first": first, "ts": ts(node.id), "book": null, "frame": f.id })));
    }
    // 收回收集盒的子白板、单张与架子读书白板（架子根上的 group 框，kb-domain shelf.rs）：一块一条，显示成一块白板而不是一堆散卡；
    // 独立地图（kind == map）列在地图下拉，不列在收集盒；收回收集盒的单张卡（非框）也不是白板。
    // 和演示板一样带 frame，拖出来就是把这个框 `move` 回白板。排序用框实例 id（收回时不换 id，就按摆上白板的时间）。
    for f in snap.instances.iter().filter(|i| kb_domain::shelf::holds(i) && i.parent.is_none()) {
        let Some(node) = snap.nodes.get(&f.node) else { continue };
        if node.kind == kb_domain::board::MAP || !kb_domain::board::is_frame(snap, f) {
            continue;
        }
        let inside: Vec<Id> = snap.instances.iter().filter(|i| i.parent == Some(f.id)).map(|i| i.node).collect();
        let book = inside.iter().find_map(|n| book_of.get(n)).copied();
        out.push((f.id, json!({ "region": f.region, "name": node.title, "count": inside.len(), "first": inside.first().copied().unwrap_or(f.node), "ts": ts(f.id), "book": book, "frame": f.id })));
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.into_iter().map(|(_, v)| v).collect()
}

/// ULID 里的毫秒时间换成 Unix 秒。
fn ts(id: Id) -> i64 {
    (id.millis() / 1000) as i64
}
