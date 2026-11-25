//! 整窗截图（chat_shots.rs 调用，进 `--shots` 那一组，放 full/）：聊天栏、白板、右上角工具条、顶部面包屑画在同一张图里。
//! 每一帧的步骤照 window.rs 的 redraw：收预览 → 工具条取后台结果 → 相机飞一步 → 白板画 → 按白板报的进出换坐标系 → 聊天栏、工具条、面包屑各画各的 → 合成一张。
//! 四个场景：根空间、进一层框（带面包屑）、树状图、聚焦；每个两种窗口。

use std::{collections::HashSet, sync::Arc, time::Duration};

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::{Board, DrawList, Viewport, cull::{Cull, Job}};
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    board_bar::Bar,
    camera::Camera,
    chat::ChatPane,
    crumbs::{self, Crumbs},
    shots::{SIZES, Shooter, plain},
};

/// 一个窗口：和 window.rs 的 Live + App 里画画面要用的那些。
struct Win<'a> {
    theme: &'a Theme,
    engine: &'a Engine,
    cull: &'a Arc<Cull>,
    board: Board,
    camera: Camera,
    bar: Bar,
    crumbs: Crumbs,
    pane: ChatPane,
    view: Viewport,
    selected: HashSet<Id>,
    now: f64,
}

/// pane：一轮之后的聊天栏（含嵌入的白板）；snap 是聊天那一轮之后的最新快照。
pub fn run(s: &mut Shooter, theme: &Theme, engine: &Engine, snap: &Arc<Snapshot>, pane: &dyn Fn() -> ChatPane) {
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space() }.run());
    // 进框：根空间里第一个有子项的框；聚焦：这个框里关系最多的那个子项（起始视口对着这个框，聚焦的一圈排在它周围看得见的地方）。
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    let frame = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).expect("演示库里有框").id;
    let degree = |n: Id| snap.relations.iter().filter(|r| r.from == n || r.to == n).count();
    let card = snap.instances.iter().filter(|i| i.parent == Some(frame)).max_by_key(|i| degree(i.node)).expect("框里有卡").id;
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let new = || Win::new(theme, engine, &cull, pane(), size);
        let mut w = new();
        w.settle();
        w.shoot(s, &format!("full/{tag}-root"));

        let mut w = new();
        w.fly_in(frame);
        w.shoot(s, &format!("full/{tag}-in1"));

        let mut w = new();
        w.bar.tree.toggle();
        w.fit_shown();
        w.shoot(s, &format!("full/{tag}-tree"));

        let mut w = new();
        w.selected = [card].into();
        let here = (w.board.space(), cull.spaces.config);
        w.bar.spot.enter(card, snap, theme, here);
        w.fit_shown();
        w.shoot(s, &format!("full/{tag}-focus"));
    }
}

