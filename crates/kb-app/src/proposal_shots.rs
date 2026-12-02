//! 提议虚线框的离屏截图（`kb-app --proposal-shots <目录>`）：演示库里没有整理提议，这里在内存里挑画面中间看得见的几张卡当两条提议
//! （成员收在收起的框里时圈那个框，由白板自己判断）。两种窗口大小、三档缩放。不写库。


use kb_domain::{Id, Snapshot};
use kb_scene::{Ui, Viewport, ui::Proposed};
use kb_ui::Input;

use crate::{proposal_bar::ProposalBar, shots::{SIZES, Shooter, plain, Env}};

pub fn run(c: &Env) {
    let (snap, files, dir) = (&c.snap, c.files, c.dir);
    let theme = files.load().expect("主题有错");
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        for zoom in [0.4, 0.7, 1.2] {
            let mut v = s.view(size, zoom);
            let mut stage = Shooter::stage(v);
            stage.draw(snap, &theme, &plain(None), 0.0);
            let mut nodes = visible(&stage, snap, v);
            // 取景点（总览 / 中心主题的中心）放大后可能正好落在空地上（演示库就是）：依次对准离它最近的根空间实例（框也算，卡都在框里），挑第一个看得见两张卡的。
            if nodes.len() < 2 {
                let c = v.to_world([v.size[0] / 2.0, v.size[1] / 2.0]);
                let mut roots: Vec<[f64; 2]> = snap.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos).collect();
                roots.sort_by(|a, b| dist(*a, c).total_cmp(&dist(*b, c)));
                for at in roots {
                    v.center_on(at);
                    stage.view = v;
                    stage.draw(snap, &theme, &plain(None), 0.0);
                    nodes = visible(&stage, snap, v);
                    if nodes.len() >= 2 {
                        break;
                    }
                }
            }
            let half = nodes.len() / 2;
            let message = nodes[0];
            let proposals = [Proposed { key: (message, 0), members: nodes[..half].to_vec(), label: String::new(), tool: String::new() }, Proposed { key: (message, 1), members: nodes[half..].to_vec(), label: String::new(), tool: String::new() }];
            let ui = Ui { proposals: &proposals, ..plain(None) };
            stage.draw(snap, &theme, &ui, 0.0);
            let mut list = stage.draw(snap, &theme, &ui, 0.0).list;
            let (input, dpr) = (Input::default(), size.2 as f32);
            let mut bar = ProposalBar::default();
            let mut st = kb_ui::UiState::default();
            let mut kui = kb_ui::Ui::new(&theme, &mut st, &input, dpr, 0.0);
            bar.frame(&mut kui, &theme, &stage.board, dpr);
            list.items.extend(kui.finish().list.items);
            s.save(&format!("{}-proposal-{zoom}", crate::shots::tag(size)), &list, [size.0, size.1]);
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// 画面中间一格格点下看得见的卡（每格取最上面那张，去重），离中心最近的 8 个：前 4 个一条提议，后 4 个一条。
fn visible(stage: &crate::stage::Stage, snap: &Snapshot, v: Viewport) -> Vec<Id> {
    let (w, h) = (v.size[0] as f32, v.size[1] as f32);
    let mut seen: Vec<Id> = Vec::new();
    let mut pts: Vec<[f32; 2]> = (1..20).flat_map(|i| (1..20).map(move |j| [w * i as f32 / 20.0, h * j as f32 / 20.0])).collect();
    pts.sort_by(|a, b| (a[0] - w / 2.0).hypot(a[1] - h / 2.0).total_cmp(&(b[0] - w / 2.0).hypot(b[1] - h / 2.0)));
    for p in pts {
        let node = stage.board.index().top(p).and_then(|inst| snap.instances.iter().find(|i| i.id == inst)).map(|i| i.node);
        if let Some(n) = node.filter(|n| !seen.contains(n)) {
            seen.push(n);
        }
    }
    seen.truncate(8);
    seen
}
