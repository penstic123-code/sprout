//! 播放（主人 2026-11-27 定，ui-redesign.md「白板编辑规矩」播放）：一块白板或一个框里的卡按读的顺序（play_order.rs）一张张放映。
//! 当前那张大大地放在窗口正中（`place`，kb-scene page `Mode::Focus`）；前后两张缩小、
//! 压一层墨，悬在左右只露一部分；再远的不画。后面整窗压一层深的暖墨（盖住导航和聊天栏，只看卡）。
//! 进：当前那张从它在板上画着的地方飞到中间，罩子和两边的卡同时淡入；退：当前那张飞回它在板上的位置。
//! 镜头从头到尾不动，所以退回来白板还在原处。
//! 换卡：左右键、Home / End、下面那条的 ‹ ›、滚轮、拖着甩一下、点旁边那张。回车或双击中间那张 = 打开可编辑卡片浮窗。
//! 里面还装着东西的（子框）也是一张卡，后面叠两张纸、右上角多一颗"进入"，
//! 回车 / 双击 / "进入"都是走进去接着播它里面的；↑ 或 Esc 先退出这一层，再 Esc 回白板。
//! "第几张"是一根弹簧（kb-motion spring.rs，[motion.spring.play]），值是小数——滑到一半就是 2.5；每张卡的位置、大小、压多深
//! 都只由"它离当前差几张"算出来（`slot`），所以键盘、滚轮、拖动走同一条路，中途改主意不断速度。
//! 每张卡按停下来的样子排好，整块套一层 `Prim::Layer` 只做缩放、位移、透明，不为滑动重新排字。
//! 只读：播放是看，要改字回车打开卡片浮窗。数在 [ui.play]（卡宽借 [ui.focus]），进出时长 [motion] play_view，插值只在 kb-motion。

use std::{collections::HashMap, path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_motion::{Motion, Springs};
use kb_scene::{draw::{Prim, Rect}, page::{self, Mode, Sheet}, sheet};
use kb_theme::{FocusRule, PlayRule, Theme};
use kb_ui::{Cursor, Event, Flags, Icon, Input, Layer, Ui, geom::contains, id::Id as UiId};

use crate::{
    float_bar::enter,
    interact::{DOUBLE_CLICK, DOUBLE_SLOP},
    page_doc::{DocFetch, Origin},
    page_text::PageText,
    play_order::{self, Card},
};

/// 播放中间那张卡停下来在哪：宽不超 card_w、高不超 max_h 倍可用区高，居中摆位。
fn place(r: &FocusRule, area: Rect, from: Rect, height: f32, d: f32) -> Rect {
    let (aw, ah) = (area[2] - area[0], area[3] - area[1]);
    let max_w = (r.card_w * d).min(aw - 2.0 * r.side * d).max(0.0);
    let max_h = (ah * r.max_h).max(0.0);
    let (fw, fh) = (from[2] - from[0], from[3] - from[1]);
    let (w, h) = if fw > 1.0 && fh > 1.0 {
        let ratio = (fh / fw).clamp(0.45, 2.2);
        let mut w = max_w;
        let mut h = w * ratio;
        if h > max_h && max_h > 0.0 {
            w *= max_h / h;
            h = max_h;
        }
        (w, h)
    } else {
        (max_w, height.min(max_h))
    };
    let (x, y) = (area[0] + (aw - w) / 2.0, area[1] + (ah - h) / 2.0);
    [x, y, x + w, y + h]
}

/// 弹簧的 key（只有一根）。
const POS: u64 = 0;
/// 指针按下后挪不到这么多（逻辑像素）松手算点，不算拖。是"手抖"的界，和白板上点 / 拖的阈值同一个意思。
const CLICK: f32 = 4.0;

#[derive(Default)]
pub struct PlayView {
    open: Option<Open>,
    pos: Springs,
    /// 进出：0 = 没开，1 = 开好；罩子和两边的卡一起淡。
    show: Motion<f32>,
    /// 当前那张进出时飞的屏幕矩形（板上 ↔ 中间）。
    fly: Motion<[f32; 4]>,
    /// 页从后台取（page_doc.rs），一张卡一份；只留当前前后两张以内的。
    docs: HashMap<Id, DocFetch>,
    /// 每张卡的内容多高（上一帧画出来的；没有 = 还没量）。
    heights: HashMap<Id, f32>,
    text: PageText,
    photos: Vec<(usize, [f32; 2])>,
    items: Vec<Prim>,
    last: Option<f64>,
    /// 左上返回钮的悬停名要量字宽。
    measure: crate::measure::Measure,
}

struct Open {
    /// 一层一层：最外面是开始播的那块，走进子框压一层。
    levels: Vec<Level>,
    closing: bool,
    /// 当前那张正在板上和中间之间飞（进来、退回去）；飞完就按 `slot` 摆。
    flying: bool,
    drag: Option<Drag>,
    /// 滚轮攒着的量（屏幕像素），够 [ui.play] wheel 换一张。
    wheel: f32,
    /// 当前那张往下翻了多少（换卡归零）。
    scroll: f32,
    /// 上一次点在中间那张上（时刻、位置）：第二下够快够近就是双击。
    tap: Option<(f64, [f32; 2])>,
    /// 要聚焦看的那张（回车、双击中间那张），调用方取走（`take_focus`）。
    focus: bool,
    /// 中间那张上一帧画在哪（聚焦看从这里飞出来、落回这里）。
    centre: Option<Rect>,
    /// 这一趟飞的两头（从哪、到哪）：起飞那一帧定下。
    ends: Option<(Rect, Rect)>,
}

struct Level {
    cards: Vec<Card>,
    /// 停在第几张（弹簧的目标）。
    at: usize,
}

struct Drag {
    from: [f32; 2],
    /// 按下时弹簧在哪。
    pos: f32,
    moved: bool,
}

/// 一帧要的东西。area：播放铺的那块（整窗，屏幕像素）；layer：画在哪一层（导航之上）。
/// card：当前那张这一帧画在板上的哪里（进出时从这里飞、飞回这里；看不见就是 None，只淡入淡出）。
/// hide：聚焦看正开着这张（从播放里打开的）：它不画、播放不接指针，关掉落回来再接着播。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub area: Rect,
    pub win: [f32; 2],
    pub input: &'a Input,
    pub root: Option<&'a Path>,
    pub now: f64,
    pub reduced: bool,
    pub dpr: f32,
    pub layer: Layer,
    pub card: Option<Rect>,
    pub hide: Option<Id>,
}

