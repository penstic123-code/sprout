//! 表格组件在白板上的离屏截图（`kb-app --fake --shots board <目录>` 的 sheet 场景，design/views.md「表格组件」）：
//! 一张手填的表放在假白板的卡旁边，卡片级、标签级、远看三档，两种窗口。表格没有后台出数，不碰知识库。
//! 格子里的输入框是 egui 的字，离屏截图里没有（同卡片编辑）；页面上的样子见 user_page_shots 的 `sheet`。

use std::sync::Arc;

use kb_domain::{sheet::{Col, Sheet, SheetRow}, Component, Id};

use crate::shots::{plain, Env, Shooter, SIZES};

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
    snap.components.insert(id, Component { id, kind: kb_domain::sheet::KIND.into(), region, parent: None, pos: at, size: None, data: serde_json::to_string(&sheet).expect("表格能转 JSON") });
    snap.rev = 1;
    let snap = Arc::new(snap);
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on(at);
            s.shoot(&format!("{}-sheet-{name}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
        }
    }
}
