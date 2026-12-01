//! "让开"钮的离屏截图（`kb-app <库> --shots room <目录>`，design/map.md 第 8 节）：两块区域，把乙拖到压着甲（松手后区域旁出钮）、
//! 按"让开"之后（乙不动，甲被推开，钮没了）。每帧走 full_shots.rs 的窗口；写入走真的命令层，在一个临时空库里（不碰传进来的库）。

use std::sync::Arc;

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::cull::Job;
use kb_store::Vault;
use kb_theme::Theme;
use serde_json::json;

use crate::{chat::ChatPane, full_shots::Win, shot_seed::act, shots::{Env, SIZES, Shooter}};

/// 一块区域：建一个框、里面放两张卡；返回框的实例 id。
fn region(engine: &Engine, title: &str, at: [f64; 2]) -> Id {
    let made = act(engine, "batch", json!({ "commands": [
        { "name": "create", "args": { "title": title, "kind": kb_domain::board::KIND } },
        { "name": "place", "args": { "node": "$0", "region": "main", "pos": at } },
    ] }));
    let frame = made["results"][1]["instance"].as_str().expect("框的实例").to_string();
    for (k, x) in [-140.0, 140.0].into_iter().enumerate() {
        act(engine, "batch", json!({ "commands": [
            { "name": "create", "args": { "title": format!("{title}{}", k + 1), "status": "confirmed" } },
            { "name": "place", "args": { "node": "$0", "parent": frame, "pos": [x, 0.0] } },
        ] }));
    }
    frame.parse().expect("实例 id")
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("room");
    let engine = Engine::new(Arc::new(Vault::open(&root).expect("临时库打得开")), kb_command::Settings::load(None).expect("默认设置"));
    let (a, b) = (region(&engine, "甲", [0.0, 0.0]), region(&engine, "乙", [900.0, 0.0]));
    let start = engine.store().snapshot();
    let cull = |snap: &Arc<Snapshot>| Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None }.run());
    // 拖乙压到甲上松手（一条 move，和界面松手发的一样）；按钮盯着乙。
    let at = start.instance(b).expect("乙在").pos;
    act(&engine, "move", json!({ "instance": b, "pos": [at[0] - 450.0, at[1] + 60.0] }));
    let dropped = engine.store().snapshot();
    act(&engine, "make_room", json!({ "frame": b }));
    let pushed = engine.store().snapshot();

    let mut s = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut w = Win::new(&theme, &engine, cull(&start), ChatPane::default(), size);
        w.room.arm(&start, [b]);
        for (name, snap) in [("before", &dropped), ("after", &pushed)] {
            w.load(snap.clone());
            let left = w.area()[0];
            let spread = |snap: &Snapshot| [a, b].map(|i| snap.instance(i).expect("在").pos);
            let at: Vec<[f64; 2]> = spread(&dropped).into_iter().chain(spread(&pushed)).flat_map(|p| [[p[0] - 420.0, p[1] - 220.0], [p[0] + 420.0, p[1] + 220.0]]).collect();
            crate::shots::fit_points(&mut w.stage.view, at, 120.0, left);
            w.settle();
            w.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
}
