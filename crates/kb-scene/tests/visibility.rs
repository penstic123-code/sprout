//! 白板视口和拖动共用候选时，画序、命中和拖入屏内的卡片都不能重漏。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Instance, Node, Region, Snapshot, Status};
use kb_scene::{Board, Ui, Viewport, space::Config};

#[test]
fn drag_and_pan_keep_one_hit_per_visible_card_and_respect_z_order() {
    let theme = kb_theme::load(&[]).unwrap();
    let config = Config {
        geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 },
        lines: 3,
    };
    let region = Id(1);
    let node = Id(2);
    let make = |id, x, z| Instance { id: Id(id), node, region, parent: None, pos: [x, 0.0], size: None, style: None, pad: None, z };
    let far = 30_000.0;
    for (z, top) in [(None, Id(102)), (Some(3.0), Id(101))] {
        let snap = Arc::new(Snapshot {
            nodes: [(node, Node { id: node, kind: "note".into(), title: "笔记".into(), body: "内容".into(), status: Status::Confirmed, aliases: vec![] })].into(),
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            instances: vec![make(101, 0.0, z), make(102, 0.0, None), make(103, far, None)],
            ..Snapshot::default()
        });
        for zoom in [0.08, 1.0] {
            let mut board = Board::new(config);
            let mut view = Viewport { pan: [0.0; 2], zoom, dpr: 1.0, size: [1024.0, 768.0] };
            view.center_on([0.0; 2]);
            let center = view.to_screen([0.0; 2]).map(|x| x as f32);
            let at = |b: &Board| b.index().top(center);
            board.frame(&snap, &view, None, &theme, &Ui::default(), 0.0);
            assert_eq!(at(&board), Some(top));
            let selected = HashSet::from([Id(101)]);
            let ui = Ui { selected: &selected, drag: Some((&selected, [0.0; 2])), ..Ui::default() };
            board.frame(&snap, &view, None, &theme, &ui, 1.0);
            assert_eq!(at(&board), Some(Id(101)));
            assert_eq!(board.index().cards().count(), 2);
            let incoming = HashSet::from([Id(103)]);
            let ui = Ui { selected: &incoming, drag: Some((&incoming, [-far, 0.0])), ..Ui::default() };
            board.frame(&snap, &view, None, &theme, &ui, 2.0);
            assert_eq!(at(&board), Some(Id(103)));
            assert_eq!(board.index().cards().count(), 3);
            view.center_on([far, 0.0]);
            board.frame(&snap, &view, None, &theme, &Ui::default(), 3.0);
            assert_eq!(board.index().cards().count(), 1);
            assert_eq!(at(&board), Some(Id(103)));
        }
    }
}
