//! 白板目录档的离屏截图（`kb-app <空文件夹> --shots list <目录>`）：固定的假白板树（三层子白板、一块空的、另一个区域），
//! 每种窗口出：默认、折起一节、指着一张卡、勾了几张、拖到树里另一块白板上、"移到…"弹层、空白板（这几张没导入过东西，树里没有"导入的资料"）；
//! 导入过以后的：整个"导入的资料"、Markdown 多层、AI 对话。最后量几千张时一帧花多久，打在输出里。
//! 帧和窗口里同一条路：layers::run 一帧里聊天面板 + 目录那一层 + 导航。

use std::sync::Arc;

use kb_domain::{Id, Instance, Node, Region, Snapshot, Status, board, origin};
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
        use crate::{cross_drop::Source, overlays::Effect};
        let flash = kb_ui::geom::centre(sh.cover.nav.rect_of(Opens::Cards).unwrap());
        sh.drag(&mut s, &format!("{tag}-drop-flash"), card, flash);
        assert!(matches!(sh.last.as_slice(), [Effect::DropCards(Source::List, nodes, p)] if nodes.len() == 1 && *p == flash), "未勾选也可拖一张");
        // 先划过树，最后一帧才移到闪卡，不能意外搬到刚才的白板上。
        sh.step(&Input { pointer: Some(card), pressed: true, down: true, ..Input::default() });
        sh.step(&Input { pointer: Some(sh.tree_row(2)), down: true, ..Input::default() });
        sh.step(&Input { pointer: Some(flash), released: true, ..Input::default() });
        assert!(matches!(sh.last.as_slice(), [Effect::DropCards(Source::List, nodes, p)] if nodes.len() == 1 && *p == flash));
        sh.pointer = None;
        sh.list.pick_first(3);
        sh.shoot(&mut s, &format!("{tag}-picked"));
        // 从勾上的第一张拖到树里第三行。
        sh.drag(&mut s, &format!("{tag}-drag"), card, sh.tree_row(2));
        assert!(matches!(sh.last.as_slice(), [Effect::Gather(ids, bring, _)] if ids.len() + bring.len() == 3), "仍然能把选中的三张一起拖进白板");
        sh.list.pick_first(3);
        sh.list.open_picker();
        sh.shoot(&mut s, &format!("{tag}-move"));
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(EMPTY_FRAME)));
        sh.shoot(&mut s, &format!("{tag}-empty"));
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(HISTORY_FRAME)));
        sh.shoot(&mut s, &format!("{tag}-sub"));
        // 在独立地图里进目录：只列那张地图的树。
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(MAP_ROOT)));
        sh.shoot(&mut s, &format!("{tag}-map"));
        let mut sh = Shot::new(&theme, size, snap.clone(), Some(id(MAP_SUB)));
        sh.shoot(&mut s, &format!("{tag}-map-sub"));
        // 导入过东西以后：树下面多出"导入的资料"。查看某次导入 = 选中装得下那次的卡的那一层。
        let (with, batches) = imported();
        let with = Arc::new(with);
        for (name, cards) in [("imported", &batches.all), ("imported-markdown", &batches.markdown), ("imported-chats", &batches.chats)] {
            let mut sh = Shot::new(&theme, size, with.clone(), None);
            sh.list.reveal(cards.clone().into());
            sh.shoot(&mut s, &format!("{tag}-{name}"));
            if name == "imported-markdown" {
                sh.list.pick_first(2);
                sh.shoot(&mut s, &format!("{tag}-imported-picked"));
            }
        }
    }
    measure(&theme);
}

/// 几千张导入的卡时，目录视图一帧在界面线程上花多久（只算排版和出绘制清单，不含显卡）：
/// 快照换版本后的第一帧（重建树和分节）、之后停着的帧、一路滚到底的帧。
fn measure(theme: &Theme) {
    const CARDS: u64 = 5000;
    let snap = Arc::new(many(CARDS));
    let size = SIZES[1];
    let mut sh = Shot::new(theme, size, snap.clone(), None);
    let cards: Vec<Id> = snap.props.keys().copied().collect();
    sh.list.reveal(cards.into());
    let time = |sh: &mut Shot, input: &Input| {
        let t = std::time::Instant::now();
        sh.step(input);
        t.elapsed().as_secs_f64() * 1000.0
    };
    let first = time(&mut sh, &Input::default());
    sh.settle(&Input::default());
    let report = |name: &str, mut ms: Vec<f64>| {
        ms.sort_by(f64::total_cmp);
        println!("量 {CARDS} 张 {name}：中位 {:.2} ms，P99 {:.2} ms，最大 {:.2} ms（{} 帧）", ms[ms.len() / 2], ms[ms.len() * 99 / 100], ms[ms.len() - 1], ms.len());
    };
    println!("量 {CARDS} 张 第一帧（解记录、建树、分节、排版）：{first:.2} ms");
    let still = (0..200).map(|_| time(&mut sh, &Input::default())).collect();
    report("停着", still);
    let at = sh.first_card();
    let scrolling = (0..400).map(|_| time(&mut sh, &Input { pointer: Some(at), wheel: 700.0, ..Input::default() })).collect();
    report("滚动", scrolling);
    // 快照换了一版（别处改了一张卡）后的那一帧：来源记录按原文缓存着。
    let mut next = (*snap).clone();
    next.rev += 1;
    sh.snap = Arc::new(next);
    let again = time(&mut sh, &Input::default());
    println!("量 {CARDS} 张 快照换版本后的第一帧：{again:.2} ms");
}

