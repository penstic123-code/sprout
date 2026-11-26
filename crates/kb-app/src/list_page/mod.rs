//! 目录 + 卡片流页（design/space.md「第三种视图：目录 + 卡片流」）：和白板、树状图是同一份数据的第三种看法。
//! 盖住白板露出来的那块（和收集盒页一样在白板页面里，聊天面板留着）；左边目录（白板 → 框 → 子框，层级和树状图同一份，见 tree_view.rs `children`），
//! 右边是选中那一层里的卡一张张排下来（新的在前，没选目录时是最近的卡）；点一张卡沉浸打开（`Origin::Card`）。
//! 数据直接读快照（`data.rs`，快照换了版本才重算）；摆放在 place.rs（唯一的函数），卡只露标题和正文头几行，所以卡高是定值，
//! 只画屏上看得到的那几行 / 几张，一万张卡也不用逐张量。
//! 入口只有一个：面包屑右端的钮（crumbs.rs），打开时选中当前所在的那个框。

mod data;
mod place;

use std::collections::HashSet;

use chrono::TimeZone;
use kb_domain::{Id, Snapshot};
use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::{TextStyle, Theme};
use kb_ui::{Event, Flags, Icon, Ui};

use crate::{inbox_page::card, layers::COVER, measure::Measure, overlays::{Effect, Overlay, PageIn}, page_view::Origin};
use data::{Entry, Model, Sel};

/// 目录页里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("list").part(name)
}

#[derive(Default)]
pub struct ListPage {
    pub open: bool,
    /// 点了一张卡：交给白板页面沉浸打开。
    out: Vec<Effect>,
    /// 选中的一层（None = 最近）。
    sel: Option<Sel>,
    /// 换一层就换一个滚动位置（卡栏的滚动 id 带它），新的一层从顶上看起。
    epoch: usize,
    /// 展开着的行。
    open_rows: HashSet<Sel>,
    model: Model,
    /// 没收起的目录行（`model.entries` 的下标）和选中那一层的卡。
    rows: Vec<usize>,
    cards: Vec<Id>,
    rev: Option<u64>,
    measure: Measure,
}

