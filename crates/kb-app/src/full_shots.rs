//! 整窗截图（chat_shots.rs 调用，进 `--shots` 那一组，放 full/）：聊天栏、白板、右上角工具条、左上位置栏画在同一张图里。
//! 每一帧的步骤和窗口共用一份（白板这一块 stage.rs、三层 kb-ui layers.rs）：收预览、相机飞一步、白板画、位置栏 / 工具条 / 聊天栏摆进同一个 kb-ui Ui，合成一张。
//! 窗口里"要预览的历史版本"是发给命令线程的，这里当场向命令层取。
//! 场景：根空间、飞到一个框（带位置栏）、树状图、聚焦，聊天面板的过去的对话、选取模式（选了最后一轮）、收起（角上黄点），
//! 指针停在导航右上的搜索上（悬停垫底）、搜索浮层；每个两种窗口。

use std::{collections::HashSet, sync::Arc, time::Duration};

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::{Board, DrawList, cull::{Cull, Job}};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    board_bar::{Bar, Tools},
    chat::ChatPane,
    crumbs::Crumbs,
    layers::{self, Pass},
    search::{Hit, Search},
    shots::{SIZES, Shooter, plain},
    spotlight::Spotlight,
    stage::{self, Stage},
};

/// 一个窗口：和 window.rs 的 Live + App 里画画面要用的那些（AI 演示的白板这边也在：镜头、落卡挪卡、光圈和步数、板上那排钮）。
pub(crate) struct Win<'a> {
    theme: &'a Theme,
    engine: &'a Engine,
    cull: Arc<Cull>,
    pub(crate) stage: Stage,
    bar: Bar,
    search: Search,
    spot: Spotlight,
    crumbs: Crumbs,
    pub(crate) pane: ChatPane,
    pub(crate) ai: crate::ai_board::AiBoard,
    pub(crate) motion: crate::ai_motion::AiMotion,
    measure: crate::measure::Measure,
    pub(crate) room: crate::room_button::RoomButton,
    ui: UiState,
    nav: crate::page::Nav,
    selected: HashSet<Id>,
    /// 指针位置（物理像素）；None 是不在窗口里。
    pointer: Option<[f32; 2]>,
    pub(crate) now: f64,
}

/// pane：一轮之后的聊天栏（含嵌入的白板）；snap 是聊天那一轮之后的最新快照。
pub fn run(s: &mut Shooter, theme: &Theme, engine: &Engine, snap: &Arc<Snapshot>, pane: &dyn Fn() -> ChatPane) {
    let cull = Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
    // 飞到框：根空间里第一个有子项的框；聚焦：这个框里关系最多的那个子项（起始视口对着这个框，聚焦的一圈排在它周围看得见的地方）。
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    let frame = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).expect("演示库里有框").id;
    let degree = |n: Id| snap.relations.iter().filter(|r| r.from == n || r.to == n).count();
    let card = snap.instances.iter().filter(|i| i.parent == Some(frame)).max_by_key(|i| degree(i.node)).expect("框里有卡").id;
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let new = || Win::new(theme, engine, cull.clone(), pane(), size);
        let mut w = new();
        w.settle();
        w.shoot(s, &format!("full/{tag}-root"));

        let mut w = new();
        w.fit(frame);
        w.shoot(s, &format!("full/{tag}-in1"));

        let mut w = new();
        w.selected = [card].into();
        let here = (w.stage.camera.here(), cull.spaces.config);
        w.spot.enter(card, snap, theme, here);
        w.fit_shown();
        w.shoot(s, &format!("full/{tag}-focus"));

        let mut w = new();
        w.pane.set_history(true);
        w.settle();
        w.shoot(s, &format!("full/{tag}-chat-sessions"));

        let mut w = new();
        w.pane.picking = true;
        let last = w.pane.turn_of(w.pane.entries.len() - 1);
        w.pane.picked.insert(last);
        w.settle();
        w.shoot(s, &format!("full/{tag}-chat-pick"));

        let mut w = new();
        (w.pane.folded, w.pane.inbox_count) = (true, Some(1));
        w.settle();
        w.shoot(s, &format!("full/{tag}-chat-folded"));

        // 搜索浮层：用库里第一张卡标题的头两个字当查询，命中标题或正文的卡（摘要从命中处起一行；egui 的输入行截图里没有，字不显示）。
        let mut w = new();
        // 卡按 id 排好再挑：`nodes` 是散列表，遍历顺序每次不同。
        let mut nodes: Vec<&kb_domain::Node> = snap.nodes.values().collect();
        nodes.sort_by_key(|n| n.id);
        let query: String = nodes.iter().map(|n| n.title.chars().take(2).collect::<String>()).find(|q| !q.is_empty()).unwrap_or_default();
        // 命中的排前面，不够 6 条用别的卡补满（只为看版面）。
        let hit = |n: &&kb_domain::Node| n.title.contains(&query) || n.body.contains(&query);
        let hits = nodes
            .iter()
            .filter(|n| hit(n))
            .chain(nodes.iter().filter(|n| !hit(n)))
            .take(6)
            .map(|n| {
                let at = n.body.find(&query).unwrap_or(0);
                let snippet: String = n.body[at..].split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
                let region = snap.instances.iter().find(|i| i.node == n.id).and_then(|i| snap.regions.get(&i.region));
                Hit { id: n.id, title: n.title.clone(), snippet, kind: n.kind.clone(), region: region.map(|r| r.name.clone()), region_id: region.map(|r| r.id), tag_color: None }
            })
            .collect();
        w.search.query = query.clone();
        w.search.show(false);
        w.search.found(query, hits, Vec::new(), snap, theme, None);
        w.settle();
        w.shoot(s, &format!("full/{tag}-search"));

        // 指针停在导航右上第一枚（搜索）中间：它垫上悬停的底。
        let mut w = new();
        let (strip, corner, d) = (theme.ui_style("nav_strip", &[]), theme.ui_style("nav_corner", &[]), size.2 as f32);
        let step = corner.size[0] + strip.padding;
        w.pointer = Some([size.0 as f32 - (strip.size[0] + 2.0 * step + corner.size[0] / 2.0) * d, strip.size[1] * d / 2.0]);
        w.settle();
        w.shoot(s, &format!("full/{tag}-nav"));
    }
}

