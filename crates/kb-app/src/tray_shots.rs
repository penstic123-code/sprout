//! 白板托盘的离屏截图（`kb-app <库> --shots tray <目录>`，ui-redesign.md「白板托盘规矩」，对照样张 `?s=board&v=j&tray=1`）：
//! 演示库的白板在下面，托盘升起、装着收集盒的假卡（和收集盒页截图同一份）；每种窗口两张：托盘开着、拖着第一张卡移到白板上半（幽灵歪着跟手，原卡留淡影）。
//! 每帧和窗口里同一条路：layers::run 里聊天面板 + 托盘那一层 + 导航；拖动用按下、移动两帧的 Input 喂。

use std::sync::Arc;

use kb_scene::DrawList;
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    inbox_page::{Group, InboxPage},
    inbox_shots::{fake, now, regions},
    layers,
    page::Nav,
    shots::{Rig, Env, SIZES, Shooter, plain},
    overlays::PageIn,
    tray::Tray,
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let tints = Arc::new(regions());
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
        let mut stage = Shooter::stage(s.view(size, 0.8));
        let base = stage.draw(&c.snap, &theme, &plain(None), 0.0).list;
        let mut sh = Shot::new(&theme, size, &tints);
        sh.settle();
        sh.save(&mut s, &format!("{tag}-open"), &base);
        // 按在第一张卡上，再移到托盘上方的白板里。
        let row = layers::tray(&theme, layers::board_area(&theme, Some(layers::chat_open(&theme)), win, d), 1.0, d).row;
        let down = [row[0] + 60.0 * d, row[1] + 40.0 * d];
        sh.step(Input { pointer: Some(down), down: true, pressed: true, ..Input::default() });
        let to = [down[0] + 90.0 * d, (row[1] - 140.0 * d).max(0.0)];
        for k in 1..=2 {
            let at = [down[0] + (to[0] - down[0]) * k as f32 / 2.0, down[1] + (to[1] - down[1]) * k as f32 / 2.0];
            sh.step(Input { pointer: Some(at), down: true, ..Input::default() });
        }
        sh.save(&mut s, &format!("{tag}-drag"), &base);
        // 主题分组、只看白板（同一份 group，页上点的和托盘点的一样）。
        let mut sh = Shot::new(&theme, size, &tints);
        sh.set_group(Group::Topics);
        sh.settle();
        sh.save(&mut s, &format!("{tag}-topics"), &base);
        sh.tray.only_boards();
        sh.settle();
        sh.save(&mut s, &format!("{tag}-boards"), &base);
    }
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    cover: Rig,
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
        let pane = ChatPane { inbox_count: Some(inbox.waiting as u32), ..ChatPane::default() };
        let mut tray = Tray::default();
        tray.toggle();
        Shot { theme, size, cover: Rig::new(Nav::new(), pane), inbox, tray, snap: snap.clone(), now: 0.0, list: DrawList::default() }
    }

    fn set_group(&mut self, g: Group) {
        self.inbox.group = g;
        let (data, last) = fake(g);
        self.inbox.fill(data, last, 0);
    }

    /// 一帧：聊天面板、托盘、导航；input 是这一帧的指针。
    fn step(&mut self, input: Input) -> bool {
        let f = PageIn { now: self.now, unix: now(), ..crate::shots::page_in(self.theme, &self.snap, &input, self.size) };
        let (inbox, tray) = (&mut self.inbox, &mut self.tray);
        tray.rise(self.theme, self.now, false);
        let (out, busy) = self.cover.frame(&f, false, |ui| tray.frame(ui, inbox, &f, false));
        self.tray.handle(&out.events, &mut self.inbox);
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
