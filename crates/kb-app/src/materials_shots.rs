//! 框的材质和卡面的样张（`kb-app --shots board <目录>` 里的 materials）：五种框材质（白板、黑板、方格纸、横线纸、软木）各一个框，
//! 框里几张卡、一段手绘、一条连线（黑板上再放一段自由文字，看粉笔白）；一面墙把 [float_bar] faces 的卡面全排一遍；
//! 一张全部材质的总览。快照在内存里造，不碰任何知识库。两种窗口（shots::SIZES）。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Id, Instance, Node, Relation, RelationKind, Snapshot, Status, Stroke};
use kb_scene::{Viewport, fit, ui::Ui};
use kb_theme::Theme;

use crate::shots::{Env, SIZES, Shooter, plain, tag};

/// 卡的大小、卡和卡的间距（世界单位）：[node.card] 的标称大小，一行三张。
const CARD: [f64; 2] = [220.0, 200.0];
const STEP: [f64; 2] = [262.0, 244.0];

/// 一张卡：功能、标题、正文、卡面（None = 普通纸）、色板、第几列第几行。
struct Card<'a>(&'a str, &'a str, &'a str, Option<&'a str>, Option<&'a str>, [f64; 2]);

struct Mat {
    look: &'static str,
    name: &'static str,
    cards: Vec<Card<'static>>,
    links: Vec<(usize, usize)>,
    /// 画在框面上的笔迹（框的局部坐标）：工具、点、带不带箭头。
    ink: Vec<(&'static str, Vec<[f64; 2]>, bool)>,
}

fn mats() -> Vec<Mat> {
    vec![
        Mat {
            look: "whiteboard",
            name: "周会 · 本周要点",
            cards: vec![
                Card("note", "上线新版收集盒", "周三前合进主干，周四给三位朋友试用。", None, None, [0.0, 0.0]),
                Card("note", "每日整理变慢了", "一万张卡时要 40 秒。", Some("sticky"), Some("sun"), [1.0, 0.0]),
                Card("note", "下周的分享", "讲白板的远看三档。", Some("lined"), None, [2.0, 0.0]),
                Card("note", "待定", "要不要给框加材质？", Some("tint"), Some("sky"), [0.5, 1.0]),
                Card("note", "复盘", "每批一次总审。", Some("dots"), None, [1.6, 1.0]),
            ],
            links: vec![(0, 3), (1, 4)],
            ink: vec![("marker", vec![[-115.0, 300.0], [-60.0, 322.0], [8.0, 304.0]], true)],
        },
        Mat {
            look: "blackboard",
            name: "日语 N3 · 语法",
            cards: vec![
                Card("note", "〜わけにはいかない", "不能……（出于道理、情面）。", None, None, [0.0, 0.0]),
                Card("note", "〜ばかりか", "不仅……而且。", Some("index"), None, [1.0, 0.0]),
                Card("note", "〜に限って", "偏偏、唯独。", Some("grid"), None, [2.0, 0.0]),
                Card("note", "易混", "三个放一起记。", Some("sticky"), Some("coral"), [0.4, 1.0]),
                Card("text", "周五自测，抄三遍", "周五自测，抄三遍", None, None, [1.5, 1.05]),
            ],
            links: vec![(0, 3), (3, 4)],
            ink: vec![("pen", vec![[640.0, 168.0], [590.0, 182.0], [514.0, 236.0]], true), ("pencil", vec![[560.0, 338.0], [600.0, 341.0], [640.0, 338.0]], false)],
        },
        Mat {
            look: "grid",
            name: "小屋改造",
            cards: vec![
                Card("note", "东墙开窗", "120 × 90，窗台离地 85。", None, None, [0.0, 0.0]),
                Card("note", "地板", "旧木地板打磨后上一层哑光油。", Some("kraft"), None, [1.0, 0.0]),
                Card("note", "预算", "窗 3200 · 地板 900 · 灯 600。", Some("graph"), None, [2.0, 0.0]),
                Card("note", "问师傅", "承重墙能不能开到 120 宽？", Some("sticky"), Some("lime"), [0.6, 1.0]),
                Card("note", "灯", "书桌上方一盏可以拉低的吊灯。", Some("stock"), None, [1.7, 1.0]),
            ],
            links: vec![(0, 3), (2, 4)],
            ink: Vec::new(),
        },
        Mat {
            look: "lined",
            name: "读书笔记 · 置身事内",
            cards: vec![
                Card("note", "地方政府是一家公司", "土地财政把地方政府变成了经营城市的主体。", None, None, [0.0, 0.0]),
                Card("note", "土地金融", "城投公司拿土地做抵押借钱。", Some("lined"), None, [1.0, 0.0]),
                Card("note", "我的疑问", "地价不涨了以后，这套循环靠什么转？", Some("sticky"), Some("violet"), [2.0, 0.0]),
                Card("note", "摘抄", "要想理解中国经济，就要理解地方政府。", Some("index"), None, [0.5, 1.0]),
                Card("note", "下一本", "《大国大城》。", Some("grid"), None, [1.6, 1.0]),
            ],
            links: vec![(0, 1), (1, 2)],
            ink: Vec::new(),
        },
        Mat {
            look: "cork",
            name: "旅行 · 京都五天",
            cards: vec![
                Card("note", "第一天 · 东山", "清水寺、二年坂、八坂神社。", None, None, [0.0, 0.0]),
                Card("note", "第二天 · 岚山", "竹林早上七点前去，人少。", Some("lined"), None, [1.0, 0.05]),
                Card("note", "住", "四条河原町附近的町屋。", Some("tint"), Some("teal"), [2.0, -0.03]),
                Card("note", "要买", "一保堂的茶、开化堂的茶筒。", Some("kraft"), None, [0.45, 1.0]),
                Card("note", "雨天备选", "京都国立博物馆、三十三间堂。", Some("dots"), None, [1.55, 1.02]),
            ],
            links: vec![(0, 1)],
            ink: Vec::new(),
        },
    ]
}

struct Ids(u128);

impl Ids {
    fn next(&mut self) -> Id {
        self.0 += 1;
        Id(self.0)
    }
}

fn node(snap: &mut Snapshot, id: Id, kind: &str, title: &str, body: &str) {
    snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: body.to_string(), aliases: vec![] });
}

