//! 白板目录档的离屏截图（`kb-app <空文件夹> --shots list <目录>`）：固定的假白板树（三层子白板、一块空的、另一个区域），
//! 每种窗口出：默认、折起一节、指着一张卡、勾了几张、拖到树里另一块白板上、"移到…"弹层、空白板。
//! 帧和窗口里同一条路：layers::run 一帧里聊天面板 + 目录那一层 + 导航。

use std::sync::Arc;

use kb_domain::{Id, Instance, Node, Region, Snapshot, Status, board};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    board_list::BoardList,
    chat::ChatPane,
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    shots::{Env, Rig, SIZES, Shooter},
};

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    let snap = Arc::new(fake());
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, size, snap.clone(), None);
        sh.shoot(&mut s, &format!("{tag}-list"));
        // 卡流第一排左数第一张的正中（指针停上去）。
        let card = sh.first_card();
        sh.pointer = Some(card);
        sh.shoot(&mut s, &format!("{tag}-hover"));
        sh.pointer = None;
        sh.list.pick_first(3);
        sh.shoot(&mut s, &format!("{tag}-picked"));
        // 从勾上的第一张拖到树里第三行。
        sh.drag(&mut s, &format!("{tag}-drag"), card, sh.tree_row(2));
        sh.list.pick_first(3);
        sh.list.open_picker();
        sh.shoot(&mut s, &format!("{tag}-move"));
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(EMPTY_FRAME)));
        sh.shoot(&mut s, &format!("{tag}-empty"));
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(HISTORY_FRAME)));
        sh.shoot(&mut s, &format!("{tag}-sub"));
    }
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    cover: Rig,
    list: BoardList,
    snap: Arc<Snapshot>,
    now: f64,
    pointer: Option<[f32; 2]>,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>, at: Option<Id>) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::List(at));
        let mut list = BoardList::default();
        list.show(&snap, at);
        Shot { theme, size, cover: Rig::new(nav, ChatPane::default()), list, snap, now: 0.0, pointer: None }
    }

    fn page(&self) -> (kb_scene::draw::Rect, f32) {
        let d = self.size.2 as f32;
        (crate::layers::board_area(self.theme, crate::layers::chat_open(self.theme), [self.size.0 as f32, self.size.1 as f32], d), d)
    }

    fn first_card(&self) -> [f32; 2] {
        let (area, d) = self.page();
        let switch = crate::board_list::switch_rect(self.theme, area, d);
        let (page, card) = (self.theme.ui_style("board_list", &[]), self.theme.ui_style("inbox_card_tray", &[]));
        let x = area[0] + (page.padding + page.size[0]) * d + (page.band + card.size[0] / 2.0) * d;
        let y = switch[3] + (page.band * 1.5 + page.size[1] + card.size[1] / 2.0) * d;
        [x, y]
    }

    /// 树里第 k 行的正中。
    fn tree_row(&self, k: usize) -> [f32; 2] {
        let (area, d) = self.page();
        let switch = crate::board_list::switch_rect(self.theme, area, d);
        let (page, paper, row) = (self.theme.ui_style("board_list", &[]), self.theme.ui_style("board_list_tree", &[]), self.theme.ui_style("list_item", &[]));
        [area[0] + (page.padding / 2.0 + page.size[0] / 2.0) * d, switch[3] + (page.band + paper.padding + row.size[1] * (k as f32 + 0.5)) * d]
    }

    fn step(&mut self, input: &Input) -> (kb_scene::DrawList, bool) {
        let f = PageIn { now: self.now, unix: crate::inbox_shots::now(), ..crate::shots::page_in(self.theme, &self.snap, input, self.size) };
        let list = &mut self.list;
        let (out, busy) = self.cover.frame(&f, false, |ui| list.frame(ui, &f));
        self.list.handle(&out.events, &f);
        self.list.take();
        self.now += 1.0 / 60.0;
        (out.list, busy || out.animating)
    }

    fn settle(&mut self, input: &Input) -> kb_scene::DrawList {
        for _ in 0..600 {
            if !self.step(input).1 {
                break;
            }
            // "移到…"弹层右边的预览在后台画。
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.step(input).0
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let list = self.settle(&Input { pointer: self.pointer, ..Input::default() });
        s.save(name, &list, [self.size.0, self.size.1]);
    }

    /// 在 from 按下、拖到 to（还没松手）时的样子；之后松手收掉。
    fn drag(&mut self, s: &mut Shooter, name: &str, from: [f32; 2], to: [f32; 2]) {
        self.settle(&Input { pointer: Some(from), ..Input::default() });
        self.step(&Input { pointer: Some(from), pressed: true, down: true, ..Input::default() });
        let held = Input { pointer: Some(to), down: true, ..Input::default() };
        let list = self.settle(&held);
        s.save(name, &list, [self.size.0, self.size.1]);
        self.step(&Input { pointer: Some(to), released: true, ..Input::default() });
    }
}

