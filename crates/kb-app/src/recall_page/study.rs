//! 闪卡复习页（restyle-v3.md P12c，ui-redesign.md「闪卡规矩」复习那几行）：沉浸（导航、聊天退下，同编辑页外壳），左上返回 + 路径、右上进度点，
//! 中间一张卡、两边 ‹ ›、下面三颗评分钮、右下已做堆；全评完是结束页（三堆 + 张数 / 分钟 + "完成"）。
//! 这个文件只管规矩：队列、揭开、判对错、评分、换卡、拖卡、飞走的阶段；摆放在 study_place.rs，卡的画法在 study_card.rs，结束页和点、堆在 study_end.rs。
//! 分数只来自用户本人：自评（钮、键、拖）或选择 / 填空判完的对错，经 `review` 命令（design/recall.md「命令」）。保存成功后更新进度，改评原地重算。

use std::collections::HashMap;

use kb_motion::Motion;
use kb_domain::{Id, Snapshot};
use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Input, Ui, geom::contains};
use serde_json::Value;

use super::{
    DeckKey,
    study_card::{self, View},
    study_data::{self, Ask, Face, Kind},
    study_end,
    study_place::{self, Places, Shape},
    study_related,
};
use crate::float_window::Peek;
use crate::{layers::COVER, measure::Measure, ops::{next_tag, Request}};

/// 揭开答案的两种（设置 `[recall] reveal`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Reveal {
    /// 翻面：卡绕竖轴转到侧面时换成上问下答（默认，安静、快）。
    #[default]
    Flip,
    /// 撕封纸：答案盖着带纸纹的封纸，点一下撕开落下。
    Tear,
}

impl Reveal {
    pub fn named(s: &str) -> Self {
        if s == "tear" { Reveal::Tear } else { Reveal::Flip }
    }
}

/// 三档自评 = FSRS 的 again / hard / good（recall.md「状态和评分」）。顺序就是钮的顺序、键 1 / 2 / 3、结束页三堆。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Again,
    Hard,
    Good,
}

pub const GRADES: [(Grade, &str, &str, Icon); 3] = [(Grade::Again, "again", "忘了", Icon::Back), (Grade::Hard, "hard", "模糊", Icon::Wave), (Grade::Good, "good", "记得", Icon::Check)];

impl Grade {
    pub fn index(self) -> usize {
        GRADES.iter().position(|g| g.0 == self).unwrap_or(0)
    }
    /// 拖卡、飞走的方向：右 = 记得，左 = 忘了，上 = 模糊。
    fn dir(self) -> [f32; 2] {
        match self {
            Grade::Again => [-1.0, 0.0],
            Grade::Hard => [0.0, -1.0],
            Grade::Good => [1.0, 0.0],
        }
    }
}

/// 队列里的一张卡和用户在它上面做的事。
pub struct Item {
    pub ask: Ask,
    pub face: Option<Face>,
    pub grade: Option<Grade>,
    /// 本轮首次评分前的历史复习状态快照（改评时传给 `review` 原地重算）。
    before_state: Option<Value>,
    /// 选择题点了哪些（按 face.options 的顺序）、作答写的、填空每个空写的。
    pub picked: Vec<bool>,
    pub typed: String,
    pub blanks: Vec<String>,
    /// 揭开了（自评的卡）或判完了（选择、填空）。
    pub shown: bool,
    /// 判完的对错（自评的卡是 None）。
    pub judged: Option<bool>,
}

/// 同一时刻只提交一次评分或撤销。过期回包不能改动下一次提交。
#[derive(Clone, Copy)]
enum Pending {
    Review { tag: u64, index: usize, grade: Grade },
    Undo(u64),
}

#[derive(PartialEq)]
enum Queue {
    Loading,
    Ready,
    Failed,
}

/// 每次保存成功留一条。撤销改评要恢复前一档，撤销首次评分还要恢复原临时卡号。
struct Graded {
    index: usize,
    op: String,
    before: Option<Grade>,
    card: String,
}

/// 「相关」一行排版按的东西：变了才重排。
#[derive(Clone, Copy, PartialEq)]
struct RelatedKey {
    rev: u64,
    node: Id,
    width: u32,
    theme: u64,
    dpr: u32,
    rows: usize,
}

/// 飞走：先朝评分方向飞一段，保存成功后才缩进已做堆。
#[derive(Clone, Copy)]
struct Fly {
    item: usize,
    grade: Grade,
    out: bool,
    from: [f32; 2],
}

pub struct Study {
    /// 从哪一页进来的（None = 闪卡首页，Some(包) = 那一包的卡包页）：返回、完成都回这里。
    pub from: Option<DeckKey>,
    pub path: Vec<String>,
    /// 卡包色（卡左上的签、答案描线）；全部到期时没有一包的颜色，用部件本来的样子。
    pub color: Option<String>,
    pub reveal: Reveal,
    pub items: Vec<Item>,
    queue: Queue,
    queue_args: Value,
    /// 正在看第几张。
    pub at: usize,
    /// 判完的时刻（动画时钟秒）：停 `judged` 秒再飞。
    judged_at: Option<f64>,
    /// 按下的位置（卡上）、此刻拖到哪；拖不够远松手就从 back 弹回。
    press: Option<[f32; 2]>,
    drag: Option<[f32; 2]>,
    back: Option<([f32; 2], u64)>,
    fly: Option<Fly>,
    /// 开始的时刻（秒，动画时钟）和结束的时刻：结束页的分钟。
    started: Option<f64>,
    ended: Option<f64>,
    pub fields: Vec<Rect>,
    /// 换了卡：下一帧第一个输入框抓住键盘。
    pub grab: bool,
    asks: Vec<Request>,
    queue_tag: u64,
    cards_waiting: HashMap<u64, usize>,
    pending: Option<Pending>,
    graded: Vec<Graded>,
    motion: Motion<f32>,
    measure: Measure,
    /// 弹回、升起每次用新的轨道（`drive_from` 只在新 key 上从起点出发）。
    serial: u64,
    /// 点了"完成"或返回：外面（Recall）收起复习页。
    pub leave: bool,
    /// 要外面开的小窗（点了相关的卡、「在白板上看」）。
    peeks: Vec<Peek>,
    source: Option<Id>,
    /// 当前摘录题的显示用题面，按快照和队列序号缓存。
    excerpt_face: Option<(u64, usize, Option<Face>)>,
    /// 翻到答案这一面后才让评分和回看按钮响应。
    answer_ready: Option<usize>,
    /// 揭开后这张卡的相关卡（按快照版本和卡缓存：(id, 胶囊显示字)）；点"+N"后在这张卡上展开。
    related: Option<(u64, Id, Vec<(Id, String)>)>,
    /// 「相关」一行的排版，连同它按的什么排的（卡、快照版本、答案区宽、主题、像素比、行数）：键不变就不重排。
    related_lay: Option<(RelatedKey, kb_ui::ChipsLayout)>,
    expanded: Option<usize>,
}

