//! 传送门四枚模切贴纸的离屏截图（`kb-app <临时库> --shots portal <目录>`，design/map.md 第 6 节）：
//! 并排展示拱门、小汽车、火车、飞机四枚贴纸（各跟不同目的地色板）与一枚失效/废纸篓传送门，
//! 在近看、中档、远看（flat 剪影）与两种窗口下出图，供验收外观。

use std::sync::Arc;

use kb_domain::{
    Component, Id, Instance, Node, Region, Snapshot, Status,
    portal::{self, Portal},
};

use crate::shots::{Env, SIZES, Shooter, plain};

const ZOOMS: [(&str, f64); 3] = [("card", 1.35), ("mid", 0.7), ("far", 0.14)];

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut snap = Snapshot::default();
    let main_id = Id(1);
    snap.regions.insert(main_id, Region { id: main_id, name: "main".into(), bounds: [-600.0, -300.0, 600.0, 300.0], style: None, page: None });

    let regions = [
        (Id(10), "写作", "sage"),
        (Id(11), "生活", "clay"),
        (Id(12), "工作", "fog"),
        (Id(13), "灵感", "sky"),
    ];
    for (id, name, tint) in regions {
        snap.regions.insert(id, Region { id, name: name.into(), bounds: [0.0, 0.0, 400.0, 400.0], style: Some(format!("tint = \"{tint}\"")), page: None });
    }

    let targets = [
        (Id(20), Id(30), Id(10), "group", Status::Confirmed, "大纲", "arch", -380.0),
        (Id(21), Id(31), Id(11), "group", Status::Confirmed, "旅行计划", "car", -190.0),
        (Id(22), Id(32), Id(12), "map", Status::Confirmed, "工作地图", "train", 0.0),
        (Id(23), Id(33), Id(13), "note", Status::Confirmed, "灵感卡片", "plane", 190.0),
        (Id(24), Id(34), Id(10), "note", Status::Trashed { at: 0 }, "旧草稿", "arch", 380.0),
    ];

    for (idx, (nid, iid, rid, kind, status, title, look, x)) in targets.into_iter().enumerate() {
        snap.nodes.insert(nid, Node { id: nid, kind: kind.into(), status, title: title.into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: iid, node: nid, region: rid, parent: None, pos: [x, -900.0], size: None, style: None, pad: None, z: None });
        let cid = Id(100 + idx as u128);
        let data = serde_json::to_string(&Portal { to: iid, look: look.into(), cover: None }).expect("传送门能转 JSON");
        snap.components.insert(cid, Component { id: cid, kind: portal::KIND.into(), region: main_id, parent: None, pos: [x, 0.0], size: None, z: 0.0, data });
    }
    snap.rev = 1;
    let snap = Arc::new(snap);
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on([0.0, 0.0]);
            s.shoot(&format!("{}-portal-{name}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
        }
    }
}
