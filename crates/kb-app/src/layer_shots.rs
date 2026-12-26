//! 层次的离屏截图（`kb-app <库> --shots layer <目录>`，design/map.md R5）：两张卡压在一起，乙在甲上面；
//! 对乙做"放到最底下"（和右键菜单发的一样，一条 move 只写 z）之后甲在上面。写入走真的命令层，在一个临时空库里（不碰传进来的库）。

use std::sync::Arc;

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::cull::Job;
use kb_store::Vault;
use kb_theme::Theme;
use serde_json::json;

use crate::{chat::ChatPane, full_shots::Win, shot_seed::act, shots::{Env, SIZES, Shooter}};

/// 摆一张带正文的卡，返回它的实例 id。
fn card(engine: &Engine, title: &str, body: &str, at: [f64; 2]) -> Id {
    let made = act(engine, "batch", json!({ "commands": [
        { "name": "create", "args": { "title": title, "body": body, "status": "confirmed" } },
        { "name": "place", "args": { "node": "$0", "region": "main", "pos": at } },
    ] }));
    made["results"][1]["instance"].as_str().expect("实例").parse().expect("实例 id")
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("layer");
    let engine = Engine::new(Arc::new(Vault::open(&root).expect("临时库打得开")), kb_command::Settings::load(None).expect("默认设置"));
    let (a, b) = (card(&engine, "甲", "先放的一张", [0.0, 0.0]), card(&engine, "乙", "后放的一张", [120.0, 60.0]));
    let before = engine.store().snapshot();
    let pos = before.instance(b).expect("乙在").pos;
    act(&engine, "move", json!({ "instance": b, "pos": pos, "z": "bottom" }));
    let after = engine.store().snapshot();
    let cull = |snap: &Arc<Snapshot>| Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());

    let mut s = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut w = Win::new(&theme, &engine, cull(&before), ChatPane::default(), size);
        for (name, snap) in [("before", &before), ("after", &after)] {
            w.load(snap.clone());
            let left = w.area()[0];
            let p = [a, b].map(|i| snap.instance(i).expect("在").pos);
            crate::shots::fit_points(&mut w.stage.view, p.iter().flat_map(|p| [[p[0] - 260.0, p[1] - 200.0], [p[0] + 260.0, p[1] + 200.0]]).collect::<Vec<_>>(), 120.0, left);
            w.settle();
            w.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
}
