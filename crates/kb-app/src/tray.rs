//! 白板托盘（restyle-v3.md 4.3 S2b、ui-redesign.md「白板托盘规矩」）：按 I 或点底部工具条的收集盒钮，从白板露出来那块的底下升起一块纸，
//! 里面一行横滚的收集盒小卡（笔记；读书白板等白板项只能点开，没有命令把整块白板放成文件夹卡）。按住一张卡移动 4 px 起算拖，
//! 幽灵（`Prim::Layer` 歪一点）跟手，原卡留淡影；松在托盘上方 = `place` 到松手处（一次撤销），托盘不收，可以接着拖；松在托盘里 = 没动。
//! 数据只读收集盒页那一份（`InboxPage::data`，托盘开着时它照样跟快照重取，不另起查询）；卡的版面和画法是收集盒页的同一个文件（`card`，托盘版）。
//! 位置只在 layers.rs `tray`；数在 `[ui.tray*]`、`[ui.inbox_card_tray]`。升起时底部工具条跟着坐在托盘上面（layers.rs `toolbar` 读 `rise`），收集盒钮一直点得到。

use kb_ui::geom::contains;
use std::{cmp::Reverse, collections::HashSet};


use kb_domain::Id;
use kb_motion::Motion;
use kb_scene::draw::{Prim, Rect};
use kb_ui::{Event, Flags, Icon, Ui};

use crate::{
    inbox_page::{
        Entry, InboxPage,
        card::{self, What},
        pick, what,
    },
    layers::{self, COVER},
    paint,
    measure::Measure,
    overlays::PageIn,
};

/// 按下的那张卡：按下时指针的位置、指针在卡里的位置（幽灵抓在卡的哪儿）；起算拖了没有。
struct Press {
    id: Id,
    from: [f32; 2],
    grab: [f32; 2],
    size: [f32; 2],
    dragging: bool,
}

#[derive(Default)]
pub struct Tray {
    pub open: bool,
    /// 点了右上的小圆钮：白板页面取走，切到收集盒页。
    pub to_page: bool,
    /// 一行卡往左滚了多少（物理像素）。
    scroll: f32,
    press: Option<Press>,
    /// 松手落在白板上、还没发出去的那张：（卡 id，松手处屏幕中心）。
    dropped: Option<(Id, [f32; 2])>,
    /// 已放上白板、数据还没回来的卡（收集盒下一次数据回来就清空，避免 place 失败后卡片永久消失）。
    placed: HashSet<Id>,
    placed_serial: u64,
    motion: Motion<f32>,
    /// 这一帧升起了几成（`rise` 推好，`frame` 和工具条都读这一份）。
    up: f32,
    measure: Measure,
    /// 托盘里的卡（新的在前、去掉已放上白板的）和各自的版面：数据、主题、像素比、已放张数变了才重排，不每帧量字。
    row: Option<(RowKey, Vec<Entry>, Vec<card::Layout>)>,
}

#[derive(Clone, Copy, PartialEq)]
struct RowKey {
    serial: u64,
    theme: u64,
    dpr: u32,
    placed: usize,
}

fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("tray").part(name)
}

