//! 样张 j 那块白板的离屏截图（`--shots board` 的 paper 场景，对照 lab/out/v3/*-j-board.png）：几块区域（浅槽 + 区域名小签）、
//! 卡面五种、边框、标题装饰四种、便利贴、满版照片、做成闪卡的卡、文件夹（收起的框）、连线。
//! 字照样张；位置是世界单位，按样张的版面大致摆（样张是规矩和数的参照，不是一张要追像素的图）。
//! 几个缩放 × 两种窗口（shots::SIZES）；不碰知识库，快照在内存里造。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status};
use kb_scene::Viewport;
use kb_theme::Theme;

use crate::shots::{Env, SIZES, Shooter, plain};

/// 地图档（区域收成一叠）、中间档（居中标题）、样张那一屏 69%、样张 106%、再近（[lod] middle / map 按正文屏上 7 / 4.2 px 切）。
const ZOOMS: [f64; 5] = [0.2, 0.4, 0.69, 1.06, 1.6];
/// 镜头对准的世界坐标（整块版面的中间）。
const STAGE: [f64; 2] = [800.0, 560.0];

/// 一张卡：（功能、标题、正文、中心、尺寸、实例覆盖、是不是闪卡）。
type Card = (&'static str, &'static str, &'static str, [f64; 2], [f64; 2], Option<&'static str>, bool);

/// 一块区域：（名字、色板、里面的卡）。区域就是一个展开的框（分组节点），色板写在框的实例覆盖里。
/// 卡的中心按样张 j 的版面（lab/v3.html 的 N，世界单位）写；框里的比例是 1（设置 [space] scale），框的位置取卡的外接框中心，
/// 局部坐标就和世界坐标重合——区域里的卡和散卡一样大，位置也就是样张上的位置。
const REGIONS: &[(&str, &str, &[Card])] = &[
    ("读书 · 置身事内", "violet", &[
        ("note", "土地财政是发动机", "地方靠卖地融资，投进基建，地价上涨又回到财政。
— 经济 · 第3章", [191.0, 204.0], [254.0, 152.0], None, false),
        ("photo", "图书馆三楼", "![](cup.png)

拍于 2025-11-20", [479.0, 233.0], [274.0, 210.0], None, false),
        ("note", "", "政府不是市场的对立面，而是市场的一部分。
— 兰小欢", [191.0, 377.0], [254.0, 158.0], Some("heading = \"none\""), false),
        ("note", "债务与风险", "城投债为什么最难算。", [479.0, 407.0], [274.0, 98.0], None, true),
    ]),
    ("写作 · 年终长文", "lime", &[
        ("note", "开头：从一张旧车票写起", "2019 年的硬座票，站名已经褪色。", [817.0, 203.0], [206.0, 150.0], None, false),
        ("note", "结构：三段一转折", "离开、停下、回来。转折在搬家那天。", [1036.0, 203.0], [200.0, 150.0], Some("border = \"thin\""), false),
    ]),
    ("工作 · 第四季度", "teal", &[
        ("note", "发布 0.3 版本", "白板缩放、区域折叠", [1329.0, 188.0], [190.0, 120.0], Some("face = \"sticky\""), false),
        ("note", "整理竞品笔记", "Heptabase · Tana · Muse 各看一遍。", [1430.0, 316.0], [392.0, 100.0], Some("heading = \"line\""), false),
    ]),
    ("灵感", "coral", &[
        ("note", "慢一点，想清楚", "", [1329.0, 590.0], [190.0, 120.0], Some("face = \"dark\""), false),
        ("note", "卡纸上的一页", "厚一点的纸，暖一点的白。", [1533.0, 590.0], [186.0, 120.0], Some("face = \"stock\"
border = \"thick\""), false),
    ]),
];

/// 不在区域里的卡（世界坐标）：页签标题、淡色底。
const LOOSE: &[Card] = &[
    ("note", "十一月", "读完两本，写完初稿。", [1062.0, 560.0], [195.0, 140.0], Some("heading = \"tab\"
tint = \"green\""), false),
    ("note", "周末去建材市场", "地板、灯具、踢脚线。", [250.0, 600.0], [230.0, 110.0], Some("face = \"tint\"
tint = \"sky\""), false),
];

/// 文件夹：一个框（远看收成一叠；近看够大会摊开，"一直收着"是 B4c 的事）。中心（世界坐标）和里面几张卡（局部坐标，按格子排）。
const FOLDER: (&str, &str, [f64; 2], &[&str]) = ("小屋改造", "sun", [700.0, 920.0], &["厨房吊柜尺寸", "旧木地板翻新", "灯具清单", "预算", "周六去建材市场"]);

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
    for (i, (name, tint, kids)) in REGIONS.iter().enumerate() {
        let hub = Id(300_100 + i as u128);
        node(&mut snap, hub, "group", name, "");
        // 框的中心 = 卡的外接框中心：局部坐标和世界坐标重合（比例 1）。
        let (lo, hi) = kids.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), c| ([0, 1].map(|a| lo[a].min(c.3[a] - c.4[a] / 2.0)), [0, 1].map(|a| hi[a].max(c.3[a] + c.4[a] / 2.0))));
        place(&mut snap, hub, None, [0, 1].map(|a| (lo[a] + hi[a]) / 2.0), None, Some(format!("tint = \"{tint}\"")));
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
    // 深色桌面（设置 [look] style = dark）：区域平纸、地图档的叠在暗处也要读得出，看近看和地图档两档。
    let dark: Theme = crate::themes::Files { layers: c.files.layers.clone(), fonts: c.files.fonts.clone(), style: "dark".into() }.load().expect("深色主题有错");
    for size in SIZES {
        for zoom in ZOOMS {
            let v = view(size, zoom);
            s.shoot_with(&format!("{}x{}-z{zoom}", size.0, size.1), &snap, &theme, &[(v, plain(None), 0.0), (v, plain(None), 1.0)]);
        }
        for zoom in [ZOOMS[0], ZOOMS[2]] {
            let v = view(size, zoom);
            s.shoot_with(&format!("{}x{}-z{zoom}-dark", size.0, size.1), &snap, &dark, &[(v, plain(None), 0.0), (v, plain(None), 1.0)]);
        }
    }
}
