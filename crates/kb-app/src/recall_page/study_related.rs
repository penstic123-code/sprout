//! 复习页的「相关」一行：揭开答案后，卡下方一排小片，列出和这张卡连着的卡（它指向的、指向它的、有关系线相连的），点一枚在右边开一扇单卡小窗。
//! 这里只管两件事：从快照里取相关的卡（`of`）、把它们排成一行（`lay`）；摆在哪在 study_place.rs，画和点击在 study.rs。
//! 小片的样子和排版复用 kb-ui 的 `chips_layout` / `draw_chips`（聊天里选中的小片同一份），一行放不下的收成末尾的"+N"，点它展开到 `MORE_ROWS` 行。

use kb_domain::{Id, Snapshot, deck};
use kb_theme::Theme;
use kb_ui::{Chip, ChipsLayout, Measure, Ui, chips_layout};

/// 点"+N"后最多展开几行（再多还是"+N"）。
pub const MORE_ROWS: usize = 2;

/// 和这张卡相连的卡：双链和语义关系两个方向都算（包含关系是白板的框、不算；被拒绝的不算），去重，按标题排。
/// 已退场的、卡包笔记不列。
pub fn of(snap: &Snapshot, node: Id) -> Vec<Id> {
    let mut ids: Vec<Id> = snap
        .relations
        .iter()
        .filter(|r| r.live() && !r.kind.is_structure())
        // 书已由「原文」打开，不重复放在关联笔记里。
        .filter(|r| !(r.from == node && matches!(&r.kind, kb_domain::RelationKind::Semantic(t) if t == kb_domain::excerpt::RELATION)))
        .filter_map(|r| match (r.from == node, r.to == node) {
            (true, false) => Some(r.to),
            (false, true) => Some(r.from),
            _ => None,
        })
        .filter(|n| snap.nodes.get(n).is_some_and(|x| !x.status.retired() && x.kind != deck::KIND))
        .collect();
    ids.sort_by(|a, b| snap.nodes[a].title.cmp(&snap.nodes[b].title).then(a.cmp(b)));
    ids.dedup();
    ids
}

/// 取相关卡的显示文字（有标题用标题，无标题取正文首行短摘录，保证不画出空白无字胶囊）。
pub fn items(snap: &Snapshot, ids: &[Id]) -> Vec<(Id, String)> {
    ids.iter()
        .map(|&id| {
            let label = snap
                .nodes
                .get(&id)
                .map(crate::card_face::chip_title)
                .unwrap_or_else(|| "摘录".to_string());
            (id, label)
        })
        .collect()
}

/// 小片的数据（没有缩影色线）。
pub fn chips<'a>(items: &'a [(Id, String)]) -> Vec<Chip<'a>> {
    items.iter().map(|(_, title)| Chip { title: title.as_str(), frame: false, color: None }).collect()
}

/// 排成最多 `rows` 行，宽 width 物理像素（d 是像素比）；返回排版（逻辑像素；`rows` 实际行数、`h` 高）。
pub fn lay(ui: &mut Ui, theme: &Theme, m: &mut dyn Measure, chips: &[Chip], width: f32, d: f32, rows: usize) -> ChipsLayout {
    let looks = ui.chip_looks().max_rows(rows);
    chips_layout(&looks, theme, width / d, chips, false, false, 0.0, m)
}

#[cfg(test)]
mod tests {
    use kb_domain::{Node, Relation, RelationKind, Status};

    use super::*;

    fn node(n: u128, kind: &str) -> Node {
        Node { id: Id(n), kind: kind.into(), status: Status::Confirmed, title: format!("卡{n}"), body: String::new(), aliases: vec![] }
    }

    /// 两个方向都算、同一张只列一次、包含关系和卡包笔记不算。
    #[test]
    fn related_cards_both_directions_deduped() {
        let mut snap = Snapshot::default();
        for (n, kind) in [(1, "note"), (2, "note"), (3, "note"), (4, "note"), (5, deck::KIND)] {
            snap.nodes.insert(Id(n), node(n, kind));
        }
        snap.relations.push(Relation::new(Id(1), Id(2), RelationKind::Reference));
        snap.relations.push(Relation::new(Id(2), Id(1), RelationKind::Semantic("supports".into())));
        snap.relations.push(Relation::new(Id(3), Id(1), RelationKind::Reference));
        snap.relations.push(Relation::new(Id(1), Id(4), RelationKind::Contains));
        snap.relations.push(Relation::new(Id(1), Id(5), RelationKind::Reference));
        assert_eq!(of(&snap, Id(1)), vec![Id(2), Id(3)]);
    }

    #[test]
    fn untitled_related_node_uses_cleaned_first_line_snippet() {
        let mut snap = Snapshot::default();
        snap.nodes.insert(
            Id(1),
            Node { id: Id(1), kind: "note".into(), status: Status::Confirmed, title: "".into(), body: "\n> 第一行摘录内容在这里\n第二行".into(), aliases: vec![] },
        );
        snap.nodes.insert(
            Id(2),
            Node { id: Id(2), kind: "note".into(), status: Status::Confirmed, title: "   ".into(), body: "![](../files/pic.png)\n".into(), aliases: vec![] },
        );
        let list = items(&snap, &[Id(1), Id(2)]);
        assert_eq!(list[0].1, "第一行摘录内容在这里");
        assert!(!list[1].1.is_empty());
        let built = chips(&list);
        assert_eq!(built[0].title, "第一行摘录内容在这里");
    }
}
