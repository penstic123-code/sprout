//! 地图底纹和名字的整窗截图（`--shots map` 的 map-look，design/map.md 第 9 节「改名和底纹」）：主地图和新建的地图各一张，
//! 默认时底纹要一样（都是桌面）；两张都经 `map_set` 改名、换成方格后再各拍一张。每个两种窗口。写入走真的命令层，在临时空库里。

use std::sync::Arc;

use kb_command::Engine;
use kb_domain::Id;
use kb_scene::cull::Job;
use kb_store::Vault;
use serde_json::json;

use crate::{chat::ChatPane, full_shots::Win, shot_seed::act, shots::{Env, SIZES, Shooter}};

fn card(engine: &Engine, title: &str, parent: Option<Id>, pos: [f64; 2]) {
    let mut place = json!({ "node": "$0", "pos": pos });
    match parent {
        Some(f) => place["parent"] = json!(f),
        None => place["region"] = json!("main"),
    }
    act(engine, "batch", json!({ "commands": [{ "name": "create", "args": { "title": title, "status": "confirmed" } }, { "name": "place", "args": place }] }));
}

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("map-look");
    let engine = Engine::new(Arc::new(Vault::open(&root).expect("临时库打得开")), kb_command::Settings::load(None).expect("默认设置"));
    act(&engine, "map_set", json!({ "title": "主地图" }));
    for (k, t) in ["早晨", "读书", "记账"].iter().enumerate() {
        card(&engine, t, None, [k as f64 * 300.0, 0.0]);
    }
    let map: Id = act(&engine, "map", json!({ "new": true }))["frame"].as_str().and_then(|s| s.parse().ok()).expect("新地图的框");
    for (k, t) in ["计划", "周报"].iter().enumerate() {
        card(&engine, t, Some(map), [k as f64 * 300.0, 0.0]);
    }
    let first = engine.store().snapshot();
    let mut s = Shooter::new(&first, c.dir);
    for (stage, set) in [("default", None), ("grid", Some(("工作", "grid")))] {
        if let Some((title, look)) = set {
            act(&engine, "map_set", json!({ "frame": map, "title": title, "look": look }));
            act(&engine, "map_set", json!({ "title": "家", "look": look }));
        }
        let snap = engine.store().snapshot();
        let cull = Arc::new(Job { key: (theme.version, snap.rev), snap, theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
        for size in SIZES {
            let tag = crate::shots::tag(size);
            for (name, here) in [("main", None), ("map", Some(map))] {
                let mut w = Win::new(&theme, &engine, cull.clone(), ChatPane::default(), size);
                w.open_map(here);
                w.shoot(&mut s, &format!("{tag}-{stage}-{name}"));
            }
        }
    }
}