/// 这一帧画复习页要的东西。
pub struct Frame<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Snapshot,
    pub win: [f32; 2],
    pub input: &'a Input,
    pub dpr: f32,
    pub now: f64,
}

pub(super) fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("study").part(name)
}

fn key(name: &str, n: u64) -> u64 {
    id(name).child(n as usize).0
}

impl Study {
    /// 开始复习 deck（None = 全部到期）；from 是进来的那一页。先要队列，卡的答案随后一张张取。
    pub fn new(deck: Option<DeckKey>, from: Option<DeckKey>, path: Vec<String>, color: Option<String>, reveal: Reveal) -> Self {
        let args = match deck {
            Some(Some(k)) => serde_json::json!({ "deck": k }),
            Some(None) => serde_json::json!({ "inbox": true }),
            None => serde_json::json!({}),
        };
        let queue_tag = next_tag();
        Study {
            from,
            path,
            color,
            reveal,
            items: Vec::new(),
            queue: Queue::Loading,
            queue_args: args.clone(),
            at: 0,
            judged_at: None,
            press: None,
            drag: None,
            back: None,
            fly: None,
            started: None,
            ended: None,
            fields: Vec::new(),
            grab: true,
            asks: vec![Request::Read("review_queue", args, queue_tag)],
            queue_tag,
            cards_waiting: HashMap::new(),
            pending: None,
            graded: Vec::new(),
            motion: Motion::default(),
            measure: Measure::default(),
            serial: 0,
            leave: false,
            peeks: Vec::new(),
            source: None,
            excerpt_face: None,
            answer_ready: None,
            related: None,
            related_lay: None,
            expanded: None,
        }
    }

