//! 白板编辑记号的离屏截图（`--shots edit`，ui-redesign.md「白板编辑规矩」）：选中一张（选中框 + 八个手柄）、
//! Shift 框选（卡碰到就选、区域整块框进来，区域也出选中框）、改大小（正文跟着重排、"宽 × 高"小签、对齐细线）、锁住的卡（淡墨 + 小锁）。
//! 用样张 j 那块白板（paper_shots.rs 的快照）；两种窗口（shots::SIZES），近看一档。手势的状态按松手前那一刻直接摆进 Ui。

use std::{collections::HashSet, sync::Arc};

use kb_domain::Id;
use kb_scene::{Ui, Viewport, draw::Rect, marks::{Handles, Marks}};
use kb_theme::Theme;

use crate::{
    paper_shots::{snapshot, view},
    shots::{Env, SIZES, Shooter, plain},
};

const ZOOM: f64 = 1.06;
/// 散卡"十一月"（paper_shots LOOSE 第一张）：中心、尺寸（世界单位，不在区域里，局部就是世界）。
const CARD: (Id, [f64; 2], [f64; 2]) = (Id(300_010), [1000.0, 560.0], [200.0, 140.0]);
/// 散卡"周末去建材市场"：锁住的那张。
const LOCKED: Id = Id(300_011);
/// 区域"工作 · 第四季度"和它里面的两张卡。
const REGION: [Id; 3] = [Id(300_102), Id(300_006), Id(300_007)];

fn rect(v: &Viewport, c: [f64; 2], z: [f64; 2]) -> Rect {
    let (a, b) = (v.to_screen([c[0] - z[0] / 2.0, c[1] - z[1] / 2.0]), v.to_screen([c[0] + z[0] / 2.0, c[1] + z[1] / 2.0]));
    [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut snap = snapshot();
    snap.props.insert(LOCKED, vec![(kb_domain::prop::LOCKED.to_string(), "true".to_string())]);
    let snap = Arc::new(snap);
    let mut s = Shooter::new(&snap, c.dir);
    let root = std::env::temp_dir().join("kb-paper-shots");
    crate::demo::images(&root);
    s.images(root);
    let (id, at, size) = CARD;
    for sz in SIZES {
        let v = view(sz, ZOOM);
        let tag = format!("{}x{}", sz.0, sz.1);
        // 选中一张：选中框 + 八个手柄（白板先画一帧让状态过渡走完）。
        let one: HashSet<Id> = [id].into();
        let ui = || Ui { selected: &one, marks: Marks { handles: Some((rect(&v, at, size), Handles::All)), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("select-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // Shift 框选：框盖住"工作"整块区域和"十一月"的一角——区域整块进来才选，卡碰到就选。
        let picked: HashSet<Id> = REGION.into_iter().chain([id]).collect();
        let r = { let (a, b) = (v.to_screen([1050.0, -60.0]), v.to_screen([1520.0, 520.0])); [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32] };
        let ui = || Ui { selected: &picked, marks: Marks { marquee: Some(r), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("marquee-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 改大小：拖右下角，左上不动，宽高吸到 8 的倍数（264 × 176）；正文跟着重排，指针旁"宽 × 高"，右边对上别的卡出一条竖线。
        let to = [264.0, 176.0];
        let shift = [(to[0] - size[0]) / 2.0, (to[1] - size[1]) / 2.0];
        let now = [at[0] + shift[0], at[1] + shift[1]];
        let r = rect(&v, now, to);
        let tip = [r[2], r[3]];
        let x = r[2];
        let guide = [[x, v.to_screen([0.0, 380.0])[1] as f32], [x, r[3]]];
        let ui = || Ui {
            selected: &one,
            drag: Some((&one, shift)),
            size: Some((id, to)),
            marks: Marks { handles: Some((r, Handles::All)), pill: Some((tip, [264, 176])), guides: [Some(guide), None], ..Marks::default() },
            ..plain(None)
        };
        s.shoot_with(&format!("resize-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 锁住的卡选中：淡墨选中框 + 右上角小锁，没有手柄。
        let lock: HashSet<Id> = [LOCKED].into();
        let ui = || Ui { selected: &lock, ..plain(None) };
        s.shoot_with(&format!("locked-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);
    }
}
