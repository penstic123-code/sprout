//! 播放（主人 2026-11-27："怎么播放一个白板里面的卡片？可以左右切换的那种，其他的在左右悬空"）：
//! 一块白板或一个框里的卡按读的顺序（play_order.rs）一张张放映。当前那张大大地放在露出来的白板正中，宽高、排版和聚焦看同一份
//! （focus_view.rs `place`，kb-scene page `Mode::Focus`）；前后两张缩小、变淡，悬在左右只露一部分；再远的不画。
//! 左右键、下面那条的 ‹ ›、滚轮、拖着甩一下、点旁边那张都换卡；Esc 回白板，白板不动（镜头没走过），所以回到原处。
//! 里面还装着东西的（子框）也是一张卡，右上角多一颗"进入"，进去接着播它里面的，Esc 先退出这一层。
//! "第几张"是一根弹簧（kb-motion spring.rs，[motion.spring.play]），值是小数——滑到一半就是 2.5；每张卡的位置、大小、淡多少
//! 都只由"它离当前差几张"算出来（`slot`），所以键盘、滚轮、拖动走的是同一条路，中途改主意不断速度。
//! 每张卡按停下来的样子排好，整块套一层 `Prim::Layer` 只做缩放、位移、透明（同聚焦看的 FLIP），不为滑动重新排字。
//! 只读：播放是看，不改字；要改就 Esc 回去双击。数在 [ui.play]（卡宽高借 [ui.focus]），进出时长 [motion] play_view。

