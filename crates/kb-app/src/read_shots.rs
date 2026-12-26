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
const ROW_TITLES: [&str; 10] = ["置身事内", "设计心理学", "城市的胜利", "原则", "长安的荔枝", "乡土中国", "国富论", "网格系统", "思考快与慢", "货币金融"];
const ROW_BOOKS: usize = 50;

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
    kb_reader::epub::write_sample_epub(&files.join("sample.epub"), "认知与设计", "Sprout", Some([46, 94, 118])).expect("写示例 EPUB");
    kb_reader::epub::write_sample_epub(&files.join("warm.epub"), "设计心理学", "Norman", Some([148, 72, 54])).expect("写暖色封面 EPUB");
    kb_reader::epub::write_sample_epub(&files.join("nocover.epub"), "乡土中国", "费孝通", None).expect("写无封面 EPUB");
    for k in 0..ROW_BOOKS {
        std::fs::copy(&pdf, files.join(format!("row{k}.pdf"))).expect("放多行书");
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
    let rows_snap = Arc::new(fake_rows());
    for size in SIZES.into_iter().chain([(800, 560, 1.0)]) {
        let tag = crate::shots::tag(size);
        // 一本书也没有：顶行的加书钮 + 中央的空书位。
        let mut empty = Shot::new(&theme, size, Arc::new(Snapshot::default()), &root, &mut books);
        empty.settle(None);
        empty.shoot(&mut s, &format!("{tag}-empty"));
        let mut sh = Shot::new(&theme, size, snap.clone(), &root, &mut books);
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-shelf"));
        // 悬停示例 EPUB：封面轻轻上浮（不再需要点书脊转身）。
        let second_id = id(6);
        let second = sh.book_center(second_id);
        sh.settle(Some(second));
        sh.shoot(&mut s, &format!("{tag}-hover"));
        // 右键示例 EPUB：在展开的封面上弹出书架管理菜单。
        sh.settle(None);
        let menu_target = sh.book_center(second_id);
        sh.input(Input { pointer: Some(menu_target), context: true, ..Input::default() });
        assert!(sh.read.shelf_menu_rect().is_some(), "右键应打开书架菜单");
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-shelf-menu"));
        // 多行平铺封面书架 + 筛选条 + 首行一本书悬停上浮。
        let mut rows = Shot::new(&theme, size, rows_snap.clone(), &root, &mut books);
        rows.settle(None);
        let rc = rows.read.shelf_book_rect(id(100 + ROW_BOOKS as u64 - 4)).expect("多行书架首行有矩形");
        let pt = [(rc[0] + rc[2]) * 0.5, (rc[1] + rc[3]) * 0.5];
        rows.settle(Some(pt));
        rows.shoot_at(&mut s, &format!("{tag}-shelf-rows"), Some(pt));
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
        if let Some(r) = sh.read.reading_mut() {
            r.handle(&[kb_ui::Event::Clicked(kb_ui::Id::new("read_book").part("more_colors"))], &snap, &[], &[]);
        }
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-excerpt-palette"));
        sh.read.back();
        sh.settle(None);
        sh.cross_drop(&mut s, &tag, sh.char_at(&layer, page, 20, 0.5), false);
        sh.nav.notice = Default::default();
        sh.settle(None);
        // 顶栏「选中即摘」：上面几张是关着的，重开这本带着它开着再拍一张（钮亮着）。
        sh.read.pick = true;
        sh.read.open_book(&snap, id(0));
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-pick-on"));
        sh.read.set_full(true);
        sh.settle(None);
        sh.shoot(&mut s, &format!("{tag}-full"));

        // EPUB 连续竖滚（含高亮摘录 + 顶栏「按摘录出卡」星芒钮 + 右侧读书白板）、选字浮条（含「制卡」）、左右翻页模式。
        let mut ep = Shot::new(&theme, size, snap.clone(), &root, &mut books);
        ep.focus = [8350.0, 0.0];
        ep.read.open_book(&snap, id(6));
        ep.settle(None);
        ep.shoot(&mut s, &format!("{tag}-epub-scroll"));

        let (ep_layer, ep_size) = ep.read.epub_layer(id(6), 0).expect("EPUB 第 1 页文字层");
        let (sel_start, sel_end) = find_span(ep_layer, "先记录真实的想法").expect("EPUB 第 1 页选字");
        let (ea, eb) = (ep.char_at_page(ep_layer, ep_size, sel_start, 0.25), ep.char_at_page(ep_layer, ep_size, sel_end, 0.75));
        ep.input(Input { pointer: Some(ea), pressed: true, down: true, ..Input::default() });
        ep.input(Input { pointer: Some(eb), down: true, ..Input::default() });
        ep.input(Input { pointer: Some(eb), released: true, ..Input::default() });
        ep.settle(Some(eb));
        ep.shoot(&mut s, &format!("{tag}-epub-sel"));
        ep.cross_drop(&mut s, &tag, ea, true);
        ep.nav.notice = Default::default();
        ep.settle(None);

        if let Some(r) = ep.read.reading_mut() {
            r.paged = true;
        }
        ep.input(Input { keys: vec![kb_ui::Key::ArrowRight], ..Input::default() });
        ep.settle(None);
        ep.shoot(&mut s, &format!("{tag}-epub-paged"));

        picker(&theme, size, &mut s);
    }
    // 夜读（全暗暖炭纸护眼模式）下的 EPUB 阅读分屏效果。
    let night: Theme = c.files.with_style("night").load().expect("夜读主题有错");
    let mut ep_night = Shot::new(&night, (1280, 800, 1.0), snap.clone(), &root, &mut books);
    ep_night.focus = [8350.0, 0.0];
    ep_night.read.open_book(&snap, id(6));
    ep_night.settle(None);
    ep_night.shoot(&mut s, "1280x800-epub-night");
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
    for (name, shown) in [("demo-empty", None), ("demo-board", Some(board)), ("demo-full", Some(board))] {
        let mut p = crate::float_window::FloatWindows::default();
        // 放大的窗不盖工具条和最小化小条：再开一张卡、最小化它，窗放大，同帧画出工具条。
        let full = name == "demo-full";
        p.open_demo(shown);
        if full {
            p.open_card(id(0), None);
            p.shot_full_and_strip();
        }
        let (mut state, input) = (UiState::default(), Input::default());
        let sk = crate::sketch::Sketcher::default();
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
                layer: crate::layers::FLOAT,
                sk: &sk,
                mentions: None,
                window: None,
            };
            p.frame(&mut ui, &cx);
            if full {
                crate::toolbar::Toolbar::default().frame(&mut ui, &crate::toolbar::In { theme, area, d, sk: &sk, rise: 0.0, dragging: false });
            }
            list = Some(ui.finish().list);
        }
        s.save(&format!("{tag}-{name}"), &list.expect("画了一帧"), [size.0, size.1]);
    }
}

