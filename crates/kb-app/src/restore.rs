//! 数据库重建之后的白板：笔记回来了，位置没有。

use kb_command::{Ctx, Engine};
use kb_domain::{Actor, Store};
use kb_store::Vault;
use serde_json::json;

/// 恢复出来的笔记放进的区域名。
const REGION: &str = "恢复的笔记";

fn restorable(snap: &kb_domain::Snapshot, n: &kb_domain::Node) -> bool {
    !n.status.retired()
        && !matches!(n.kind.as_str(), kb_domain::deck::KIND | kb_command::TOPIC_KIND | kb_domain::board::KIND | kb_domain::board::MAP)
        && kb_domain::deck::mark(snap, n) != Some(kb_domain::deck::Mark::Suggested)
}

/// 白板位置回不来：笔记从 Markdown 重建好了，但没有任何实例。活着的笔记（没被合并、取代、扔掉，且不是卡包/主题/框/地图或待收闪卡）全放进一个区域，
/// 先摆成方格，再走命令层的 `arrange`（力导向，有关系的靠近）。区域和主题的划分以后由每日整理做。
/// 摆不上去就回错（调用方打日志），不 panic。
pub fn board(vault: &Vault, engine: &Engine) -> Result<(), String> {
    let snap = vault.snapshot();
    let mut ids: Vec<_> = snap.nodes.values().filter(|n| restorable(&snap, n)).map(|n| (n.title.clone(), n.id)).collect();
    if ids.is_empty() {
        return Ok(());
    }
    ids.sort();
    let spacing = kb_theme::load(&[]).map_err(|e| format!("内置主题读不了：{e}"))?.layout.spacing;
    let cols = (ids.len() as f64).sqrt().ceil() as usize;
    let user = Ctx::new(Actor::User);
    // 同一批里两次 place 到一个新区域会建两个区域：先放一个建出区域，再放其余。
    let places: Vec<_> = ids.iter().enumerate().map(|(i, (_, id))| json!({ "name": "place", "args": { "node": id, "region": REGION, "new": true, "pos": [(i % cols) as f64 * spacing, (i / cols) as f64 * spacing] } })).collect();
    for batch in [&places[..1], &places[1..]] {
        if !batch.is_empty() {
            engine.exec("batch", json!({ "commands": batch }), &user).map_err(|e| format!("重建白板失败：{e}"))?;
        }
    }
    let region = engine.store().snapshot().region_named(REGION).map(|r| r.id).ok_or("重建白板失败：区域没建出来")?;
    engine.exec("arrange", json!({ "region": region, "spacing": spacing }), &user).map_err(|e| format!("重建白板排布失败：{e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use kb_domain::{deck, Id, Node, Snapshot, Status};

    use super::restorable;

    fn node(id: u128, kind: &str, status: Status) -> Node {
        Node { id: Id(id), kind: kind.into(), status, title: format!("n{id}"), body: String::new(), aliases: Vec::new() }
    }

    #[test]
    fn restorable_filters_structural_retired_and_suggested_flashcards() {
        let mut snap = Snapshot::default();
        let plain = node(1, kb_domain::node::NOTE, Status::Confirmed);
        let card = node(2, kb_domain::node::NOTE, Status::Draft);
        let suggested = node(3, kb_domain::node::NOTE, Status::Draft);
        let retired = node(4, kb_domain::node::NOTE, Status::Trashed { at: 0 });
        let deck_node = node(5, kb_domain::deck::KIND, Status::Confirmed);
        let topic_node = node(6, kb_command::TOPIC_KIND, Status::Confirmed);
        let group_node = node(7, kb_domain::board::KIND, Status::Confirmed);
        let map_node = node(8, kb_domain::board::MAP, Status::Confirmed);

        for n in [&plain, &card, &suggested, &retired, &deck_node, &topic_node, &group_node, &map_node] {
            snap.nodes.insert(n.id, n.clone());
        }
        snap.props.insert(card.id, vec![(deck::MARK.into(), deck::Mark::Card.raw())]);
        snap.props.insert(suggested.id, vec![(deck::MARK.into(), deck::Mark::Suggested.raw())]);

        assert!(restorable(&snap, &plain));
        assert!(restorable(&snap, &card));
        assert!(!restorable(&snap, &suggested));
        assert!(!restorable(&snap, &retired));
        assert!(!restorable(&snap, &deck_node));
        assert!(!restorable(&snap, &topic_node));
        assert!(!restorable(&snap, &group_node));
        assert!(!restorable(&snap, &map_node));
    }
}
