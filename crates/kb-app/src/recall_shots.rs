//! 闪卡首页的离屏截图（`kb-app --fake --shots cards <目录>`，ui-redesign.md「闪卡规矩」，对照样张 `?s=cards&v=j`）：
//! 假卡包（四个卡包，日语下面套了五层子卡包，+ 收集盒）和假卡直接装进页面（截图没有命令线程）；首页静止、悬停一包（右栏换成它）、
//! 进一包的网格（带子卡包那一排）、点开「＋」「⋯」菜单、右键一张卡、没有子卡包的包、「未分类」的「⋯」、子卡包里、最深一层和从那里开始复习、
//! 子卡包和单张卡的「移到…」弹层（含搜索）、一层嵌套都没有时和卡包很多时的弹层、搜索命中子卡包，两种窗口。
//! 每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 闪卡页那一层 + 导航 → 合成（白板被闪卡页盖住，不画）。

use std::collections::HashMap;

use kb_domain::{Id, Node, Snapshot, Status, deck, prop, recall::State};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    chat::ChatPane,
    layers,
    page::{Nav, Opens},
    overlays::{Effect, Overlay, PageIn},
    search::Search,
    recall_page::{Card, Deck, DeckKey, DeckList, Moving, Recall, Within},
    shots::{Rig, Env, SIZES, Shooter},
};

/// 截图里的"现在"（Unix 秒）：到期按它算。
const NOW: i64 = 1_790_000_000;
const DAY: i64 = 86_400;

