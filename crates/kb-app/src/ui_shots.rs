//! 白板外观大修的离屏截图（`kb-app <临时库> --ui-shots <目录>`）：对准"英语写作"那棵树，
//! 七个缩放 × 两种窗口，加一张和用户截图一样大小（1487 × 865，系统缩放 1.25）的，和两次换级的中间帧。
//! 只看白板本身（工具条在窗口里画，这里不画）。

use std::{path::Path, sync::Arc};

use kb_domain::Snapshot;
use kb_scene::Viewport;
use kb_theme::Theme;

use crate::{
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

const ZOOMS: [f64; 7] = [0.06, 0.25, 0.45, 0.8, 1.0, 1.6, 3.0];
const TREE: &str = "英语写作";

/// 对准那棵树：区域里所有实例的外接框中心。
fn tree_view(snap: &Snapshot, (w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
    let region = snap.regions.values().find(|r| r.name == TREE).map(|r| r.id);
    let pts: Vec<[f64; 2]> = snap.instances.iter().filter(|i| Some(i.region) == region).map(|i| i.pos).collect();
    let b = pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
    v.center_on([(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
    v
}

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme: Theme = files.load().expect("主题有错");
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        for zoom in ZOOMS {
            let v = tree_view(snap, size, zoom);
            s.shoot_with(&format!("{}x{}-z{zoom}", size.0, size.1), snap, &theme, &[(v, plain(None), 0.0)]);
        }
    }
    let owner = (1487, 865, 1.25);
    s.shoot_with("owner-view", snap, &theme, &[(tree_view(snap, owner, 0.36), plain(None), 0.0)]);
    // 换级的中间帧：停在阈值下面，放大越过阈值，取过渡一半处。
    let half = theme.transition("lod").ms as f64 / 2000.0;
    for (name, t) in [("dot-label", theme.lod.dot_to_label), ("label-card", theme.lod.label_to_card)] {
        let (a, b) = (tree_view(snap, SIZES[0], t * 0.9), tree_view(snap, SIZES[0], t * 1.2));
        s.shoot_with(&format!("switch-{name}-half"), snap, &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);
    }
    for name in kb_theme::STYLES.iter().map(|(n, _)| *n) {
        let theme = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.shoot_with(&format!("style-{name}-z0.8"), snap, &theme, &[(tree_view(snap, SIZES[0], 0.8), plain(None), 0.0)]);
    }
}
