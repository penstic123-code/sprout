//! P6 包 ② 的离屏截图（`kb-app --rb-shots <目录>`）：白板上的关系白板组件（七种风格、几个缩放、两种布局、节点很多时）、
//! 聊天里的预览卡。组件只加在内存里的快照上（不写库）。节点里引用的是库里真有的卡（正式样），另有几个只有标签的（草稿样）。

use std::{path::Path, sync::Arc};

use kb_domain::{
    relation_board::{Item, Link, RelationBoard},
    Component, Id, Snapshot,
};
use kb_scene::Viewport;

use crate::{
    chat::{ChatPane, Entry},
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let a = snap.instances.iter().next().expect("库里有卡");
    let cards: Vec<_> = snap.instances.iter().filter(|i| i.region == a.region).filter_map(|i| snap.nodes.get(&i.node)).take(3).collect();
    let item = |k: &str, label: &str, card: Option<Id>| Item { key: k.into(), label: label.into(), card };
    let link = |f: &str, t: &str, k: &str| Link { from: f.into(), to: t.into(), kind: k.into() };
    let mut nodes: Vec<Item> = cards.iter().enumerate().map(|(i, n)| item(&format!("n{}", i + 1), &n.title, Some(n.id))).collect();
    nodes.extend([item("n4", "梯度消失", None), item("n5", "残差连接", None)]);
    let links = vec![link("n1", "n2", "supports"), link("n2", "n3", "depends_on"), link("n4", "n1", "causes"), link("n5", "n4", "contradicts"), link("n3", "n5", "example")];
    let n = nodes.len();
    let board = |layout: &str, nodes: Vec<Item>, links: Vec<Link>| RelationBoard { title: "几个概念的联系".into(), layout: layout.into(), nodes, links };
    // 节点很多：一圈 12 个标签，检查放不下时整体缩小。
    let many: Vec<Item> = (1..=12).map(|i| item(&format!("n{i}"), &format!("概念 {i}"), None)).collect();
    let many_links: Vec<Link> = (1..=12).map(|i| link(&format!("n{i}"), &format!("n{}", i % 12 + 1), "uses")).chain([link("n1", "n7", "supports")]).collect();
    let id = |k: u64| Id(((a.id.0 >> 64) << 64) | (0xBEEF_0000 + k as u128));
    let mut s0 = Snapshot::clone(snap);
    // 放射：第一个节点是中心，四条关系从它出发。
    let hub_links = vec![link("n1", "n2", "supports"), link("n1", "n3", "depends_on"), link("n4", "n1", "causes"), link("n1", "n5", "example"), link("n2", "n3", "extends")];
    let boards = [board("force", nodes.clone(), links), board("radial", nodes, hub_links), board("force", many, many_links)];
    let spot = [a.pos[0], a.pos[1] + 330.0];
    for (k, b) in boards.iter().enumerate() {
        let c = Component { id: id(k as u64), kind: "relation_board".into(), region: a.region, parent: None, pos: [spot[0] + 480.0 * k as f64, spot[1]], data: serde_json::to_string(b).unwrap() };
        s0.components.insert(c.id, c);
    }
    assert!(n >= 4);

    let s0 = Arc::new(s0);
    let mut s = Shooter::new(&s0, dir);
    let view = |size: (u32, u32, f64), zoom: f64, at: [f64; 2]| {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on(at);
        v
    };
    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let t = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.shoot_with(&format!("board-{name}"), &s0, &t, &[(view(SIZES[0], 1.0, [spot[0] + 480.0, spot[1]]), plain(None), 0.0)]);
    }
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        for zoom in [0.45, 1.0, 2.0] {
            s.shoot_with(&format!("{tag}-rb-{zoom}"), &s0, &theme, &[(view(size, zoom, [spot[0] + 480.0, spot[1]]), plain(None), 0.0)]);
        }
        for (k, name) in ["force", "radial", "many"].into_iter().enumerate() {
            let mut pane = ChatPane {
                entries: vec![Entry::User("这几个概念是什么关系".into()), Entry::Ai("画给你看。".into()), Entry::Component { component: id(k as u64), rev: s0.rev, kind: "relation_board".into() }],
                ..ChatPane::default()
            };
            crate::chat_shots::shoot(&mut s, &s0, &theme, size, &format!("chat-{name}-{tag}"), &mut pane, &[]);
        }
    }
}
