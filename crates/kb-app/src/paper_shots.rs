//! 样张 j 那块白板的离屏截图（`--shots board` 的 paper 场景，对照 lab/out/v3/*-j-board.png）：几块区域（浅槽 + 区域名小签）、
//! 卡面五种、边框、标题装饰四种、便利贴、满版照片、做成闪卡的卡、文件夹（收起的框）、连线。
//! 字照样张；位置是世界单位，按样张的版面大致摆（样张是规矩和数的参照，不是一张要追像素的图）。
//! 几个缩放 × 两种窗口（shots::SIZES）；不碰知识库，快照在内存里造。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status};
use kb_scene::Viewport;
use kb_theme::Theme;

use crate::shots::{Env, SIZES, Shooter, plain};

/// 远看（区域开始收成文件夹）、中间、近看、样张 106%、再近。
const ZOOMS: [f64; 5] = [0.3, 0.55, 0.8, 1.06, 1.6];
/// 镜头对准的世界坐标（样张那一屏的中间）。
const STAGE: [f64; 2] = [640.0, 360.0];

/// 一张卡：（功能、标题、正文、中心（框里的局部坐标或世界坐标）、尺寸、实例覆盖、是不是闪卡）。
type Card = (&'static str, &'static str, &'static str, [f64; 2], [f64; 2], Option<&'static str>, bool);

/// 一块区域：（名字、色板、中心（世界坐标）、里面的卡）。区域就是一个展开的框（分组节点），色板写在框的实例覆盖里。
const REGIONS: &[(&str, &str, [f64; 2], &[Card])] = &[
    ("读书 · 置身事内", "violet", [150.0, 190.0], &[
        ("note", "土地财政是发动机", "地方靠卖地融资，投进基建，地价上涨又回到财政。", [-150.0, -80.0], [270.0, 160.0], None, false),
        ("photo", "图书馆三楼", "![](cup.png)", [150.0, -60.0], [290.0, 220.0], None, false),
        ("note", "", "政府不是市场的对立面，而是市场的一部分。\n— 兰小欢", [-150.0, 105.0], [270.0, 166.0], Some("heading = \"none\""), false),
        ("note", "债务与风险", "城投债为什么最难算。", [150.0, 125.0], [290.0, 104.0], None, true),
    ]),
    ("写作 · 年终长文", "lime", [800.0, 150.0], &[
        ("note", "开头：从一张旧车票写起", "2019 年的硬座票，站名已经褪色。", [-120.0, 0.0], [220.0, 160.0], None, false),
        ("note", "结构：三段一转折", "离开、停下、回来。转折在搬家那天。", [120.0, 0.0], [214.0, 160.0], Some("border = \"thin\""), false),
    ]),
    ("工作 · 第四季度", "teal", [1290.0, 150.0], &[
        ("note", "发布 0.3 版本", "白板缩放、区域折叠", [0.0, -80.0], [200.0, 126.0], Some("face = \"sticky\""), false),
        ("note", "整理竞品笔记", "Heptabase · Tana · Muse 各看一遍。", [0.0, 80.0], [240.0, 106.0], Some("heading = \"line\""), false),
    ]),
    ("灵感", "coral", [1290.0, 560.0], &[
        ("note", "慢一点，想清楚", "", [-80.0, 0.0], [200.0, 100.0], Some("face = \"dark\""), false),
        ("note", "卡纸上的一页", "厚一点的纸，暖一点的白。", [140.0, 0.0], [210.0, 120.0], Some("face = \"stock\"\nborder = \"thick\""), false),
    ]),
];

/// 不在区域里的卡（世界坐标）：页签标题、淡色底。
const LOOSE: &[Card] = &[
    ("note", "十一月", "读完两本，写完初稿。", [1000.0, 560.0], [200.0, 140.0], Some("heading = \"tab\"\ntint = \"green\""), false),
    ("note", "周末去建材市场", "地板、灯具、踢脚线。", [110.0, 600.0], [230.0, 110.0], Some("face = \"tint\"\ntint = \"sky\""), false),
];