/// 一张导入来的卡：节点和它的来源记录。placed：同时摆在主白板上。
fn put_imported(snap: &mut Snapshot, n: u64, title: &str, body: &str, from: origin::From, root: &str, place: &str, path: &str, batch: u8, date: Option<&str>) -> Id {
    let card = id(n);
    snap.nodes.insert(card, Node { id: card, kind: "note".into(), status: Status::Confirmed, title: title.into(), body: body.into(), aliases: vec![] });
    let o = origin::Origin { batch: format!("b{batch}"), at: format!("2026-11-{:02}T14:05", 20 + batch), from, root: root.into(), place: place.into(), path: path.into(), date: date.map(Into::into) };
    snap.props.insert(card, vec![(origin::KEY.into(), o.raw())]);
    card
}

struct Batches {
    all: Vec<Id>,
    markdown: Vec<Id>,
    chats: Vec<Id>,
}

/// 上面那棵假白板树，加上几批导入：一个多层的 Markdown 文件夹（有只含子文件夹的层、两个同名的）、另一处的同名最外层、两次对话、一个单文件。
fn imported() -> (Snapshot, Batches) {
    let mut snap = fake();
    use origin::From::{Chat, File, Folder};
    let md = [
        ("读书/历史/明清笔记.md", "明清笔记", "海禁时松时紧，沿海的生计跟着起落。"),
        ("读书/历史/年表.md", "年表", "先列大事，再把读到的细节挂上去。"),
        ("读书/小说/人物表.md", "人物表", "人一多就记不住，开头先抄一张表。"),
        ("读书/书单.md", "书单", "今年想读完的十二本。"),
        ("工作/项目/历史/复盘.md", "复盘", "哪一步最费时间，下次怎么省。"),
        ("工作/项目/历史/会议记录.md", "会议记录", "定了三件事，负责人和日期写在后面。"),
        ("首页.md", "首页", "从这里进各个文件夹。"),
    ];
    let mut markdown = Vec::new();
    for (k, (path, title, body)) in md.into_iter().enumerate() {
        markdown.push(put_imported(&mut snap, 3000 + k as u64, title, body, Folder, "我的笔记", "aa", path, 1, None));
    }
    // 其中一张已经摆上白板：悬停时才有"在白板上看"。
    let main = id(1);
    snap.instances.push(Instance { id: id(4000), node: markdown[6], region: main, parent: None, pos: [2000.0, 0.0], size: None, style: None, pad: None, z: None });
    let other = put_imported(&mut snap, 3100, "旧电脑上的随手记", "搬电脑前拷出来的。", Folder, "我的笔记", "bb", "随手记.md", 2, None);
    let mut chats = Vec::new();
    for (k, (title, date)) in [("阳台种菜", "2025-03-02"), ("番茄为什么裂果", "2025-03-09"), ("读书会怎么开", "2025-06-18"), ("行李清单", "2026-01-05")].into_iter().enumerate() {
        chats.push(put_imported(&mut snap, 3200 + k as u64, title, "## 1 · 我

想问一件事。

## 2 · Claude

可以这样考虑。", Chat, "conversations.json", "", "conversations.json", 3, Some(date)));
    }
    let more = put_imported(&mut snap, 3300, "浇水的节奏", "## 1 · 我

多久浇一次水？", Chat, "claude.json", "", "claude.json", 4, Some("2026-10-30"));
    let single = put_imported(&mut snap, 3400, "拖进来的一篇", "单个文件直接归在根下。", File, "拖进来的一篇.md", "", "拖进来的一篇.md", 5, None);
    snap.instances.sort_by_key(|i| i.id);
    let all = markdown.iter().chain(&chats).copied().chain([other, more, single]).collect();
    (snap, Batches { all, markdown, chats })
}

/// 量速度用：n 张分在 40 × 5 个文件夹和两次对话导入里。
fn many(n: u64) -> Snapshot {
    let mut snap = fake();
    for k in 0..n {
        let title = format!("第 {k} 篇笔记");
        let body = "一段不长不短的正文，够排两三行。一段不长不短的正文，够排两三行。";
        if k % 5 == 4 {
            put_imported(&mut snap, 10_000 + k, &title, body, origin::From::Chat, "conversations.json", "", "conversations.json", (k % 2) as u8, Some("2025-03-02"));
        } else {
            let path = format!("分类 {}/子类 {}/{title}.md", k % 40, k % 5);
            put_imported(&mut snap, 10_000 + k, &title, body, origin::From::Folder, "我的笔记", "aa", &path, 1, None);
        }
    }
    snap
}

pub(crate) struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    cover: Rig,
    pub(crate) list: BoardList,
    snap: Arc<Snapshot>,
    now: f64,
    pointer: Option<[f32; 2]>,
    last: Vec<crate::overlays::Effect>,
}

impl<'a> Shot<'a> {
    pub(crate) fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>, at: Option<Id>) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::List(at));
        let mut list = BoardList::default();
        list.show(at);
        Shot { theme, size, cover: Rig::new(nav, ChatPane::default()), list, snap, now: 0.0, pointer: None, last: Vec::new() }
    }

    fn page(&self) -> (kb_scene::draw::Rect, f32) {
        let d = self.size.2 as f32;
        (crate::layers::board_area(self.theme, Some(crate::layers::chat_open(self.theme)), [self.size.0 as f32, self.size.1 as f32], d), d)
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
        self.cover.nav.zones.source = self.list.carrying().then_some(crate::cross_drop::Source::List);
        let list = &mut self.list;
        let (out, busy) = self.cover.frame(&f, false, |ui| list.frame(ui, &f));
        self.list.handle(&out.events, &f);
        self.last = self.list.take();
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

    pub(crate) fn shoot(&mut self, s: &mut Shooter, name: &str) {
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
const MAP_ROOT: u64 = 70;
const MAP_SUB: u64 = 71;

/// 固定的时间（ULID 高位是毫秒）：卡角注的日期每次一样。
fn id(n: u64) -> Id {
    Id(((crate::inbox_shots::now() as u128 - 86_400 * (n as u128 % 9)) * 1000) << 80 | n as u128)
}

/// 假卡在白板上的几种尺寸（宽高比不一样，目录里才看得出瀑布流）。
const SIZES_ON_BOARD: [[f64; 2]; 4] = [[300.0, 200.0], [300.0, 400.0], [300.0, 300.0], [400.0, 200.0]];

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
        snap.instances.push(Instance { id: inst, node, region, parent: parent.map(id), pos, size: (kind != board::KIND).then(|| SIZES_ON_BOARD[at % SIZES_ON_BOARD.len()]), style: None, pad: None, z: None });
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
    snap.props.insert(id(102), vec![(kb_domain::deck::MARK.into(), kb_domain::deck::Mark::Card.raw())]);
    snap.props.insert(id(105), vec![(kb_domain::deck::MARK.into(), kb_domain::deck::Mark::Card.raw())]);
    put(HISTORY_FRAME, board::KIND, "历史", "", None, main, 8);
    many(&mut put, 4, Some(HISTORY_FRAME), main);
    put(41, board::KIND, "中国近代史", "", Some(HISTORY_FRAME), main, 8);
    many(&mut put, 7, Some(41), main);
    put(50, board::KIND, "写作素材", "", None, main, 12);
    many(&mut put, 3, Some(50), main);
    put(EMPTY_FRAME, board::KIND, "旅行计划", "", None, main, 16);
    many(&mut put, 6, None, other);
    // 独立地图「新世界」：架子上的根框，里面两层子白板。
    let shelf = kb_domain::shelf::ID;
    put(MAP_SUB, board::KIND, "航线", "", Some(MAP_ROOT), shelf, 0);
    many(&mut put, 3, Some(MAP_SUB), shelf);
    put(MAP_SUB + 1, board::KIND, "港口", "", Some(MAP_SUB), shelf, 4);
    many(&mut put, 4, Some(MAP_SUB + 1), shelf);
    snap.nodes.insert(id(MAP_ROOT + 2000), Node { id: id(MAP_ROOT + 2000), kind: board::MAP.into(), status: Status::Confirmed, title: "新世界".into(), body: String::new(), aliases: vec![] });
    snap.instances.push(Instance { id: id(MAP_ROOT), node: id(MAP_ROOT + 2000), region: shelf, parent: None, pos: [0.0; 2], size: None, style: None, pad: None, z: None });
    snap.instances.sort_by_key(|i| i.id);
    snap
}