const HISTORY_FRAME: u64 = 40;
const EMPTY_FRAME: u64 = 60;

/// 固定的时间（ULID 高位是毫秒）：卡角注的日期每次一样。
fn id(n: u64) -> Id {
    Id(((crate::inbox_shots::now() as u128 - 86_400 * (n as u128 % 9)) * 1000) << 80 | n as u128)
}

fn fake() -> Snapshot {
    let mut snap = Snapshot { rev: 1, ..Snapshot::default() };
    let (main, other) = (id(1), id(2));
    for (r, name) in [(main, "main"), (other, "读书笔记")] {
        snap.regions.insert(r, Region { id: r, name: name.into(), bounds: [0.0; 4], style: None, page: None });
    }
    let mut put = |n: u64, kind: &str, title: &str, body: &str, parent: Option<u64>, region: Id, at: usize| {
        snap.nodes.insert(id(n), Node { id: id(n), kind: kind.into(), status: Status::Confirmed, title: title.into(), body: body.into(), aliases: vec![] });
        // 实例的 id 和节点错开一段，框的实例就用节点的编号（调用方好指）。
        let inst = if kind == board::KIND { id(n) } else { id(n + 1000) };
        let node = if kind == board::KIND {
            let hub = id(n + 2000);
            let mut moved = snap.nodes.remove(&id(n)).expect("刚放进去");
            moved.id = hub;
            snap.nodes.insert(hub, moved);
            hub
        } else {
            id(n)
        };
        let pos = [(at % 4) as f64 * 320.0, (at / 4) as f64 * 240.0];
        snap.instances.push(Instance { id: inst, node, region, parent: parent.map(id), pos, size: None, style: None, pad: None, z: None });
    };
    let texts = [
        ("周六的旧书摊", "文庙那边每周六早上有旧书摊，七点开始，九点以后好书就剩得不多了。带零钱。"),
        ("白板怎么分层", "一块白板里可以再放子白板，层级就是目录；卡只放一处，别处用链接。"),
        ("读书会提纲", "先各自说一段最有感触的，再挑一个问题深入聊，最后定下一本。"),
        ("", "随手记：雨天的图书馆人少，适合整理笔记。"),
        ("间隔重复", "忘得快的时候再复习一次最划算，记牢了就拉长间隔。"),
    ];
    let mut n = 100;
    let mut many = |put: &mut dyn FnMut(u64, &str, &str, &str, Option<u64>, Id, usize), count: usize, parent: Option<u64>, region: Id| {
        for k in 0..count {
            n += 1;
            let (t, b) = texts[(n as usize) % texts.len()];
            put(n, "note", t, b, parent, region, k);
        }
    };
    many(&mut put, 5, None, main);
    put(HISTORY_FRAME, board::KIND, "历史", "", None, main, 8);
    many(&mut put, 4, Some(HISTORY_FRAME), main);
    put(41, board::KIND, "中国近代史", "", Some(HISTORY_FRAME), main, 8);
    many(&mut put, 7, Some(41), main);
    put(50, board::KIND, "写作素材", "", None, main, 12);
    many(&mut put, 3, Some(50), main);
    put(EMPTY_FRAME, board::KIND, "旅行计划", "", None, main, 16);
    many(&mut put, 6, None, other);
    snap.instances.sort_by_key(|i| i.id);
    snap
}
