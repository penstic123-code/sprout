//! P10 ⑥乙的离屏截图（`kb-app --edge-note-shots <目录>`）：悬停的卡出四个连接点、从连接点拖线（淡墨预览）、
//! 带批注的线（几个缩放，小到看不清就不画）。库里的线没有批注，这里在内存里把五张叶子卡拿出来摆在根空间、连上几条带说明的线（不写库）。

use std::{path::Path, sync::Arc};

use kb_domain::{Relation, RelationKind, Snapshot};
use kb_scene::{Board, Viewport, ui::Link};

use crate::{
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

const NOTES: [&str; 3] = ["因为", "反例", "比较两种做法的差别"];

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut noted = Snapshot::clone(snap);
    // 叶子卡：没有别的实例挂在它下面。摆成一圈，中间那张连向其余几张。
    let leaves: Vec<usize> = (0..noted.instances.len()).filter(|&k| noted.instances[k].parent.is_some() && noted.instances.iter().all(|j| j.parent != Some(noted.instances[k].id))).take(5).collect();
    // 摆在所有根空间内容的右边，免得压在别的框上。
    let right = noted.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos[0]).fold(0.0, f64::max) + 3000.0;
    let spots = [[0.0, 0.0], [420.0, -260.0], [420.0, 260.0], [-420.0, -260.0], [-420.0, 260.0]];
    for (&k, at) in leaves.iter().zip(spots) {
        noted.instances[k].parent = None;
        noted.instances[k].pos = [right + at[0], at[1]];
    }
    let node = |n: usize| noted.instances[leaves[n]].node;
    for n in 1..leaves.len() {
        let mut r = Relation::new(node(0), node(n), RelationKind::Semantic("supports".into()));
        r.note = Some(NOTES[n % NOTES.len()].to_string());
        noted.relations.push(r);
    }
    let center = noted.instances[leaves[0]].clone();
    let noted = Arc::new(noted);
    let mut s = Shooter::new(&noted, dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let view = |zoom: f64| {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(center.pos);
            v
        };
        // 批注：几个缩放。
        for zoom in [0.3, 0.7, 1.2] {
            s.shoot_with(&format!("{tag}-note-{zoom}"), &noted, &theme, &[(view(zoom), plain(None), 0.0)]);
        }
        // 悬停中心那张卡：先画一帧知道它在哪，鼠标放在它中间；再画一帧，这一帧里连接点出来了。
        let v = view(1.0);
        let mut board = Board::new(&theme, v.zoom, crate::vault::default_space());
        board.frame(&noted, &v, &theme, &plain(None), 0.0);
        let c = v.to_screen(center.pos).map(|x| x as f32);
        board.frame(&noted, &v, &theme, &plain(Some(c)), 0.0);
        let list = board.frame(&noted, &v, &theme, &plain(Some(c)), 0.0).list;
        s.save(&format!("{tag}-anchors"), &list, [size.0, size.1]);
        // 从右边的连接点拖出一条线，鼠标在右下方。
        let Some((_, at)) = board.anchor_at([c[0] + 1000.0, c[1] + 1000.0]).or_else(|| anchor_right(&board, c)) else { continue };
        let ui = kb_scene::Ui { link: Some(Link { start: at, to: [at[0] + 220.0 * size.2 as f32, at[1] + 140.0 * size.2 as f32] }), ..plain(None) };
        let list = board.frame(&noted, &v, &theme, &ui, 0.0).list;
        s.save(&format!("{tag}-drag"), &list, [size.0, size.1]);
    }
}

/// 悬停那张卡右边连接点附近找一个点：从卡中心往右一点点试，第一个落在连接点命中范围里的。
fn anchor_right(board: &Board, c: [f32; 2]) -> Option<(kb_domain::Id, [f32; 2])> {
    (0..600).find_map(|d| board.anchor_at([c[0] + d as f32, c[1]]))
}