    /// 截图用：直接装上队列和每张的答案（截图没有命令线程）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn fill(&mut self, cards: Vec<(Ask, Face)>) {
        self.asks.clear();
        self.items = cards.into_iter().map(|(a, f)| Self::item(a, Some(f))).collect();
        self.queue = Queue::Ready;
    }

    fn item(ask: Ask, face: Option<Face>) -> Item {
        let (n, b) = face.as_ref().map_or((0, 0), |f| (f.options.len(), f.blanks.len()));
        Item { ask, face, grade: None, before_state: None, picked: vec![false; n], typed: String::new(), blanks: vec![String::new(); b], shown: false, judged: None }
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.asks)
    }

    /// 这张卡的摆放要知道的形状；related = 「相关」一行占的高（物理像素）。
    fn shape(&self, related: f32) -> Shape {
        self.current().and_then(|it| it.face.as_ref()).map_or(Shape { kind: Kind::Qa, image: false, options: 0, explanation: false, blanks: 0, related }, |fc| Shape {
            kind: fc.kind,
            image: !fc.question.images.is_empty(),
            options: fc.options.len(),
            explanation: fc.explanation(),
            blanks: fc.blanks.len(),
            related,
        })
    }

    /// 截图用：「在白板上看」钮和每枚相关小片的矩形（物理像素），点击它们走真路径。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn tool_rects(&self, theme: &Theme, win: [f32; 2], d: f32) -> (Rect, Vec<Rect>) {
        let h = self.related_lay.as_ref().map_or(0.0, |(_, l)| l.h * d);
        let p = study_place::places(theme, win, d, &self.shape(h));
        let chips = self.related_lay.iter().flat_map(|(_, l)| l.rects.iter().chain(l.more.iter().map(|(_, r)| r)));
        (p.locate, chips.map(|r| [p.related[0] + r[0] * d, p.related[1] + r[1] * d, p.related[0] + r[2] * d, p.related[1] + r[3] * d]).collect())
    }

    pub fn take_peeks(&mut self) -> Vec<Peek> {
        std::mem::take(&mut self.peeks)
    }

    /// 这张卡揭开后的相关卡（快照没换、还是这张卡就沿用缓存）；没揭开是空的。
    fn sync_related(&mut self, snap: &Snapshot) {
        let node = self.current().filter(|it| it.shown).map(|it| it.ask.node);
        match (node, &self.related) {
            (None, _) => { self.related = None; self.source = None; }
            (Some(n), Some((rev, m, _))) if *rev == snap.rev && *m == n => {}
            (Some(n), _) => {
                let ids = study_related::of(snap, n);
                let items = study_related::items(snap, &ids);
                self.source = crate::read_page::study_excerpt(snap, n);
                self.related = Some((snap.rev, n, items));
            }
        }
    }

    /// 只认本复习会话发出的请求，过期或重复回包直接丢弃。
    pub fn reply(&mut self, name: &str, v: &Value, tag: u64) {
        match name {
            "review_queue" if tag == self.queue_tag && self.queue == Queue::Loading => {
                if !v["due"].is_array() && !v["new"].is_array() {
                    self.queue = Queue::Failed;
                    return;
                }
                self.items = study_data::queue(v).into_iter().map(|a| Self::item(a, None)).collect();
                self.queue = Queue::Ready;
                for (i, it) in self.items.iter().enumerate() {
                    let t = next_tag();
                    self.cards_waiting.insert(t, i);
                    self.asks.push(Request::Read("card", study_data::ask_card(&it.ask), t));
                }
            }
            "card" => {
                if let Some(i) = self.cards_waiting.remove(&tag)
                    && let Some(slot) = self.items.get_mut(i)
                {
                    let ask = slot.ask.clone();
                    *slot = Self::item(ask, study_data::face(v));
                }
            }
            "review" => {
                let Some(Pending::Review { tag: expected, index, grade }) = self.pending else { return };
                if tag != expected { return; }
                self.pending = None;
                let Some(op) = study_data::review_op(v) else {
                    // 保留已揭开的答案和上次成功写入的评分，不自动重试。
                    self.fly = None;
                    self.drag = None;
                    self.press = None;
                    return;
                };
                let Some(slot) = self.items.get_mut(index) else { self.fly = None; return };
                self.graded.push(Graded { index, op, before: slot.grade, card: slot.ask.card.clone() });
                if let Some(card) = study_data::review_card(v) {
                    slot.ask.card = card;
                }
                if slot.grade.is_none() {
                    slot.before_state = study_data::review_before(v);
                }
                slot.grade = Some(grade);
            }
            "undo" if matches!(self.pending, Some(Pending::Undo(t)) if t == tag) => {
                self.pending = None;
                if v["ok"] != true { return; }
                let Some(g) = self.graded.pop() else { return };
                let Some(slot) = self.items.get_mut(g.index) else { return };
                slot.ask.card = g.card;
                if g.before.is_some() {
                    slot.grade = g.before;
                } else {
                    *slot = Self::item(slot.ask.clone(), slot.face.take());
                }
                self.answer_ready = None;
                (self.at, self.ended, self.judged_at, self.grab) = (g.index, None, None, true);
            }
            _ => {}
        }
    }

    pub fn current(&self) -> Option<&Item> {
        self.items.get(self.at)
    }

    /// 只在请求已经返回、内容却没拿到时显示重试。加载中不闪错误。
    fn load_error(&self) -> Option<&'static str> {
        if self.queue == Queue::Failed { return Some("复习列表读取失败"); }
        (self.current()?.face.is_none() && !self.cards_waiting.values().any(|&i| i == self.at)).then_some("这张卡片读取失败")
    }

    fn retry_load(&mut self) {
        if self.load_error().is_none() { return; }
        let t = next_tag();
        if self.queue == Queue::Failed {
            self.queue_tag = t;
            self.queue = Queue::Loading;
            self.asks.push(Request::Read("review_queue", self.queue_args.clone(), t));
        } else if let Some(it) = self.current() {
            self.asks.push(Request::Read("card", study_data::ask_card(&it.ask), t));
            self.cards_waiting.insert(t, self.at);
        }
    }

    /// 全评完（或队列是空的）：结束页。
    pub fn finished(&self) -> bool {
        self.queue == Queue::Ready && self.fly.is_none() && self.cards_waiting.is_empty() && self.items.iter().all(|i| i.grade.is_some())
    }

    /// 揭开（点卡、空格、作答回车）：自评的卡翻面 / 撕开；选择题、填空在这里判。
    pub fn reveal_now(&mut self, now: f64) {
        let Some(it) = self.items.get_mut(self.at) else { return };
        let Some(face) = &it.face else { return };
        if it.shown || it.grade.is_some() {
            return;
        }
        it.judged = match face.kind {
            Kind::Choice => Some(face.options.iter().zip(&it.picked).all(|((_, right), on)| right == on)),
            // 一个空都没填就撕开自评（同作答）。
            Kind::Cloze if it.blanks.iter().any(|b| !b.trim().is_empty()) => Some(face.blanks.iter().zip(&it.blanks).all(|(a, b)| same_answer(a, b))),
            _ => None,
        };
        it.shown = true;
        // 无需读解析的正确答案照常自动推进。答错或有解析时，让人自己决定何时看完。
        self.judged_at = (it.judged == Some(true) && !face.explanation()).then_some(now);
    }

    fn automatic_grade(&self) -> Option<Grade> {
        let it = self.current()?;
        if self.answer_ready != Some(self.at) || it.grade.is_some() || self.fly.is_some() { return None; }
        it.judged.map(|ok| if ok { Grade::Good } else { Grade::Again })
    }

    /// 选择题点了一个选项：单选点一下就判，多选只是勾上（按"确定"才判）。
    pub fn pick(&mut self, n: usize, now: f64) {
        let Some(it) = self.items.get_mut(self.at) else { return };
        let Some(face) = &it.face else { return };
        if it.shown || n >= it.picked.len() {
            return;
        }
        let multi = face.options.iter().filter(|o| o.1).count() > 1;
        if multi {
            it.picked[n] = !it.picked[n];
        } else {
            it.picked.iter_mut().enumerate().for_each(|(i, p)| *p = i == n);
            self.reveal_now(now);
        }
    }

    /// 评这一张：首次评分写 `review`，改评用 `regrade: true` 原地重算（不动笔记里的 `^id` 避免多卡笔记冲突），然后飞走。
    pub fn grade(&mut self, g: Grade) {
        let Some(it) = self.items.get_mut(self.at) else { return };
        if !it.shown || self.fly.is_some() || self.pending.is_some() {
            return;
        }
        if it.grade == Some(g) {
            self.fly = Some(Fly { item: self.at, grade: g, out: false, from: self.drag.unwrap_or_default() });
            return;
        }
        let is_regrade = it.grade.is_some();
        let t = next_tag();
        self.pending = Some(Pending::Review { tag: t, index: self.at, grade: g });
        let args = if is_regrade {
            study_data::ask_regrade(&it.ask, GRADES[g.index()].1, it.before_state.as_ref())
        } else {
            study_data::ask_review(&it.ask, GRADES[g.index()].1)
        };
        self.asks.push(Request::Act("review", args, t));
        self.judged_at = None;
        self.fly = Some(Fly { item: self.at, grade: g, out: false, from: self.drag.unwrap_or_default() });
    }

    /// Ctrl+Z：请求撤销最近一次评分。收到成功回包才退栈、回到该卡。
    pub fn undo_last(&mut self) -> bool {
        let Some(last) = self.graded.last() else { return false };
        if self.fly.is_some() || self.pending.is_some() { return false; }
        let tag = next_tag();
        self.pending = Some(Pending::Undo(tag));
        self.asks.push(Request::Act("undo", serde_json::json!({ "ops": [last.op] }), tag));
        true
    }

    /// ‹ 上一张（已评的亮出原评分，可以改评）；› 跳过，去下一张没评的。
    pub fn step(&mut self, by: isize) {
        if self.fly.is_some() || self.pending.is_some() || self.items.is_empty() {
            return;
        }
        let n = self.items.len() as isize;
        self.at = if by < 0 { (self.at as isize - 1).rem_euclid(n) as usize } else { self.next_open(self.at + 1).unwrap_or(self.at) };
        self.judged_at = None;
        self.grab = true;
    }

    /// 先做已读到的题，剩余没读到的仍在队里，可以重试。
    fn next_open(&self, from: usize) -> Option<usize> {
        let n = self.items.len();
        let mut open = (0..n).map(|k| (from + k) % n).filter(|&i| self.items[i].grade.is_none());
        open.clone().find(|&i| self.items[i].face.is_some()).or_else(|| open.next())
    }

    /// 画一帧；返回还有没有过渡在跑。
    pub fn frame(&mut self, ui: &mut Ui, f: &Frame) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        self.started.get_or_insert(f.now);
        let page = theme.ui_style("recall", &[]);
        let screen = [0.0, 0.0, f.win[0], f.win[1]];
        ui.claim(screen);
        ui.prims([Prim::Fill { rect: screen, radius: 0.0, corner: 1.0, color: page.fill.0 }]);
        // 读解析、滚动或按下按钮时暂停，不能在点击过程中自动切换卡片。
        if f.input.pressed || f.input.wheel != 0.0 {
            self.judged_at = None;
        }
        if let Some(t) = self.judged_at
            && f.now - t >= theme.recall.study.judged as f64
            && let Some(g) = self.automatic_grade()
        {
            self.grade(g);
        }
        let shape = self.shape(0.0);
        let mut p = study_place::places(theme, f.win, d, &shape);
        crate::page_head::back(ui, theme, id("back"), p.back, &mut self.measure);
        let names = crumbs(&self.path, theme.recall.study.crumbs as usize);
        ui.path(p.path, &names, false, &mut self.measure);
        if self.queue == Queue::Loading { return self.motion.sweep(); }
        if self.finished() {
            let t = *self.ended.get_or_insert(f.now);
            let counts = GRADES.map(|g| self.items.iter().filter(|i| i.grade == Some(g.0)).count());
            let minutes = ((t - self.started.unwrap_or(t)) / 60.0) as usize;
            study_end::end(ui, theme, &mut self.motion, &p, counts, minutes, f.now, d);
            ui.button_as(id("done"), p.done, Some(Icon::Check), "完成", "recall_start", Flags::default());
            return self.motion.sweep();
        }
        // 揭开后的「相关」一行：先按答案区的宽排出来，用了几行答案区就让出几行。
        self.sync_related(f.snap);
        match &self.related {
            Some((rev, node, items)) if !items.is_empty() => {
                let rows = if self.expanded == Some(self.at) { study_related::MORE_ROWS } else { 1 };
                let w = p.answer[2] - p.answer[0];
                let key = RelatedKey { rev: *rev, node: *node, width: w.to_bits(), theme: theme.version, dpr: d.to_bits(), rows };
                if self.related_lay.as_ref().is_none_or(|(k, _)| *k != key) {
                    let chips = study_related::chips(items);
                    self.related_lay = Some((key, study_related::lay(ui, theme, &mut self.measure, &chips, w, d, rows)));
                }
            }
            _ => self.related_lay = None,
        }
        if let Some((_, lay)) = &self.related_lay {
            p = study_place::places(theme, f.win, d, &Shape { related: lay.h * d, ..shape });
        }
        let mut out = Vec::new();
        if !self.items.is_empty() {
            study_end::progress(&mut out, theme, &mut self.measure, &p, &self.items, d);
        }
        let done = self.items.iter().filter(|i| i.grade.is_some()).count();
        study_end::pile(&mut out, theme, &mut self.measure, &p, done, d);
        ui.prims(out);
        if self.items.len() > 1 {
            ui.icon_button_as(id("prev"), p.prev, Icon::ChevronLeft, "round_button", Flags::default());
            // 没有别的没评的卡可去时 › 变灰（跳过的卡留在队里，不是被丢掉）。
            let can_skip = self.next_open(self.at + 1).is_some_and(|i| i != self.at);
            ui.icon_button_as(id("next"), p.next, Icon::ChevronRight, "round_button", Flags { disabled: !can_skip, ..Flags::default() });
        }
        if let Some(msg) = self.load_error() {
            self.fields.clear();
            self.answer_ready = None;
            study_end::retry(ui, theme, &p, msg, id("retry"), d);
            return self.motion.sweep();
        }
        self.gesture(ui, f, &p);
        self.draw_card(ui, f, &p);
        self.motion.sweep() | self.judged_at.is_some() | self.drag.is_some() | (self.fly.is_some() && self.pending.is_none())
    }

    /// 指针：没揭开的问答点卡 = 揭开；揭开后按住卡拖 = 评分（过阈值松手就评，否则弹回）。
    fn gesture(&mut self, ui: &mut Ui, f: &Frame, p: &Places) {
        let r = &f.theme.recall.study;
        let d = f.dpr;
        // 卡上的小钮和「相关」小片按下归它们，不算拿起卡。
        let inside = |q: [f32; 2]| q[0] >= p.card[0] && q[0] <= p.card[2] && q[1] >= p.card[1] && q[1] <= p.card[3] && !contains(p.locate, q) && !contains(p.related, q)
            && !(self.answer_ready == Some(self.at) && (contains(p.note, q) || contains(p.source, q)));
        let Some(it) = self.current() else { return };
        let (shown, kind) = (it.shown, it.face.as_ref().map(|fc| fc.kind));
        if f.input.pressed && self.fly.is_none() {
            self.press = f.input.pointer.filter(|q| inside(*q) && ui.top(*q) == COVER);
        }
        let Some(start) = self.press else { return };
        let at = f.input.pointer.unwrap_or(start);
        let delta = [at[0] - start[0], at[1] - start[1]];
        if shown && self.answer_ready == Some(self.at) && self.judged_at.is_none() && f.input.down {
            self.drag = Some(delta);
        }
        if !f.input.released {
            return;
        }
        self.press = None;
        let Some(dx) = self.drag.take() else {
            // 没拖：问答、作答点卡就揭开（作答在框里打字时点卡不揭）。
            if !shown && kind == Some(Kind::Qa) {
                self.reveal_now(f.now);
            }
            return;
        };
        let g = if dx[0] > r.drag[0] * d {
            Some(Grade::Good)
        } else if dx[0] < -r.drag[0] * d {
            Some(Grade::Again)
        } else if dx[1] < -r.drag[1] * d {
            Some(Grade::Hard)
        } else {
            None
        };
        match g {
            Some(g) => {
                self.drag = Some(dx);
                self.grade(g);
                self.drag = None;
            }
            None => {
                self.serial += 1;
                self.back = Some((dx, self.serial));
            }
        }
    }

    /// 这张卡此刻的位移、缩放、转角，翻面进度、撕纸进度；然后交给 study_card 画。
    fn draw_card(&mut self, ui: &mut Ui, f: &Frame, p: &Places) {
        let (theme, d, now) = (f.theme, f.dpr, f.now);
        let r = &theme.recall.study;
        let at = self.at;
        // 位移：拖着就跟手；弹回、飞走、升起都走 kb-motion。
        let mut off = self.drag.unwrap_or_default();
        let mut scale = 1.0;
        if let Some((from, n)) = self.back {
            let sp = theme.transition("bounce");
            off = [self.motion.drive_from(key("bx", n), from[0], 0.0, sp, now), self.motion.drive_from(key("by", n), from[1], 0.0, sp, now)];
            if off == [0.0, 0.0] {
                self.back = None;
            }
        }
        let mut showing = at;
        if let Some(fl) = self.fly {
            showing = fl.item;
            let dir = fl.grade.dir();
            let sp = theme.transition("fly");
            let out = [fl.from[0] + dir[0] * r.fly * d, fl.from[1] + dir[1] * r.fly * d];
            let n = fl.item as u64;
            let (ox, oy) = (self.motion.drive_from(key("fx", n), fl.from[0], out[0], sp, now), self.motion.drive_from(key("fy", n), fl.from[1], out[1], sp, now));
            off = [ox, oy];
            if fl.out {
                // 缩进右下的堆：卡中心对准堆中心。
                let pile = [(p.pile[0] + p.pile[2]) / 2.0 - (p.card[0] + p.card[2]) / 2.0, (p.pile[1] + p.pile[3]) / 2.0 - (p.card[1] + p.card[3]) / 2.0];
                let sp = theme.transition("pile");
                off = [self.motion.drive_from(key("px", n), ox, pile[0], sp, now), self.motion.drive_from(key("py", n), oy, pile[1], sp, now)];
                scale = self.motion.drive_from(key("ps", n), 1.0, r.pile_scale, sp, now);
                if scale == r.pile_scale {
                    self.fly = None;
                    self.serial += 1;
                    let next = self.next_open(fl.item + 1);
                    self.at = next.unwrap_or(fl.item);
                    self.grab = true;
                }
            } else if off == out && self.pending.is_none() {
                self.fly = Some(Fly { out: true, ..fl });
            }
        }
        // 下一张从后面那叠升起（每次换卡一条新轨道）。
        let peek = r.peek[0] * d * 2.0;
        let rise = if self.fly.is_none() { self.motion.drive_from(key("rise", self.serial), peek, 0.0, theme.transition("rise"), now) } else { 0.0 };
        off[1] += rise;
        let Some(it) = self.items.get(showing) else { return };
        let flip = self.motion.drive(key("flip", showing as u64), if it.shown { 1.0 } else { 0.0 }, theme.transition("flip"), now);
        let tear = self.motion.drive(key("tear", showing as u64), if it.shown { 1.0 } else { 0.0 }, theme.transition("tear"), now);
        let sp = theme.transition("panel");
        let back_visible = it.shown && self.fly.is_none() && (it.face.as_ref().is_some_and(|fc| fc.kind == Kind::Choice)
            || match self.reveal { Reveal::Flip => flip >= 0.5, Reveal::Tear => tear >= 0.5 });
        self.answer_ready = back_visible.then_some(showing);
        let tools_in = self.motion.drive(key("tools", showing as u64), if back_visible { 1.0 } else { 0.0 }, sp, now);
        let auto = self.automatic_grade().is_some();
        let grades_in = self.motion.drive(key("grades", showing as u64), if back_visible && !auto { 1.0 } else { 0.0 }, sp, now);
        // 只有手拖着时才转（飞走、弹回不转）。
        let tilt = self.drag.map_or(0.0, |dx| (dx[0] / d * r.tilt).clamp(-r.tilt_max, r.tilt_max).to_radians());
        let hint = self.drag.and_then(|dx| hint_of(dx, r, d));
        if it.face.is_some() && self.excerpt_face.as_ref().is_none_or(|(rev, i, _)| *rev != f.snap.rev || *i != showing) {
            let excerpt = it.face.as_ref().and_then(|face| study_data::excerpt_face(f.snap, it.ask.node, face));
            self.excerpt_face = Some((f.snap.rev, showing, excerpt));
        }
        let excerpt = self.excerpt_face.as_ref().filter(|(_, i, _)| *i == showing).and_then(|(_, _, face)| face.as_ref());
        let tag = if excerpt.is_some() { it.ask.question.as_str() } else { self.path.last().map_or("", String::as_str) };
        let scroll = id("paper").child(self.queue_tag as usize).child(showing);
        // 卡跟着手走起来了（超过手抖）就是握拳。
        if self.drag.is_some_and(|dx| dx[0].hypot(dx[1]) > theme.edit.slop as f32 * d) {
            ui.cursor_hold(Cursor::Grabbing);
        }
        let view = View { item: it, face: excerpt.or(it.face.as_ref()), color: self.color.as_deref(), tag, reveal: self.reveal, flip, tear, off, scale, tilt, hint, under: self.fly.is_none(), scroll };
        self.fields = study_card::draw(ui, theme, &mut self.measure, p, &view, d);
        // 揭开后浮上来三颗评分钮；改评时原来那颗带一圈。
        if grades_in > 0.0 && self.fly.is_none() {
            for (i, (g, _, name, icon)) in GRADES.iter().enumerate() {
                let mut fl = Flags::default();
                fl.selected = it.grade == Some(*g);
                let lift = (1.0 - grades_in) * r.grade_gap * d;
                let b = p.grades[i];
                ui.button_as(id("grade").child(i), [b[0], b[1] + lift, b[2], b[3] + lift], Some(*icon), name, "study_grade", fl);
            }
        }
        // 多选确认和判定后的继续，共用一个位置。
        if auto && self.judged_at.is_none() {
            ui.button_as(id("continue"), p.ok, None, "继续", "recall_start", Flags::default());
        } else if let Some(fc) = &it.face
            && fc.kind == Kind::Choice && !it.shown && fc.options.iter().filter(|o| o.1).count() > 1
        {
            let disabled = !it.picked.iter().any(|p| *p);
            ui.button_as(id("ok"), p.ok, None, "确定", "recall_start", Flags { disabled, ..Flags::default() });
        }
        if self.fly.is_none() && self.drag.is_none() {
            self.tools(ui, f, p, tools_in);
        }
    }

    /// 卡右上「在白板上看」（小窗里看这张卡所在的白板）和揭开后卡下方「相关」一行；都不离开复习。
    fn tools(&mut self, ui: &mut Ui, f: &Frame, p: &Places, shown: f32) {
        let d = f.dpr;
        let Some(node) = self.current().map(|it| it.ask.node) else { return };
        if kb_domain::board::placed(f.snap, node).next().is_some() {
            let b = p.locate;
            ui.icon_button_as(id("locate"), b, Icon::Locate, "chat_tool_button", Flags::default());
            let text = f.theme.toolbar.tag("locate").to_string();
            crate::page_head::tag_below(ui, f.theme, id("locate").part("tag"), b, &text, &mut self.measure);
        }
        if shown <= 0.0 || self.answer_ready != Some(self.at) { return; }
        // 固定动作和关联笔记分开，操作不挤占相关内容的位置。
        if self.source.is_some() {
            ui.button_faded(id("source"), p.source, None, "原文", "chat_tool_button", Flags::default(), shown);
        }
        if f.snap.nodes.get(&node).is_some_and(|note| !note.status.retired()) {
            ui.button_faded(id("note"), p.note, None, "笔记", "chat_tool_button", Flags::default(), shown);
        }
        let (Some((_, lay)), Some((_, _, items))) = (&self.related_lay, &self.related) else { return };
        let looks = ui.chip_looks();
        let chips = study_related::chips(items);
        let o = [p.related[0], p.related[1]];
        ui.draw_chips(id("rel"), o, lay, &looks, &chips, false, shown);
        let at = |r: &Rect| [o[0] + r[0] * d, o[1] + r[1] * d, o[0] + r[2] * d, o[1] + r[3] * d];
        for (i, r) in lay.rects.iter().enumerate() {
            ui.hit(id("relhit").child(i), at(r), "chat_chip", Flags::default(), Cursor::Hand);
        }
        if let Some((_, r)) = &lay.more {
            ui.hit(id("relhit").part("more"), at(r), "chat_chip", Flags::default(), Cursor::Hand);
        }
    }

    /// 这一帧的点击：返回、完成、‹ ›、评分钮、选项、确定。
    pub fn handle(&mut self, events: &[Event], now: f64) {
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == id("back") || i == id("done") {
                self.leave = true;
            } else if i == id("retry") {
                self.retry_load();
            } else if i == id("prev") {
                self.step(-1);
            } else if i == id("next") {
                self.step(1);
            } else if i == id("ok") {
                self.reveal_now(now);
            } else if i == id("continue") {
                if let Some(g) = self.automatic_grade() { self.grade(g); }
            } else if i == id("locate") {
                // 正在看笔记、白板或原文时不自动跳到下一题，回来可在原题确认评分。
                self.judged_at = None;
                self.peeks.extend(self.current().map(|it| Peek::Board(it.ask.node)));
            } else if i == id("source") && self.current().is_some_and(|it| it.shown) {
                self.judged_at = None;
                self.peeks.extend(self.source.map(Peek::Source));
            } else if i == id("note") && self.current().is_some_and(|it| it.shown) {
                self.judged_at = None;
                self.peeks.extend(self.current().map(|it| Peek::Card(it.ask.node)));
            } else if i == id("relhit").part("more") {
                self.expanded = if self.expanded == Some(self.at) { None } else { Some(self.at) };
            } else if let Some(n) = (0..self.related.as_ref().map_or(0, |r| r.2.len())).find(|n| i == id("relhit").child(*n)) {
                self.judged_at = None;
                self.peeks.extend(self.related.as_ref().map(|r| Peek::Card(r.2[n].0)));
            } else if let Some(n) = (0..GRADES.len()).find(|n| i == id("grade").child(*n)) {
                self.grade(GRADES[n].0);
            } else if let Some(n) = (0..self.current().map_or(0, |it| it.picked.len())).find(|n| i == id("option").child(*n)) {
                self.pick(n, now);
            }
        }
    }

    /// 键盘（egui 那一趟，没有输入框抓着时）：空格揭开，1 / 2 / 3 评分，← / → 换卡。
    pub fn keys(&mut self, ctx: &egui::Context, now: f64) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let pressed = |k| ctx.input(|i| i.key_pressed(k));
        if self.load_error().is_some() && pressed(egui::Key::Enter) {
            self.retry_load();
            return;
        }
        if let Some(g) = self.automatic_grade() && (pressed(egui::Key::Space) || pressed(egui::Key::Enter)) {
            self.grade(g);
            return;
        }
        if pressed(egui::Key::Space) {
            self.reveal_now(now);
        }
        for (n, k) in [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3].into_iter().enumerate() {
            if self.answer_ready == Some(self.at) && pressed(k) {
                self.grade(GRADES[n].0);
            }
        }
        if pressed(egui::Key::ArrowLeft) {
            self.step(-1);
        }
        if pressed(egui::Key::ArrowRight) {
            self.step(1);
        }
    }

    /// 作答框、填空框（egui，打在这一帧摆好的框上）：回车 = 下一个空 / 揭开（最后一个空回车就判）。
    pub fn fields(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32, now: f64) {
        let rects = self.fields.clone();
        let grab = std::mem::take(&mut self.grab);
        let Some(it) = self.items.get_mut(self.at) else { return };
        if it.shown || rects.is_empty() {
            return;
        }
        let pad = theme.ui_style("study_field", &[]).padding * dpr;
        let mut enter = None;
        let n = rects.len();
        for (k, r) in rects.iter().enumerate() {
            let text = if it.blanks.is_empty() { &mut it.typed } else { &mut it.blanks[k] };
            let rect = [r[0] + pad, r[1], r[2] - pad, r[3]];
            let name = format!("study-field-{k}");
            let resp = crate::egui_layer::line_field(ctx, &name, rect, theme, dpr, "study_field", |ui, size| {
                ui.add_sized(size, crate::egui_layer::bare(egui::TextEdit::singleline(text)).id(egui::Id::unique(("study-field", k))))
            });
            if grab && k == 0 {
                crate::egui_layer::grab(&resp);
            }
            if resp.lost_focus() && ctx.input(|i| i.key_pressed(egui::Key::Enter)) {
                enter = Some(k);
            }
        }
        match enter {
            Some(k) if k + 1 < n => ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("study-field", k + 1)))),
            Some(_) => self.reveal_now(now),
            None => {}
        }
    }
}

