//! 卡包命令共用的小查找（design/recall.md「卡包」）：认卡包、认闪卡、改属性成一条 Change，以及读命令共用的"每张卡现在怎样"。
//! 键名和读法在 kb-domain `deck.rs`，这里不另写。

use std::collections::HashMap;

use kb_domain::{
    deck::{self, Decks, Mark},
    prop,
    recall::{self, Review},
    Change, Id, Props, Snapshot,
};

use crate::{command::Cx, notes::node_id};

/// 参数里的卡包（id 或名字）。
pub fn deck_id(snap: &Snapshot, s: &str) -> Result<Id, String> {
    let id = node_id(snap, s)?;
    // 退场（已合并）的卡包不认：认了，卡会悄悄落回收集盒。
    Decks::read(snap).get(id).map(|_| id).ok_or_else(|| format!("不是卡包：{s}"))
}

/// 参数里的闪卡（含待收卡），和它的标记。
pub fn card_id(snap: &Snapshot, s: &str) -> Result<(Id, Mark), String> {
    let id = node_id(snap, s)?;
    deck::mark(snap, &snap.nodes[&id]).map(|m| (id, m)).ok_or_else(|| format!("不是闪卡：{s}"))
}

/// 卡包颜色只能是设置里可选的那几种（黄色留给收集盒，不在里面）。
pub fn check_color(cx: &Cx, color: Option<&str>) -> Result<(), String> {
    let colors = &cx.settings.recall.deck_colors;
    match color {
        Some(c) if !colors.iter().any(|x| x == c) => Err(format!("卡包颜色只能是：{}", colors.join("、"))),
        _ => Ok(()),
    }
}

/// 写进 `deck` 属性的原文；None = 删掉（回收集盒 / 成顶层）。
pub fn deck_raw(deck: Option<Id>) -> Option<String> {
    deck.map(|d| prop::text_raw(&d.to_string()))
}

/// 改一篇笔记的属性；没变就不出改动。`changes` 里已经有这篇的改动时接着改那一条，免得同一次操作里两条互相覆盖。
pub fn edit_props(snap: &Snapshot, changes: &mut Vec<Change>, id: Id, f: impl FnOnce(&mut Props)) {
    if let Some(Change::Note { after: Some(n), .. }) = changes.iter_mut().find(|c| matches!(c, Change::Note { after: Some(n), .. } if n.node.id == id)) {
        f(&mut n.props);
        return;
    }
    let before = snap.note(id).expect("调用方已确认节点存在");
    let mut after = before.clone();
    f(&mut after.props);
    if after != before {
        changes.push(Change::Note { before: Some(before), after: Some(after) });
    }
}

/// 一张闪卡现在的样子，读命令（decks、deck_cards）共用。
pub struct Card {
    pub id: Id,
    pub mark: Mark,
    /// 所在的包；None = 收集盒。
    pub home: Option<Id>,
    pub state: recall::State,
    /// 下次复习时间（Unix 秒）；新卡没有。
    pub due: Option<i64>,
}

/// 全部闪卡（含待收卡），按 id 排。复习记录从存储读，所以调用的命令要标 `reads_store`。
pub fn all(cx: &Cx, decks: &Decks) -> Result<Vec<Card>, String> {
    let last: HashMap<Id, Review> = cx.store.last_reviews().map_err(|e| e.to_string())?.into_iter().map(|r| (r.node, r)).collect();
    let days = cx.settings.recall.verified_days;
    Ok(deck::cards(cx.snap)
        .into_iter()
        .map(|(id, mark)| {
            let r = last.get(&id);
            Card { id, mark, home: decks.home(cx.snap, id), state: recall::state(r, days), due: r.map(|r| r.due) }
        })
        .collect())
}
