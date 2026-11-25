//! 树状图的离屏截图（`kb-app --fake --tree-shots <目录>`，design/space.md 规则 5）：
//! 两种窗口，各三张：框视图、根空间的树状图、双击第一个框进一层后的树状图。排布走 tree_view.rs 同一条路，
//! 画面走白板同一个通道（Ui.focus）；聊天栏和工具条不画。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Viewport, cull::Job, ui::Ui};

use crate::{
    camera::Camera,
    shots::{SIZES, Shooter, plain},
    themes::Files,
    tree_view::TreeView,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let space = crate::vault::default_space();
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: space }.run());
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    let first = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).expect("假库里有框").id;
    let mut s = Shooter::new(snap, dir);
    for (w, h, dpr) in SIZES {
        let mut board = Board::new(&theme, 1.0, cull.spaces.config).background();
        board.install(cull.clone());
        let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] };
        let mut camera = Camera::default();
        let mut now = 0.0;
        let tag = format!("{w}x{h}");
        let play = |board: &mut Board, view: &mut Viewport, camera: &mut Camera, now: &mut f64, tree: Option<&TreeView>| {
            // 画到相机停下、展开和过渡走完，再取最后一帧。
            let mut list = None;
            let end = *now + 3.0;
            while *now < end {
                camera.tick(view, snap, &cull.spaces, board, *now, &theme);
                let ui = Ui { focus: tree.and_then(|t| t.view(board.space())), ..plain(None) };
                let frame = board.frame(snap, view, &theme, &ui, *now);
                camera.follow(frame.enter, frame.exit, view, snap, &cull.spaces, board);
                *now += 1.0 / 60.0;
                list = Some(frame.list);
            }
            list.expect("至少一帧")
        };
        // 框视图：缩到第一个框收起成一叠、旁边看得到别的。
        view.zoom = 0.12;
        view.center_on(cull.spaces.pos_in(snap, cull.spaces.at[&first], 0));
        s.save(&format!("{tag}-boxes"), &play(&mut board, &mut view, &mut camera, &mut now, None), [w, h]);
        for (name, enter) in [("tree-root", false), ("tree-in1", true)] {
            if enter {
                view.zoom = 0.12;
                view.center_on(cull.spaces.pos_in(snap, cull.spaces.at[&first], 0));
                let area = [0.0, 0.0, view.size[0], view.size[1]];
                camera.fly_in(first, &view, snap, &cull.spaces, area, now, &theme);
                play(&mut board, &mut view, &mut camera, &mut now, None);
            }
            let mut tree = TreeView::default();
            tree.toggle();
            assert_eq!(board.space().is_some(), enter, "进一层要真的进了框");
            let here = (board.space(), cull.spaces.config);
            while tree.view(here.0).is_none() {
                tree.sync(snap, &theme, here);
                std::thread::yield_now();
            }
            let at = &tree.view(here.0).expect("排好了").at;
            let mut save = |name: &str, view: &mut Viewport, board: &mut Board, camera: &mut Camera, now: &mut f64| {
                s.save(&format!("{tag}-{name}"), &play(board, view, camera, now, Some(&tree)), [w, h]);
            };
            if enter {
                // 进框后的视口就是看着这一层的视口，树的中心对齐原来的中心，不用另取景。
                save(name, &mut view, &mut board, &mut camera, &mut now);
                continue;
            }
            // 根空间：先看第一个框和它的子项（字看得清），再把整棵树放满窗口。
            view.zoom = 0.4;
            view.center_on(at[&first]);
            save(name, &mut view, &mut board, &mut camera, &mut now);
            let (lo, hi) = at.values().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
            let pad = 400.0;
            view.zoom = (view.size[0] / (hi[0] - lo[0] + pad)).min(view.size[1] / (hi[1] - lo[1] + pad));
            view.center_on([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
            save("tree-root-all", &mut view, &mut board, &mut camera, &mut now);
        }
    }
}