impl<'a> Win<'a> {
    fn new(theme: &'a Theme, engine: &'a Engine, cull: &'a Arc<Cull>, pane: ChatPane, (w, h, dpr): (u32, u32, f64)) -> Self {
        let mut board = Board::new(cull.spaces.config).background();
        board.install(cull.clone());
        // 起始视口同 window.rs resumed：设置里的起始缩放、对准 focus::home。
        let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_start, dpr, size: [w as f64, h as f64] };
        view.center_on(crate::focus::home(&cull.snap));
        Win { theme, engine, cull, board, camera: Camera::default(), bar: Bar::default(), crumbs: Crumbs::default(), pane, view, selected: HashSet::new(), now: 0.0 }
    }

    /// 聊天栏盖住的宽度（物理像素），同 window.rs side_width。
    fn side(&self) -> f64 {
        if self.pane.folded { 0.0 } else { self.theme.ui_style("chat", &[]).size[0] as f64 * self.view.dpr }
    }

    /// 一帧：返回合成好的绘制清单。步骤和 window.rs redraw 一致。
    fn step(&mut self) -> DrawList {
        let (snap, sp) = (&self.cull.snap, &self.cull.spaces);
        let (theme, dpr) = (self.theme, self.view.dpr as f32);
        let win = [self.view.size[0] as f32, self.view.size[1] as f32];
        // 预览：收后台画好的，缺的历史版本让"命令线程"（这里当场）取回来。
        self.pane.previews.poll();
        self.pane.previews.set_space(sp.config);
        for (region, rev) in self.pane.previews.take_wanted() {
            self.pane.previews.loaded(region, rev, crate::ops::canvas_at(self.engine, region, rev));
        }
        self.bar.poll(snap, theme, (self.board.space(), sp.config));
        self.camera.tick(&mut self.view, snap, sp, &mut self.board, self.bar.shown(), self.now, theme);
        let ui = kb_scene::Ui { selected: &self.selected, focus: self.bar.view(), ..plain(None) };
        let frame = self.board.frame(snap, &self.view, theme, &ui, self.now);
        self.camera.follow(frame.enter, frame.exit, &mut self.view, snap, sp, &mut self.board, self.bar.shown());
        let input = Input::default();
        let mut list = frame.list;

        let mut st = std::mem::take(&mut self.pane.ui);
        let mut ui = Ui::new(theme, &mut st, &input, dpr, self.now);
        self.pane.frame(&mut ui, snap, theme, win, dpr, &[]);
        list.items.extend(ui.finish().list.items);
        self.pane.ui = st;

        let mut st = std::mem::take(&mut self.bar.ui);
        let mut ui = Ui::new(theme, &mut st, &input, dpr, self.now);
        self.bar.frame(&mut ui, theme, win, dpr, self.selected.len() == 1);
        list.items.extend(ui.finish().list.items);
        self.bar.ui = st;

        let names = crumbs::names(snap, self.camera.path());
        let mut st = std::mem::take(&mut self.crumbs.ui);
        let mut ui = Ui::new(theme, &mut st, &input, dpr, self.now);
        self.crumbs.frame(&mut ui, theme, &names, self.side() as f32, dpr);
        list.items.extend(ui.finish().list.items);
        self.crumbs.ui = st;

        self.now += 1.0 / 60.0;
        list
    }

    /// 一直画到相机停下、后台的预览和树状图 / 聚焦都排好、过渡走完（最多画 3 秒的帧）。
    fn settle(&mut self) {
        let end = self.now + 3.0;
        while self.now < end || self.camera.flying() {
            self.step();
            if self.bar.busy() || self.pane.previews.busy() || self.pane.links.busy() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
    }

    /// 树状图 / 聚焦排好后，把临时摆的这些卡整个放进露出来的白板（窗口里是用户自己平移缩放；这里取"整个放满"那一个镜头，同 tree_shots）。
    fn fit_shown(&mut self) {
        self.settle();
        let at = &self.bar.view().expect("临时位置排好了").at;
        let (lo, hi) = at.values().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
        let (side, margin) = (self.side() / self.view.dpr, 200.0);
        let room = [self.view.size[0] / self.view.dpr - side, self.view.size[1] / self.view.dpr];
        self.view.zoom = ((room[0] - margin) / (hi[0] - lo[0]).max(1.0)).min((room[1] - margin) / (hi[1] - lo[1]).max(1.0));
        self.view.center_on([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
        // center_on 对准整个窗口的中心，聊天栏盖着左边：往右挪半个聊天栏。
        self.view.pan[0] += self.side() / 2.0;
    }

    fn fly_in(&mut self, frame: Id) {
        let area = [self.side(), 0.0, self.view.size[0], self.view.size[1]];
        self.camera.fly_in(frame, &self.view, &self.cull.snap, &self.cull.spaces, area, self.bar.shown(), self.now, self.theme);
        self.settle();
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        self.settle();
        let list = self.step();
        s.save(name, &list, [self.view.size[0] as u32, self.view.size[1] as u32]);
    }
}
