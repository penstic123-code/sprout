//! 白板外观大修的离屏截图（`kb-app <临时库> --ui-shots <目录>`）：进到演示库里"写作"那个框（嵌套空间里的一棵树），
//! 七个缩放 × 两种窗口，加一张和用户截图一样大小（1487 × 865，系统缩放 1.25）的，和一次换级的中间帧。
//! 只看白板本身（工具条在窗口里画，这里不画）。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_theme::Theme;

use crate::{
    shots::{SIZES, Shooter, local_view, shoot_in},
    themes::Files,
};

const ZOOMS: [f64; 7] = [0.06, 0.25, 0.45, 0.8, 1.0, 1.6, 3.0];
const TREE: &str = "写作";

/// 那棵树：标题是 TREE、里面有子项的实例（框）。演示库里没有就看根空间。
fn tree(snap: &Snapshot) -> Option<Id> {
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    snap.instances.iter().find(|i| snap.nodes.get(&i.node).is_some_and(|n| n.title == TREE) && has_kids(i.id)).map(|i| i.id)
}

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme: Theme = files.load().expect("主题有错");
    let mut s = Shooter::new(snap, dir);
    let (here, space) = (tree(snap), crate::vault::default_space());
    for size in SIZES {
        for zoom in ZOOMS {
            shoot_in(&mut s, &format!("{}x{}-z{zoom}", size.0, size.1), &theme, space, here, &[(local_view(snap, here, None, size, zoom), 0.0)]);
        }
    }
    let owner = (1487, 865, 1.25);
    shoot_in(&mut s, "owner-view", &theme, space, here, &[(local_view(snap, here, None, owner, 0.36), 0.0)]);
    // 换级的中间帧：停在阈值下面，放大越过阈值，取过渡一半处。
    let half = theme.transition("lod").ms as f64 / 2000.0;
    let t = theme.lod.label_to_card;
    let (a, b) = (local_view(snap, here, None, SIZES[0], t * 0.9), local_view(snap, here, None, SIZES[0], t * 1.2));
    shoot_in(&mut s, "switch-label-card-half", &theme, space, here, &[(a, 0.0), (b, 1.0), (b, 1.0 + half)]);
    for name in kb_theme::STYLES.iter().map(|(n, _)| *n) {
        let theme = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        shoot_in(&mut s, &format!("style-{name}-z0.8"), &theme, space, here, &[(local_view(snap, here, None, SIZES[0], 0.8), 0.0)]);
    }
}
