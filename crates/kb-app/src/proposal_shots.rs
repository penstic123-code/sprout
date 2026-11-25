//! 提议虚线框的离屏截图（`kb-app --proposal-shots <目录>`）：演示库里没有整理提议，这里在内存里挑两组离得近的卡当两条提议
//! （其中一组的成员收在收起的框里时圈那个框，由白板自己判断）。两种窗口大小、三档缩放。不写库。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, ui::Proposed, Viewport};
use kb_ui::Input;

use crate::{proposal_bar::ProposalBar, shots::{SIZES, Shooter, plain}, themes::Files};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let centre = snap.instances.iter().max_by_key(|i| snap.relations.iter().filter(|r| r.from == i.node || r.to == i.node).count()).expect("库里有卡");
    // 离中心卡最近的 8 张：前 4 张一条提议，后 4 张一条。
    let mut near: Vec<_> = snap.instances.iter().collect();
    near.sort_by(|a, b| (a.pos[0] - centre.pos[0]).hypot(a.pos[1] - centre.pos[1]).total_cmp(&(b.pos[0] - centre.pos[0]).hypot(b.pos[1] - centre.pos[1])));
    let nodes: Vec<Id> = near.iter().take(8).map(|i| i.node).collect();
    let proposals = [Proposed { id: 0, members: &nodes[..4] }, Proposed { id: 1, members: &nodes[4..] }];
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        for zoom in [0.4, 0.7, 1.2] {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(centre.pos);
            let ui = Ui { proposals: &proposals, ..plain(None) };
            let mut board = Board::new(&theme, zoom, crate::vault::default_space());
            board.frame(snap, &v, &theme, &ui, 0.0);
            let mut list = board.frame(snap, &v, &theme, &ui, 0.0).list;
            let (input, dpr) = (Input::default(), size.2 as f32);
            let mut bar = ProposalBar::default();
            let mut st = std::mem::take(&mut bar.ui);
            let mut kui = kb_ui::Ui::new(&theme, &mut st, &input, dpr, 0.0);
            bar.frame(&mut kui, &theme, &board, dpr);
            list.items.extend(kui.finish().list.items);
            s.save(&format!("{}x{}-proposal-{zoom}", size.0, size.1), &list, [size.0, size.1]);
        }
    }
}