/// 停在第几张（弹簧的目标）；没开是 0。
fn level_at(open: &Option<Open>) -> f32 {
    open.as_ref().and_then(|o| o.levels.last()).map_or(0.0, |l| l.at as f32)
}

fn id() -> UiId {
    UiId::new("play_view")
}

/// 离当前差 o 张（小数）的卡：缩放、横移（屏幕像素）、压多深的墨（退到暗处）、整张透明。pitch：相邻两张中心的距离。
/// 一张以内从中间那张的样子平滑变到两边那张的样子（纸不透明，只压墨，后面不透过来）；一张到两张之间接着往外走、淡到没有。
fn slot(o: f32, r: &PlayRule, pitch: f32) -> (f32, f32, f32, f32) {
    let t = o.abs().min(1.0);
    let scale = 1.0 + (r.side_scale - 1.0) * t;
    (scale, o * pitch, r.side_shade * t, (2.0 - o.abs()).clamp(0.0, 1.0))
}

/// 把按 settled 排好的一张映到 to（只有缩放和位移，同聚焦看飞的那一下）。
fn map(settled: Rect, to: Rect) -> [f32; 6] {
    let k = [(to[2] - to[0]) / (settled[2] - settled[0]), (to[3] - to[1]) / (settled[3] - settled[1])];
    [k[0], 0.0, 0.0, k[1], to[0] - k[0] * settled[0], to[1] - k[1] * settled[1]]
}

impl PlayView {
    /// 开始播 frame（框的实例；None = 根空间）里的卡，从 start 那张开始（没给就从第一张）；里面什么都没有就不开。
    pub fn open(&mut self, snap: &Snapshot, theme: &Theme, frame: Option<Id>, start: Option<Id>) {
        let cards = play_order::cards(snap, frame, theme.ui.play.row as f64);
        if cards.is_empty() {
            return;
        }
        let at = start.and_then(|s| cards.iter().position(|c| c.inst == s)).unwrap_or(0);
        (self.pos, self.show, self.fly, self.last) = (Springs::default(), Motion::default(), Motion::default(), None);
        self.open = Some(Open { levels: vec![Level { cards, at }], closing: false, flying: true, drag: None, wheel: 0.0, scroll: 0.0, tap: None, focus: false, centre: None, ends: None });
    }

    /// 开着、没在退：白板的快捷键不管，键盘归播放。
    pub fn active(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
    }