/// 基准：闪卡页进一个两千张卡的包（卡片网格）来回滚 `PAN_FRAMES` 帧，每帧交一份清单。
pub(crate) fn pan(theme: &Theme, size: (u32, u32, f64), sink: &mut dyn FnMut(kb_scene::DrawList)) {
    let (mut decks, _) = fake();
    decks.list[0].total = 2000;
    let big: Vec<Card> = (0..2000)
        .map(|i| Card { node: id(1000 + i as u64), card: format!("big-{i}"), question: format!("第 {i} 张的问题"), deck: decks.list[0].key, state: State::Learning, due: Some(NOW - DAY) })
        .collect();
    let mut sh = Shot::new(theme, size);
    sh.recall.fill(decks.clone(), [((decks.list[0].key, 0, Within::All), big)].into(), 0);
    sh.recall.enter(decks.list[0].key);
    for k in 0..crate::shots::PAN_FRAMES {
        sink(sh.frame(&crate::shots::pan_wheel(size, k)).0);
    }
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    for size in SIZES.into_iter().chain([(800, 560, 1.0)]) {
        let tag = crate::shots::tag(size);
        let mut sh = Shot::new(&theme, size);
        sh.shoot(&mut s, &format!("{tag}-home"), None);
        if let Some(card) = sh.recall.first_preview {
            let from = kb_ui::geom::centre(card);
            let to = kb_ui::geom::centre(sh.cover.nav.rect_of(Opens::Page(crate::page::BOARD)).expect("白板入口"));
            sh.settle(Some(from));
            sh.frame(&Input { pointer: Some(from), pressed: true, down: true, ..Input::default() });
            let held = Input { pointer: Some(to), down: true, ..Input::default() };
            sh.shoot_after(&mut s, &format!("{tag}-drop-board"), &held, 30);
            assert!(sh.recall.carrying(), "拖到顶部时仍拿着闪卡");
            sh.frame(&Input { pointer: Some(to), released: true, ..Input::default() });
            assert!(!sh.recall.carrying());
            sh.settle(None);
        }
        // 首页右上 ＋ 的菜单（盖在右栏顶部的按钮上面，点菜单项不能点穿）。
        sh.click_header(0);
        sh.shoot(&mut s, &format!("{tag}-home-plus"), None);
        sh.recall.back();
        sh.settle(None);
        // 右栏的 AI 草稿：在同一栏里看问题、答案，返回后继续按卡包预览。
        let chip = sh.recall.suggest_chip_center();
        sh.settle(chip);
        sh.frame(&Input { pointer: chip, pressed: true, down: true, ..Input::default() });
        sh.frame(&Input { pointer: chip, released: true, ..Input::default() });
        sh.shoot(&mut s, &format!("{tag}-drafts"), None);
        sh.recall.back();
        sh.settle(None);
        if size.0 == 800 { continue; }
        // 悬停第二个文件夹（日语）：它抬起、右栏换成它的卡。
        let p = sh.folder_center(1);
        sh.settle(p);
        sh.shoot(&mut s, &format!("{tag}-hover"), p);
        // 把第三个文件夹（写作）拖到日语上：跟手的那份和能放进去的高亮。
        let (from, to) = (sh.folder_center(2), sh.folder_center(1));
        sh.settle(None);
        sh.frame(&Input { pointer: from, pressed: true, down: true, ..Input::default() });
        let held = Input { pointer: to.map(|p| [p[0] + 40.0, p[1] + 30.0]), down: true, ..Input::default() };
        sh.shoot_after(&mut s, &format!("{tag}-drag"), &held, 60);
        // 松手要发出来，不然界面库当主键还按着，后面第一下点击会被吞掉。
        sh.frame(&Input { released: true, ..Input::default() });
        sh.recall.enter(Some(id(3)));
        sh.shoot(&mut s, &format!("{tag}-deck"), None);
        for (i, name) in ["add", "more"].into_iter().enumerate() {
            sh.settle(None);
            sh.click_header(i);
            sh.shoot(&mut s, &format!("{tag}-deck-{name}"), None);
            sh.recall.back();
        }
        // 右键网格第一张卡（顶行和子卡包那一排下面）。
        let (w, h, dpr) = sh.size;
        let area = layers::board_area(&theme, Some(layers::chat_open(&theme)), [w as f32, h as f32], dpr as f32);
        let card = Some([area[0] + 150.0 * dpr as f32, area[1] + 220.0 * dpr as f32]);
        sh.settle(card);
        sh.frame(&Input { pointer: card, context: true, ..Input::default() });
        sh.shoot(&mut s, &format!("{tag}-deck-card-menu"), card);
        sh.recall.back();
        sh.recall.enter(Some(id(1)));
        sh.shoot(&mut s, &format!("{tag}-nosubs"), None);
        sh.recall.enter(None);
        sh.settle(None);
        sh.click_header(1);
        sh.shoot(&mut s, &format!("{tag}-inbox-more"), None);
        sh.recall.back();
        sh.recall.enter(Some(id(6)));
        sh.shoot(&mut s, &format!("{tag}-subdeck"), None);
        sh.recall.ask_move(Moving::Deck(id(6)));
        sh.shoot(&mut s, &format!("{tag}-move"), None);
        sh.recall.back();
        sh.recall.ask_move(Moving::Card(id(100), Some(id(6))));
        sh.shoot(&mut s, &format!("{tag}-card-move"), None);
        sh.recall.back();
        sh.recall.ask_move(Moving::Card(id(100), None));
        sh.shoot(&mut s, &format!("{tag}-card-move-top"), None);
        sh.recall.search_move("语");
        sh.shoot(&mut s, &format!("{tag}-move-search"), None);
        sh.recall.back();
        // 最深一层：它自己下面没有子卡包；「＋」里照样能再建。
        sh.recall.enter(Some(id(10)));
        sh.shoot(&mut s, &format!("{tag}-deepest"), None);
        sh.click_header(0);
        sh.shoot(&mut s, &format!("{tag}-deepest-add"), None);
        sh.recall.back();
        sh.recall.ask_move(Moving::Card(id(100), Some(id(10))));
        sh.shoot(&mut s, &format!("{tag}-deep-card-move"), None);
        sh.recall.back();
        sh.recall.study(Some(Some(id(10))));
        sh.shoot(&mut s, &format!("{tag}-deep-study"), None);
        sh.recall.leave_study();
        // 一层嵌套都没有（不要左栏）、和很多卡包（右边要滚动）。
        for (name, count) in [("flat", 3), ("many", 30)] {
            let mut sh = Shot::with(&theme, size, plain(count));
            sh.recall.ask_move(Moving::Deck(id(1)));
            sh.shoot(&mut s, &format!("{tag}-{name}-move"), None);
            sh.recall.back();
            sh.recall.ask_move(Moving::Card(id(100), Some(id(2))));
            sh.shoot(&mut s, &format!("{tag}-{name}-card-move"), None);
        }
        let mut sh = Shot::new(&theme, size);
        let mut search = Search::default();
        search.show(true);
        search.query = "n3".into();
        search.search_flashcards(search.query.clone(), &sh.snap, &theme);
        sh.cover.search = Some(search);
        sh.shoot(&mut s, &format!("{tag}-search"), None);
    }
}

