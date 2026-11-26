//! 视图组件的离屏截图（`kb-app --fake --shots board <目录>` 的 views 场景，design/views.md）：一块平铺的假白板，
//! 上方放两个视图——今天的待办（列表）、工作（表格，列 due / est / done）；行由 views.rs 同一个出数函数当场算好。
//! 卡片级、标签级、远看、更远四档缩放，两种窗口。不碰知识库。

use std::sync::Arc;

use kb_scene::Ui;

use crate::shots::{SIZES, Shooter, plain, Env};

const ZOOMS: [(&str, f64); 4] = [("card", 1.25), ("label", 0.6), ("far", 0.25), ("tiny", 0.1)];

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let today = chrono::Local::now().date_naive();
    let mut snap = crate::fake::flat(60);
    // 两个视图放在卡的上方：x 取卡的中间，y 在最上面那张卡再往上一截。
    let (lo, hi) = snap.instances.iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), i| ([lo[0].min(i.pos[0]), lo[1].min(i.pos[1])], [hi[0].max(i.pos[0]), hi[1].max(i.pos[1])]));
    let at = [(lo[0] + hi[0]) / 2.0, lo[1] - 420.0];
    crate::fake::with_views(&mut snap, at, today);
    snap.rev = 1;
    let snap = Arc::new(snap);
    let feeds = crate::views::run(&snap, &crate::vault::default_settings(), &today.format("%Y-%m-%d").to_string());
    let ui = || Ui { views: Some(&feeds), ..plain(None) };
    let mut s = Shooter::new(&snap, c.dir);
    for size in SIZES {
        for (name, zoom) in ZOOMS {
            let mut v = s.view(size, zoom);
            v.center_on([at[0] + 30.0, at[1] + 120.0]);
            s.shoot(&format!("{}x{}-{name}", size.0, size.1), &theme, &[(v, ui(), 0.0)]);
        }
    }
}