    /// 开着（含退的途中）：导航、聊天栏退下，板上那张空着。
    pub fn shown(&self) -> bool {
        self.open.is_some()
    }

    /// 板上空着的那张：当前那张（退回去的途中也空着，落下才露出来）。
    pub fn hidden(&self) -> Option<Id> {
        let l = self.open.as_ref()?.levels.last()?;
        Some(l.cards[l.at].inst)
    }

    /// 退回白板（当前那张飞回板上）；返回刚才是不是开着。去别的页时也走它。
    pub fn close(&mut self) -> bool {
        let Some(o) = self.open.as_mut().filter(|o| !o.closing) else { return false };
        (o.closing, o.flying, o.drag, o.ends) = (true, true, None, None);
        self.fly = Motion::default();
        true
    }

    /// Esc：在子框里先退出这一层，否则退回白板；返回刚才是不是开着。
    pub fn escape(&mut self) -> bool {
        self.up() || self.close()
    }

    /// ↑：在子框里退出这一层；返回退了没有。
    pub fn up(&mut self) -> bool {
        let Some(o) = self.open.as_mut().filter(|o| !o.closing && o.levels.len() > 1) else { return false };
        o.levels.pop();
        o.scroll = 0.0;
        self.pos = Springs::default();
        true
    }

    /// 往前 / 往后换 by 张（左右键、‹ ›、Home / End 给一个很大的数），到头就停。
    pub fn step(&mut self, by: i32) {
        if let Some(o) = self.open.as_mut().filter(|o| !o.closing) {
            let l = o.levels.last_mut().expect("至少一层");
            let at = (l.at as i64 + by as i64).clamp(0, l.cards.len() as i64 - 1) as usize;
            if at != l.at {
                (l.at, o.scroll) = (at, 0.0);
            }
        }
    }

    /// 回车、双击中间那张：子框就走进去，别的卡交给聚焦看（调用方 `take_focus` 取）。
    pub fn open_current(&mut self, snap: &Snapshot, theme: &Theme) {
        let Some(o) = self.open.as_mut().filter(|o| !o.closing) else { return };
        let l = o.levels.last().expect("至少一层");
        let c = l.cards[l.at];
        let inside = if c.inner { play_order::cards(snap, Some(c.inst), theme.ui.play.row as f64) } else { Vec::new() };
        if inside.is_empty() {
            o.focus = true;
        } else {
            o.levels.push(Level { cards: inside, at: 0 });
            o.scroll = 0.0;
            self.pos = Springs::default();
        }
    }

    /// 要聚焦看的那张（实例、笔记、它此刻在中间画着的矩形）：取一次就清。
    pub fn take_focus(&mut self) -> Option<(Id, Id, Rect)> {
        let o = self.open.as_mut()?;
        if !std::mem::take(&mut o.focus) {
            return None;
        }
        let l = o.levels.last()?;
        Some((l.cards[l.at].inst, l.cards[l.at].node, o.centre?))
    }

