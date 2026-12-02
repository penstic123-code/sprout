//! 表格组件在白板上的离屏截图（`kb-app --fake --shots board <目录>` 的 sheet 场景，design/views.md「表格组件」）：
//! 一张手填的表放在假白板的卡旁边，卡片级、标签级、远看三档，两种窗口。表格没有后台出数，不碰知识库。
//! 表下面再放一张进度卡和一块关系白板（另两种组件也在白板上看一眼）。
//! 格子里的输入框是 egui 的字，离屏截图里没有（同卡片编辑）；页面上的样子见 user_page_shots 的 `sheet`。

use std::sync::Arc;

use kb_domain::{sheet::{Col, Sheet, SheetRow}, Component, Id};

use crate::shots::{plain, Env, Shooter, SIZES};
use kb_scene::Ui;

const ZOOMS: [(&str, f64); 3] = [("card", 1.25), ("label", 0.6), ("far", 0.25)];

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut snap = crate::fake::flat(20);
    let at = snap.instances.first().map_or([0.0, 0.0], |i| [i.pos[0] + 420.0, i.pos[1]]);
    let row = |key: &str, cells: &[(&str, &str)]| SheetRow { key: key.into(), cells: cells.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
    let sheet = Sheet {
        title: "采购".into(),
        cols: [("a", "名称"), ("b", "数量"), ("c", "日期"), ("d", "买了")].map(|(key, label)| Col { key: key.into(), label: label.into() }).into(),
        rows: vec![row("r1", &[("a", "稿纸"), ("b", "12"), ("c", "2026-11-30"), ("d", "true")]), row("r2", &[("a", "墨水"), ("b", "3"), ("c", "2026-12-02"), ("d", "false")]), row("r3", &[])],
    };
    let region = snap.regions.keys().min().copied().unwrap_or(Id(0));
    let id = Id(0x5ee7);
    snap.components.insert(id, Component { id, kind: kb_domain::sheet::KIND.into(), region, parent: None, pos: at, size: None, z: 0.0, data: serde_json::to_string(&sheet).expect("表格能转 JSON") });
    let card = snap.nodes.keys().next().copied();
    let others = [
        (Id(0x5ee8), kb_domain::progress::KIND, [at[0], at[1] + 300.0], serde_json::json!({ "title": "读完《纸与墨》", "track": "task", "state": "doing", "done": 3, "total": 8 })),
        (Id(0x5ee9), kb_domain::relation_board::KIND, [at[0] + 520.0, at[1] + 120.0], serde_json::json!({
            "title": "纸的来源", "layout": "force",
            "nodes": [{ "key": "n1", "label": "树", "card": card }, { "key": "n2", "label": "纸浆" }, { "key": "n3", "label": "稿纸" }, { "key": "n4", "label": "墨水" }],
            "links": [{ "from": "n1", "to": "n2", "kind": "做成" }, { "from": "n2", "to": "n3", "kind": "做成" }, { "from": "n4", "to": "n3", "kind": "写在" }],
        })),
    ];
    for (id, kind, pos, data) in others {
        snap.components.insert(id, Component { id, kind: kind.into(), region, parent: None, pos, size: None, z: 0.0, data: data.to_string() });
    }
    snap.rev = 1;
    let snap = Arc::new(snap);
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on([at[0] + 260.0, at[1] + 150.0]);
            s.shoot(&format!("{}-sheet-{name}", crate::shots::tag(size)), &theme, &[(v.clone(), plain(None), 0.0)]);
            // 选中了的表（点表身先选中，再点格子才打字：canvas.rs press）。
            if name == "card" {
                let picked = std::collections::HashSet::from([id]);
                s.shoot(&format!("{}-sheet-selected", crate::shots::tag(size)), &theme, &[(v, Ui { selected: &picked, ..plain(None) }, 0.0)]);
            }
        }
    }
}
