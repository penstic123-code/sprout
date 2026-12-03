//! 子白板自己的颜色的离屏截图（`kb-app <库> --shots board <目录>` 里的 board-tint，design/ui-redesign.md「区域色」）：
//! 一块涂了色的大白板里连建四块子白板（命令层取色，不是手涂的），其中一块里再嵌两块；展开和缩远两档、两种窗口。
//! 写入走真的命令层，在一个临时空库里（不碰传进来的库）。

use std::{collections::HashSet, sync::Arc};

use kb_command::Engine;
use kb_scene::{ui::Ui, Viewport};
use kb_store::Vault;
use kb_theme::Theme;
use serde_json::json;

use crate::{shot_seed::act, shots::{plain, Env, Shooter, SIZES}};

/// 在 into 里建一块子白板（不写 into 就是根），里面放两张卡；返回框的实例 id。
fn board(engine: &Engine, into: Option<&str>, title: &str, at: [f64; 2]) -> String {
    let mut args = json!({ "at": at });
    if let Some(i) = into {
        args["into"] = json!(i);
        args["here"] = json!(i);
    }
    let frame = act(engine, "new_frame", args)["results"][1]["instance"].as_str().expect("框的实例").to_string();
    for k in 0..2 {
        let card = act(engine, "batch", json!({ "commands": [
            { "name": "create", "args": { "title": format!("{title}{}", k + 1), "status": "confirmed" } },
            { "name": "place", "args": { "node": "$0", "parent": frame, "pos": [k as f64 * 280.0, 0.0] } },
        ] }));
        assert!(card["results"][1]["instance"].is_string());
    }
    frame
}

/// 展开、缩远两档（缩远时只靠颜色分得出子白板）。
const ZOOMS: [(&str, f64); 2] = [("open", 0.4), ("far", 0.25)];

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("board-tint");
    let engine = Engine::new(Arc::new(Vault::open(&root).expect("临时库打得开")), kb_command::Settings::load(None).expect("默认设置"));
    let outer = board(&engine, None, "写作", [0.0, 0.0]);
    act(&engine, "style", json!({ "target": outer, "style": "tint = \"sky\"" }));
    let subs: Vec<String> = (0..4).map(|k| board(&engine, Some(&outer), &format!("子{}", k + 1), [(k % 2) as f64 * 1300.0, (k / 2) as f64 * 1100.0])).collect();
    for k in 0..2 {
        board(&engine, Some(&subs[0]), &format!("孙{}", k + 1), [k as f64 * 800.0, 450.0]);
    }
    let snap = engine.store().snapshot();
    let mut s = Shooter::new(&snap, c.dir);
    let none = HashSet::new();
    for size in SIZES {
        let tag = crate::shots::tag(size);
        for (name, zoom) in ZOOMS {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on([650.0, 550.0]);
            let ui = || Ui { selected: &none, ..plain(None) };
            s.shoot_with(&format!("{tag}-{name}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0), (v, ui(), 2.0)]);
        }
    }
}
