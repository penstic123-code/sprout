//! 书架和阅读页的离屏截图（`kb-app --fake --shots read <目录>`，ui-redesign.md「阅读规矩」，对照样张 `?s=read&v=j`、`&m=book`、`&m=excerpt`）：
//! 临时库里放六本书（都是 kb-reader 的测试 PDF，先跑 scripts/fetch-pdfium.ps1），第一本带两张摘录（一段字、一块框）摆在它的读书白板上。
//! 每种窗口：书架、悬停抽出一本、点了转身的中途、转好；打开第一本（一半，右边是读书白板）、拖选一段（"摘"钮）、铺满。
//! 每帧和窗口里同一条路：白板（stage.rs）→ kb-ui 一帧里阅读那一层（书架在收集盒那一格，阅读页在编辑页那一层）→ 合成。

use std::{path::Path, sync::Arc, time::Duration};

use kb_domain::{Excerpt, Id, Instance, Node, Relation, RelationKind, Snapshot, Status, excerpt, region::Region};
use kb_reader::{Job, Reply, Tier, Want};
use kb_scene::{DrawList, Viewport};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    books::Books,
    layers::{self, Pass},
    overlays::{Overlay, PageIn},
    page::{Nav, Opens},
    read_page::{self, ReadPage},
    shots::{Env, SIZES, Shooter, plain},
};

const TITLES: [&str; 6] = ["置身事内", "设计心理学", "城市的胜利", "原则", "长安的荔枝", "乡土中国"];

fn id(n: u64) -> Id {
    Id(0x1c0d_0000 + n as u128)
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::scratch("read");
    let files = root.join("files");
    std::fs::create_dir_all(&files).expect("建 files 文件夹");
    let pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kb-reader/testdata/zh.pdf");
    for k in 0..TITLES.len() {
        std::fs::copy(&pdf, files.join(format!("book{k}.pdf"))).expect("放书");
    }
    let mut s = Shooter::new(&c.snap, c.dir);
    let mut books = s.images(root.clone());
    // 第一页的文字层：摘录的矩形、拖选的起止点都按真字框算。
    let (probe, replies, _) = books.reading(|| {});
    probe.open(Arc::from(files.join("book0.pdf")));
    let size = replies.iter().find_map(|r| match r {
        Reply::Opened { sizes, .. } => Some(sizes.expect("测试 PDF 打得开")[0]),
        _ => None,
    });
    let page = size.expect("页尺寸");
    probe.want(vec![Want { book: Arc::from(files.join("book0.pdf")), page: 0, job: Job::Text, tier: Tier::Visible }]);
    let layer = replies.iter().find_map(|r| match r {
        Reply::Text { layer, .. } => Some(layer.expect("测试 PDF 有字")),
        _ => None,
    });
    let layer = layer.expect("文字层");
    let snap = Arc::new(fake(&layer));
    for size in SIZES {
        let tag = crate::shots::tag(size);
        // 一本书也没有：顶行的加书钮 + 中央的空书位。
        let mut empty = Shot::new(&theme, size, Arc::new(Snapshot::default()), &root, &mut books);
        empty.settle(None);
        empty.shoot(&mut s, &format!("{tag}-empty"));
        let mut sh = Shot::new(&theme, size, snap.clone(), &root, &mut books);
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-shelf"));
        // 悬停第二本：抽出来。
        let second = sh.spine(1);
        sh.settle(Some(second));
        sh.shoot(&mut s, &format!("{tag}-hover"));
        // 点它：转身到一半拍一张，转好再拍一张。
        sh.input(Input { pointer: Some(second), pressed: true, down: true, ..Input::default() });
        sh.input(Input { pointer: Some(second), released: true, ..Input::default() });
        for _ in 0..12 {
            sh.input(Input { pointer: Some(second), ..Input::default() });
        }
        sh.shoot(&mut s, &format!("{tag}-turn"));
        sh.settle(Some(second));
        sh.shoot(&mut s, &format!("{tag}-turned"));
        // 打开第一本：一半，右边是它的读书白板。
        sh.read.open_book(&snap, id(0));
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-book"));
        // 在第一页上拖选第 15–25 个字：选区 + "摘"钮。
        let (a, b) = (sh.char_at(&layer, page, 15, 0.25), sh.char_at(&layer, page, 25, 0.75));
        sh.input(Input { pointer: Some(a), pressed: true, down: true, ..Input::default() });
        sh.input(Input { pointer: Some(b), down: true, ..Input::default() });
        sh.input(Input { pointer: Some(b), released: true, ..Input::default() });
        sh.settle(Some(b));
        sh.shoot(&mut s, &format!("{tag}-excerpt"));
        // 顶栏「选中即摘」：上面几张是关着的，重开这本带着它开着再拍一张（钮亮着）。
        sh.read.pick = true;
        sh.read.open_book(&snap, id(0));
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-pick-on"));
        sh.read.set_full(true);
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-full"));
        picker(&theme, size, &mut s);
    }
}