impl Tray {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.press = None;
    }

    /// Esc：开着就收起，返回是不是收了。
    pub fn close(&mut self) -> bool {
        self.press = None;
        std::mem::take(&mut self.open)
    }

    /// 松手落在白板上的那张卡：（卡 id，屏幕像素中心），由白板页面按落点算目标框和坐标后发 `place`。
    pub fn take_drop(&mut self) -> Option<(Id, [f32; 2])> {
        self.dropped.take()
    }

    /// 这一帧点了什么：把手收起，小圆钮去收集盒页。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("handle") => _ = self.close(),
                Event::Clicked(i) if i == id("inbox") => self.to_page = true,
                _ => {}
            }
        }
    }

    /// 这一帧升起了几成（0 收着、1 到位），每帧在 `frame` 和摆工具条之前调一次。
    /// 收起以后每帧也问一次，轨道才不被 sweep 丢掉（下次升起才有过渡）。
    pub fn rise(&mut self, theme: &kb_theme::Theme, now: f64, reduced: bool) -> f32 {
        self.motion.reduced = reduced;
        self.up = self.motion.drive(0, f32::from(self.open), theme.transition(if self.open { "tray_up" } else { "tray_down" }), now);
        self.up
    }

    /// 托盘展开着时的面板矩形（白板卡片拖到这里松手即收回收集盒）。
    pub fn panel(&self, theme: &kb_theme::Theme, area: Rect, d: f32) -> Option<Rect> {
        (self.open && self.up > 0.0).then(|| layers::tray(theme, area, self.up, d).panel)
    }

    /// 画一帧（调用方包在 `layers::COVER` 层里，这一帧先调过 `rise`）；drop_hover = 正拖着白板卡片悬在托盘上方。返回还有没有过渡在跑。
    pub fn frame(&mut self, ui: &mut Ui, inbox: &mut InboxPage, f: &PageIn, drop_hover: bool) -> bool {
        let (theme, d, pointer) = (f.theme, f.dpr, f.input.pointer);
        let rise = self.up;
        if rise <= 0.0 {
            return self.motion.sweep();
        }
        let r = layers::tray(theme, f.area, rise, d);
        let t = paint::style(theme, &["tray"], None);
        ui.surface(id("bg"), r.panel, "tray");
        if drop_hover {
            let m = &theme.edit.marquee;
            let mut ring = Vec::new();
            kb_scene::pencil::ring(&mut ring, r.panel, t.radius * d, t.corner, m.color.0, m.width * d);
            ui.prims(ring);
        }
        ui.claim(r.panel);
        // 把手：一条短横线，整行是点按块。
        let handle = paint::style(theme, &["tray_handle"], None);
        ui.button_as(id("handle"), r.handle, None, "", "inbox_hit", Flags::default());
        let (hw, hh, cy) = (handle.size[0] * d / 3.0, handle.band * d, r.panel[1] + (t.padding * d + handle.size[1] * d) / 2.0);
        let mid = (r.panel[0] + r.panel[2]) / 2.0;
        ui.prims([Prim::Fill { rect: [mid - hw / 2.0, cy - hh / 2.0, mid + hw / 2.0, cy + hh / 2.0], radius: hh / 2.0, corner: 1.0, color: handle.fill.0 }]);
        ui.icon_button_as(id("inbox"), r.inbox, Icon::Expand, "toolbar_glyph", Flags::default());

        // 卡：收集盒页那份数据，新的在前；放上白板还没回数据的先藏，数据一刷新就清空（防止命令失败时卡永久消失）。
        inbox.refresh(f);
        let data = &inbox.data;
        if inbox.serial() != self.placed_serial {
            self.placed.clear();
            self.placed_serial = inbox.serial();
        }
        let key = RowKey { serial: inbox.serial(), theme: theme.version, dpr: d.to_bits(), placed: self.placed.len() };
        let spec = paint::style(theme, &["inbox_card_tray"], None);
        let cw = spec.size[0] * d;
        if self.row.as_ref().is_none_or(|(k, ..)| *k != key) {
            let mut order: Vec<Entry> = (0..data.items.len()).map(Entry::Card).chain((0..data.boards.len()).map(Entry::Board)).collect();
            order.retain(|e| what(data, *e).is_some_and(|w| !self.placed.contains(&w.id())));
            order.sort_by_key(|e| Reverse(what(data, *e).map_or(0, |w| w.ts())));
            let layouts = order.iter().filter_map(|e| what(data, *e)).map(|w| card::layout(theme, &mut self.measure, &w, cw, d, true)).collect();
            self.row = Some((key, order, layouts));
        }
        let Some((_, order, layouts)) = &self.row else { unreachable!("上面刚填过") };
        let whats: Vec<What> = order.iter().filter_map(|e| what(data, *e)).collect();
        let gap = t.band * d;
        let content = (whats.len() as f32 * (cw + gap) - gap).max(0.0);
        let view_w = r.row[2] - r.row[0];
        // 竖滚轮转横滚；拖着的时候不滚。
        let over = pointer.is_some_and(|p| contains(r.panel, p));
        if over && self.press.is_none() {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, (content - view_w).max(0.0));
        let rects: Vec<Rect> = layouts.iter().enumerate().map(|(i, l)| {
            let x = r.row[0] - self.scroll + i as f32 * (cw + gap);
            [x, r.row[1], x + cw, r.row[1] + l.height()]
        }).collect();

        // 按下 / 拖 / 松手。
        let hit = pointer.filter(|p| contains(r.row, *p) && ui.top(*p) == COVER).and_then(|p| rects.iter().position(|c| contains(*c, p)));
        if f.input.pressed
            && let (Some(i), Some(p)) = (hit, pointer)
        {
            self.press = Some(Press {
                id: whats[i].id(),
                from: p,
                grab: [p[0] - rects[i][0], p[1] - rects[i][1]],
                size: [rects[i][2] - rects[i][0], rects[i][3] - rects[i][1]],
                dragging: false,
            });
        }
        let threshold = paint::style(theme, &["tray_ghost"], None).padding * d;
        if let (Some(pr), Some(p)) = (&mut self.press, pointer)
            && f.input.down
            && !pr.dragging
            && matches!(whats.iter().find(|w| w.id() == pr.id), Some(What::Card(_)))
            && (p[0] - pr.from[0]).hypot(p[1] - pr.from[1]) > threshold
        {
            pr.dragging = true;
        }
        if f.input.released
            && let Some(pr) = self.press.take()
        {
            match (pr.dragging, pointer) {
                (true, Some(p)) if p[1] < r.panel[1] && contains(f.area, p) => {
                    // 按幽灵卡中心算落点，卡放下去正好落在鼠标拖着的位置。
                    let center = [p[0] - pr.grab[0] + pr.size[0] / 2.0, p[1] - pr.grab[1] + pr.size[1] / 2.0];
                    self.dropped = Some((pr.id, center));
                    self.placed.insert(pr.id);
                    self.placed_serial = inbox.serial();
                }
                (false, _) => inbox.out.extend(whats.iter().find(|w| w.id() == pr.id).map(pick)),
                _ => {}
            }
        }

        // 画：卡在托盘里裁；拖着的那张原处留淡影，幽灵单独画在最上面。
        let ghost = paint::style(theme, &["tray_ghost"], None);
        let mut out = vec![Prim::Clip { rect: r.panel, radius: t.radius * d, corner: t.corner }];
        let lifted = self.press.as_ref().filter(|p| p.dragging).map(|p| p.id);
        for ((w, at), l) in whats.iter().zip(&rects).zip(layouts) {
            if at[2] < r.row[0] - gap || at[0] > r.row[2] + gap {
                continue;
            }
            let (at, l) = (*at, &l.at(*at));
            let region = match w {
                What::Card(it) => it.tint.as_deref(),
                What::Board(_) => None,
            };
            let hover = lifted.is_none() && pointer.is_some_and(|p| contains(at, p) && ui.top(p) == COVER);
            let paint = card::Paint { l, hover, tint: region, now: f.unix, tray: true };
            let faint = lifted == Some(w.id());
            if faint {
                out.push(Prim::Layer { clip: at, alpha: ghost.opacity, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
            }
            card::draw(&mut out, theme, w, &paint, d);
            if faint {
                out.push(Prim::Unlayer);
            }
        }
        out.push(Prim::Unclip);
        ui.prims(out);
        let held = self.press.as_ref().filter(|p| p.dragging);
        if let (Some(pr), Some(p)) = (held, pointer)
            && let Some(((w, at), l)) = whats.iter().zip(&rects).zip(layouts).find(|((w, _), _)| Some(w.id()) == lifted)
            && let l = &l.at(*at)
        {
            // 绕抓住的那一点歪 ghost.lift 度，再把那一点挪到指针上。
            let (s, c) = ghost.lift.to_radians().sin_cos();
            let g = [at[0] + pr.grab[0], at[1] + pr.grab[1]];
            let (e, y) = (p[0] - (c * g[0] - s * g[1]), p[1] - (s * g[0] + c * g[1]));
            let m = 48.0 * d;
            let mut out = vec![Prim::Layer { clip: [at[0] - m, at[1] - m, at[2] + m, at[3] + m], alpha: 1.0, transform: [c, s, -s, c, e, y] }];
            card::draw(&mut out, theme, w, &card::Paint { l, hover: true, tint: None, now: f.unix, tray: true }, d);
            out.push(Prim::Unlayer);
            ui.prims(out);
        }
        self.motion.sweep() | held.is_some()
    }
}