/// 拖着时卡顶浮出被拖向的那个字（还没过阈值也显示方向，过了才算数）。
fn hint_of(dx: [f32; 2], r: &kb_theme::StudyRule, d: f32) -> Option<usize> {
    let (ax, ay) = (dx[0].abs() / (r.drag[0] * d), -dx[1] / (r.drag[1] * d));
    if ax.max(ay) < 0.25 {
        return None;
    }
    Some(if ay > ax { Grade::Hard.index() } else if dx[0] > 0.0 { Grade::Good.index() } else { Grade::Again.index() })
}

/// 路径最多写 keep 格：超出时留开头和结尾几格，中间收成一格"…"。
fn crumbs(path: &[String], keep: usize) -> Vec<&str> {
    let mut names: Vec<&str> = path.iter().map(String::as_str).collect();
    if names.len() > keep && keep >= 3 {
        names.splice(1..names.len() - (keep - 2), ["…"]);
    }
    names
}

/// 填空判对错：去掉两头空白、不分大小写。
pub fn same_answer(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn only_write(s: &mut Study, name: &str) -> (Value, u64) {
        let requests = s.take_requests();
        let [Request::Act(key, args, tag)] = requests.as_slice() else { panic!("expected one write") };
        assert_eq!(*key, name);
        (args.clone(), *tag)
    }

    #[test]
    fn answers_wait_for_reading_and_only_commit_once() {
        for (correct, why, timed) in [(true, "", true), (true, "解释", false), (false, "", false)] {
            let mut s = Study::new(None, None, vec![], None, Reveal::Flip);
            let ask = Ask { node: Id(5), card: "c1".into(), kind: Kind::Choice, question: "问题".into() };
            let face = Face { kind: Kind::Choice, question: study_data::rich("问题"), answer: study_data::rich(why),
                options: vec![("甲".into(), true), ("乙".into(), false)], blanks: vec![] };
            s.items.push(Study::item(ask, Some(face)));
            s.take_requests();
            s.pick(usize::from(!correct), 2.0);
            assert_eq!(s.judged_at.is_some(), timed);
            assert!(s.automatic_grade().is_none(), "答案还没露出");
            s.answer_ready = Some(0);
            let grade = if correct { Grade::Good } else { Grade::Again };
            assert_eq!(s.automatic_grade(), Some(grade));
            s.handle(&[Event::Clicked(id("continue")), Event::Clicked(id("continue"))], 3.0);
            assert_eq!(s.items[0].grade, None);
            let (_, tag) = only_write(&mut s, "review");
            s.reply("review", &json!({ "op": "op1" }), tag);
            assert_eq!(s.items[0].grade, Some(grade));
            assert!(!s.undo_last(), "飞出过程先不撤销");
            s.fly = None;
            assert!(s.undo_last(), "飞出结束后仍可撤销");
            assert!(!s.undo_last(), "不能重复撤销");
            let (args, tag) = only_write(&mut s, "undo");
            assert_eq!(args["ops"], json!(["op1"]));
            assert_eq!(s.items[0].grade, Some(grade));
            s.reply("undo", &json!({"ok": true}), tag);
            assert!(s.answer_ready.is_none() && !s.items[0].shown && s.items[0].grade.is_none());
        }
    }

    #[test]
    fn source_and_note_require_reveal_and_keep_the_same_unplaced_card() {
        use kb_domain::{Node, Relation, RelationKind, Status, deck, excerpt};
        let mut s = Study::new(None, None, vec![], None, Reveal::Flip);
        let (note, excerpt, book) = (Id(4), Id(5), Id(6));
        let mut snap = Snapshot::default();
        for id in [note, excerpt, book] {
            snap.nodes.insert(id, Node { id, kind: "note".into(), status: Status::Confirmed, title: "原文".into(), body: "正文".into(), aliases: vec![] });
        }
        let pos = excerpt::Excerpt { page: Some(3), cfi: None, turn: None, rects: vec![], quote: "正文".into(), at: "2026-12-15".into(), color: None };
        snap.props.insert(excerpt, vec![(excerpt::KEY.into(), pos.raw())]);
        snap.relations.push(Relation::new(note, excerpt, RelationKind::Semantic(deck::SOURCE.into())));
        snap.relations.push(Relation::new(excerpt, book, RelationKind::Semantic(excerpt::RELATION.into())));
        s.reply("review_queue", &json!({"due":[{"node":note.to_string(), "card":"c1","type":"qa","question":"问题"}]}), s.queue_tag);
        let tag = *s.cards_waiting.keys().next().unwrap();
        s.reply("card", &json!({"type":"qa","question":"问题","answer":"回答"}), tag);
        s.sync_related(&snap);
        assert!(s.related.is_none());
        s.reveal_now(0.0);
        s.sync_related(&snap);
        s.handle(&[Event::Clicked(id("source")), Event::Clicked(id("note"))], 1.0);
        assert!(matches!(s.take_peeks().as_slice(), [Peek::Source(a), Peek::Card(b)] if *a == excerpt && *b == note));
        assert!(s.current().unwrap().shown && s.current().unwrap().grade.is_none());
        snap.nodes.remove(&book);
        snap.rev += 1;
        s.sync_related(&snap);
        s.handle(&[Event::Clicked(id("source")), Event::Clicked(id("note"))], 2.0);
        assert!(matches!(s.take_peeks().as_slice(), [Peek::Card(n)] if *n == note));
    }

    /// P0-4：过时、乱序或无效 tag 的异步回包被安全丢弃，不会按错位下标越界 panic 或污染当前队列。
    #[test]
    fn study_ignores_stale_or_out_of_order_tagged_replies() {
        let mut s = Study::new(None, None, vec!["测试包".into()], None, Reveal::Flip);
        // 队列尚未加载（空队列）时收到滞后的 card / review 回包：不能 panic。
        s.reply("card", &json!({ "type": "qa", "question": "Q", "answer": "A" }), 999);
        s.reply("review", &json!({ "interval_days": 3.0 }), 999);
        assert!(s.items.is_empty());

        // 不匹配的 review_queue tag 必须被忽略。
        let q_tag = s.queue_tag;
        s.reply("review_queue", &json!({ "due": [{ "node": kb_domain::Id(1).to_string(), "card": "c1", "type": "qa", "question": "Q1" }] }), q_tag + 1);
        assert!(s.items.is_empty(), "不匹配的 review_queue tag 必须被忽略");

        // 正确 tag 加载队列并触发 card 请求。
        s.reply("review_queue", &json!({ "due": [{ "node": kb_domain::Id(1).to_string(), "card": "c1", "type": "qa", "question": "Q1" }] }), q_tag);
        assert_eq!(s.items.len(), 1);
        let card_tag = *s.cards_waiting.keys().next().expect("应发出带 tag 的 card 请求");
        // 错误 tag 不应填充当前卡。
        s.reply("card", &json!({ "type": "qa", "question": "错", "answer": "错" }), card_tag + 42);
        assert!(s.items[0].face.is_none());
        // 正确 tag 精准回填。
        s.reply("card", &json!({ "type": "qa", "question": "对", "answer": "答" }), card_tag);
        assert_eq!(s.items[0].face.as_ref().map(|f| f.answer.text.as_str()), Some("答"));
        // 重复回包同样安全忽略。
        s.reply("card", &json!({ "type": "qa", "question": "旧", "answer": "旧" }), card_tag);
        assert_eq!(s.items[0].face.as_ref().map(|f| f.answer.text.as_str()), Some("答"));
    }

    #[test]
    fn read_failure_retries_only_the_missing_question_in_the_same_deck() {
        let deck = Id(25);
        let mut s = Study::new(Some(Some(deck)), None, vec![], None, Reveal::Flip);
        let old = s.queue_tag;
        s.take_requests();
        s.reply("review_queue", &Value::Null, old);
        assert!(s.load_error().is_some() && !s.finished());
        s.handle(&[Event::Clicked(id("retry")), Event::Clicked(id("retry"))], 0.0);
        assert!(matches!(s.take_requests().as_slice(), [Request::Read("review_queue", args, t)] if args["deck"] == json!(deck) && *t != old));
        s.reply("review_queue", &json!({"new":[]}), old);
        assert!(!s.finished() && s.load_error().is_none());
        let q = json!({"new":[{"node":Id(8).to_string(), "card":"c1"}, {"node":Id(8).to_string(), "card":"c2"}]});
        s.reply("review_queue", &q, s.queue_tag);
        let requests = s.take_requests();
        let [Request::Read("card", _, t1), Request::Read("card", _, t2)] = requests.as_slice() else { panic!("expected both questions") };
        let qa = json!({"type":"qa","question":"问题","answer":"回答"});
        s.reply("card", &Value::Null, *t1);
        s.reply("card", &qa, *t2);
        assert!(s.load_error().is_some() && !s.finished());
        s.step(1);
        assert_eq!(s.at, 1);
        s.items[1].grade = Some(Grade::Good);
        assert!(!s.finished());
        s.step(1);
        assert_eq!(s.at, 0);
        s.retry_load();
        s.retry_load();
        let retry = s.take_requests();
        let [Request::Read("card", args, t)] = retry.as_slice() else { panic!("expected one retry") };
        assert_eq!(args["card"], "c1");
        s.reply("card", &Value::Null, *t1);
        assert!(s.load_error().is_none() && !s.finished());
        s.reply("card", &qa, *t);
        assert!(s.current().unwrap().face.is_some() && !s.finished());
        assert_eq!(s.items[1].grade, Some(Grade::Good));
        s.items[0].grade = Some(Grade::Again);
        assert!(s.finished());
    }

    #[test]
    fn failed_review_keeps_the_answer_and_never_finishes_early() {
        let mut s = Study::new(None, None, vec![], None, Reveal::Flip);
        let q = json!({"due":[{"node":Id(8).to_string(), "card":"c1","type":"qa","question":"问题"}]});
        s.reply("review_queue", &q, s.queue_tag);
        let tag = *s.cards_waiting.keys().next().unwrap();
        s.reply("card", &json!({"type":"qa","question":"问题","answer":"回答"}), tag);
        s.take_requests();
        s.items[0].typed = "我的答案".into();
        s.reveal_now(0.0);
        s.grade(Grade::Hard);
        let (_, first) = only_write(&mut s, "review");
        s.reply("review_queue", &q, s.queue_tag);
        s.reply("review", &Value::Null, first);
        assert!(s.fly.is_none() && s.items[0].shown && !s.finished());
        assert_eq!(s.items[0].typed, "我的答案");
        assert!(!s.undo_last());
        s.grade(Grade::Good);
        let (args, retry) = only_write(&mut s, "review");
        assert_eq!(args["grade"], "good");
        assert!(args.get("regrade").is_none());
        s.reply("review", &json!({"op":"stale"}), first);
        assert!(!s.finished() && s.items[0].grade.is_none());
        s.reply("review", &json!({"op":"correct"}), retry);
        s.reply("review", &Value::Null, retry);
        s.fly = None;
        assert!(s.finished());
        assert_eq!(s.items[0].grade, Some(Grade::Good));
        assert_eq!(s.graded.len(), 1);
        assert_eq!(s.graded[0].op, "correct");
    }

    #[test]
    fn study_regrade_updates_card_key_and_avoids_conflicting_undo() {
        let mut s = Study::new(None, None, vec!["测试包".into()], None, Reveal::Flip);
        let q_tag = s.queue_tag;
        let note = kb_domain::Id(10);
        s.reply(
            "review_queue",
            &json!({
                "new": [
                    { "node": note.to_string(), "card": "#tmp1", "type": "qa", "question": "Q1" },
                    { "node": note.to_string(), "card": "#tmp2", "type": "qa", "question": "Q2" },
                ]
            }),
            q_tag,
        );
        let tags: Vec<u64> = s.cards_waiting.keys().copied().collect();
        for t in tags {
            s.reply("card", &json!({ "type": "qa", "question": "Q", "answer": "A" }), t);
        }
        let _ = s.take_requests();

        // 第 1 张首次评分：发 review（无 regrade），回包返回永久卡片键 c101。
        s.items[0].shown = true;
        s.grade(Grade::Again);
        let reqs = s.take_requests();
        assert_eq!(reqs.len(), 1);
        let Request::Act("review", args1, rev_tag1) = &reqs[0] else { panic!("expected review") };
        assert_eq!(args1["card"], "#tmp1");
        assert!(args1.get("regrade").is_none());
        s.reply("review", &json!({ "node": note.to_string(), "card": "c101", "op": "op_1", "before_state": null }), *rev_tag1);
        assert_eq!(s.items[0].ask.card, "c101");

        // 切到第 1 张改评为 Good：不发冲突的 undo，而是发带 regrade=true 和永久键 c101 的 review。
        s.fly = None;
        s.grade(Grade::Good);
        let reqs2 = s.take_requests();
        assert_eq!(reqs2.len(), 1);
        let Request::Act("review", args2, tag2) = &reqs2[0] else { panic!("expected review") };
        assert_eq!(args2["card"], "c101");
        assert_eq!(args2["grade"], "good");
        assert_eq!(args2["regrade"], true);
        s.reply("review", &Value::Null, *tag2);
        assert_eq!(s.items[0].grade, Some(Grade::Again));
        assert!(s.items[0].shown && s.fly.is_none());
        s.grade(Grade::Good);
        let (args, retry) = only_write(&mut s, "review");
        assert_eq!(args, *args2);
        s.reply("review", &json!({"op":"op_2", "card":"c101"}), retry);
        s.fly = None;
        assert!(s.undo_last());
        let (args, failed) = only_write(&mut s, "undo");
        assert_eq!(args["ops"], json!(["op_2"]));
        s.reply("undo", &Value::Null, failed);
        assert_eq!(s.items[0].grade, Some(Grade::Good));
        assert!(s.undo_last());
        let (args, undo) = only_write(&mut s, "undo");
        assert_eq!(args["ops"], json!(["op_2"]));
        s.reply("undo", &json!({"ok": true}), failed);
        assert_eq!(s.items[0].grade, Some(Grade::Good));
        s.reply("undo", &json!({"ok": true}), undo);
        assert_eq!(s.items[0].grade, Some(Grade::Again));
        assert_eq!(s.items[0].ask.card, "c101");
        assert!(s.items[0].shown && s.undo_last());
        let (args, undo) = only_write(&mut s, "undo");
        assert_eq!(args["ops"], json!(["op_1"]));
        s.reply("undo", &json!({"ok": true}), undo);
        assert_eq!(s.items[0].ask.card, "#tmp1");
        assert!(s.items[0].grade.is_none() && !s.items[0].shown && !s.undo_last());
    }
}
