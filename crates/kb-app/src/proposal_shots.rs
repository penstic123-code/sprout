//! 提议虚线框的离屏截图（`kb-app --proposal-shots <目录>`）：演示库里没有整理提议，这里在内存里挑画面中间看得见的几张卡当两条提议
//! （成员收在收起的框里时圈那个框，由白板自己判断）。两种窗口大小、三档缩放。不写库。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Ui, ui::Proposed};
use kb_ui::Input;

use crate::{proposal_bar::ProposalBar, shots::{SIZES, Shooter, plain}, themes::Files};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        for zoom in [0.4, 0.7, 1.2] {
            let v = s.view(size, zoom);
            let mut board = Board::new(&theme, zoom, crate::vault::default_space());
            board.frame(snap, &v, &theme, &plain(None), 0.0);
            // 画面中间一格格点下看得见的卡（每格取最上面那张，去重），离中心最近的 8 个：前 4 个一条提议，后 4 个一条。
            let (w, h) = (v.size[0] as f32, v.size[1] as f32);
            let mut seen: Vec<Id> = Vec::new();
            let mut pts: Vec<[f32; 2]> = (1..20).flat_map(|i| (1..20).map(move |j| [w * i as f32 / 20.0, h * j as f32 / 20.0])).collect();
            pts.sort_by(|a, b| (a[0] - w / 2.0).hypot(a[1] - h / 2.0).total_cmp(&(b[0] - w / 2.0).hypot(b[1] - h / 2.0)));
            for p in pts {
                let node = board.top(p).and_then(|inst| snap.instances.iter().find(|i| i.id == inst)).map(|i| i.node);
                if let Some(n) = node.filter(|n| !seen.contains(n)) {
                    seen.push(n);
                }
            }
            let nodes: Vec<Id> = seen.into_iter().take(8).collect();
            let half = nodes.len() / 2;
            let message = nodes[0];
            let proposals = [Proposed { key: (message, 0), members: nodes[..half].to_vec() }, Proposed { key: (message, 1), members: nodes[half..].to_vec() }];
            let ui = Ui { proposals: &proposals, ..plain(None) };
            board.frame(snap, &v, &theme, &ui, 0.0);
            let mut list = board.frame(snap, &v, &theme, &ui, 0.0).list;
            let (input, dpr) = (Input::default(), size.2 as f32);
            let mut bar = ProposalBar::default();
            let mut st = kb_ui::UiState::default();
            let mut kui = kb_ui::Ui::new(&theme, &mut st, &input, dpr, 0.0);
            bar.frame(&mut kui, &theme, &board, dpr, 0.0, &[], &mut Vec::new());
            list.items.extend(kui.finish().list.items);
            s.save(&format!("{}x{}-proposal-{zoom}", size.0, size.1), &list, [size.0, size.1]);
        }
    }
}
