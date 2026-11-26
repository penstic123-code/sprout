//! 目录 + 卡片流页的离屏截图（`kb-app --fake --shots list <目录>`）：自己搭一份快照（两块白板、框套框、几十张卡），
//! 每种窗口出两张：没选目录（最近的卡）、选中一个二层框（目录展开到它）。每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 目录页那一层 + 导航。

use std::sync::Arc;

use kb_domain::{Id, Instance, Node, Snapshot, region::Region};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    chat::ChatPane,
    layers::{self, Pass},
    list_page::{In, ListPage},
    page::Nav,
    shots::{Env, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let snap = Arc::new(fake());
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let mut sh = Shot::new(&theme, size, snap.clone());
        sh.page.show(&snap, None);
        sh.shoot(&mut s, &format!("{tag}-recent"));
        sh.page.show(&snap, Some(inst(FRAME2)));
        sh.shoot(&mut s, &format!("{tag}-frame"));
    }
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    ui: UiState,
    nav: Nav,
    pane: ChatPane,
    page: ListPage,
    snap: Arc<Snapshot>,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>) -> Self {
        Shot { theme, size, ui: UiState::default(), nav: Nav::new(), pane: ChatPane::default(), page: ListPage::default(), snap }
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let theme = self.theme;
        let (w, h, dpr) = self.size;
        let win = [w as f32, h as f32];
        let d = dpr as f32;
        let input = Input::default();
        let pass = Pass { theme, input: &input, dpr: d, now: 0.0, reduced: false, win, search: None, zen: false };
        let f = In { theme, area: layers::board_area(theme, false, win, d), pointer: None, dpr: d, snap: &self.snap };
        let (pane, page, snap) = (&mut self.pane, &mut self.page, self.snap.clone());
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            ui.layer(layers::CHAT, |ui| pane.frame(ui, &snap, theme, win, d));
            ui.layer(layers::LIST, |ui| page.frame(ui, &f));
        });
        s.save(name, &out.list, [self.size.0, self.size.1]);
    }
}

const FRAME1: u64 = 100;
const FRAME2: u64 = 101;

/// 实例 id（节点 id 另算，带时间）。
fn inst(n: u64) -> Id {
    Id(0x2b0c_0000 + n as u128)
}

/// 节点 id：高 48 位是毫秒时间（2026-11-20 起每张晚一小时），所以"新的在前"有得排。
fn node(n: u64) -> Id {
    Id((((1_795_000_000_000u64 + n * 3_600_000) as u128) << 80) | n as u128)
}

fn fake() -> Snapshot {
    let mut snap = Snapshot::default();
    for (n, name) in [(1, "读书"), (2, "写作")] {
        snap.regions.insert(inst(n), Region { id: inst(n), name: name.into(), bounds: [0.0; 4], style: None, page: None });
    }
    let mut put = |n: u64, region: u64, parent: Option<u64>, title: &str, body: &str| {
        snap.nodes.insert(node(n), Node { id: node(n), kind: "note".into(), status: Default::default(), title: title.into(), body: body.into(), aliases: Vec::new() });
        snap.instances.push(Instance { id: inst(n), node: node(n), region: inst(region), parent: parent.map(inst), pos: [n as f64 * 10.0, 0.0], size: None, style: None, pad: None });
    };
    // 读书：框"小说"里有框"第一章"（FRAME2）和两张卡；写作：一个框和散卡。
    put(FRAME1, 1, None, "小说", "");
    put(FRAME2, 1, Some(FRAME1), "第一章", "");
    let body = "雨下了一整夜，早上起来院子里积了一层薄水，落叶贴在青石板上，一动不动。她站在门口看了很久，没有说话。远处传来第一班电车的声音，很轻，像是从水底浮上来的。";
    for n in 1..=14 {
        put(200 + n, 1, Some(FRAME2), &format!("第 {n} 段的草稿"), body);
    }
    put(301, 1, Some(FRAME1), "人物小传", "林远，三十二岁，在一家出版社做校对。\n不爱说话，习惯把笔记写在手背上。");
    put(302, 1, Some(FRAME1), "结尾的几种写法", "三个备选：一，什么也没发生；二，电话响了；三，她把伞留在了门外。");
    put(2, 1, None, "读书札记", "《夜航西飞》：写飞行的段落几乎没有形容词。");
    put(401, 2, None, "今天的想法", "把收集盒当成信箱，而不是书桌。每天只处理一次。");
    put(402, 2, None, "一句话", "好文章先是好句子，再是好结构。");
    snap.rev = 1;
    snap.instances.sort_by_key(|i| i.id);
    snap
}
