//! 教程库的离屏截图（`kb-app <教程库的副本> --shots pile <目录>` 里的 tutorial 场景，design/tutorial.md）：
//! 每个区域各拍近看（读得清卡）一张，两种窗口大小；看卡字读不读得清、有没有压在一起、区域是不是整齐地从上往下排。

use kb_scene::cull::Job;

use crate::shots::{Env, SIZES, Shooter, plain};

/// 区域的近看缩放：窗口放得下一个区域的宽。
const ZOOM: f64 = 0.45;

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let cull = Job { key: (theme.version, c.snap.rev), snap: c.snap.clone(), theme: std::sync::Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run();
    let mut s = Shooter::new(&c.snap, c.dir);
    // 根空间里的框，从上到下。
    let mut tops: Vec<(f64, String, [f64; 2])> = c
        .snap
        .instances
        .iter()
        .filter(|i| i.parent.is_none())
        .filter(|i| c.snap.nodes.get(&i.node).is_some_and(|n| n.kind == kb_domain::board::KIND))
        .filter_map(|i| Some((i.pos[1], c.snap.nodes.get(&i.node)?.title.clone(), cull.spaces.at.get(&i.id).map(|&k| cull.spaces.pos_in(&c.snap, k, 0))?)))
        .collect();
    tops.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (n, (_, title, at)) in tops.iter().enumerate() {
        for size in SIZES {
            let mut v = s.view(size, ZOOM);
            v.center_on(*at);
            s.shoot(&format!("{n:02}-{title}-{}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
        }
    }
}