/// 文件夹：一个收起的框（缩到够小时就是文件夹的样子；近看会摊开）。
const FOLDER: (&str, &str, [f64; 2], &[&str]) = ("小屋改造", "sun", [640.0, 580.0], &["厨房吊柜尺寸", "旧木地板翻新", "灯具清单", "预算", "周六去建材市场"]);

/// 连线：（从第几张卡, 到第几张卡），按建卡的顺序（区域里的卡、散卡、文件夹里的卡）。
const LINKS: [(usize, usize); 3] = [(0, 4), (5, 6), (3, 12)];

fn node(snap: &mut Snapshot, id: Id, kind: &str, title: &str, body: &str) {
    snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: body.to_string(), aliases: vec![] });
}

fn place(snap: &mut Snapshot, id: Id, parent: Option<Id>, pos: [f64; 2], size: Option<[f64; 2]>, style: Option<String>) {
    snap.instances.push(Instance { id, node: id, region: Id(0), parent, pos, size, style, pad: None });
}

pub fn snapshot() -> Snapshot {
    let mut snap = Snapshot { rev: 1, nodes: HashMap::new(), instances: Vec::new(), regions: HashMap::new(), relations: Vec::new(), ..Snapshot::default() };
    let mut cards: Vec<Id> = Vec::new();
    let mut put = |snap: &mut Snapshot, c: &Card, parent: Option<Id>| {
        let id = Id(300_000 + cards.len() as u128);
        let (kind, title, body, pos, size, style, flash) = *c;
        node(snap, id, kind, title, body);
        place(snap, id, parent, pos, Some(size), style.map(str::to_string));
        if flash {
            snap.props.insert(id, vec![(kb_domain::deck::MARK.to_string(), "true".to_string())]);
        }
        cards.push(id);
    };
    for (i, (name, tint, at, kids)) in REGIONS.iter().enumerate() {
        let hub = Id(300_100 + i as u128);
        node(&mut snap, hub, "group", name, "");
        place(&mut snap, hub, None, *at, None, Some(format!("tint = \"{tint}\"")));
        for c in *kids {
            put(&mut snap, c, Some(hub));
        }
    }
    for c in LOOSE {
        put(&mut snap, c, None);
    }
    let (name, tint, at, kids) = FOLDER;
    let hub = Id(300_200);
    node(&mut snap, hub, "group", name, "");
    place(&mut snap, hub, None, at, None, Some(format!("tint = \"{tint}\"")));
    put(&mut snap, &("photo", "旧橱柜", "![](cup.png)", [0.0, 0.0], [240.0, 200.0], None, false), Some(hub));
    for (i, t) in kids.iter().enumerate() {
        put(&mut snap, &("note", t, "", [260.0 + (i % 2) as f64 * 240.0, (i / 2) as f64 * 140.0], [220.0, 120.0], None, false), Some(hub));
    }
    for (a, b) in LINKS {
        snap.relations.push(Relation::new(cards[a], cards[b], RelationKind::Reference));
    }
    snap
}

pub fn view((w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
    v.center_on(STAGE);
    v
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let snap = Arc::new(snapshot());
    let mut s = Shooter::new(&snap, c.dir);
    // 照片卡的 `![](cup.png)`：和演示库一样把图放进一个临时"知识库"的笔记文件夹。
    let root = std::env::temp_dir().join("kb-paper-shots");
    crate::demo::images(&root);
    s.images(root);
    for size in SIZES {
        for zoom in ZOOMS {
            let v = view(size, zoom);
            s.shoot_with(&format!("{}x{}-z{zoom}", size.0, size.1), &snap, &theme, &[(v, plain(None), 0.0), (v, plain(None), 1.0)]);
        }
    }
}
