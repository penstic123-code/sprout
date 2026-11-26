//! 白板托盘的离屏截图（`kb-app <库> --shots tray <目录>`，ui-redesign.md「白板托盘规矩」，对照样张 `?s=board&v=j&tray=1`）：
//! 演示库的白板在下面，托盘升起、装着收集盒的假卡（和收集盒页截图同一份）；每种窗口两张：托盘开着、拖着第一张卡移到白板上半（幽灵歪着跟手，原卡留淡影）。
//! 每帧和窗口里同一条路：layers::run 里聊天面板 + 托盘那一层 + 导航；拖动用按下、移动两帧的 Input 喂。

use std::sync::Arc;

use kb_scene::DrawList;
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    chat::ChatPane,
    inbox_page::InboxPage,
    inbox_shots::{fake, now, regions},
    layers::{self, Pass},
    page::Nav,
    shots::{Env, SIZES, Shooter, plain},
    tray::{self, Tray},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let tints = Arc::new(regions());
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
        let mut stage = Shooter::stage(s.view(size, 0.8));
        let base = stage.draw(&c.snap, &theme, &plain(None), None, 0.0).list;
        let mut sh = Shot::new(&theme, size, &tints);
        sh.settle();
        sh.save(&mut s, &format!("{tag}-open"), &base);
        // 按在第一张卡上，再移到托盘上方的白板里。
        let row = layers::tray(&theme, layers::board_area(&theme, false, win, d), 1.0, d).row;
        let down = [row[0] + 60.0 * d, row[1] + 40.0 * d];
        sh.step(Input { pointer: Some(down), down: true, pressed: true, ..Input::default() });
        let to = [down[0] + 90.0 * d, (row[1] - 140.0 * d).max(0.0)];
        for k in 1..=2 {
            let at = [down[0] + (to[0] - down[0]) * k as f32 / 2.0, down[1] + (to[1] - down[1]) * k as f32 / 2.0];
            sh.step(Input { pointer: Some(at), down: true, ..Input::default() });
        }
        sh.save(&mut s, &format!("{tag}-drag"), &base);
    }
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    ui: UiState,
    nav: Nav,
    pane: ChatPane,
    inbox: InboxPage,
    tray: Tray,
    snap: Arc<kb_domain::Snapshot>,
    now: f64,
    list: DrawList,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: &Arc<kb_domain::Snapshot>) -> Self {
        let mut inbox = InboxPage::default();
        let (data, last) = fake(Default::default());
        inbox.fill(data, last, 0);
        let pane = ChatPane { inbox_waiting: true, inbox_count: Some(inbox.waiting as u32), ..ChatPane::default() };
        let mut tray = Tray::default();
        tray.toggle();
        Shot { theme, size, ui: UiState::default(), nav: Nav::new(), pane, inbox, tray, snap: snap.clone(), now: 0.0, list: DrawList::default() }
    }

    /// 一帧：聊天面板、托盘、导航；input 是这一帧的指针。
    fn step(&mut self, input: Input) -> bool {
        let theme = self.theme;
        let (w, h, dpr) = self.size;
        let win = [w as f32, h as f32];
        let d = dpr as f32;
        let pass = Pass { theme, input: &input, dpr: d, now: self.now, reduced: false, win, search: None, zen: false };
        let f = tray::In { theme, area: layers::board_area(theme, false, win, d), input: &input, dpr: d, now: self.now, unix: now(), reduced: false, snap: &self.snap };
        let (pane, inbox, tray) = (&mut self.pane, &mut self.inbox, &mut self.tray);
        let snap = self.snap.clone();
        let mut busy = false;
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            ui.layer(layers::CHAT, |ui| pane.frame(ui, &snap, theme, win, d));
            busy = ui.layer(layers::TRAY, |ui| tray.frame(ui, inbox, &f));
        });
        self.tray.handle(&out.events);
        self.now += 1.0 / 60.0;
        self.list = out.list;
        busy || out.animating
    }

    /// 升起走完（第二帧起命中表才有托盘，所以多走几帧）。
    fn settle(&mut self) {
        for _ in 0..120 {
            if !self.step(Input::default()) {
                break;
            }
        }
        self.step(Input::default());
    }

    fn save(&mut self, s: &mut Shooter, name: &str, base: &DrawList) {
        let mut list = DrawList { background: base.background.clone(), items: base.items.clone() };
        list.items.extend(self.list.items.clone());
        s.save(name, &list, [self.size.0, self.size.1]);
    }
}