impl<'a> Win<'a> {
    pub(crate) fn new(theme: &'a Theme, engine: &'a Engine, cull: Arc<Cull>, pane: ChatPane, (w, h, dpr): (u32, u32, f64)) -> Self {
        let mut stage = Stage::new(Board::new(cull.spaces.config).background(), stage::start_view(theme, &cull.snap, dpr, [w as f64, h as f64]));
        // 截图没有知识库设置：自动链接用默认门槛（和打开知识库时 board_page 给的同一份来源）。
        stage.board.set_link(crate::settings::default_link());
        stage.install(cull.clone());
        // 拍的是白板：导航亮"白板"（Nav::new 亮的是开机页"主页"，真窗口里点哪页 Nav::clicked 就亮哪页，路由没错，是取景没设）。
        let mut nav = crate::page::Nav::new();
        nav.mark(crate::page::Opens::Page(crate::page::BOARD));
        Win { theme, engine, cull, stage, bar: Bar::default(), search: Search::default(), spot: Spotlight::default(), crumbs: Crumbs::default(), pane, ai: Default::default(), motion: Default::default(), measure: Default::default(), room: Default::default(), ui: UiState::default(), nav, selected: HashSet::new(), pointer: None, now: 0.0 }
    }

    /// 换上另一份快照（库里又写了东西）：当场建好缓存装上，同窗口里后台做好换上。
    pub(crate) fn load(&mut self, snap: Arc<Snapshot>) {
        let cull = Arc::new(Job { key: (self.theme.version, snap.rev), snap, theme: Arc::new(self.theme.clone()), config: self.cull.spaces.config, link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
        self.stage.install(cull.clone());
        self.cull = cull;
    }

    /// 白板露出来的那块（layers.rs `board_area`）。
    pub(crate) fn area(&self) -> [f64; 4] {
        let v = &self.stage.view;
        layers::board_area(self.theme, self.pane.side(self.theme, v.size[0] as f32 / v.dpr as f32), [v.size[0] as f32, v.size[1] as f32], v.dpr as f32).map(f64::from)
    }

    /// 一帧：返回合成好的绘制清单。
    pub(crate) fn step(&mut self) -> DrawList {
        let (snap, config) = (&self.cull.snap.clone(), self.cull.spaces.config);
        let theme = self.theme;
        let v = &self.stage.view;
        self.pane.fit(theme, [v.size[0] as f32, v.size[1] as f32], v.dpr as f32);
        self.pane.previews.poll();
        self.pane.previews.set_space(config);
        self.stage.begin(self.now, false);
        // AI 演示：同 board_page.rs 那一帧（落卡挪卡按白板正在画的那份快照比，镜头跟着 AI 写的卡）。
        let area = self.area();
        let running = self.pane.turn.is_some();
        if let Some(c) = self.stage.board.drawn() {
            self.motion.tick(&c.snap, snap.rev, running, &self.selected, self.stage.view.zoom, theme, self.now, false);
        }
        self.ai.tick(&self.pane, snap, &mut self.stage, area, self.motion.written(), self.now, theme);
        let here = self.stage.camera.here();
        self.spot.poll(here);
        let ui = kb_scene::Ui { selected: &self.selected, shift: self.motion.offsets(), focus: self.spot.view(), ..plain(None) };
        let frame = self.stage.draw(snap, theme, &ui, self.now);
        if let Some(c) = self.stage.board.drawn() {
            self.pane.links.adopt(c.basis.mentions.titles());
        }
        let dpr = self.stage.view.dpr as f32;
        let marks = crate::ai_board_view::marks(&self.pane, &self.ai, snap, &self.stage.board, here, theme, dpr);
        let row = crate::ai_board_view::row(&self.ai, &self.pane, snap, here);
        self.room.update(snap, self.stage.board.drawn(), false);
        let (area32, measure) = (area.map(|v| v as f32), &mut self.measure);
        let input = Input { pointer: self.pointer, ..Input::default() };
        let win = [self.stage.view.size[0] as f32, self.stage.view.size[1] as f32];
        let pass = Pass { theme, input: &input, dpr: self.stage.view.dpr as f32, now: self.now, reduced: false, win, search: self.search.open.then_some(&self.search), zen: false, peek: false };
        let tools = Tools { spot: &self.spot };
        let path = crate::crumbs::located(self.stage.board.index(), snap, area32, here, theme.map.here);
        let (pane, bar, crumbs, view, room, board) = (&mut self.pane, &mut self.bar, &mut self.crumbs, &self.stage.view, &self.room, &self.stage.board);
        let (_, mut out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            ui.layer(layers::LINES, |ui| ui.prims(marks));
            ui.layer(layers::TOOLBAR, |ui| crate::ai_board_view::buttons(ui, row, theme, area32, dpr, measure));
            ui.layer(layers::TOOLBAR, |ui| room.buttons(ui, theme, board, area32, dpr, measure));
            {
                layers::bars(ui, theme, pane, bar, &tools, crumbs, snap, view, area32, here, &path, false, false);
                layers::chat(ui, pane, snap, theme, win, dpr)
            }
        });
        // 要预览的历史版本：窗口里发给命令线程，这里当场向命令层取（白板预览、组件卡）。
        for (region, rev) in self.pane.previews.take_wanted() {
            self.pane.previews.loaded(region, rev, crate::ops::canvas_at(self.engine, region, rev));
        }
        for (id, rev) in self.pane.previews.take_wanted_cards() {
            self.pane.previews.loaded_card(id, rev, crate::ops::component_at(self.engine, id, rev));
        }
        let mut list = frame.list;
        list.items.append(&mut out.list.items);
        self.now += 1.0 / 60.0;
        list
    }

    /// 画到相机停下、后台的预览 / 树状图 / 聚焦都排好为止，再多画几秒让过渡走完。
    pub(crate) fn settle(&mut self) {
        let end = self.now + 2.0;
        loop {
            self.step();
            let busy = self.stage.camera.flying() || self.spot.busy() || self.pane.previews.busy();
            if busy {
                std::thread::sleep(Duration::from_millis(2));
            } else if self.now >= end {
                break;
            }
        }
    }

    /// 聚焦排好后，把临时摆的这些卡整个放进露出来的白板。
    fn fit_shown(&mut self) {
        self.settle();
        let at: Vec<[f64; 2]> = self.spot.view().expect("临时位置排好了").at.values().copied().collect();
        let left = self.area()[0];
        crate::shots::fit_points(&mut self.stage.view, at, 200.0, left);
        // 镜头变了，缩放级别的过渡要重新走完。
        self.settle();
    }

    /// 换到某张地图（None = 主地图）并装下它的全部内容（同窗口里 nav.rs `switch_map` 的首次打开）。
    pub(crate) fn open_map(&mut self, map: Option<Id>) {
        self.stage.camera.switch_map(map);
        self.settle();
        let area = self.area();
        if let Some(c) = self.stage.board.drawn() {
            self.stage.camera.fit_all_instant(&mut self.stage.view, c, area, self.theme);
        }
        self.settle();
    }

    /// 点区域名：飞到这块区域（飞完才返回）。
    fn fit(&mut self, frame: Id) {
        let area = self.area();
        self.stage.fit(frame, area, self.now, self.theme);
        self.settle();
    }

    /// 拍一张：场景函数已经把画面带到位，这里只画最后一帧。
    pub(crate) fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let list = self.step();
        s.save(name, &list, [self.stage.view.size[0] as u32, self.stage.view.size[1] as u32]);
    }
}
