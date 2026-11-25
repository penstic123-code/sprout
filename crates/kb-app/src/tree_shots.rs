//! 树状图的离屏截图（`kb-app --fake --tree-shots <目录>`，design/space.md 规则 5）：
//! 两种窗口，每种：框视图；根空间的树状图（看得清的一块、整棵放满）；在树状图里双击第一个框飞进去（飞到一半、到了换成里面的树状图）。
//! 排布走 tree_view.rs 同一条路，相机走 camera.rs 同一条路（带树状图的位置），画面走白板同一个通道（Ui.focus）；聊天栏和工具条不画。

use std::{path::Path, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, DrawList, Viewport, cull::{Cull, Job}, ui::Ui};
use kb_theme::Theme;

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
        let mut run = Run { theme: &theme, cull: &cull, board: Board::new(&theme, 1.0, cull.spaces.config).background(), camera: Camera::default(), tree: TreeView::default(), view: Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] }, now: 0.0 };
        run.board.install(cull.clone());
        let tag = format!("{w}x{h}");
        let mut save = |name: &str, list: DrawList| s.save(&format!("{tag}-{name}"), &list, [w, h]);
        // 框视图：缩到第一个框收起成一叠、旁边看得到别的。
        run.view.zoom = 0.12;
        run.view.center_on(cull.spaces.pos_in(snap, cull.spaces.at[&first], 0));
        save("boxes", run.play(1.0));
        // 根空间的树状图：先看第一个框和它的子项（字看得清），再把整棵树放满窗口。
        run.tree.toggle();
        run.ready();
        run.view.zoom = 0.4;
        run.view.center_on(run.at(first));
        save("tree-root", run.play(1.0));
        let (lo, hi) = run.tree.view(None).expect("排好了").at.values().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        run.view.zoom = (run.view.size[0] / (hi[0] - lo[0] + 400.0)).min(run.view.size[1] / (hi[1] - lo[1] + 400.0));
        run.view.center_on([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
        save("tree-root-all", run.play(1.0));
        // 在树状图里双击第一个框：飞到它画着的位置，到了进去（里面也是树状图）。
        run.view.zoom = 0.4;
        run.view.center_on(run.at(first));
        run.play(1.0);
        let area = [0.0, 0.0, run.view.size[0], run.view.size[1]];
        run.camera.fly_in(first, &run.view, snap, &cull.spaces, area, run.tree.view(None).map(|f| &f.at), run.now, &theme);
        save("tree-fly", run.play(0.25));
        save("tree-in1", run.play(3.0));
        assert!(run.board.space().is_some(), "双击框要真的进了框");
    }
}

/// 一个窗口里的一串操作：白板、相机、树状图、时间。
struct Run<'a> {
    theme: &'a Theme,
    cull: &'a Arc<Cull>,
    board: Board,
    camera: Camera,
    tree: TreeView,
    view: Viewport,
    now: f64,
}

impl Run<'_> {
    /// 当前空间的树状图排好（后台算，等到为止）。
    fn ready(&mut self) {
        while self.tree.view(self.board.space()).is_none() {
            self.tree.sync(&self.cull.snap, self.theme, (self.board.space(), self.cull.spaces.config));
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// 实例在当前树状图里画在哪。
    fn at(&self, id: Id) -> [f64; 2] {
        self.tree.view(self.board.space()).expect("排好了").at[&id]
    }

    /// 和窗口里一样一帧帧画：取后台结果、相机飞一步、画、按白板报的进出换坐标系；画 secs 秒，返回最后一帧。
    fn play(&mut self, secs: f64) -> DrawList {
        let (snap, sp) = (&self.cull.snap, &self.cull.spaces);
        let end = self.now + secs;
        let mut list = None;
        while self.now < end {
            let here = (self.board.space(), sp.config);
            self.tree.sync(snap, self.theme, here);
            let shown = self.tree.view(here.0).map(|f| &f.at);
            self.camera.tick(&mut self.view, snap, sp, &mut self.board, shown, self.now, self.theme);
            let ui = Ui { focus: self.tree.view(self.board.space()), ..plain(None) };
            let frame = self.board.frame(snap, &self.view, self.theme, &ui, self.now);
            let space = self.board.space();
            self.camera.follow(frame.enter, frame.exit, &mut self.view, snap, sp, &mut self.board, self.tree.view(space).map(|f| &f.at));
            self.now += 1.0 / 60.0;
            if self.tree.busy() {
                std::thread::sleep(Duration::from_millis(2));
            }
            list = Some(frame.list);
        }
        list.expect("至少一帧")
    }
}
