//! 进出框的离屏截图（`kb-app --fake --camera-shots <目录>`，design/space-build.md「相机和路径」）：
//! 两种窗口，根空间一张；双击第一个框飞进去（走 camera.rs 同一条路，飞完换坐标系），带面包屑一张；再双击里面的框进第二层一张；
//! Esc 飞出一层一张。白板和面包屑画在同一张图上，聊天栏和工具条不画。

use std::{path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{Board, Viewport, cull::{Cull, Job}};
use kb_theme::Theme;

use crate::{
    camera::Camera,
    crumbs::{self, Crumbs},
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let space = crate::vault::default_space();
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: space }.run());
    // 进框的路：根空间里第一个框，再它里面第一个框。
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    let first = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).expect("假库里有框").id;
    let second = snap.instances.iter().find(|i| i.parent == Some(first) && has_kids(i.id)).map(|i| i.id);
    let mut s = Shooter::new(snap, dir);
    for size in SIZES {
        let mut run = Run::new(&theme, &cull, size);
        let tag = format!("{}x{}", size.0, size.1);
        // 根空间：缩到第一个框收起成一叠、旁边看得到别的。
        run.view.zoom = 0.12;
        run.view.center_on(cull.spaces.pos_in(snap, cull.spaces.at[&first], 0));
        run.shoot(&mut s, &format!("{tag}-root"));
        run.fly_in(first);
        run.shoot(&mut s, &format!("{tag}-in1"));
        if let Some(f) = second {
            run.fly_in(f);
            run.shoot(&mut s, &format!("{tag}-in2"));
        }
        run.escape();
        run.shoot(&mut s, &format!("{tag}-esc"));
    }
    ink_in_frame(snap, &theme, first, dir);
}

/// 框里画的笔迹（design/space-build.md 墨迹层）：笔迹存成框的局部坐标，进框后画在卡旁边、框外根空间看到的是缩在框里的同一笔。
/// 一笔圈住第一个子项（跟着卡），一笔波浪线在它下面；进框一张、退回根空间放大到框展开一张。
fn ink_in_frame(snap: &Arc<Snapshot>, theme: &Theme, frame: Id, dir: &Path) {
    use kb_domain::Stroke;
    let kid = snap.instances.iter().find(|i| i.parent == Some(frame)).expect("框里有子项");
    let [w, h] = kid.size.unwrap_or(crate::vault::default_space().geometry.slot);
    let [x, y] = kid.pos;
    let ring: Vec<[f64; 3]> = (0..=48).map(|k| k as f64 / 48.0 * std::f64::consts::TAU * 1.04).map(|t| [x + w * 0.75 * t.cos(), y + h * 0.75 * t.sin(), 1.0]).collect();
    let wave: Vec<[f64; 3]> = (0..=40).map(|k| k as f64 / 40.0).map(|t| [x - w * 0.7 + t * w * 1.4, y + h * 0.85 + 8.0 * (t * 12.0).sin(), 1.0]).collect();
    let mut with = (**snap).clone();
    with.rev += 1;
    for (n, (points, members)) in [(ring, vec![kid.id]), (wave, vec![])].into_iter().enumerate() {
        let anchor = (!members.is_empty()).then_some([x, y, x, y]);
        let s = Stroke { parent: Some(frame), members, anchor, ..Stroke::new(Id(900 + n as u128), kid.region, "pen", points) };
        with.strokes.insert(s.id, s);
    }
    let with = Arc::new(with);
    let cull = Arc::new(Job { key: (theme.version, with.rev), snap: with.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space() }.run());
    let mut s = Shooter::new(&with, dir);
    for size in SIZES {
        let mut run = Run::new(theme, &cull, size);
        let tag = format!("{}x{}", size.0, size.1);
        run.fly_in(frame);
        run.shoot(&mut s, &format!("{tag}-ink-in"));
        run.escape();
        run.view.zoom = 0.3;
        run.view.center_on(cull.spaces.pos_in(&with, cull.spaces.at[&frame], 0));
        run.shoot(&mut s, &format!("{tag}-ink-out"));
    }
}

/// 一个窗口里的一串操作：白板、相机、面包屑、时间。
struct Run<'a> {
    theme: &'a Theme,
    cull: &'a Arc<Cull>,
    board: Board,
    camera: Camera,
    crumbs: Crumbs,
    view: Viewport,
    now: f64,
}

impl<'a> Run<'a> {
    fn new(theme: &'a Theme, cull: &'a Arc<Cull>, (w, h, dpr): (u32, u32, f64)) -> Self {
        let mut board = Board::new(theme, 1.0, cull.spaces.config).background();
        board.install(cull.clone());
        let view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] };
        Run { theme, cull, board, camera: Camera::default(), crumbs: Crumbs::default(), view, now: 0.0 }
    }

    fn area(&self) -> [f64; 4] {
        [0.0, 0.0, self.view.size[0], self.view.size[1]]
    }

    /// 画一帧，和窗口里一样：相机飞一步，画，按白板报的进入 / 退出换坐标系。
    fn step(&mut self) -> kb_scene::DrawList {
        let (snap, sp) = (&self.cull.snap, &self.cull.spaces);
        self.camera.tick(&mut self.view, snap, sp, &mut self.board, None, self.now, self.theme);
        let frame = self.board.frame(snap, &self.view, self.theme, &plain(None), self.now);
        self.camera.follow(frame.enter, frame.exit, &mut self.view, snap, sp, &mut self.board, None);
        self.now += 1.0 / 60.0;
        frame.list
    }

    /// 一直画到相机停下、展开动画走完。
    fn settle(&mut self) {
        let end = self.now + 2.0;
        while self.now < end {
            self.step();
        }
    }

    fn fly_in(&mut self, frame: Id) {
        let area = self.area();
        self.camera.fly_in(frame, &self.view, &self.cull.snap, &self.cull.spaces, area, None, self.now, self.theme);
        self.settle();
    }

    fn escape(&mut self) {
        let (area, level) = (self.area(), self.camera.path().len().saturating_sub(1));
        self.camera.fly_out(level, &mut self.view, &self.cull.snap, &self.cull.spaces, &mut self.board, area, None, self.now, self.theme);
        self.settle();
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        self.settle();
        let mut list = self.step();
        let dpr = self.view.dpr as f32;
        let (mut st, input) = (kb_ui::UiState::default(), kb_ui::Input::default());
        let mut ui = kb_ui::Ui::new(self.theme, &mut st, &input, dpr, self.now);
        self.crumbs.frame(&mut ui, self.theme, &crumbs::names(&self.cull.snap, self.camera.path()), 0.0, dpr);
        list.items.extend(ui.finish().list.items);
        s.save(name, &list, [self.view.size[0] as u32, self.view.size[1] as u32]);
    }
}