fn inside(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

/// 一行目录的名字：最近、白板名、框的标题。
fn label(e: &Entry) -> &str {
    if e.at == Sel::Recent { "最近" } else { &e.label }
}

/// 一段字在高 h 的格子里竖着居中时的上沿。
fn mid(r: Rect, t: &TextStyle, d: f32) -> f32 {
    r[1] + (r[3] - r[1] - card::line(t, d)) / 2.0
}

impl ListPage {
    /// 打开，选中白板现在所在的框 `here`（None = 没进任何框：选最近的卡），并把它上面的各层展开。
    pub fn show(&mut self, snap: &Snapshot, here: Option<Id>) {
        self.open = true;
        let inst = here.and_then(|h| snap.instance(h));
        if let Some(inst) = inst {
            self.open_rows.insert(Sel::Region(inst.region));
            self.open_rows.extend(kb_layout::space::ancestors(snap, inst.id).skip(1).map(|a| Sel::Frame(a.id)));
        }
        self.sel = Some(inst.map_or(Sel::Recent, |i| Sel::Frame(i.id)));
        self.epoch += 1;
        self.rebuild(snap);
    }

    fn sel(&self) -> Sel {
        self.sel.unwrap_or(Sel::Recent)
    }

    /// 快照换了版本（或刚打开）：重读目录和选中那层的卡；选中的那层没了就回到最近。
    fn rebuild(&mut self, snap: &Snapshot) {
        self.rev = Some(snap.rev);
        self.model = Model::build(snap);
        if self.model.find(self.sel()).is_none() {
            self.sel = None;
        }
        self.rows = self.model.visible(&self.open_rows);
        self.cards = self.model.cards(snap, self.sel());
    }

    /// 左栏：一行一个目录项（缩进、展开钮、名字、张数），选中那行垫一块。只摆屏上看得到的行。
    fn dir(&mut self, ui: &mut Ui, theme: &Theme, p: &place::Places, d: f32, sel: Sel) {
        let (st, chev, picked) = (card::style(theme, &["list_dir"], None), theme.ui_style("list_chev", &[]), card::style(theme, &["list_row_selected"], None));
        let (side, pad) = (chev.size[0] * d, st.padding * d);
        let Self { model, rows, open_rows, measure, .. } = self;
        ui.scroll(id("dir"), p.dir, p.dir_content(rows.len()), |ui, top| {
            let mut out = Vec::new();
            for i in p.rows_in(top, rows.len()) {
                let (e, r) = (&model.entries[rows[i]], p.row(i, top));
                ui.button_as(id("row").child(i), r, None, "", "list_hit", Flags::default());
                if e.at == sel {
                    ui.prims([Prim::Fill { rect: r, radius: picked.radius * d, corner: 1.0, color: picked.fill.0 }]);
                }
                let x = r[0] + pad + e.depth as f32 * p.indent;
                if e.has_kids(rows[i]) {
                    let cy = (r[1] + r[3]) / 2.0;
                    let c = [x, cy - side / 2.0, x + side, cy + side / 2.0];
                    ui.icon(c, if open_rows.contains(&e.at) { Icon::ChevronDown } else { Icon::ChevronRight }, "list_chev");
                    ui.button_as(id("chev").child(i), [c[0] - pad / 2.0, r[1], c[2] + pad / 2.0, r[3]], None, "", "list_hit", Flags::default());
                }
                // 没有子项的行也留出展开钮那一格，同一层的名字对齐。
                let x = x + side + pad;
                let count = e.count.to_string();
                let cw = card::width(measure, theme, &count, &st.minor, d);
                let right = r[2] - pad;
                card::text(&mut out, theme, [right - cw, mid(r, &st.minor, d)], cw + d, &count, &st.minor, d, Align::Start);
                card::text(&mut out, theme, [x, mid(r, &st.title, d)], right - cw - pad - x, label(e), &st.title, d, Align::Start);
                ui.prims(std::mem::take(&mut out));
            }
        });
    }

    /// 右栏：卡一张张排下来。只画屏上看得到的卡，每张是纸面 + 角注行（日期、在哪一层）+ 标题 + 正文头几行。
    fn stream(&mut self, ui: &mut Ui, f: &PageIn, p: &place::Places, over: Option<[f32; 2]>) {
        let (theme, d, snap) = (f.theme, f.dpr, f.snap);
        let meta = card::style(theme, &["list_meta"], None);
        let chars = theme.ui_style("list_stream", &[]).lift as usize;
        let Self { cards, epoch, measure, .. } = self;
        ui.scroll(id("stream").child(*epoch), p.stream, p.stream_content(cards.len()), |ui, top| {
            let mut out = Vec::new();
            for i in p.cards_in(top, cards.len()) {
                let r = p.card(i, top);
                let Some((inst, node)) = snap.instance(cards[i]).and_then(|x| Some((x, snap.nodes.get(&x.node)?))) else { continue };
                ui.button_as(id("card").child(i), r, None, "", "list_hit", Flags::default());
                let hot = over.is_some_and(|q| inside(r, q));
                let st = card::style(theme, if hot { &["list_card", "list_card_hover"] } else { &["list_card"] }, None);
                card::sheet(&mut out, r, &st, d);
                let r = [r[0], r[1] - st.lift * d, r[2], r[3] - st.lift * d];
                let (pad, w) = (st.padding * d, r[2] - r[0] - 2.0 * st.padding * d);
                let mut y = r[1] + pad;
                // 记录时间：卡的节点 id 里的毫秒（ULID 的前 48 位）。
                let secs = ((node.id.0 >> 80) / 1000) as i64;
                let when = chrono::Local.timestamp_opt(secs, 0).single().map_or_else(String::new, |t| t.format("%Y-%m-%d %H:%M").to_string());
                card::text(&mut out, theme, [r[0] + pad, y], w, &when, &meta.title, d, Align::Start);
                // 在哪一层：上一层框的标题，在根空间就是白板的名字。
                let place = inst.parent.and_then(|q| snap.instance(q)).and_then(|q| snap.nodes.get(&q.node)).map(|n| n.title.as_str()).or_else(|| snap.regions.get(&inst.region).map(|g| g.name.as_str())).unwrap_or_default();
                let pw = card::width(measure, theme, place, &meta.minor, d).min(w / 2.0);
                card::text(&mut out, theme, [r[2] - pad - pw, y], pw + d, place, &meta.minor, d, Align::Start);
                y += card::line(&meta.title, d) + st.band * d;
                card::text(&mut out, theme, [r[0] + pad, y], w, &node.title, &st.title, d, Align::Start);
                y += card::line(&st.title, d) + st.band * d;
                // 正文：去掉空行、拼成一段，只取开头一截（太长的不拿去排版）。
                let body: String = node.body.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ").chars().take(chars).collect();
                card::text(&mut out, theme, [r[0] + pad, y], w, &body, &st.body, d, Align::Start);
                ui.prims(std::mem::take(&mut out));
            }
        });
    }

}

impl Overlay for ListPage {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
    }

    /// 画一帧；没有过渡在跑，总是 false。
    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        if self.rev != Some(f.snap.rev) {
            self.rebuild(f.snap);
        }
        let (theme, d) = (f.theme, f.dpr);
        let p = place::places(theme, f.area, d);
        let page = card::style(theme, &["list_page"], None);
        ui.claim(p.page);
        ui.prims([Prim::Fill { rect: p.page, radius: 0.0, corner: 1.0, color: page.fill.0 }]);
        let over = f.pointer.filter(|q| ui.top(*q) == COVER);
        let sel = self.sel();
        // 顶行：选中那层的名字、张数、关闭。
        let name = self.model.find(sel).map_or("", label);
        let count = self.cards.len().to_string();
        let name_w = card::width(&mut self.measure, theme, name, &page.title, d).min(p.name[2] - p.name[0]);
        let gap = card::style(theme, &["list_dir"], None).band * d / 2.0;
        let mut out = Vec::new();
        card::text(&mut out, theme, [p.name[0], mid(p.name, &page.title, d)], name_w + d, name, &page.title, d, Align::Start);
        card::text(&mut out, theme, [p.name[0] + name_w + gap, mid(p.name, &page.minor, d)], p.name[2] - p.name[0], &count, &page.minor, d, Align::Start);
        ui.prims(out);
        ui.icon_button(id("close"), p.close, Icon::Close, Flags::default());
        self.dir(ui, theme, &p, d, sel);
        self.stream(ui, f, &p, over);
        false
    }

    /// 这一帧的点击：关闭、换一层、展开 / 收起、点开一张卡。
    fn handle(&mut self, events: &[Event], f: &PageIn) {
        let snap = f.snap;
        let hit = |e: &Event, name: &str, n: usize| (0..n).find(|k| matches!(e, Event::Clicked(i) if *i == id(name).child(*k)));
        // 展开钮压在行上：同一下点到它就不算选行。
        let mut taken = false;
        for e in events {
            if matches!(e, Event::Clicked(i) if *i == id("close")) {
                self.close();
            }
            if let Some(k) = hit(e, "chev", self.rows.len()) {
                let at = self.model.entries[self.rows[k]].at;
                if !self.open_rows.remove(&at) {
                    self.open_rows.insert(at);
                }
                self.rows = self.model.visible(&self.open_rows);
                taken = true;
            }
        }
        if taken {
            return;
        }
        for e in events {
            if let Some(k) = hit(e, "row", self.rows.len()) {
                let at = self.model.entries[self.rows[k]].at;
                if at != self.sel() {
                    self.sel = Some(at);
                    self.epoch += 1;
                    self.cards = self.model.cards(snap, at);
                }
            }
            if let Some(i) = hit(e, "card", self.cards.len()).and_then(|k| snap.instance(self.cards[k])) {
                self.out.push(Effect::Open(i.node, Origin::Card(i.id)));
            }
        }
    }

    fn take(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.out)
    }

    /// Esc 关上目录页（它不在导航上，关了就是白板）。
    fn back(&mut self) {
        self.close();
    }
}

