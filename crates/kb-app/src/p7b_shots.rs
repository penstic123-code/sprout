//! P7b ① 的离屏截图（`kb-app --p7b-shots <目录>`）：建议关系的淡虚线（七种风格）、悬停在建议线上出的确认 / 拒绝按钮、
//! 确认之后变成普通线。两种窗口大小。演示库里没有建议关系，这里在内存里把关系最多那张卡的语义关系改一半成建议、
//! 一条成拒绝（不写库）。

use std::{collections::HashSet, path::Path, sync::Arc};

use kb_domain::{RelationKind, RelationStatus, Snapshot};
use kb_scene::{Board, Ui, Viewport};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    edge_bar::EdgeBar,
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let semantic = |r: &kb_domain::Relation| matches!(r.kind, RelationKind::Semantic(_));
    let center = snap.instances.iter().max_by_key(|i| snap.relations.iter().filter(|r| semantic(r) && (r.from == i.node || r.to == i.node)).count()).expect("库里有卡");
    let mut mixed = Snapshot::clone(snap);
    let mine: Vec<usize> = (0..mixed.relations.len()).filter(|&k| semantic(&mixed.relations[k]) && (mixed.relations[k].from == center.node || mixed.relations[k].to == center.node)).collect();
    for (n, &k) in mine.iter().enumerate() {
        mixed.relations[k].status = match n % 3 {
            0 | 1 => RelationStatus::Suggested,
            _ => RelationStatus::Rejected,
        };
    }
    let mixed = Arc::new(mixed);
    let snap = &mixed;
    let mut s = Shooter::new(snap, dir);
    let none = HashSet::new();
    let at = |size: (u32, u32, f64), zoom: f64| {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on(center.pos);
        v
    };

    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let t = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.shoot_with(&format!("suggested-{name}"), snap, &t, &[(at(SIZES[0], 0.7), plain(None), 0.0)]);
        hover(&mut s, snap, &t, at(SIZES[0], 0.7), SIZES[0], &format!("hover-{name}"));
    }
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        for zoom in [0.4, 0.7, 1.2] {
            hover(&mut s, snap, &theme, at(size, zoom), size, &format!("{tag}-hover-{zoom}"));
        }
        // 确认之后：同一视野，第一条建议变成已确认。
        let mut done = Snapshot::clone(snap);
        if let Some(r) = done.relations.iter_mut().find(|r| r.status == RelationStatus::Suggested) {
            r.status = RelationStatus::Confirmed;
        }
        let done = Arc::new(done);
        s.shoot_with(&format!("{tag}-confirmed"), &done, &theme, &[(at(size, 0.7), Ui { selected: &none, ..plain(None) }, 0.0)]);
    }
}

/// 鼠标停在第一条建议线的中点：白板画一帧，再按这一帧的线摆按钮。
fn hover(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, v: Viewport, size: (u32, u32, f64), name: &str) {
    let mut board = Board::new(theme, v.zoom, crate::vault::default_space());
    board.frame(snap, &v, theme, &plain(None), 0.0);
    let Some(line) = board.edge_lines().iter().find(|l| board.relation(l).status == kb_domain::RelationStatus::Suggested && board.top(l.mid()).is_none() && inside(l.mid(), size)).cloned() else {
        eprintln!("{name}：视野里没有不压在卡上的建议线");
        return;
    };
    let cursor = line.mid();
    let mut list = board.frame(snap, &v, theme, &plain(Some(cursor)), 0.0).list;
    let dpr = size.2 as f32;
    let input = Input::default();
    let mut bar = EdgeBar::default();
    let mut st = std::mem::take(&mut bar.ui);
    let mut ui = kb_ui::Ui::new(theme, &mut st, &input, dpr, 0.0);
    bar.frame(&mut ui, theme, &board, Some(cursor), dpr);
    list.items.extend(ui.finish().list.items);
    s.save(name, &list, [size.0, size.1]);
}

/// 点在窗口里（离边留一成）。
fn inside(p: [f32; 2], (w, h, _): (u32, u32, f64)) -> bool {
    let (w, h) = (w as f32, h as f32);
    p[0] > w * 0.1 && p[0] < w * 0.9 && p[1] > h * 0.1 && p[1] < h * 0.9
}