/// 选白板的弹层：嵌套几层、两块同名（区域一块、主白板里一块）；打开（停在当前白板上）和搜索各一张。
fn picker(theme: &Theme, size: (u32, u32, f64), s: &mut Shooter) {
    use crate::board_picker::{BoardPicker, Choice, Mode};
    let mut snap = Snapshot::default();
    for (n, name) in [(1, "main"), (2, "中国近代史"), (3, "置身事内")] {
        snap.regions.insert(id(n), Region { id: id(n), name: name.into(), bounds: [0.0, 0.0, 4000.0, 3000.0], style: None, page: None });
    }
    // （编号, 名字, 种类, 区域, 父框, 位置）
    let boards = [
        (10, "历史", true, 1, None, [0.0, 0.0]),
        (11, "中国近代史", true, 1, Some(10), [0.0, 0.0]),
        (12, "洋务运动", true, 1, Some(11), [0.0, 0.0]),
        (13, "认知科学", true, 1, None, [340.0, 0.0]),
        (14, "神经网络入门", true, 1, Some(13), [0.0, 0.0]),
        (15, "军事自强", false, 1, Some(11), [320.0, 0.0]),
        (16, "民用工业", false, 1, Some(11), [160.0, 220.0]),
        (17, "条约时间线", true, 2, None, [0.0, 0.0]),
        (18, "福州船政局", false, 1, Some(12), [0.0, 0.0]),
    ];
    for (n, title, is_board, region, parent, pos) in boards {
        let kind = if is_board { kb_domain::board::KIND } else { "note" };
        snap.nodes.insert(id(n), Node { id: id(n), kind: kind.into(), status: Status::Confirmed, title: title.into(), body: String::new(), aliases: vec![] });
        snap.instances.push(Instance { id: id(100 + n), node: id(n), region: id(region), parent: parent.map(|p| id(100 + p)), pos, size: None, style: None, pad: None, z: None });
    }
    let snap = Arc::new(snap);
    let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
    let tag = crate::shots::tag(size);
    demo_window(theme, size, &snap, id(111), &tag, s);
    for (name, query) in [("picker", ""), ("picker-search", "近代")] {
        let mut p = BoardPicker::new("shot_picker");
        p.remember(id(114));
        p.toggle();
        p.set_query(query);
        let (mut state, input) = (UiState::default(), Input::default());
        let current = Choice::Board { id: id(111), name: "中国近代史".into() };
        let mut list = None;
        for _ in 0..600 {
            let mut ui = kb_ui::Ui::new(theme, &mut state, &input, d, 0.0);
            p.frame(&mut ui, theme, d, win, None, &snap, crate::vault::default_space(), Mode::Demo, &current, None, "main");
            list = Some(ui.finish().list);
            if !p.busy() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        s.save(&format!("{tag}-{name}"), &list.expect("画了一帧"), [size.0, size.1]);
    }
}

/// 演示白板小窗：空的一张、装着一块白板的一张（纸面、淡紫点格底、画布裁剪看这两张）。
fn demo_window(theme: &Theme, size: (u32, u32, f64), snap: &Arc<Snapshot>, board: Id, tag: &str, s: &mut Shooter) {
    let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
    // 「记一笔」小窗（右上＋在主页、收集盒页点开的）：空白的一张；打字区是 egui 画的，离屏看不到字。
    for (name, shown) in [("demo-empty", None), ("demo-board", Some(board)), ("demo-full", Some(board)), ("memo", None)] {
        let mut p = crate::float_window::FloatWindows::default();
        // 放大的窗不盖工具条和最小化小条：再开一张卡、最小化它，窗放大，同帧画出工具条。
        let full = name == "demo-full";
        if name == "memo" {
            p.open_memo();
        } else {
            p.open_demo(shown);
        }
        if full {
            p.open_card(id(0), None);
            p.shot_full_and_strip();
        }
        let (mut state, input) = (UiState::default(), Input::default());
        let mut list = None;
        for _ in 0..3 {
            let mut ui = kb_ui::Ui::new(theme, &mut state, &input, d, 0.0);
            let area = [0.0, 0.0, win[0], win[1]];
            let cx = crate::float_window::In {
                theme,
                snap,
                area,
                win,
                input: &input,
                root: None,
                dpr: d,
                now: 0.0,
                reduced: true,
                target: kb_ai::Target::NewDemo,
                space_cfg: crate::vault::default_space(),
                main_board: "main",
                sounds: kb_scene::skins::Sounds::default(),
                window: None,
            };
            p.frame(&mut ui, &cx);
            if full {
                let sk = crate::sketch::Sketcher::default();
                crate::toolbar::Toolbar::default().frame(&mut ui, &crate::toolbar::In { theme, area, d, sk: &sk, rise: 0.0, dragging: false });
            }
            list = Some(ui.finish().list);
        }
        s.save(&format!("{tag}-{name}"), &list.expect("画了一帧"), [size.0, size.1]);
    }
}

/// 六本书 + 第一本的两张摘录（一段字：第 2–12 个字；一块框：页下半的一块），摆在名为书名的读书白板上。
fn fake(layer: &kb_reader::TextLayer) -> Snapshot {
    let mut snap = Snapshot::default();
    let node = |n: u64, title: &str, body: String, status| Node { id: id(n), kind: "note".into(), status, title: title.into(), body, aliases: vec![] };
    for (k, t) in TITLES.iter().enumerate() {
        snap.nodes.insert(id(k as u64), node(k as u64, t, format!("[{t}](../files/book{k}.pdf)\n"), Status::Confirmed));
    }
    let rects = kb_reader::rects(layer, 2..12);
    let text = kb_reader::quote(layer, 2..12);
    let box_ = [72.0, 120.0, 300.0, 180.0];
    let marks = [(20, format!("> {}\n", text.trim()), rects), (21, "![](<../files/shot.png>)\n".to_string(), vec![box_])];
    let region = id(30);
    snap.regions.insert(region, Region { id: region, name: TITLES[0].into(), bounds: [0.0, 0.0, 4000.0, 3000.0], style: Some("tint = \"violet\"".into()), page: None });
    for (k, (n, body, rects)) in marks.into_iter().enumerate() {
        snap.nodes.insert(id(n), node(n, &format!("{} p.1", TITLES[0]), body, Status::Draft));
        snap.relations.push(Relation::new(id(n), id(0), RelationKind::Semantic(excerpt::RELATION.into())));
        let at = Excerpt { page: Some(1), cfi: None, turn: None, rects, quote: String::new(), at: "2026-11-26".into(), color: None };
        snap.props.insert(id(n), vec![(excerpt::KEY.into(), at.raw())]);
        snap.instances.push(Instance { id: id(40 + n), node: id(n), region, parent: None, pos: [k as f64 * 300.0, 0.0], size: None, style: None, pad: None, z: None });
    }
    snap.instances.sort_by_key(|i| i.id);
    snap
}

struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    ui: UiState,
    nav: Nav,
    read: ReadPage,
    snap: Arc<Snapshot>,
    root: &'a Path,
    now: f64,
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>, root: &'a Path, books: &mut Books) -> Self {
        let mut read = ReadPage::new(books.reading(|| {}));
        read.show();
        let mut nav = Nav::new();
        nav.mark(Opens::Read);
        Shot { theme, size, ui: UiState::default(), nav, read, snap, root, now: 0.0 }
    }

    fn win(&self) -> ([f32; 2], f32) {
        ([self.size.0 as f32, self.size.1 as f32], self.size.2 as f32)
    }

    /// 书架上第 k 本书脊的中间（按书架的摆法算，页数取测试 PDF 的 1 页）。
    fn spine(&self, k: usize) -> [f32; 2] {
        let (win, d) = self.win();
        let r = &self.theme.ui.read;
        let area = layers::board_area(self.theme, None, win, d);
        let sizes: Vec<[f32; 3]> = (0..TITLES.len())
            .map(|i| {
                let (spine, tall, cover) = read_page::dims(r, id(i as u64), 1);
                [if i == 0 { cover } else { spine } * d, tall * d, 0.0]
            })
            .collect();
        let rc = read_page::layout(r, area, &sizes, d)[k];
        [(rc[0] + rc[2]) / 2.0, (rc[1] + rc[3]) / 2.0]
    }

    /// 第一页上第 i 个字的屏幕位置（at = 字宽里的比例）：一半、缩放 1、没滚动。
    fn char_at(&self, layer: &kb_reader::TextLayer, size: [f32; 2], i: usize, at: f32) -> [f32; 2] {
        let (win, d) = self.win();
        let r = &self.theme.ui.read;
        let rc = read_page::pages(r, read_page::column(r, win, false), &[size], r.zoom[0], false, d)[0];
        let c = layer.chars[i].rect;
        read_page::to_screen(rc, size, [c[0] + c[2] * at, c[1] + c[3] / 2.0])
    }

    /// 一帧：读书白板（一半时右边露出来）+ 阅读那一层。
    fn input(&mut self, input: Input) -> (DrawList, bool) {
        let theme = self.theme;
        let (win, d) = self.win();
        // 白板：镜头对着两张摘录，挪到右半边中间（同 BoardPage::show_beside）。
        let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr: self.size.2, size: [win[0] as f64, win[1] as f64] };
        view.center_on([150.0, 0.0]);
        view.pan[0] += view.size[0] * f64::from(theme.ui.read.split) / 2.0;
        let mut stage = Shooter::stage(view);
        let board = stage.draw(&self.snap, theme, &plain(None), self.now).list;
        let zen = self.read.zen();
        let pass = Pass { theme, input: &input, dpr: d, now: self.now, reduced: false, win, search: None, zen, peek: false };
        let f = PageIn { area: layers::board_area(theme, None, win, d), now: self.now, root: Some(self.root), ..crate::shots::page_in(theme, &self.snap, &input, self.size) };
        let read = &mut self.read;
        let mut busy = false;
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| busy = ui.layer(read.layer(), |ui| read.frame(ui, &f)));
        busy |= read.pending();
        self.read.handle(&out.events, &f);
        self.read.take();
        self.now += 1.0 / 60.0;
        let mut list = if zen { board } else { DrawList { background: board.background, items: Vec::new() } };
        list.items.extend(out.list.items);
        (list, busy || out.animating)
    }

    /// 画到静下来（文档线程的活回来、过渡走完）；pointer：指针停在哪。
    fn settle(&mut self, pointer: Option<[f32; 2]>) {
        for _ in 0..600 {
            if !self.input(Input { pointer, ..Input::default() }).1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn shoot(&mut self, s: &mut Shooter, name: &str) {
        let (list, _) = self.input(Input::default());
        s.save(name, &list, [self.size.0, self.size.1]);
    }
}
