//! 白板编辑记号的离屏截图（`--shots edit`，ui-redesign.md「白板编辑规矩」）：选中一张（选中框 + 八个手柄）、
//! 没写标题的新卡（灰的"无标题"）、Shift 框选（卡碰到就选、区域整块框进来，区域也出选中框）、改大小（正文跟着重排、"宽 × 高"小签、对齐细线）、锁住的卡（淡墨 + 小锁）。
//! 用样张 j 那块白板（paper_shots.rs 的快照）；两种窗口（shots::SIZES），近看一档。手势的状态按松手前那一刻直接摆进 Ui。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Ui, Viewport, draw::Rect, marks::{Handles, Marks}};
use kb_theme::Theme;

use crate::{
    paper_shots::{snapshot, view},
    shots::{Env, SIZES, Shooter, plain},
};

const ZOOM: f64 = 1.06;
/// 改大小、选中的那张（散卡，局部就是世界）、锁住的那张、框选进来的区域：按标题从快照里找，位置和尺寸只认 paper_shots 那一份
/// （以前抄了一份坐标，样张版面挪了以后手柄和卡对不上）。
const CARD: &str = "十一月";
const LOCKED: &str = "周末去建材市场";
const REGION: &str = "工作 · 第四季度";

/// 标题是 title 的那个实例。
fn find(snap: &Snapshot, title: &str) -> Id {
    snap.instances.iter().find(|i| snap.nodes[&i.node].title == title).expect("paper_shots 里有这张").id
}

fn rect(v: &Viewport, c: [f64; 2], z: [f64; 2]) -> Rect {
    let (a, b) = (v.to_screen([c[0] - z[0] / 2.0, c[1] - z[1] / 2.0]), v.to_screen([c[0] + z[0] / 2.0, c[1] + z[1] / 2.0]));
    [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut snap = snapshot();
    let (id, locked, region) = (find(&snap, CARD), find(&snap, LOCKED), find(&snap, REGION));
    let card = snap.instances.iter().find(|i| i.id == id).expect("刚找到");
    let (at, size) = (card.pos, card.size.expect("paper_shots 的卡都写了尺寸"));
    // 区域里的卡（比例 1，局部即世界）合起来的外框：框选框盖住它、再碰到"十一月"的右上角。
    let kids: Vec<Id> = snap.instances.iter().filter(|i| i.parent == Some(region)).map(|i| i.id).collect();
    let (lo, hi) = snap.instances.iter().filter(|i| i.parent == Some(region)).fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), i| {
        let z = i.size.unwrap_or_default();
        ([lo[0].min(i.pos[0] - z[0] / 2.0), lo[1].min(i.pos[1] - z[1] / 2.0)], [hi[0].max(i.pos[0] + z[0] / 2.0), hi[1].max(i.pos[1] + z[1] / 2.0)])
    });
    snap.props.insert(locked, vec![(kb_domain::prop::LOCKED.to_string(), "true".to_string())]);
    let snap = Arc::new(snap);
    let blank = { let mut b = (*snap).clone(); let node = b.instances.iter().find(|i| i.id == id).expect("刚找到").node; b.nodes.get_mut(&node).expect("卡的笔记").title.clear(); b.rev += 1; Arc::new(b) };
    let mut s = Shooter::new(&snap, c.dir);
    let root = crate::shots::demo_root("edit");
    s.images(root);
    for sz in SIZES {
        let v = view(sz, ZOOM);
        let tag = crate::shots::tag(sz);
        // 选中一张：光晕；指针在卡上时再加四个角手柄（白板先画一帧让状态过渡走完）。
        let one: HashSet<Id> = [id].into();
        let quiet = || Ui { selected: &one, ..plain(None) };
        s.shoot_with(&format!("select-rest-{tag}"), &snap, &theme, &[(v, quiet(), 0.0), (v, quiet(), 1.0)]);
        let ui = || Ui { selected: &one, marks: Marks { handles: Some((rect(&v, at, size), Handles::All)), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("select-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // Shift 框选：框盖住"工作"整块区域和"十一月"的一角——区域整块进来才选，卡碰到就选。
        let picked: HashSet<Id> = kids.iter().copied().chain([region, id]).collect();
        let m = 60.0;
        let r = { let (a, b) = (v.to_screen([at[0] + size[0] / 2.0 - 30.0, lo[1] - 2.0 * m]), v.to_screen([hi[0] + m, at[1] - size[1] / 2.0 + 30.0])); [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32] };
        let ui = || Ui { selected: &picked, marks: Marks { marquee: Some(r), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("marquee-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 改大小：拖右下角，左上不动，宽高吸到 8 的倍数（264 × 176）；正文跟着重排，指针旁"宽 × 高"，右边对上别的卡出一条竖线。
        let to = [264.0, 176.0];
        let shift = [(to[0] - size[0]) / 2.0, (to[1] - size[1]) / 2.0];
        let now = [at[0] + shift[0], at[1] + shift[1]];
        let r = rect(&v, now, to);
        let tip = [r[2], r[3]];
        let x = r[2];
        let guide = [[x, v.to_screen([0.0, hi[1]])[1] as f32], [x, r[3]]];
        let ui = || Ui {
            selected: &one,
            drag: Some((&one, shift)),
            size: Some((id, to)),
            marks: Marks { handles: Some((r, Handles::All)), pill: Some((tip, [264, 176])), guides: [Some(guide), None], ..Marks::default() },
            ..plain(None)
        };
        s.shoot_with(&format!("resize-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 锁住的卡选中：淡墨选中框 + 右上角小锁，没有手柄。
        let lock: HashSet<Id> = [locked].into();
        let ui = || Ui { selected: &lock, ..plain(None) };
        s.shoot_with(&format!("locked-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 新建的卡还没写标题：卡上标题位写灰的"无标题"（kb-theme untitled.rs），选中着。
        let ui = || Ui { selected: &one, ..plain(None) };
        s.shoot_with(&format!("untitled-{tag}"), &blank, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);
    }
}