/// 六本 PDF + 一本 3 章中文 EPUB（「认知与设计」），第一本 PDF 带两张摘录、EPUB 带一条 CFI 摘录摆在各自读书白板上。
fn fake(layer: &kb_reader::TextLayer) -> Snapshot {
    let mut snap = Snapshot::default();
    let node = |n: u64, title: &str, body: String, status| Node { id: id(n), kind: "note".into(), status, title: title.into(), body, aliases: vec![] };
    for (k, t) in TITLES.iter().enumerate() {
        let link = if k == 5 { "../files/nocover.epub".to_string() } else { format!("../files/book{k}.pdf") };
        snap.nodes.insert(id(k as u64), node(k as u64, t, format!("[{t}]({link})\n"), Status::Confirmed));
    }
    snap.nodes.insert(id(6), node(6, "认知与设计", "[认知与设计](../files/sample.epub)\n".into(), Status::Confirmed));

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

    let ep_region = id(31);
    snap.regions.insert(ep_region, Region { id: ep_region, name: "认知与设计".into(), bounds: [8000.0, 0.0, 12000.0, 3000.0], style: Some("tint = \"violet\"".into()), page: None });
    snap.nodes.insert(id(19), node(19, "认知与设计", "> 知识不是线性的清单，而是\u{201C}可生长的空间网络\u{201D}\n".into(), Status::Draft));
    snap.relations.push(Relation::new(id(19), id(6), RelationKind::Semantic(excerpt::RELATION.into())));
    let ep_at = Excerpt {
        page: None,
        cfi: Some("epubcfi(/6/2!/4/4)".into()),
        turn: None,
        rects: Vec::new(),
        quote: "知识不是线性的清单，而是\u{201C}可生长的空间网络\u{201D}".into(),
        at: "2026-12-14".into(),
        color: Some("sun".into()),
    };
    snap.props.insert(id(19), vec![(excerpt::KEY.into(), ep_at.raw())]);
    snap.instances.push(Instance { id: id(59), node: id(19), region: ep_region, parent: None, pos: [8350.0, 0.0], size: None, style: None, pad: None, z: None });

    snap.instances.sort_by_key(|i| i.id);
    snap
}

