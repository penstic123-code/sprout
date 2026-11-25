//! bend 包的离屏截图（`kb-app --bend-shots <目录>`，design/line-bend.md）：一条线弯之前（鼠标在中点出把手）、
//! 拖动中的预览、弯好存下之后、弯好后把一头的卡挪开（线跟着两头走）、弯过又带批注的线（把手让到批注外面）。两种窗口大小。
//! 和 edge_note_shots 一样在内存里把几张叶子卡摆到根空间、连上线，弯法也只放进内存里的快照（不写库）。

use std::{path::Path, sync::Arc};

use kb_domain::{Bend, Relation, RelationKind, Snapshot};
use kb_scene::{Board, Viewport, edge_hit::EdgeKey};

use crate::{
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut base = Snapshot::clone(snap);
    let leaves: Vec<usize> = (0..base.instances.len()).filter(|&k| base.instances[k].parent.is_some() && base.instances.iter().all(|j| j.parent != Some(base.instances[k].id))).take(3).collect();
    let right = base.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos[0]).fold(0.0, f64::max) + 3000.0;
    for (&k, at) in leaves.iter().zip([[-300.0, 0.0], [300.0, 0.0], [0.0, 320.0]]) {
        base.instances[k].parent = None;
        base.instances[k].pos = [right + at[0], at[1]];
    }
    let node = |n: usize| base.instances[leaves[n]].node;
    let rel = Relation::new(node(0), node(1), RelationKind::Semantic("supports".into()));
    let other = Relation::new(node(0), node(2), RelationKind::Semantic("supports".into()));
    let key = EdgeKey::of(&rel);
    let bend = Bend { from: rel.from, to: rel.to, kind: rel.kind.clone(), at: [0.5, -0.45] };
    base.relations.extend([rel, other]);
    let center = [right, 100.0];
    let plain_snap = Arc::new(base.clone());
    let mut bent = base.clone();
    bent.bends.insert(bend.id(), bend.clone());
    let mut moved = bent.clone();
    // 弯好之后把终点那张卡往右下挪：弯法记在弦上，线跟着两头一起转、一起伸长。
    moved.instances[leaves[1]].pos = [right + 420.0, 260.0];
    let mut noted = bent.clone();
    let at = noted.relations.len() - 2;
    noted.relations[at].note = Some("比较两种做法的差别".into());
    let (bent, moved, noted) = (Arc::new(bent), Arc::new(moved), Arc::new(noted));
    let mut s = Shooter::new(&plain_snap, dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let view = |zoom: f64| {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(center);
            v
        };
        let v = view(1.0);
        // 弯之前：先画一帧知道线在哪，鼠标放到它的把手上，再画一帧出墨点。
        let mut board = Board::new(crate::vault::default_space());
        board.frame(&plain_snap, &v, None, &theme, &plain(None), 0.0);
        let Some(handle) = board.edge_lines().iter().find(|l| key.is(board.relation(l))).map(|l| l.handle) else { continue };
        let list = board.frame(&plain_snap, &v, None, &theme, &plain(Some(handle)), 0.0).list;
        s.save(&format!("{tag}-before"), &list, [size.0, size.1]);
        // 拖动中：把手往上拖，线跟着鼠标弯。
        let to = [handle[0], handle[1] - 160.0 * size.2 as f32];
        let ui = kb_scene::Ui { bend: Some((&key, to)), ..plain(None) };
        let list = board.frame(&plain_snap, &v, None, &theme, &ui, 0.0).list;
        s.save(&format!("{tag}-drag"), &list, [size.0, size.1]);
        // 带批注：把手在批注外面，鼠标放上去出墨点。
        let mut board = Board::new(crate::vault::default_space());
        board.frame(&noted, &v, None, &theme, &plain(None), 0.0);
        if let Some(h) = board.edge_lines().iter().find(|l| key.is(board.relation(l))).map(|l| l.handle) {
            let list = board.frame(&noted, &v, None, &theme, &plain(Some(h)), 0.0).list;
            s.save(&format!("{tag}-noted"), &list, [size.0, size.1]);
        }
        // 存下之后、挪卡之后：几个缩放。
        for zoom in [0.5, 1.0, 1.6] {
            s.shoot_with(&format!("{tag}-after-{zoom}"), &bent, &theme, &[(view(zoom), plain(None), 0.0)]);
            s.shoot_with(&format!("{tag}-moved-{zoom}"), &moved, &theme, &[(view(zoom), plain(None), 0.0)]);
        }
    }
}
