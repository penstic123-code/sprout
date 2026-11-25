//! 纸卡片的离屏截图（`kb-app --paper-shots <目录>`）：一小块自造的白板，各种功能的卡各一张（构图各不同），
//! 其中一张写着日期（元信息行的小日期）、一张带链接，一张选中、一张悬停。四个缩放 × 两种窗口，
//! 和 docs/design/refs/paper-cards/ 对照。不碰知识库，快照在内存里造。

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status};
use kb_scene::{Viewport, ui::Ui};
use kb_theme::Theme;

use crate::{
    shots::{SIZES, Shooter},
    themes::Files,
};

const ZOOMS: [f64; 4] = [0.3, 0.6, 1.0, 1.6];
/// 格子间距（世界单位）。
const CELL: [f64; 2] = [300.0, 280.0];

/// （功能、色板、标题、正文）：正文只用普通 Markdown，手账件全靠内容自动认。
const CARDS: &[(&str, &str, &str, &str)] = &[
    ("concept", "sage", "平行结构", "并列的成分用同样的语法形式，读起来有节奏。"),
    ("image", "clay", "咖啡喝起来", "![](cup.png)"),
    ("idea", "rose", "爱上一个夏天的番茄", "2026-11-24 在菜市场想到：红色让人放松。"),
    ("source", "fog", "《风格的要素》", "Strunk & White，第二章。\nhttps://example.com/elements"),
    ("note", "oat", "每天写一段", "写完问一句：这段在说什么？"),
    ("question", "lilac", "要不要背范文？", "背会了会不会变成套话。"),
    ("todo", "sage", "本周练习", "- [x] 仿写三段\n- [ ] 背 20 个连接词\n- [ ] 改一篇旧文"),
    ("quote", "fog", "省略", "Omit needless words. 去掉多余的词。\n— Strunk"),
];

fn snapshot() -> Snapshot {
    let mut snap = Snapshot { rev: 1, nodes: HashMap::new(), instances: Vec::new(), regions: HashMap::new(), relations: Vec::new(), ..Snapshot::default() };
    for (i, (kind, tint, title, body)) in CARDS.iter().enumerate() {
        let id = Id(200_000 + i as u128);
        snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: body.to_string(), aliases: vec![] });
        let pos = [(i % 4) as f64 * CELL[0], (i / 4) as f64 * CELL[1]];
        snap.instances.push(Instance { id, node: id, region: Id(0), parent: None, pos, size: None, style: Some(format!("tint = \"{tint}\"")) });
    }
    // 一条引用：看纸卡之间的手画弧线。
    snap.relations.push(Relation::new(Id(200_000), Id(200_004), RelationKind::Reference));
    snap
}

fn view((w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
    v.center_on([CELL[0] * 1.5, CELL[1] * 0.5]);
    v
}

pub fn run(files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme: Theme = files.load().expect("主题有错");
    let snap = Arc::new(snapshot());
    let mut s = Shooter::new(&snap, dir);
    // 图片卡的 `![](cup.png)`：和演示库一样把图放进一个临时"知识库"的笔记文件夹。
    let root = std::env::temp_dir().join("kb-paper-shots");
    crate::demo::images(&root);
    s.images(root);
    // 第二张卡选中；悬停的是第六张（指针放在它的中心）。
    let selected: HashSet<Id> = [Id(200_001)].into();
    for size in SIZES {
        for zoom in ZOOMS {
            let v = view(size, zoom);
            let hover = v.to_screen([CELL[0], CELL[1]]);
            // Ui 不可复制（带借用字段），两帧各造一份。
            let ui = || Ui { cursor: Some([hover[0] as f32, hover[1] as f32]), selected: &selected, drag: None, marquee: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false };
            s.shoot_with(&format!("{}x{}-z{zoom}", size.0, size.1), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);
        }
    }
}