fn find_span(layer: &kb_reader::TextLayer, query: &str) -> Option<(usize, usize)> {
    let q: Vec<char> = query.chars().collect();
    let compact: Vec<(char, usize)> = layer.chars.iter().enumerate().filter(|(_, c)| c.ch != '\r' && c.ch != '\n').map(|(i, c)| (c.ch, i)).collect();
    let pos = compact.windows(q.len()).position(|w| w.iter().zip(&q).all(|((hc, _), qc)| hc == qc))?;
    Some((compact[pos].1, compact[pos + q.len() - 1].1))
}

/// 50 本书（两行以上），含在读 / 已读状态和「经济」「设计」分类，用于验证多行书架、筛选条与真封面。
fn fake_rows() -> Snapshot {
    let mut snap = Snapshot::default();
    for k in 0..ROW_BOOKS {
        let nid = id(100 + k as u64);
        let base = ROW_TITLES[k % ROW_TITLES.len()];
        let title = if k < ROW_TITLES.len() { base.to_string() } else { format!("{base} {}", k / ROW_TITLES.len() + 1) };
        let file_ref = match k % 4 {
            1 => "../files/sample.epub".to_string(),
            2 => "../files/nocover.epub".to_string(),
            3 => "../files/warm.epub".to_string(),
            _ => format!("../files/row{k}.pdf"),
        };
        snap.nodes.insert(nid, Node { id: nid, kind: "note".into(), status: Status::Confirmed, title: title.clone(), body: format!("[{title}]({file_ref})\n"), aliases: vec![] });
        let status = if k % 3 == 1 { "finished" } else { "reading" };
        let mut props = vec![("book_status".into(), status.into())];
        if k % 3 == 0 {
            props.push(("book_category".into(), "经济".into()));
        } else if k % 3 == 1 {
            props.push(("book_category".into(), "设计".into()));
        }
        snap.props.insert(nid, props);
    }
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
    focus: [f64; 2],
}

impl<'a> Shot<'a> {
    fn new(theme: &'a Theme, size: (u32, u32, f64), snap: Arc<Snapshot>, root: &'a Path, books: &mut Books) -> Self {
        let mut read = ReadPage::new(books.reading(|| {}));
        read.show();
        let mut nav = Nav::new();
        nav.mark(Opens::Read);
        Shot { theme, size, ui: UiState::default(), nav, read, snap, root, now: 0.0, focus: [150.0, 0.0] }
    }

    fn win(&self) -> ([f32; 2], f32) {
        ([self.size.0 as f32, self.size.1 as f32], self.size.2 as f32)
    }

    /// 书架上指定书的中点（使用书架实际排版矩形，兼容混合 PDF / EPUB 书架）。
    fn book_center(&self, book: Id) -> [f32; 2] {
        let rc = self.read.shelf_book_rect(book).expect("书在书架上有矩形");
        [(rc[0] + rc[2]) / 2.0, (rc[1] + rc[3]) / 2.0]
    }

    /// 第一页上第 i 个字的屏幕位置（at = 字宽里的比例）：一半、缩放 1、没滚动。
    fn char_at(&self, layer: &kb_reader::TextLayer, size: [f32; 2], i: usize, at: f32) -> [f32; 2] {
        self.char_at_page(layer, size, i, at)
    }

    fn char_at_page(&self, layer: &kb_reader::TextLayer, size: [f32; 2], i: usize, at: f32) -> [f32; 2] {
        let (win, d) = self.win();
        let r = &self.theme.ui.read;
        let area = read_page::column(r, win, false);
        let is_wide = (area[2] - area[0]) >= win[0] * r.wide;
        let rc = read_page::pages(r, area, &[size], is_wide, d)[0];
        let c = layer.chars[i].rect;
        read_page::to_screen(rc, size, [c[0] + c[2] * at, c[1] + c[3] / 2.0])
    }

