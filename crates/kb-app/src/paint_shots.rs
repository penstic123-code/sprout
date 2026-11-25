//! 调色盘的离屏截图（`kb-app --paint-shots <目录>`）：选中并排的三张卡，选区下方出调色盘；
//! 涂色之前、涂成 sage 之后、再换成代码皮肤之后（颜色留着）。两种窗口、两个缩放。涂改在内存里做（同 ops.rs 的合并），不写库。

use std::{collections::HashSet, path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, Viewport};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    paint_bar::{Intent, PaintBar},
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    // 三张叶子卡（没有别的实例挂在它下面）拿到根空间、摆在所有内容右边并排（同 edge_note_shots.rs 的做法），相机对准中间那张。
    let mut base = Snapshot::clone(snap);
    let leaves: Vec<usize> = (0..base.instances.len()).filter(|&k| base.instances.iter().all(|j| j.parent != Some(base.instances[k].id))).take(3).collect();
    let right = base.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos[0]).fold(0.0, f64::max) + 3000.0;
    for (n, &k) in leaves.iter().enumerate() {
        base.instances[k].parent = None;
        base.instances[k].pos = [right + (n as f64 - 1.0) * 300.0, 0.0];
    }
    let selected: HashSet<Id> = leaves.iter().map(|&k| base.instances[k].id).collect();
    let center = base.instances[leaves[1]].clone();
    let snap = &Arc::new(base);
    let painted = restyle(snap, &selected, Intent::Paper(Some("sage".into())));
    let skinned = restyle(&painted, &selected, Intent::Skin(Some("code".into())));
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        for zoom in [0.7, 1.2] {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(center.pos);
            for (name, snap) in [("before", snap), ("sage", &painted), ("code", &skinned)] {
                shoot(&mut s, snap, &theme, v, size, &selected, &format!("{tag}-{zoom}-{name}"));
            }
        }
    }
}

/// 和命令线程同一条合并（kb_theme::with_keys），直接改内存里的快照。
fn restyle(snap: &Arc<Snapshot>, ids: &HashSet<Id>, it: Intent) -> Arc<Snapshot> {
    let keys = it.keys();
    let keys: Vec<(&str, Option<&str>)> = keys.iter().map(|(k, v)| (*k, v.as_deref())).collect();
    let mut out = Snapshot::clone(snap);
    for i in out.instances.iter_mut().filter(|i| ids.contains(&i.id)) {
        i.style = kb_theme::with_keys(i.style.as_deref(), &keys);
    }
    out.rev += 1;
    Arc::new(out)
}

/// 白板画一帧（知道选中的卡画在哪），再画一帧、按它摆调色盘。
fn shoot(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, v: Viewport, size: (u32, u32, f64), selected: &HashSet<Id>, name: &str) {
    let ui = Ui { selected, ..plain(None) };
    let mut board = Board::new(crate::vault::default_space());
    board.frame(snap, &v, theme, &ui, 0.0);
    let mut list = board.frame(snap, &v, theme, &ui, 0.0).list;
    let dpr = size.2 as f32;
    let input = Input::default();
    let mut st = kb_ui::UiState::default();
    let mut kui = kb_ui::Ui::new(theme, &mut st, &input, dpr, 0.0);
    let mut hits = Vec::new();
    PaintBar::default().frame(&mut kui, theme, &board, snap, selected, dpr, 0.0, [size.0 as f32, size.1 as f32], &[], &mut hits);
    list.items.extend(kui.finish().list.items);
    s.save(name, &list, [size.0, size.1]);
}
