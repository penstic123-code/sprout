//! 纸卡片的离屏截图（`kb-app --paper-shots <目录>`）：定稿样张（docs/design/refs/directions/chosen.html）那一块白板——
//! 番茄想法、咖啡封面、要不要背范文、本周练习、Omit needless words、风格的要素、写作目录卡、一条连线，字照样张。
//! 位置照样张换算（世界 = 样张 px × 0.775），缩放 1.29、1400 × 840 的那张和样张 100% 一一对照；另有远看、换级处、1.0 和 1920 × 1080。
//! 封面那张选中（看裁切线）。不碰知识库，快照在内存里造。

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status};
use kb_scene::{Viewport, ui::Ui};
use kb_theme::Theme;

use crate::{shots::Shooter, themes::Files};

/// 远看（微缩、目录卡）、标签 / 卡片换级处、1.0、样张 100%。
const ZOOMS: [f64; 4] = [0.3, 0.62, 1.0, 1.29];
/// 样张的画布（1400 × 840）和常见的大窗口，都是 dpr 1：截图的像素和样张的 CSS 像素一一对应。
const SIZES: [(u32, u32, f64); 2] = [(1400, 840, 1.0), (1920, 1080, 1.0)];
/// 样张 px → 世界单位。
const UNIT: f64 = 0.775;
/// 镜头对准样张画布的中心（样张 px）。
const STAGE: [f64; 2] = [700.0, 420.0];

/// （功能、标题、正文、中心（样张 px））：正文只用普通 Markdown，构图全靠内容自动认（出处行 `— …` 进页脚）。
const CARDS: &[(&str, &str, &str, [f64; 2])] = &[
    ("idea", "爱上一个夏天的番茄", "红色让人放松
— 2026-11-24　在菜市场想到", [192.0, 236.0]),
    ("image", "咖啡喝起来", "![](cup.png)", [508.0, 248.0]),
    ("question", "要不要背范文？", "背会了会不会变成套话。", [860.0, 163.0]),
    ("todo", "本周练习", "- [x] 仿写三段
- [ ] 背 20 个连接词
- [ ] 改一篇旧文", [1216.0, 190.0]),
    ("quote", "Omit needless words", "Omit needless words.

删掉多余的词
— Strunk", [626.0, 631.0]),
    ("source", "《风格的要素》", "Strunk & White
— gutenberg.org/ebooks/37134", [1140.0, 502.0]),
];

/// 写作目录卡（收起的框）：中心（样张 px）和框里的卡。
const GROUP: (&str, [f64; 2]) = ("写作", [191.0, 646.0]);
const ENTRIES: &[&str] = &["爱上一个夏天的番茄", "要不要背范文？", "本周练习", "《风格的要素》", "咖啡喝起来", "平行结构", "每天写一段", "删掉多余的词"];

fn at(p: [f64; 2]) -> [f64; 2] {
    [p[0] * UNIT, p[1] * UNIT]
}

fn node(snap: &mut Snapshot, id: Id, kind: &str, title: &str, body: &str) {
    snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: body.to_string(), aliases: vec![] });
}

fn snapshot() -> Snapshot {
    let mut snap = Snapshot { rev: 1, nodes: HashMap::new(), instances: Vec::new(), regions: HashMap::new(), relations: Vec::new(), ..Snapshot::default() };
    for (i, (kind, title, body, pos)) in CARDS.iter().enumerate() {
        let id = Id(200_000 + i as u128);
        node(&mut snap, id, kind, title, body);
        snap.instances.push(Instance { id, node: id, region: Id(0), parent: None, pos: at(*pos), size: None, style: None, pad: None });
    }
    // 目录卡：一个分组，框里排着八张卡（框收起时只看得到索引卡上的标题）。
    let group = Id(200_100);
    node(&mut snap, group, "group", GROUP.0, "");
    snap.instances.push(Instance { id: group, node: group, region: Id(0), parent: None, pos: at(GROUP.1), size: None, style: None, pad: None });
    for (i, title) in ENTRIES.iter().enumerate() {
        let id = Id(200_200 + i as u128);
        node(&mut snap, id, "note", title, "");
        let pos = [(i % 2) as f64 * 240.0, (i / 2) as f64 * 180.0];
        snap.instances.push(Instance { id, node: id, region: Id(0), parent: Some(group), pos, size: None, style: None, pad: None });
    }
    // 样张那一条连线：引文 → 来源。
    snap.relations.push(Relation::new(Id(200_004), Id(200_005), RelationKind::Reference));
    snap
}

fn view((w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
    v.center_on(at(STAGE));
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
    // 封面那张选中；指针不在任何卡上（和样张一样没有悬停）。
    let selected: HashSet<Id> = [Id(200_001)].into();
    for size in SIZES {
        for zoom in ZOOMS {
            let v = view(size, zoom);
            // Ui 不可复制（带借用字段），两帧各造一份。
            let ui = || Ui { cursor: None, selected: &selected, drag: None, marquee: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false };
            s.shoot_with(&format!("{}x{}-z{zoom}", size.0, size.1), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);
        }
    }
}