/// 闪卡页的离屏一帧（study_shots.rs 也用它画复习页）。
pub(crate) struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    cover: Rig,
    pub(crate) recall: Recall,
    now: f64,
    /// 和假数据一致的卡包笔记和几张卡：「移到…」和搜索读它。
    snap: std::sync::Arc<Snapshot>,
    /// 复习时开的小窗（相关的卡、在白板上看）：和窗口一样盖在页上。
    floats: crate::float_window::FloatWindows,
}

impl<'a> Shot<'a> {
    pub(crate) fn new(theme: &'a Theme, size: (u32, u32, f64)) -> Self {
        Self::with(theme, size, fake())
    }

    fn with(theme: &'a Theme, size: (u32, u32, f64), (decks, cards): Fake) -> Self {
        let mut nav = Nav::new();
        nav.mark(Opens::Cards);
        let mut recall = Recall::default();
        let snap = std::sync::Arc::new(snapshot(&decks));
        recall.fill(decks, cards, 0);
        recall.show();
        Shot { theme, size, cover: Rig::new(nav, ChatPane::startup()), recall, now: 0.0, snap, floats: Default::default() }
    }

    /// 改假快照（复习页要卡、关系和白板上的实例）。
    pub(crate) fn edit_snap(&mut self, f: impl FnOnce(&mut Snapshot)) {
        f(std::sync::Arc::make_mut(&mut self.snap));
    }

    /// 首页第 i 个文件夹的中心（指针放这里就是悬停它）。
    fn folder_center(&self, i: usize) -> Option<[f32; 2]> {
        let (w, h, dpr) = self.size;
        let area = layers::board_area(self.theme, None, [w as f32, h as f32], dpr as f32);
        let decks = self.recall.decks.top().count();
        let r = crate::recall_page::folder_rects(self.theme, area, dpr as f32, decks).get(i).copied()?;
        Some([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0])
    }

