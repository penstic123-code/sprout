//! 卡片浮窗的离屏截图（`kb-app <库> --shots focus <目录>`）：
//! 卡片打开停稳、翻到背面关系页、点链接跳转、直接编辑、带聊天来源按钮等状态；
//! 每帧的步骤和窗口一样：白板（stage.rs）→ kb-ui 浮窗层（float_window）→ 合成。

use std::{collections::HashSet, sync::Arc, time::Duration};

use egui::Event;
use kb_domain::{Id, Instance, Snapshot};
use kb_scene::{DrawList, cull::{Cull, Job}};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    float_window::{FloatWindows, In},
    layers::{self, FLOAT, Pass},
    page::Nav,
    shots::{Env, SIZES, Shooter, plain},
    stage::{self, Stage},
};

struct Shot<'a> {
    theme: &'a Theme,
    snap: &'a Arc<Snapshot>,
    stage: Stage,
    ui: UiState,
    nav: Nav,
    floats: FloatWindows,
    sketch: crate::sketch::Sketcher,
    selected: HashSet<Id>,
    now: f64,
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let snap = &c.snap;
    // 框里正文最长的卡，以及同库另一张不同笔记的卡（截滑入淡出与左侧框外返回钮）。
    let inst = snap.instances.iter().filter(|i| i.parent.is_some()).max_by_key(|i| snap.nodes.get(&i.node).map_or(0, |n| n.body.len())).expect("演示库的框里有卡").clone();
    let other = snap.instances.iter().find(|i| i.node != inst.node && snap.nodes.get(&i.node).is_some_and(|n| !n.body.is_empty())).map(|i| i.node);
    let frame = inst.parent.expect("框里的卡");
    let mut s = Shooter::new(snap, c.dir);
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
    let mut with_chat = Snapshot::clone(snap);
    kb_domain::prop::set(with_chat.props.entry(inst.node).or_default(), "chat_session", Some(format!(" {}", Id(1))));
    let snap_chat = Arc::new(with_chat);
    let half = |name: &str| theme.transition(name).ms as f64 / 2000.0;
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, snap, &cull, size);
        sh.into_card(frame, &inst);
        sh.open(&inst);
        sh.run_for(half("focus_view") / 2.0);
        sh.shoot(&mut s, &format!("{tag}-flip"));
        sh.settle();
        sh.shoot(&mut s, &format!("{tag}-open"));
        // 翻到背面：关系一列，「被提到」含反链（正文里写到这张卡标题的卡）。
        sh.flip();
        sh.shoot(&mut s, &format!("{tag}-back"));
        sh.flip();
        if let Some(next_node) = other {
            sh.floats.navigate_top(next_node, snap);
            sh.settle();
            sh.shoot(&mut s, &format!("{tag}-jumped"));
        }
        sh.keys(vec![Event::Text("就是这样，".into())]);
        sh.shoot(&mut s, &format!("{tag}-edit"));

        // 卡片带 chat_session 属性时右上角出现「回原对话」图标钮。
        let mut sc = Shot::new(&theme, &snap_chat, &cull, size);
        sc.into_card(frame, &inst);
        sc.open(&inst);
        sc.settle();
        sc.shoot(&mut s, &format!("{tag}-chat-source"));
    }
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, snap: &'a Arc<Snapshot>, cull: &Arc<Cull>, (w, h, dpr): (u32, u32, f64)) -> Self {
        let view = stage::start_view(theme, snap, dpr, [w as f64, h as f64]);
        let mut stage = Stage::new(kb_scene::Board::new(cull.spaces.config).background(), view);
        // 截图没有知识库设置：自动链接用默认门槛（和打开知识库时 board_page 给的同一份来源）。
        stage.board.set_link(crate::settings::default_link());
        stage.install(cull.clone());
        Shot { theme, snap, stage, ui: UiState::default(), nav: Nav::new(), floats: FloatWindows::default(), sketch: Default::default(), selected: HashSet::new(), now: 0.0 }
    }

    fn area(&self) -> [f64; 4] {
        [0.0, 0.0, self.stage.view.size[0], self.stage.view.size[1]]
    }

    /// 飞到卡所在的框，再以卡片级（缩放 1）对着它偏左上一点（飞到中间的路看得出来）、选中它。
    fn into_card(&mut self, frame: Id, inst: &Instance) {
        let area = self.area();
        self.settle();
        self.stage.fit(frame, area, self.now, self.theme);
        self.settle();
        self.stage.view.zoom = 1.0;
        let c = self.stage.board.drawn().expect("缓存已换上");
        let at = crate::camera::placed(c, c.spaces.at[&inst.id], None).0;
        self.stage.view.center_on([at[0] + 320.0, at[1] + 140.0]);
        self.selected = [inst.id].into();
        self.settle();
    }

    /// 和双击一样：在统一可编辑卡片浮窗中打开。
    fn open(&mut self, inst: &Instance) {
        self.floats.open_card(inst.node, Some(inst.id));
    }

    /// 一帧：白板 + 卡片浮窗。返回合成好的清单和浮窗还忙不忙。
    fn step(&mut self) -> (DrawList, bool) {
        let theme = self.theme;
        self.stage.take_built();
        self.stage.begin(self.now, false);
        let ui = kb_scene::Ui { selected: &self.selected, ..plain(None) };
        let frame = self.stage.draw(self.snap, theme, &ui, self.now);
        let [w, h] = [self.stage.view.size[0] as f32, self.stage.view.size[1] as f32];
        let input = Input::default();
        let dpr = self.stage.view.dpr as f32;
        let pass = Pass { theme, input: &input, dpr, now: self.now, reduced: false, win: [w, h], search: None, zen: false, peek: false };
        let area = [0.0, 0.0, w, h];
        let f = In {
            theme,
            snap: self.snap,
            area,
            win: [w, h],
            input: &input,
            root: None,
            dpr,
            now: self.now,
            reduced: false,
            target: kb_ai::Target::Main,
            space_cfg: crate::vault::default_space(),
            main_board: "main",
            sounds: Default::default(),
            layer: FLOAT,
            sk: &self.sketch,
            mentions: self.stage.board.drawn().map(|c| &c.basis.mentions),
            window: None,
        };
        let mut busy = false;
        let floats = &mut self.floats;
        let (_, mut out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| busy = floats.frame(ui, &f));
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        self.now += 1.0 / 60.0;
        (list, busy)
    }

    /// 画一帧。每帧停一下：页在后台取，真窗口里两帧之间也有这么久。
    fn tick(&mut self) -> bool {
        let (_, busy) = self.step();
        std::thread::sleep(Duration::from_millis(4));
        busy
    }

    /// 翻转看背面关联，画到静下来。
    fn flip(&mut self) {
        self.floats.flip_top();
        self.settle();
    }

    fn run_for(&mut self, secs: f64) {
        let end = self.now + secs;
        while self.now < end {
            self.tick();
        }
    }

    /// 画到聚焦看静下来（页取好、飞完），至少 1.5 秒模拟时间（白板的级别过渡、后台缓存也走完）。
    fn settle(&mut self) {
        let end = self.now + 1.5;
        while self.tick() || self.now < end {}
    }

    /// egui 那一趟交来这些键盘事件（和窗口同一条路），写回请求丢掉（截图不写库），再画到静下来。
    fn keys(&mut self, events: Vec<Event>) {
        let ctx = egui::Context::default();
        let dpr = self.stage.view.dpr as f32;
        let floats = &mut self.floats;
        ctx.run_pass(egui::RawInput { events, ..Default::default() }, |ctx| _ = floats.keys(ctx, dpr)).textures_delta.clear();
        self.floats.take_requests();
        self.settle();
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let (list, _) = self.step();
        s.save(name, &list, [self.stage.view.size[0] as u32, self.stage.view.size[1] as u32]);
    }
}