    /// 一帧：读书白板（一半时右边露出来）+ 阅读那一层。
    fn input(&mut self, input: Input) -> (DrawList, bool) {
        let theme = self.theme;
        let (win, d) = self.win();
        // 白板：镜头对着当前书的摘录卡片，挪到右半边中间（同 BoardPage::show_beside）。
        let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr: self.size.2, size: [win[0] as f64, win[1] as f64] };
        view.center_on(self.focus);
        view.pan[0] += view.size[0] * f64::from(theme.ui.read.split) / 2.0;
        let mut stage = Shooter::stage(view);
        let board = stage.draw(&self.snap, theme, &plain(None), self.now).list;
        let zen = self.read.zen();
        let pass = Pass { theme, input: &input, dpr: d, now: self.now, reduced: false, win, search: None, zen, peek: false };
        let f = PageIn { area: layers::board_area(theme, None, win, d), now: self.now, root: Some(self.root), ..crate::shots::page_in(theme, &self.snap, &input, self.size) };
        self.nav.zones = crate::cross_drop::Zones {
            source: self.read.drag_source(&input, theme, d),
            beside: self.read.half().then_some([win[0] * theme.ui.read.split + theme.ui.read.edge_slop * d, layers::nav_strip(theme, win, d)[3], win[0], win[1]]),
            chat: Some(layers::chat_fab(theme, win, d)),
            ..Default::default()
        };
        self.read.hide_header(layers::zen_nav(&pass, &self.nav));
        let read = &mut self.read;
        let mut busy = false;
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| busy = ui.layer(read.layer(), |ui| read.frame(ui, &f)));
        busy |= read.pending();
        self.read.handle(&out.events, &f);
        for effect in self.read.take() {
            if let crate::overlays::Effect::Saved(receipt) = effect { self.nav.notice.saved(receipt); }
        }
        self.now += 1.0 / 60.0;
        let mut list = if zen { board } else { DrawList { background: board.background, items: Vec::new() } };
        list.items.extend(out.list.items);
        (list, busy || out.animating)
    }

    /// 使用真正的按下、二次拖动和松手，检查选区、导航落点和静止后的回执。
    fn cross_drop(&mut self, s: &mut Shooter, tag: &str, from: [f32; 2], epub: bool) {
        use crate::cross_drop::{Source, Target};
        let (win, _) = self.win();
        let right = [win[0] * 0.76, win[1] * 0.72];
        let hold = |p| Input { pointer: Some(p), down: true, ..Input::default() };
        let selected = self.read.quote().expect("应有文字选区");
        self.input(Input { pressed: true, ..hold(from) });
        self.input(hold(right));
        assert_eq!(self.nav.zones.source, Some(Source::Excerpt), "{tag} 二次拖动选区 {epub:?}");
        assert!(self.read.cancel_carry());
        self.input(Input { pointer: Some(right), released: true, ..Input::default() });
        assert!(self.read.take_drop().is_none());
        assert_eq!(self.read.quote().as_deref(), Some(selected.as_str()));
        self.input(Input { pressed: true, ..hold(from) });
        self.input(hold(right));
        self.input(hold(right));
        let landing = if epub { right } else { kb_ui::geom::centre(self.nav.rect_of(Opens::Cards).expect("拖动时导航可见")) };
        let kind = if epub { "epub-place" } else { "drop-flash" };
        for _ in 0..20 { self.input(hold(landing)); }
        let (list, _) = self.input(hold(landing));
        s.save(&format!("{tag}-{kind}"), &list, [self.size.0, self.size.1]);
        self.input(Input { pointer: Some(landing), released: true, ..Input::default() });
        let (source, p) = self.read.take_drop().expect("松手能接住选区");
        let action = crate::cross_drop::target(&self.nav, source, p).unwrap();
        assert_eq!(action, if epub { Target::Place } else { Target::Flash });
        let at = epub.then(|| serde_json::json!({ "region": "main", "pos": [0, 0] }));
        self.read.drop_excerpt(&self.snap, action, at);
        let tag_id = self.read.take().into_iter().find_map(|e| match e {
            crate::overlays::Effect::Send(crate::ops::Request::Act("excerpt", args, id)) => {
                assert_eq!(args["flashcard"].as_bool().unwrap_or(false), !epub);
                assert_eq!(args["cfi"].is_string(), epub);
                assert_eq!(args["pos"].is_array(), epub);
                assert!(!args["text"].as_str().unwrap_or_default().is_empty());
                Some(id)
            }
            _ => None,
        }).expect("拖放提交了一次摘录");
        self.read.reply("excerpt", &serde_json::json!({ "id": id(2), "instance": id(22), "op": "demo" }), tag_id);
        assert!(self.read.take_placed(&self.snap).is_none(), "手放的卡不抢镜头");
        self.settle(None);
        self.shoot(s, &format!("{tag}-{kind}-saved"));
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
        self.shoot_at(s, name, None);
    }

    fn shoot_at(&mut self, s: &mut Shooter, name: &str, pointer: Option<[f32; 2]>) {
        let (list, _) = self.input(Input { pointer, ..Input::default() });
        s.save(name, &list, [self.size.0, self.size.1]);
    }
}