    /// 在卡包顶行的钮上点一下（0 = ＋，1 = ⋯）。
    fn click_header(&mut self, i: usize) {
        let r = self.recall.header_buttons()[i];
        let pointer = Some([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
        self.frame(&Input { pointer, pressed: true, down: true, ..Input::default() });
        self.frame(&Input { pointer, released: true, ..Input::default() });
    }

    /// 画一帧（窗口里同一条路）；复习页开着时同窗口一样沉浸：导航、聊天退下。
    pub(crate) fn frame(&mut self, input: &Input) -> (kb_scene::DrawList, bool) {
        let zen = self.recall.studying();
        let area = layers::board_area(self.theme, None, [self.size.0 as f32, self.size.1 as f32], self.size.2 as f32);
        let f = PageIn { area, now: self.now, unix: NOW, floats: self.floats.has_any(), ..crate::shots::page_in(self.theme, &self.snap, input, self.size) };
        let (recall, floats) = (&mut self.recall, &mut self.floats);
        let win = [self.size.0 as f32, self.size.1 as f32];
        let sk = crate::sketch::Sketcher::default();
        let float_in = crate::float_window::In {
            theme: self.theme,
            snap: &self.snap,
            area: [0.0, 0.0, win[0], win[1]],
            win,
            input,
            root: None,
            dpr: self.size.2 as f32,
            now: self.now,
            reduced: true,
            target: kb_ai::Target::Main,
            space_cfg: crate::vault::default_space(),
            main_board: "main",
            sounds: kb_scene::skins::Sounds::default(),
            layer: crate::layers::FLOAT,
            sk: &sk,
            mentions: None,
            window: None,
        };
        let mut float_busy = false;
        self.cover.nav.zones.source = recall.carrying().then_some(crate::cross_drop::Source::Flash);
        let (out, busy) = self.cover.frame(&f, zen, |ui| {
            let busy = recall.frame(ui, &f);
            float_busy = floats.frame(ui, &float_in);
            busy
        });
        self.recall.handle(&out.events, &f);
        for e in self.recall.take() {
            if let Effect::Peek(what) = e {
                self.floats.peek(&self.snap, what);
            }
        }
        self.now += 1.0 / 60.0;
        (out.list, busy || float_busy || out.animating)
    }

    /// 画到过渡走完（悬停抬起）。
    fn step(&mut self, pointer: Option<[f32; 2]>) -> (kb_scene::DrawList, bool) {
        self.frame(&Input { pointer, ..Input::default() })
    }

    pub(crate) fn settle(&mut self, pointer: Option<[f32; 2]>) {
        for _ in 0..240 {
            if !self.step(pointer).1 {
                break;
            }
        }
    }

    pub(crate) fn shoot(&mut self, s: &mut Shooter, name: &str, pointer: Option<[f32; 2]>) {
        self.settle(pointer);
        let (list, _) = self.step(pointer);
        s.save(name, &list, [self.size.0, self.size.1]);
    }
}

fn id(n: u64) -> Id {
    Id(0x5eed_0000 + n as u128)
}

fn snapshot(decks: &DeckList) -> Snapshot {
    let mut snap = Snapshot::default();
    let mut add = |id: Id, kind: &str, title: &str, body: &str, props: Vec<(&str, String)>| {
        let node = Node { id, kind: kind.into(), status: Status::Confirmed, title: title.into(), body: body.into(), aliases: vec![] };
        snap.nodes.insert(id, node);
        snap.props.insert(id, props.into_iter().map(|(k, v)| (k.to_string(), v)).collect());
    };
    let under = |p: Option<Id>| p.map(|p| (deck::DECK, prop::text_raw(&p.to_string())));
    for d in &decks.list {
        if let Some(key) = d.key {
            add(key, deck::KIND, &d.title, "", under(d.parent).into_iter().collect());
        }
    }
    for (n, question, answer) in [(200, "N3：〜ばかりだ 怎么用", "只朝一个方向变化"), (201, "N3：〜わけではない", "并不是说")] {
        let props = [(deck::MARK, deck::Mark::Card.raw())].into_iter().chain(under(Some(id(6)))).collect();
        add(id(n), "note", question, answer, props);
    }
    // AI 出的待收卡：和假数据里未分类的 suggested 数一致。
    for (n, question, answer) in [
        (210, "〜ずに 和 〜ないで 有何区别？", "前者偏书面，后者在口语中更常见。"),
        (211, "地方政府的债务从哪来？", "包括地方政府债券等融资渠道。"),
        (212, "什么是意符？", "提示人们如何操作的可感知线索。"),
    ] {
        add(id(n), "note", question, answer, vec![(deck::MARK, deck::Mark::Suggested.raw())]);
    }
    snap
}

type Fake = (DeckList, HashMap<(DeckKey, usize, Within), Vec<Card>>);

/// count 个并排的卡包，谁也不套谁。
fn plain(count: u64) -> Fake {
    let colors = ["violet", "sky", "coral", "lime", "teal"];
    let mut list: Vec<Deck> = (1..=count)
        .map(|n| Deck { key: Some(id(n)), title: format!("卡包 {n}"), color: colors[n as usize % colors.len()].into(), cover: None, parent: None, total: 4, due: 0, new: 1, remembered: 1, suggested: 0 })
        .collect();
    list.push(Deck { key: None, title: "未分类".into(), color: "sun".into(), cover: None, parent: None, total: 0, due: 0, new: 0, remembered: 0, suggested: 0 });
    (DeckList { list, due_total: 0, new_total: 0 }, HashMap::new())
}

/// 假数据：四个卡包（同样张的读书、设计心理学、日语、写作）+ 收集盒，每包几张卡。
fn fake() -> Fake {
    let deck = |n: u64, title: &str, color: &str, [total, due, new, remembered]: [usize; 4]| Deck {
        key: (n > 0).then(|| id(n)),
        title: title.into(),
        color: color.into(),
        cover: None,
        parent: None,
        total,
        due,
        new,
        remembered,
        suggested: 0,
    };
    let mut list = vec![
        deck(1, "读书", "violet", [14, 0, 2, 4]),
        deck(2, "设计心理学", "sky", [9, 8, 1, 2]),
        deck(3, "日语", "coral", [18, 8, 4, 4]),
        deck(4, "写作", "lime", [4, 1, 0, 3]),
        deck(0, "未分类", "sun", [3, 0, 3, 0]),
    ];
    // 三张 AI 出的待收卡（snapshot() 里有对应的笔记）。
    if let Some(inbox) = list.iter_mut().find(|d| d.key.is_none()) {
        inbox.suggested = 3;
    }
    let questions: [&[&str]; 5] = [
        &["收件箱", "日语助词"],
        &["土地财政是发动机", "金融与债务", "城投公司", "转移支付", "地方债", "置身事内"],
        &["示能", "反馈", "映射", "意符", "概念模型", "下面哪些是意符？", "约束"],
        &["は と が", "て形", "敬语三类", "〜ている", "授受动词", "意志形"],
        &["开头：从一张旧车票写起", "删掉副词", "一段一个意思"],
    ];
    let mut cards = HashMap::new();
    for (k, qs) in list.iter().zip(questions.iter().skip(1).chain([&questions[0]])) {
        let made: Vec<Card> = qs
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let (state, due) = match i % 4 {
                    0 | 1 if i < k.due => (State::Learning, Some(NOW - DAY)),
                    2 => (State::New, None),
                    3 => (State::Remembered, Some(NOW + 9 * DAY)),
                    _ => (State::Learning, Some(NOW + 2 * DAY)),
                };
                Card { node: id(100 + i as u64), card: format!("{}-{i}", k.title), question: (*q).into(), deck: k.key, state, due }
            })
            .collect();
        cards.insert((k.key, 0, Within::All), made);
    }
    // 日语下面两个子卡包（颜色跟上层）。
    for sub in [deck(6, "N3 语法", "coral", [7, 3, 1, 2]), deck(7, "单词", "coral", [5, 0, 2, 1])] {
        list.push(Deck { parent: Some(id(3)), ..sub });
    }
    // N3 语法下面再往下套三层。
    for (n, title, parent) in [(8, "语法点辨析", 6), (9, "容易混的表达", 8), (10, "に开头的那几个", 9)] {
        let sub = deck(n, title, "coral", [2, 0, 1, 0]);
        list.push(Deck { parent: Some(id(parent)), ..sub });
    }
    let inside: Vec<Card> = cards[&(Some(id(3)), 0, Within::All)].iter().take(4).map(|c| Card { deck: Some(id(6)), ..c.clone() }).collect();
    cards.insert((Some(id(6)), 0, Within::All), inside);
    (DeckList { list, due_total: 17, new_total: 13 }, cards)
}

impl Shot<'_> {
    /// 往前走 n 帧（每帧 1/60 秒）不等停下，存这一帧：翻面、撕纸的半路。
    pub(crate) fn shoot_after(&mut self, s: &mut Shooter, name: &str, input: &Input, n: usize) {
        for _ in 0..n {
            self.frame(input);
        }
        let (list, _) = self.frame(input);
        s.save(name, &list, [self.size.0, self.size.1]);
    }

    /// 截图的动画时钟（秒）：判完、揭开的时刻按它记。
    pub(crate) fn now(&self) -> f64 {
        self.now
    }

    /// 窗口大小（物理像素）。
    pub(crate) fn win(&self) -> [f32; 2] {
        [self.size.0 as f32, self.size.1 as f32]
    }
}
