//! 闪卡首页的离屏截图（`kb-app --fake --shots cards <目录>`，ui-redesign.md「闪卡规矩」，对照样张 `?s=cards&v=j`）：
//! 假卡包（四个卡包 + 收集盒）和假卡直接装进页面（截图没有命令线程）；首页静止、悬停一包（右栏换成它）、进一包的网格，两种窗口。
//! 每帧和窗口里同一条路：layers::run 一帧里聊天面板 + 闪卡页那一层 + 导航 → 合成（白板被闪卡页盖住，不画）。

use std::collections::HashMap;

use kb_domain::{Id, recall::State};
use kb_theme::Theme;
use kb_ui::{Input, UiState};

use crate::{
    chat::ChatPane,
    layers::{self, Pass},
    page::{Nav, Opens},
    recall_page::{Card, Deck, DeckKey, Decks, In, Recall},
    shots::{Env, SIZES, Shooter},
};

/// 截图里的"现在"（Unix 秒）：到期按它算。
const NOW: i64 = 1_790_000_000;
const DAY: i64 = 86_400;

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let mut sh = Shot::new(&theme, size);
        sh.shoot(&mut s, &format!("{tag}-home"), None);
        // 悬停第三个文件夹（日语）：它抬起、右栏换成它的卡。
        let p = sh.folder_center(2);
        sh.settle(p);
        sh.shoot(&mut s, &format!("{tag}-hover"), p);
        sh.recall.enter(Some(id(2)));
        sh.shoot(&mut s, &format!("{tag}-deck"), None);
    }
}

/// 闪卡页的离屏一帧（study_shots.rs 也用它画复习页）。
pub(crate) struct Shot<'a> {
    theme: &'a Theme,
    size: (u32, u32, f64),
    ui: UiState,
    nav: Nav,
    pane: ChatPane,
    pub(crate) recall: Recall,
    now: f64,
}

impl<'a> Shot<'a> {
    pub(crate) fn new(theme: &'a Theme, size: (u32, u32, f64)) -> Self {
        let mut nav = Nav::new();
        nav.current = nav.rows.iter().position(|r| matches!(r.opens, Opens::Cards)).expect("页面表里有闪卡");
        let (decks, cards) = fake();
        let mut recall = Recall::default();
        recall.fill(decks, cards, 0);
        recall.show();
        Shot { theme, size, ui: UiState::default(), nav, pane: ChatPane::default(), recall, now: 0.0 }
    }

    /// 首页第 i 个文件夹的中心（指针放这里就是悬停它）。
    fn folder_center(&self, i: usize) -> Option<[f32; 2]> {
        let (w, h, dpr) = self.size;
        let area = layers::board_area(self.theme, false, [w as f32, h as f32], dpr as f32);
        let decks = self.recall.decks.top().count();
        let r = crate::recall_page::folder_rects(self.theme, area, dpr as f32, decks).get(i).copied()?;
        Some([(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0])
    }

    /// 画一帧（窗口里同一条路）；复习页开着时同窗口一样沉浸：导航、聊天退下。
    pub(crate) fn frame(&mut self, input: &Input) -> (kb_scene::DrawList, bool) {
        let pointer = input.pointer;
        let theme = self.theme;
        let (w, h, dpr) = self.size;
        let win = [w as f32, h as f32];
        let d = dpr as f32;
        let zen = self.recall.studying();
        let pass = Pass { theme, input, dpr: d, now: self.now, reduced: false, win, search: None, zen };
        let f = In { theme, area: layers::board_area(theme, false, win, d), win, input, pointer, dpr: d, now: self.now, unix: NOW, rev: 0 };
        let (pane, recall) = (&mut self.pane, &mut self.recall);
        let mut busy = false;
        let snap = std::sync::Arc::new(kb_domain::Snapshot::default());
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            if !zen {
                ui.layer(layers::CHAT, |ui| pane.frame(ui, &snap, theme, win, d, &[]));
            }
            busy = ui.layer(layers::RECALL, |ui| recall.frame(ui, &f));
        });
        self.recall.handle(&out.events);
        self.recall.take_requests();
        self.now += 1.0 / 60.0;
        (out.list, busy || out.animating)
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

/// 假数据：四个卡包（同样张的读书、设计心理学、日语、写作）+ 收集盒，每包几张卡。
fn fake() -> (Decks, HashMap<(DeckKey, usize), Vec<Card>>) {
    let deck = |n: u64, title: &str, color: &str, [total, due, new, learning, remembered]: [usize; 5]| Deck {
        key: (n > 0).then(|| id(n)),
        title: title.into(),
        color: color.into(),
        parent: None,
        total,
        due,
        new,
        learning,
        remembered,
        suggested: 0,
    };
    let list = vec![
        deck(1, "读书", "violet", [14, 7, 2, 8, 4]),
        deck(2, "设计心理学", "sky", [9, 8, 1, 6, 2]),
        deck(3, "日语", "coral", [18, 8, 4, 10, 4]),
        deck(4, "写作", "lime", [4, 1, 0, 1, 3]),
        deck(0, "收集盒", "sun", [3, 0, 3, 0, 0]),
    ];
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
        cards.insert((k.key, 0), made);
    }
    (Decks { list, due_total: 24 }, cards)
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