fn card(snap: &mut Snapshot, ids: &mut Ids, theme: &Theme, parent: Option<Id>, c: &Card, pos: [f64; 2]) -> Id {
    let id = ids.next();
    node(snap, id, c.0, c.1, c.2);
    let style = [c.3.map(|f| format!("face = \"{f}\"")), c.4.map(|t| format!("tint = \"{t}\""))].into_iter().flatten().collect::<Vec<_>>().join("\n");
    // 自由文字同真用时一样写好尺寸：宽取皮肤默认，高按字量（kb-scene fit.rs）。
    let size = if c.0 == "text" {
        let w = fit::width(theme, "text");
        [w, fit::height(theme, "text", c.1, c.2, w, None)]
    } else {
        CARD
    };
    snap.instances.push(Instance { id, node: id, region: Id(0), parent, pos, size: Some(size), style: (!style.is_empty()).then_some(style), pad: None, z: None });
    id
}

/// 把一种材质的框放进快照：框中心 at（根空间）。
fn put(snap: &mut Snapshot, ids: &mut Ids, theme: &Theme, m: &Mat, at: [f64; 2]) {
    let frame = ids.next();
    node(snap, frame, "group", m.name, "");
    snap.instances.push(Instance { id: frame, node: frame, region: Id(0), parent: None, pos: at, size: None, style: Some(format!("frame = \"{}\"", m.look)), pad: None, z: None });
    let cards: Vec<Id> = m.cards.iter().map(|c| card(snap, ids, theme, Some(frame), c, [c.5[0] * STEP[0], c.5[1] * STEP[1]])).collect();
    for &(a, b) in &m.links {
        snap.relations.push(Relation::new(cards[a], cards[b], RelationKind::Reference));
    }
    for (tool, pts, arrow) in &m.ink {
        let mut s = Stroke::new(ids.next(), Id(0), tool, pts.iter().map(|p| [p[0], p[1], 1.0]).collect());
        s.parent = Some(frame);
        s.arrow = *arrow;
        snap.strokes.insert(s.id, s);
    }
}

fn shoot(s: &mut Shooter, name: &str, snap: &Arc<Snapshot>, theme: &Theme, center: [f64; 2], zoom: f64, size: (u32, u32, f64)) {
    let none = HashSet::new();
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
    v.center_on(center);
    let ui = || Ui { selected: &none, ..plain(None) };
    // 展开 / 收起有过渡：喂几帧让它走完再存。
    let steps = [(v, ui(), 0.0), (v, ui(), 1.0), (v, ui(), 2.0)];
    s.shoot_with(&format!("{}-{name}", tag(size)), snap, theme, &steps);
}

fn fresh() -> Snapshot {
    Snapshot { rev: 1, nodes: HashMap::new(), ..Snapshot::default() }
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mats = mats();
    for size in SIZES {
        // 每种材质一张：框单独放在根空间正中。
        for m in &mats {
            let mut snap = fresh();
            put(&mut snap, &mut Ids(500_000), &theme, m, [0.0, 0.0]);
            let snap = Arc::new(snap);
            shoot(&mut Shooter::new(&snap, c.dir), &format!("material-{}", m.look), &snap, &theme, [0.0, 0.0], 1.05, size);
        }
        // 卡面墙：[float_bar] faces 全排一遍，一行四张，近看一张、远一点一张（线淡掉）。
        let mut snap = fresh();
        let mut ids = Ids(600_000);
        for (i, f) in theme.float_bar.faces.iter().enumerate() {
            let name = theme.toolbar.faces.get(f).map_or("", String::as_str);
            let c = Card("note", name, "第一行正文写在这里，第二行接着写，第三行看线对不对得上。", Some(f), Some("sky"), [0.0, 0.0]);
            card(&mut snap, &mut ids, &theme, None, &c, [(i % 4) as f64 * STEP[0], (i / 4) as f64 * STEP[1]]);
        }
        let snap = Arc::new(snap);
        let mut s = Shooter::new(&snap, c.dir);
        let mid = [1.5 * STEP[0], STEP[1]];
        shoot(&mut s, "faces", &snap, &theme, mid, if size.0 > 1500 { 1.0 } else { 0.95 }, size);
        shoot(&mut s, "faces-far", &snap, &theme, mid, 0.4, size);
        // 总览：五个框排成两行（3 + 2）。
        let mut snap = fresh();
        let mut ids = Ids(700_000);
        for (i, m) in mats.iter().enumerate() {
            let (col, row) = ((i % 3) as f64, (i / 3) as f64);
            put(&mut snap, &mut ids, &theme, m, [col * 940.0 + row * 470.0, row * 640.0]);
        }
        let snap = Arc::new(snap);
        shoot(&mut Shooter::new(&snap, c.dir), "overview", &snap, &theme, [940.0, 320.0], 0.42, size);
    }
}
