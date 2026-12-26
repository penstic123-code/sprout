//! 播放的离屏截图（`kb-app <临时库> --shots play <目录>`，play_view.rs）：两种窗口各一套——
//! 进来飞到四分之一（`fly-in`）、停在中间一张（`rest`）、回车开聚焦看（`focus`）、Esc 飞回去四分之一（`fly-out`）、往后换一张滑到一小半（`slide`，弹簧先快，这时已走了大半）、第一张（`first`）、最后一张（`last`）、
//! 有照片的那张（`image`），框里有子框时再一张停在子框上（`inner`，右上角"进入"）。
//! 播的是卡最多的框，照片那张播它所在的那块；后面的白板以能看见整个框的缩放对着它，播放不动镜头。
//! 每帧的步骤和窗口一样：白板（stage.rs）→ kb-ui 一帧里播放那一层 → 合成。

use std::{collections::HashSet, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot};
use kb_scene::{DrawList, cull::{Cull, Job}};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    float_window::{self, FloatWindows},
    layers::{self, Pass},
    page::Nav,
    play_order,
    play_view::{In, PlayView},
    shots::{Env, SIZES, Shooter, plain},
    stage::{self, Stage},
};

struct Shot<'a> {
    theme: &'a Theme,
    snap: &'a Arc<Snapshot>,
    root: &'a std::path::Path,
    stage: Stage,
    ui: UiState,
    nav: Nav,
    play: PlayView,
    floats: FloatWindows,
    now: f64,
    /// 播放那一层每帧花的时间（毫秒，只算 play_view 的 frame，不含白板和出图）。
    cost: Vec<f64>,
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let snap = &c.snap;
    let root = c.folder.clone().unwrap_or_else(|| crate::shots::demo_root("play"));
    let has_image = |node: Id| snap.nodes.get(&node).is_some_and(|n| n.body.contains("!["));
    let row = theme.ui.play.row as f64;
    // 框：直接放着的东西最多的那个（同样多取 id 大的，两遍一样）。
    let frames: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    let frame = frames.iter().copied().max_by_key(|&f| (play_order::cards(snap, Some(f), row).len(), f)).expect("演示库里有框");
    let cards = play_order::cards(snap, Some(frame), row);
    let title = |n: Id| snap.nodes.get(&n).map_or(String::new(), |n| n.title.clone());
    eprintln!("播放：{}，{} 张：{}", title(snap.instance(frame).expect("框").node), cards.len(), cards.iter().map(|c| title(c.node)).collect::<Vec<_>>().join(" · "));
    // 照片那张：不在这个框里就播它所在的那块（可能是根空间的白板），从它开始。
    let image = snap.instances.iter().filter(|i| has_image(i.node)).max_by_key(|i| snap.nodes.get(&i.node).is_some_and(|n| n.body.contains("cup.png"))).map(|i| (i.parent, i.id));
    let inner = cards.iter().position(|c| c.inner);

    let mut s = Shooter::new(snap, c.dir);
    s.images(root.clone());
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
    let at = |i: usize| Some(cards[i].inst);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, snap, &root, &cull, size, frame);
        let mid = cards.len() / 2;
        sh.settle();
        sh.play.open(snap, &theme, Some(frame), at(mid.saturating_sub(1)));
        let quarter = theme.transition("play_view").ms as f64 / 4000.0;
        sh.run_for(quarter);
        sh.shoot(&mut s, &format!("{tag}-fly-in"));
        sh.settle();
        sh.shoot(&mut s, &format!("{tag}-rest"));
        // 回车：中间那张开统一可编辑卡片浮窗（压在播放上面），Esc 关窗回播放。
        sh.play.open_current(snap, &theme);
        sh.settle();
        sh.shoot(&mut s, &format!("{tag}-focus"));
        sh.floats.esc();
        sh.settle();
        sh.play.step(1);
        sh.run_for(0.09);
        sh.shoot(&mut s, &format!("{tag}-slide"));
        // 量：一张张往后翻到底再翻回来，每次滑完，只记滑动中的帧。
        sh.settle();
        sh.cost.clear();
        for by in std::iter::repeat_n(1, cards.len()).chain(std::iter::repeat_n(-1, cards.len())) {
            sh.play.step(by);
            sh.run_for(0.5);
        }
        // Esc：当前那张飞回板上，飞到四分之一一张。
        sh.settle();
        sh.play.close();
        sh.run_for(quarter);
        sh.shoot(&mut s, &format!("{tag}-fly-out"));
        let mut c = std::mem::take(&mut sh.cost);
        c.sort_by(f64::total_cmp);
        let at = |q: f64| c[((c.len() - 1) as f64 * q) as usize];
        eprintln!("{tag} 播放每帧（毫秒）：中位 {:.2}，P99 {:.2}，最大 {:.2}，共 {} 帧", at(0.5), at(0.99), c[c.len() - 1], c.len());

        let mut sh = Shot::new(&theme, snap, &root, &cull, size, frame);
        sh.settle();
        sh.play.open(snap, &theme, Some(frame), None);
        sh.settle();
        sh.shoot(&mut s, &format!("{tag}-first"));
        sh.play.step(cards.len() as i32);
        sh.settle();
        sh.shoot(&mut s, &format!("{tag}-last"));
        let picks = [("image", image), ("inner", inner.map(|i| (Some(frame), cards[i].inst)))];
        for (name, (space, inst)) in picks.into_iter().filter_map(|(n, p)| Some((n, p?))) {
            let mut sh = Shot::new(&theme, snap, &root, &cull, size, space.unwrap_or(frame));
            sh.settle();
            sh.play.open(snap, &theme, space, Some(inst));
            sh.settle();
            sh.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
}