use std::{collections::HashMap, path::Path, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_motion::{Motion, Springs};
use kb_scene::{draw::{Prim, Rect}, page::{self, Mode, Sheet}, sheet};
use kb_theme::{PlayRule, Rgba, Theme};
use kb_ui::{Event, Flags, Icon, Input, Ui, geom::contains, id::Id as UiId};

use crate::{
    float_bar::enter,
    focus_view::place,
    layers::COVER,
    page_doc::DocFetch,
    page_text::PageText,
    page_view::Origin,
    play_order::{self, Card},
};

/// 弹簧的 key（只有一根）。
const POS: u64 = 0;
/// 指针按下后挪不到这么多（逻辑像素）松手算点，不算拖。是"手抖"的界，和别处的点 / 拖阈值同一个意思。
const CLICK: f32 = 4.0;

#[derive(Default)]
pub struct PlayView {
    open: Option<Open>,
    pos: Springs,
    /// 进出：0 = 没开，1 = 开好；罩子和卡一起淡。
    show: Motion<f32>,
    /// 页从后台取（page_doc.rs），一张卡一份；只留当前前后两张以内的。
    docs: HashMap<Id, DocFetch>,
    /// 每张卡的内容多高（上一帧画出来的；没有 = 还没量）。
    heights: HashMap<Id, f32>,
    text: PageText,
    photos: Vec<(usize, [f32; 2])>,
    items: Vec<Prim>,
    last: Option<f64>,
}

struct Open {
    /// 一层一层：最外面是开始播的那块，走进子框压一层。
    levels: Vec<Level>,
    closing: bool,
    drag: Option<Drag>,
    /// 滚轮攒着的量（屏幕像素），够 [ui.play] wheel 换一张。
    wheel: f32,
    /// 当前那张往下翻了多少（换卡归零）。
    scroll: f32,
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

/// 一帧要的东西。area：白板露出来的那块（屏幕像素）。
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
}

fn id() -> UiId {
    UiId::new("play_view")
}

/// 离当前差 o 张（小数）的卡：缩放、横移（屏幕像素）、压多深的墨（退到暗处）、整张透明。pitch：相邻两张中心的距离。
/// 一张以内从中间那张的样子平滑变到两边那张的样子（纸不透明，只压墨，后面的白板不透过来）；一张到两张之间接着往外走、淡到没有。
fn slot(o: f32, r: &PlayRule, pitch: f32) -> (f32, f32, f32, f32) {
    let t = o.abs().min(1.0);
    let scale = 1.0 + (r.side_scale - 1.0) * t;
    (scale, o * pitch, r.side_shade * t, (2.0 - o.abs()).clamp(0.0, 1.0))
}

impl PlayView {
    /// 开始播 frame（框的实例；None = 根空间）里的卡，从 start 那张开始（没给就从第一张）；里面什么都没有就不开。
    pub fn open(&mut self, snap: &Snapshot, theme: &Theme, frame: Option<Id>, start: Option<Id>) {
        let cards = play_order::cards(snap, frame, theme.ui.play.row as f64);
        if cards.is_empty() {
            return;
        }
        let at = start.and_then(|s| cards.iter().position(|c| c.inst == s)).unwrap_or(0);
        (self.pos, self.show, self.last) = (Springs::default(), Motion::default(), None);
        self.open = Some(Open { levels: vec![Level { cards, at }], closing: false, drag: None, wheel: 0.0, scroll: 0.0 });
    }

    pub fn active(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
    }

    /// Esc：在子框里先退出这一层，否则淡出回白板；返回刚才是不是开着。
    pub fn escape(&mut self) -> bool {
        let Some(o) = self.open.as_mut().filter(|o| !o.closing) else { return false };
        if o.levels.len() > 1 {
            o.levels.pop();
            self.pos = Springs::default();
            o.scroll = 0.0;
        } else {
            o.closing = true;
        }
        true
    }

    /// 往前 / 往后换一张（左右键、‹ ›），到头就停。
    pub fn step(&mut self, by: i32) {
        if let Some(o) = self.open.as_mut().filter(|o| !o.closing) {
            let l = o.levels.last_mut().expect("至少一层");
            let at = (l.at as i32 + by).clamp(0, l.cards.len() as i32 - 1) as usize;
            if at != l.at {
                (l.at, o.scroll) = (at, 0.0);
            }
        }
    }

    /// 走进当前那张（它里面还放着东西时）：压一层，从它里面的第一张开始。
    pub fn enter(&mut self, snap: &Snapshot, theme: &Theme) {
        let Some(o) = self.open.as_mut().filter(|o| !o.closing) else { return };
        let l = o.levels.last().expect("至少一层");
        let c = l.cards[l.at];
        let cards = play_order::cards(snap, Some(c.inst), theme.ui.play.row as f64);
        if c.inner && !cards.is_empty() {
            o.levels.push(Level { cards, at: 0 });
            self.pos = Springs::default();
            o.scroll = 0.0;
        }
    }

    /// 这一帧点了什么：‹ › 换卡，"进入"走进子框。
    pub fn handle(&mut self, events: &[Event], snap: &Snapshot, theme: &Theme) {
        for e in events {
            match *e {
                Event::Clicked(i) if i == id().part("prev") => self.step(-1),
                Event::Clicked(i) if i == id().part("next") => self.step(1),
                Event::Clicked(i) if i == id().part("enter") => self.enter(snap, theme),
                Event::Clicked(i) if i == id().part("up") => _ = self.escape(),
                _ => {}
            }
        }
    }

    /// 画这一帧（COVER 层）；返回还要不要接着画（在滑、在淡、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let Some(o) = self.open.as_mut() else { return false };
        let (d, r, fr) = (f.dpr, &f.theme.ui.play, &f.theme.ui.focus);
        let dt = self.last.map_or(0.0, |l| (f.now - l).clamp(0.0, 0.1)) as f32;
        self.last = Some(f.now);

        let spec = f.theme.transition("play_view");
        self.show.reduced = f.reduced;
        let show = self.show.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        if o.closing && show == 0.0 {
            self.open = None;
            self.docs.clear();
            return true;
        }
        let level = o.levels.last_mut().expect("至少一层");
        let n = level.cards.len();

        // 中间那张的宽（各张一样宽，高随内容）、相邻两张中心的距离：旁边那张的内边离中间那张 side_gap。
        let probe = place(fr, f.area, f32::MAX, d);
        let w = probe[2] - probe[0];
        // 卡至少有一张卡的样子（宽的 min_h 倍高），一句话的卡不会扁成一条。
        let fit = |h: f32| place(fr, f.area, h.max(w * r.min_h), d);
        let pitch = w / 2.0 + r.side_gap * d + w * r.side_scale / 2.0;

        // 拖：位置直接跟手（拖过头有阻力），松手按速度往前看一点，落到最近的那张。
        let p_now = self.pos.drive(POS, level.at as f32, f.theme.spring("play"), 0.0);
        if f.input.pressed && !o.closing {
            if let Some(p) = f.input.pointer.filter(|&p| contains(f.area, p) && ui.top(p) == COVER) {
                o.drag = Some(Drag { from: p, pos: p_now, moved: false });
            }
        }
        self.pos.reduced = f.reduced;
        let pos = match (&mut o.drag, f.input.pointer) {
            (Some(g), Some(p)) if f.input.down => {
                let dx = p[0] - g.from[0];
                g.moved |= dx.abs().max((p[1] - g.from[1]).abs()) > CLICK * d;
                let raw = g.pos - dx / pitch;
                let edge = raw.clamp(0.0, (n - 1) as f32);
                self.pos.hold(POS, edge + (raw - edge) * r.rubber, dt)
            }
            _ => self.pos.drive(POS, level.at as f32, f.theme.spring("play"), dt),
        };
        if let Some(g) = o.drag.take_if(|_| !f.input.down) {
            if g.moved {
                let ahead = pos + self.pos.velocity(POS) * r.fling;
                let at = ahead.round().clamp(0.0, (n - 1) as f32) as usize;
                if at != level.at {
                    (level.at, o.scroll) = (at, 0.0);
                }
            } else if let Some(p) = f.input.pointer {
                // 点：点在旁边那张上就换到它，点在罩子空处回白板，点在中间那张上不管。
                let o_at = |i: usize| i as f32 - pos;
                let hit = (0..n).filter(|&i| o_at(i).abs() < 1.5).find(|&i| {
                    let h = self.heights.get(&level.cards[i].node).copied().unwrap_or(0.0);
                    let rect = fit(h);
                    let (s, dx, ..) = slot(o_at(i), r, pitch);
                    let c = [(rect[0] + rect[2]) / 2.0 + dx, (rect[1] + rect[3]) / 2.0];
                    let (hw, hh) = ((rect[2] - rect[0]) * s / 2.0, (rect[3] - rect[1]) * s / 2.0);
                    contains([c[0] - hw, c[1] - hh, c[0] + hw, c[1] + hh], p)
                });
                match hit {
                    Some(i) if i != level.at => (level.at, o.scroll) = (i, 0.0),
                    Some(_) => {}
                    None => o.closing = true,
                }
            }
        }

        // 页：当前前后两张以内的交后台取，别的丢掉。
        let near = |i: usize| (i as f32 - pos).abs() < 2.0;
        let want: Vec<usize> = (0..n).filter(|&i| near(i) || i == level.at).collect();
        self.docs.retain(|node, _| want.iter().any(|&i| level.cards[i].node == *node));
        let mut busy = false;
        for &i in &want {
            let c = level.cards[i];
            let fetch = self.docs.entry(c.node).or_default();
            fetch.poll(c.node, Origin::Card(c.inst), f.snap, f.theme, f.root);
            busy |= fetch.busy();
        }

        // 当前那张：滚轮在卡里翻（内容比卡高时），翻不动或卡不高就攒着换卡。
        let current = level.cards[level.at];
        let cur_h = self.heights.get(&current.node).copied().unwrap_or(0.0);
        let cur_rect = fit(cur_h);
        let room = (cur_h - (cur_rect[3] - cur_rect[1])).max(0.0);
        let settled = (pos - level.at as f32).abs() < 1e-3 && o.drag.is_none();
        if f.input.wheel != 0.0 && !o.closing && f.input.pointer.is_some_and(|p| contains(f.area, p) && ui.top(p) == COVER) {
            let over = f.input.pointer.is_some_and(|p| contains(cur_rect, p));
            if over && room > 0.0 && settled {
                o.scroll = (o.scroll + f.input.wheel).clamp(0.0, room);
            } else {
                o.wheel += f.input.wheel;
                let need = r.wheel * d;
                if o.wheel.abs() >= need {
                    let by = o.wheel.signum() as i32;
                    o.wheel = 0.0;
                    let at = (level.at as i32 + by).clamp(0, n as i32 - 1) as usize;
                    if at != level.at {
                        (level.at, o.scroll) = (at, 0.0);
                    }
                }
            }
        }

        // 画：远的先画，中间那张最后（压在上面）。进出时整块淡、轻轻缩一点。
        let mut order: Vec<usize> = (0..n).filter(|&i| near(i)).collect();
        order.sort_by(|&a, &b| (b as f32 - pos).abs().total_cmp(&(a as f32 - pos).abs()));
        let enter_scale = 1.0 - (1.0 - show) * (1.0 - r.side_scale) * 0.25;
        let (items, photos, text, heights) = (&mut self.items, &mut self.photos, &mut self.text, &mut self.heights);
        let mut current_rect = None;
        for i in order {
            let c = level.cards[i];
            let Some(doc) = self.docs.get(&c.node).and_then(|f| f.doc()).cloned() else { continue };
            let sheet = |rect: Rect, scroll: f32| Sheet { rect, settled: rect, mode: Mode::Focus, scroll, alpha: 1.0, dpr: d, screen_h: f.win[1], edit: None };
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
            let s = s * enter_scale;
            let [cx, cy] = [(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0];
            items.push(Prim::Layer { clip: [0.0, 0.0, f.win[0], f.win[1]], alpha: alpha * show, transform: [s, 0.0, 0.0, s, cx - s * cx + dx, cy - s * cy] });
            if c.inner {
                // 里面还放着东西的：后面错开叠两张纸（同收起的框"叠着几张纸"），一眼看出能走进去。
                let radius = sheet::radius(&doc.paper, d, rect);
                let corner = sheet::corner(doc.paper.corner, radius, rect, f.theme.lod.corner * d);
                for k in (1..=2).rev() {
                    let off = r.stack * d * k as f32;
                    let under = [rect[0] + off, rect[1] + off, rect[2] + off, rect[3] + off];
                    // 越往下越暗一点（墨取罩子的颜色、不透明，纸不透出白板）：每张压旁边那张墨的一半。
                    let ink = Rgba([r.veil.0[0], r.veil.0[1], r.veil.0[2], 1.0]);
                    let fill = doc.paper.fill.mix(ink, r.side_shade * 0.5 * k as f32).0;
                    items.push(Prim::Fill { rect: under, radius, corner, color: fill });
                }
            }
            let scroll = if i == level.at { o.scroll } else { 0.0 };
            let drawn = page::paint(items, f.theme, &doc, &sheet(rect, scroll), text, photos);
            if shade > 0.0 {
                let radius = sheet::radius(&doc.paper, d, rect);
                let corner = sheet::corner(doc.paper.corner, radius, rect, f.theme.lod.corner * d);
                let v = r.veil.0;
                items.push(Prim::Fill { rect, radius, corner, color: [v[0], v[1], v[2], shade] });
            }
            items.push(Prim::Unlayer);
            heights.insert(c.node, drawn.height);
            if i == level.at {
                current_rect = Some(rect);
            }
        }

        let nested = o.levels.len() > 1;
        let level = o.levels.last().expect("至少一层");
        let (at, inner) = (level.at, level.cards[level.at].inner);
        let closing = o.closing;
        ui.layer(COVER, |ui| {
            let v = r.veil.0;
            ui.prims([Prim::Fill { rect: f.area, radius: 0.0, corner: 1.0, color: [v[0], v[1], v[2], v[3] * show] }]);
            ui.prims(items.drain(..));
            if closing {
                ui.claim(f.area);
                return;
            }
            // 子框：停稳了右上角出"进入"（同选中文件夹时那颗）。
            if let Some(rect) = current_rect.filter(|_| inner && settled) {
                enter::button(ui, f.theme, id().part("enter"), rect, Icon::Enter, d);
            }
            // 下面那条：‹ 3 / 12 ›，到头那颗灰掉；在子框里多一颗 ↑ 退出这一层（同 Esc）。
            let [bw, bh] = ui.size("play_bar");
            let cx = (f.area[0] + f.area[2]) / 2.0;
            let bar = [cx - bw / 2.0, f.area[3] - r.bar_gap * d - bh, cx + bw / 2.0, f.area[3] - r.bar_gap * d];
            ui.surface(id().part("bar"), bar, "play_bar");
            let pad = f.theme.ui_style("play_bar", &[]).padding * d;
            let [iw, ih] = ui.size("icon_button");
            let y = (bar[1] + bar[3] - ih) / 2.0;
            let prev = [bar[0] + pad, y, bar[0] + pad + iw, y + ih];
            let next = [bar[2] - pad - iw, y, bar[2] - pad, y + ih];
            ui.icon_button(id().part("prev"), prev, Icon::ChevronLeft, Flags { disabled: at == 0, ..Flags::default() });
            ui.icon_button(id().part("next"), next, Icon::ChevronRight, Flags { disabled: at + 1 == n, ..Flags::default() });
            ui.label_centered([prev[2], bar[1], next[0], bar[3]], &format!("{} / {}", at + 1, n), "play_count");
            if nested {
                let [rw, rh] = ui.size("round_button");
                let cy = (bar[1] + bar[3]) / 2.0;
                let up = [bar[0] - 3.0 * pad - rw, cy - rh / 2.0, bar[0] - 3.0 * pad, cy + rh / 2.0];
                ui.icon_button_as(id().part("up"), up, Icon::ChevronUp, "round_button", Flags::default());
            }
            ui.claim(f.area);
        });
        busy | self.show.sweep() | self.pos.sweep() | (current_rect.is_none() && !closing)
    }
}
