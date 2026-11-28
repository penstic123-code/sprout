//! P10 ⑥乙的离屏截图（`kb-app --edge-note-shots <目录>`）：悬停的卡出四个连接点、从连接点拖线（淡墨预览）、
//! 带批注的线（几个缩放，小到看不清就不画）。库里的线没有批注，这里在内存里把五张叶子卡拿出来摆在根空间、连上几条带说明的线（不写库）。

use std::{sync::Arc};

use kb_domain::{Actor, Relation, RelationKind, RelationStatus, Snapshot, Source};
use kb_ui::Input;
use kb_scene::{Viewport, anchor, ui::Link};

use crate::{
    edge_bar::EdgeBar,
    shots::{SIZES, Shooter, plain, Env},
    };

const NOTES: [&str; 3] = ["因为", "反例", "比较两种做法的差别"];

pub fn run(c: &Env) {
    let (snap, files, dir) = (&c.snap, c.files, c.dir);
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
    // 两条建议线：一条理由短，一条理由长到要裁成两行；悬停时小底里显示理由。
    let reasons = ["两张卡写的是同一件事", "一个说要把每天的记录整理成卡，另一个说要把零散的想法按主题收拢，两边做的其实是同一种归并，只是起点不同、说法不同，值得放在一起看"];
    for (n, reason) in [(1, reasons[0]), (2, reasons[1])] {
        let mut r = Relation::new(node(n), node(n + 2), RelationKind::Semantic("parallels".into()));
        r.status = RelationStatus::Suggested;
        r.source = Some(Source { by: Actor::Ai, model: None, confidence: 0.7, evidence: reason.to_string(), version: String::new() });
        noted.relations.push(r);
    }
    let center = noted.instances[leaves[0]].clone();
    let noted = Arc::new(noted);
    let mut s = Shooter::new(&noted, dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let view = |zoom: f64| {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(center.pos);
            v
        };
        // 批注：几个缩放。
        for zoom in [0.3, 0.7, 1.2] {
            s.shoot_with(&format!("{tag}-note-{zoom}"), &noted, &theme, &[(view(zoom), plain(None), 0.0)]);
        }
        // 悬停在建议线中点：小底里理由 + 确认 / 拒绝。
        let v = view(1.0);
        let mut stage = Shooter::stage(v);
        stage.draw(&noted, &theme, &plain(None), None, 0.0);
        let mids: Vec<[f32; 2]> = stage.board.hits().edges.lines.iter().filter(|l| stage.board.hits().edges.relation(l).status == RelationStatus::Suggested).map(|l| l.mid()).collect();
        for (k, mid) in mids.into_iter().enumerate() {
            let mut list = stage.draw(&noted, &theme, &plain(Some(mid)), None, 0.0).list;
            let (input, dpr) = (Input::default(), size.2 as f32);
            let mut st = kb_ui::UiState::default();
            let mut kui = kb_ui::Ui::new(&theme, &mut st, &input, dpr, 0.0);
            EdgeBar::default().frame(&mut kui, &theme, &stage.board, [0.0, 0.0, size.0 as f32, size.1 as f32], Some(mid), None, false, dpr);
            list.items.extend(kui.finish().list.items);
            s.save(&format!("{tag}-reason-{k}"), &list, [size.0, size.1]);
        }
        // 悬停中心那张卡：先画一帧知道它在哪，鼠标放在它中间；再画一帧，这一帧里连接点出来了。
        let v = view(1.0);
        let mut stage = Shooter::stage(v);
        stage.draw(&noted, &theme, &plain(None), None, 0.0);
        let c = v.to_screen(center.pos).map(|x| x as f32);
        stage.draw(&noted, &theme, &plain(Some(c)), None, 0.0);
        let list = stage.draw(&noted, &theme, &plain(Some(c)), None, 0.0).list;
        s.save(&format!("{tag}-anchors"), &list, [size.0, size.1]);
        // 从右边的连接点拖出一条线，鼠标在右下方。
        let Some(at) = stage.board.hits().anchors.as_ref().map(|a| anchor::points(a.rect, a.offset)[1]) else { continue };
        let ui = kb_scene::Ui { link: Some(Link { start: at, to: [at[0] + 220.0 * size.2 as f32, at[1] + 140.0 * size.2 as f32] }), ..plain(None) };
        let list = stage.draw(&noted, &theme, &ui, None, 0.0).list;
        s.save(&format!("{tag}-drag"), &list, [size.0, size.1]);
    }
}