impl<'a> Shot<'a> {
    /// 白板以整个框看得见的缩放对着它（播放不动镜头，Esc 回来还是这里）。
    fn new(theme: &'a Theme, snap: &'a Arc<Snapshot>, root: &'a std::path::Path, cull: &Arc<Cull>, (w, h, dpr): (u32, u32, f64), frame: Id) -> Self {
        let view = stage::start_view(theme, snap, dpr, [w as f64, h as f64]);
        let mut stage = Stage::new(kb_scene::Board::new(cull.spaces.config).background(), view);
        stage.install(cull.clone());
        stage.view.zoom = 0.45;
        stage.view.center_on(cull.spaces.pos_in(snap, cull.spaces.at[&frame], 0));
        Shot { theme, snap, root, stage, ui: UiState::default(), nav: Nav::new(), play: PlayView::default(), floats: FloatWindows::default(), now: 0.0, cost: Vec::new() }
    }

    fn step(&mut self) -> (DrawList, bool) {
        let theme = self.theme;
        self.stage.take_built();
        self.stage.begin(self.now, false);
        let ui = kb_scene::Ui { hidden: self.play.hidden(), ..plain(None) };
        let frame = self.stage.draw(self.snap, theme, &ui, self.now);
        let [w, h] = [self.stage.view.size[0] as f32, self.stage.view.size[1] as f32];
        let input = Input::default();
        let dpr = self.stage.view.dpr as f32;
        let card = self.play.hidden().and_then(|i| self.stage.board.index().rect(i));
        let pass = Pass { theme, input: &input, dpr, now: self.now, reduced: false, win: [w, h], search: None, zen: self.play.shown(), peek: false };
        let f = In { theme, snap: self.snap, area: [0.0, 0.0, w, h], win: [w, h], input: &input, root: Some(self.root), now: self.now, reduced: false, dpr, layer: crate::layers::PLAY, card, hide: None };
        let mut busy = false;
        let play = &mut self.play;
        let cost = &mut self.cost;
        let floats = &mut self.floats;
        let sk = crate::sketch::Sketcher::default();
        let fin = float_window::In {
            theme,
            snap: self.snap,
            area: [0.0, 0.0, w, h],
            win: [w, h],
            input: &input,
            root: Some(self.root),
            dpr,
            now: self.now,
            reduced: false,
            target: kb_ai::Target::Main,
            space_cfg: crate::vault::default_space(),
            main_board: "main",
            sounds: Default::default(),
            layer: crate::layers::PLAY,
            sk: &sk,
            mentions: None,
            window: None,
        };
        let (_, mut out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            let t = std::time::Instant::now();
            busy = play.frame(ui, &f);
            cost.push(t.elapsed().as_secs_f64() * 1000.0);
            busy |= floats.frame(ui, &fin);
        });
        if let Some((inst, node, _from)) = self.play.take_focus() {
            self.floats.open_card(node, Some(inst));
        }
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        self.now += 1.0 / 60.0;
        (list, busy)
    }

    fn tick(&mut self) -> bool {
        let (_, busy) = self.step();
        std::thread::sleep(Duration::from_millis(4));
        busy
    }

    fn run_for(&mut self, secs: f64) {
        let end = self.now + secs;
        while self.now < end {
            self.tick();
        }
    }

    fn settle(&mut self) {
        let end = self.now + 1.5;
        while self.tick() || self.now < end {}
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let (list, _) = self.step();
        s.save(name, &list, [self.stage.view.size[0] as u32, self.stage.view.size[1] as u32]);
    }
}