    /// 这一帧点了什么：‹ › 换卡，"进入"走进子框，↑ 退出这一层。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot, theme: &Theme) {
        for e in events {
            match *e {
                Event::Clicked(i) if i == id().part("prev") => self.step(-1),
                Event::Clicked(i) if i == id().part("next") => self.step(1),
                Event::Clicked(i) if i == id().part("enter") => self.open_current(snap, theme),
                Event::Clicked(i) if i == id().part("up") => _ = self.up(),
                Event::Clicked(i) if i == id().part("back") => _ = self.escape(),
                _ => {}
            }
        }
    }

    /// 画这一帧；返回还要不要接着画（在飞、在滑、在淡、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let Some(o) = self.open.as_mut() else { return false };
        let (d, r, fr) = (f.dpr, &f.theme.ui.play, &f.theme.ui.focus);
        let dt = self.last.map_or(0.0, |l| (f.now - l).max(0.0)) as f32;
        self.last = Some(f.now);
        let n = o.levels.last().expect("至少一层").cards.len();

        // 中间那张的宽（各张一样宽，高随内容、至少 min_h 倍宽）、相邻两张中心的距离：旁边那张的内边离中间那张 side_gap。
        let probe = place(fr, f.area, [0.0; 4], f32::MAX, d);
        let w = probe[2] - probe[0];
        let fit = |h: f32| place(fr, f.area, [0.0; 4], h.max(w * r.min_h), d);
        let pitch = w / 2.0 + r.side_gap * d + w * r.side_scale / 2.0;

        // 页：当前前后两张以内的交后台取，别的丢掉。
        let spring = f.theme.spring("play");
        self.pos.reduced = f.reduced;
        let level = o.levels.last().expect("至少一层");
        let before = self.pos.drive(POS, level.at as f32, spring, 0.0);
        let near = |i: usize, p: f32| (i as f32 - p).abs() < 2.0;
        let want: Vec<Card> = (0..n).filter(|&i| near(i, before) || i == level.at).map(|i| level.cards[i]).collect();
        self.docs.retain(|node, _| want.iter().any(|c| c.node == *node));
        let mut busy = false;
        for c in &want {
            let fetch = self.docs.entry(c.node).or_default();
            fetch.poll(c.node, Origin::Card(c.inst), f.snap, f.theme, None, f.root);
            busy |= fetch.busy();
        }

        // 指针：聚焦看开着、在退的途中都不接。
        let rect_of = |heights: &HashMap<Id, f32>, c: &Card| fit(heights.get(&c.node).copied().unwrap_or(0.0));
        let live = f.hide.is_none() && !o.closing;
        let pos = if live { self.pointer(ui, f, pitch, dt, &rect_of) } else { self.pos.drive(POS, level_at(&self.open), spring, dt) };
        if self.open.as_ref().and_then(|o| o.levels.last().and(o.drag.as_ref())).is_some_and(|g| g.moved) {
            ui.cursor_hold(Cursor::Grabbing);
        }
        let Some(o) = self.open.as_mut() else { return true };
        let (at, current) = {
            let l = o.levels.last().expect("至少一层");
            (l.at, l.cards[l.at])
        };
        let settled = (pos - at as f32).abs() < 1e-3 && o.drag.is_none();

        // 进出：罩子、两边的卡淡入淡出；当前那张在板上和中间之间飞（板上看不见就原地淡）。
        let spec = f.theme.transition("play_view");
        (self.show.reduced, self.fly.reduced) = (f.reduced, f.reduced);
        let show = self.show.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        let home = rect_of(&self.heights, &current);
        let board = f.card.unwrap_or(home);
        let fly = if o.flying {
            // 两头在起飞那一帧定下就不再跟着变（板上的矩形、中间那张的高后几帧还会微调，跟着变过渡会一直重来）。
            let (from, to) = *o.ends.get_or_insert(if o.closing { (o.centre.unwrap_or(home), board) } else { (board, home) });
            let at = self.fly.drive_from(0, from, to, spec, f.now);
            o.flying = at != to || o.closing;
            Some(at).filter(|_| f.card.is_some())
        } else {
            None
        };
        if o.closing && show == 0.0 {
            self.open = None;
            self.docs.clear();
            return true;
        }

        // 画：远的先画，中间那张最后（压在上面）。
        let cards = &o.levels.last().expect("至少一层").cards;
        let mut order: Vec<usize> = (0..n).filter(|&i| near(i, pos)).collect();
        order.sort_by(|&a, &b| (b as f32 - pos).abs().total_cmp(&(a as f32 - pos).abs()));
        let (items, photos, text, heights, docs) = (&mut self.items, &mut self.photos, &mut self.text, &mut self.heights, &self.docs);
        let mut centre = None;
        for i in order {
            let c = cards[i];
            let mine = i == at;
            if mine && f.hide == Some(c.inst) {
                centre = o.centre;
                continue;
            }
            let Some(doc) = docs.get(&c.node).and_then(|f| f.doc()).cloned() else { continue };
            let sheet = |rect: Rect, scroll: f32| Sheet { rect, settled: rect, mode: Mode::Focus, scroll, alpha: 1.0, dpr: d, screen_h: f.win[1], edit: None, folded: None, pointer: None, sounds: kb_scene::skins::Sounds::default() };
            let h = match heights.get(&c.node) {
                Some(&h) => h,
                None => {
                    // 第一次：按最高的卡量一遍内容多高，之后用上一帧画出来的（同聚焦看）。
                    let h = page::paint(items, f.theme, &doc, &sheet(probe, 0.0), text, photos).height;
                    items.clear();
                    heights.insert(c.node, h);
                    h
                }
            };
            let rect = fit(h);
            let (s, dx, shade, alpha) = slot(i as f32 - pos, r, pitch);
            let [cx, cy] = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            let to = [cx - (cx - rect[0]) * s + dx, cy - (cy - rect[1]) * s, cx + (rect[2] - cx) * s + dx, cy + (rect[3] - cy) * s];
            // 飞着的当前那张不跟着淡（它从板上来、回板上去）；别的随罩子淡。
            let (to, alpha) = match fly.filter(|_| mine) {
                Some(at) => (at, 1.0),
                None => (to, alpha * show),
            };
            if mine {
                centre = Some(to);
            }
            items.push(Prim::Layer { clip: [0.0, 0.0, f.win[0], f.win[1]], alpha, transform: map(rect, to) });
            if c.inner {
                // 里面还放着东西的：后面错开叠两张纸（同收起的框"叠着几张纸"），一眼看出能走进去。越往下越暗一点
                //（墨取罩子的颜色、不透明，纸不透出后面）：每张压旁边那张墨的一半。
                let radius = sheet::radius(&doc.paper, d, rect);
                let corner = sheet::corner(doc.paper.corner, radius, rect, f.theme.lod.corner * d);
                let ink = r.shade;
                for k in (1..=2).rev() {
                    let off = r.stack * d * k as f32;
                    let fill = doc.paper.fill.mix(ink, r.side_shade * 0.5 * k as f32).0;
                    items.push(Prim::Fill { rect: [rect[0] + off, rect[1] + off, rect[2] + off, rect[3] + off], radius, corner, color: fill });
                }
            }
            let drawn = page::paint(items, f.theme, &doc, &sheet(rect, if mine { o.scroll } else { 0.0 }), text, photos);
            if shade > 0.0 {
                let radius = sheet::radius(&doc.paper, d, rect);
                let corner = sheet::corner(doc.paper.corner, radius, rect, f.theme.lod.corner * d);
                let v = r.shade.0;
                items.push(Prim::Fill { rect, radius, corner, color: [v[0], v[1], v[2], shade] });
            }
            items.push(Prim::Unlayer);
            heights.insert(c.node, drawn.height);
        }
        o.centre = centre;

        let nested = o.levels.len() > 1;
        let (inner, closing) = (current.inner, o.closing);
        let rest = settled && !o.flying && f.hide.is_none();
        ui.layer(f.layer, |ui| {
            let v = r.veil.0;
            ui.prims([Prim::Fill { rect: f.area, radius: 0.0, corner: 1.0, color: [v[0], v[1], v[2], v[3] * show] }]);
            ui.prims(items.drain(..));
            ui.claim(f.area);
            if closing || !rest {
                return;
            }
            // 子框：停稳了右上角出"进入"（同选中文件夹时那颗）。
            if let Some(rect) = centre.filter(|_| inner) {
                enter::button(ui, f.theme, id().part("enter"), rect, Icon::Enter, d);
            }
            // 下面那条：‹ 3 / 12 ›，到头那颗灰掉；在子框里左边多一颗 ↑ 退出这一层（同 Esc）。
            let [bw, bh] = ui.size("play_bar");
            let mx = (f.area[0] + f.area[2]) / 2.0;
            let bar = [mx - bw / 2.0, f.area[3] - r.bar_gap * d - bh, mx + bw / 2.0, f.area[3] - r.bar_gap * d];
            ui.surface(id().part("bar"), bar, "play_bar");
            let pad = f.theme.ui_style("play_bar", &[]).padding * d;
            let [iw, ih] = ui.size("icon_button");
            let y = (bar[1] + bar[3] - ih) / 2.0;
            let prev = [bar[0] + pad, y, bar[0] + pad + iw, y + ih];
            let next = [bar[2] - pad - iw, y, bar[2] - pad, y + ih];
            ui.icon_button(id().part("prev"), prev, Icon::ChevronLeft, Flags { disabled: at == 0, ..Flags::default() });
            ui.icon_button(id().part("next"), next, Icon::ChevronRight, Flags { disabled: at + 1 == n, ..Flags::default() });
            ui.label_centered([prev[2], bar[1], next[0], bar[3]], &format!("{} / {}", at + 1, n), "play_count");
            crate::page_head::back(ui, f.theme, id().part("back"), crate::page_shell::back(f.theme, d), &mut self.measure);
            if nested {
                let [rw, rh] = ui.size("round_button");
                let cy = (bar[1] + bar[3]) / 2.0;
                let up = [bar[0] - 3.0 * pad - rw, cy - rh / 2.0, bar[0] - 3.0 * pad, cy + rh / 2.0];
                ui.icon_button_as(id().part("up"), up, Icon::ChevronUp, "round_button", Flags::default());
            }
        });
        busy | self.show.sweep() | self.fly.sweep() | self.pos.sweep() | (centre.is_none() && !closing)
    }

    /// 指针：拖（位置跟手，拖过头有阻力，松手按速度往前看一点落到最近那张）、点旁边那张换过去、双击中间那张聚焦看、
    /// 点空处退回白板、滚轮（中间那张放不下时先在卡里翻，否则攒够一格换一张）。返回弹簧此刻在第几张。
    fn pointer(&mut self, ui: &Ui, f: &In, pitch: f32, dt: f32, rect_of: &dyn Fn(&HashMap<Id, f32>, &Card) -> Rect) -> f32 {
        let (d, r) = (f.dpr, &f.theme.ui.play);
        let spring = f.theme.spring("play");
        let o = self.open.as_mut().expect("开着才问指针");
        let level = o.levels.last_mut().expect("至少一层");
        let n = level.cards.len();
        let here = |p: [f32; 2]| contains(f.area, p) && ui.top(p) == f.layer;
        let now_pos = self.pos.drive(POS, level.at as f32, spring, 0.0);
        if f.input.pressed && let Some(p) = f.input.pointer.filter(|&p| here(p)) {
            o.drag = Some(Drag { from: p, pos: now_pos, moved: false });
        }
        let pos = match (&mut o.drag, f.input.pointer) {
            (Some(g), Some(p)) if f.input.down => {
                let dx = p[0] - g.from[0];
                g.moved |= dx.abs().max((p[1] - g.from[1]).abs()) > CLICK * d;
                let raw = g.pos - dx / pitch;
                let edge = raw.clamp(0.0, (n - 1) as f32);
                self.pos.hold(POS, edge + (raw - edge) * r.rubber, dt)
            }
            _ => self.pos.drive(POS, level.at as f32, spring, dt),
        };
        if let Some(g) = o.drag.take_if(|_| !f.input.down) {
            if g.moved {
                let ahead = pos + self.pos.velocity(POS) * r.fling;
                let at = ahead.round().clamp(0.0, (n - 1) as f32) as usize;
                if at != level.at {
                    (level.at, o.scroll) = (at, 0.0);
                }
            } else if let Some(p) = f.input.pointer {
                // 点：点在旁边那张上就换到它；点在中间那张上，第二下够快够近就是双击；点在空处退回白板。
                let hit = (0..n).filter(|&i| (i as f32 - pos).abs() < 1.5).find(|&i| {
                    let rect = rect_of(&self.heights, &level.cards[i]);
                    let (s, dx, ..) = slot(i as f32 - pos, r, pitch);
                    let c = [(rect[0] + rect[2]) / 2.0 + dx, (rect[1] + rect[3]) / 2.0];
                    let (hw, hh) = ((rect[2] - rect[0]) * s / 2.0, (rect[3] - rect[1]) * s / 2.0);
                    contains([c[0] - hw, c[1] - hh, c[0] + hw, c[1] + hh], p)
                });
                match hit {
                    Some(i) if i != level.at => (level.at, o.scroll, o.tap) = (i, 0.0, None),
                    Some(_) => {
                        let again = o.tap.take().is_some_and(|(t, q)| f.now - t <= DOUBLE_CLICK.as_secs_f64() && (p[0] - q[0]).hypot(p[1] - q[1]) <= DOUBLE_SLOP as f32 * d);
                        if again {
                            o.focus = true;
                        } else {
                            o.tap = Some((f.now, p));
                        }
                    }
                    None => {
                        (o.closing, o.flying, o.ends) = (true, true, None);
                        self.fly = Motion::default();
                    }
                }
            }
        }
        // 滚轮：中间那张放不下且停稳了，指针在它上面就在卡里翻；否则攒着换卡。
        let cur = rect_of(&self.heights, &level.cards[level.at]);
        let room = (self.heights.get(&level.cards[level.at].node).copied().unwrap_or(0.0) - (cur[3] - cur[1])).max(0.0);
        let still = (pos - level.at as f32).abs() < 1e-3 && o.drag.is_none();
        if f.input.wheel != 0.0 && f.input.pointer.is_some_and(here) {
            if f.input.pointer.is_some_and(|p| contains(cur, p)) && room > 0.0 && still {
                o.scroll = (o.scroll + f.input.wheel).clamp(0.0, room);
            } else {
                o.wheel += f.input.wheel;
                if o.wheel.abs() >= r.wheel * d {
                    let at = (level.at as i32 + o.wheel.signum() as i32).clamp(0, n as i32 - 1) as usize;
                    o.wheel = 0.0;
                    if at != level.at {
                        (level.at, o.scroll) = (at, 0.0);
                    }
                }
            }
        }
        pos
    }
}
