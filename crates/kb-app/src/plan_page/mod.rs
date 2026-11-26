//! 日程页（导航的"日程"，design/views.md「目标层级」、restyle-v3.md 第 5 节主人定的摆法）：上面两栏长期目标 | 中期目标，
//! 下面四象限；盖住白板露出来的那块（同主页，聊天面板留着）。页面是 `plan` 模板建的一张系统页（assets/pages/plan.toml），
//! 块和主页同一种组件、同一套摆放（`user_page::place::places`，固定比例、竖着滚），只是版面固定：不拖块、不改大小、不加不删。
//!
//! 一条规则管点亮：块按位置排成一串（上左 → 上右 → 下），点第 i 块的一张目标卡，第 i + 1 块只亮挂在它下面的（`Views::set_focus`），
//! 再往下的选择清掉；再点一次同一张取消。点最后一块（四象限）的卡是点开它。
//! 一条规则管拖：按住任何一块里的卡，拖过 slop 就是拖，卡跟手浮起；松手落在别的卡的目标上 = 挂到它下面（`reparent`），
//! 落在自己那块里 = 那块的落点（四象限写 urgency / importance）。落点的认法同白板（kb-scene `components::parent_in` / `drop_in`）。
//! 本周档（S10b 周历）还没做：切到它下面是空的。

use kb_command::PageSettings;
use kb_domain::{view::Feeds, Component, Id, Snapshot};
use kb_scene::{
    components::{self, BuildCx, Hit},
    draw::{Prim, Rect},
};
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui};
use serde_json::json;

use crate::{
    layers::USER_PAGE,
    measure::Measure,
    ops::Request,
    user_page::{extent, inside, place, text_line},
};

/// 页面里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("plan_page").part(name)
}

/// 顶行右边两档。
const MODES: [&str; 2] = ["四象限", "本周"];

/// 每帧借给页面的东西。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Snapshot,
    /// 白板露出来的那块（物理像素）。
    pub area: Rect,
    pub input: &'a Input,
    pub dpr: f32,
    /// 视图组件的行（后台出好，views.rs）。
    pub feeds: &'a Feeds,
    pub cfg: &'a PageSettings,
}

/// 按住的一张卡。
struct Drag {
    node: Id,
    /// 按在第几块上（上一帧的块序）。
    block: usize,
    from: [f32; 2],
    /// 动过 [edit] slop 才算拖，否则松手是一下点击。
    moved: bool,
}

#[derive(Default)]
pub struct PlanPage {
    pub open: bool,
    scroll: f32,
    /// 日程页还没建、已经要过一次了（重开时清掉）。
    asked: bool,
    /// 本周档。
    week: bool,
    /// 上一帧的块（视图组件 id，按位置排）：点亮一串的顺序。
    chain: Vec<Id>,
    /// 每一块里点中的目标（下标 i 的选择点亮第 i + 1 块）。
    picked: Vec<Option<Id>>,
    drag: Option<Drag>,
    /// 上一帧画出来的：各块的屏幕矩形、组件里点得到的地方。
    blocks: Vec<(Id, Rect)>,
    pills: Vec<(Rect, Hit)>,
    /// 顶行开关的矩形。
    mode_at: Option<Rect>,
    /// 要交给 `Views::set_focus` 的（视图组件 id, 点亮的目标）。
    focus: Vec<(Id, Option<Id>)>,
    asks: Vec<Request>,
    /// 点了四象限里的一张卡：白板页面沉浸打开它。
    opened: Option<Id>,
    measure: Measure,
}

impl PlanPage {
    /// 导航的"日程"。
    pub fn show(&mut self) {
        self.open = true;
        self.asked = false;
        self.scroll = 0.0;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.drag = None;
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.asks)
    }

    pub fn take_focus(&mut self) -> Vec<(Id, Option<Id>)> {
        std::mem::take(&mut self.focus)
    }

    pub fn take_opened(&mut self) -> Option<Id> {
        self.opened.take()
    }

    /// 上一帧画出来的卡 node 的屏幕矩形（截图按它指）。
    pub fn card(&self, node: Id) -> Option<Rect> {
        self.pills.iter().find_map(|(r, h)| (*h == Hit::Card(node)).then_some(*r))
    }

    /// 上一帧顶行开关的屏幕矩形（截图按它指）。
    pub fn mode_rect(&self) -> Option<Rect> {
        self.mode_at
    }

    /// 页面上的块，按位置排（先上后下、同行先左后右）。
    fn chain_of(snap: &Snapshot, region: Id) -> Vec<&Component> {
        let mut comps: Vec<&Component> = snap.components.values().filter(|c| c.region == region).collect();
        comps.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])));
        comps
    }

    /// 画一帧；返回还要不要接着画（拖着时每帧都画）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        let st = theme.ui_style("user_page", &[]);
        ui.claim(f.area);
        ui.prims([Prim::Fill { rect: f.area, radius: 0.0, corner: 1.0, color: st.fill.0 }]);
        let Some(region) = f.snap.page_from("plan") else {
            if !self.asked {
                self.asked = true;
                self.asks.push(Request::Page(json!({ "template": "plan" })));
            }
            return false;
        };
        let comps = Self::chain_of(f.snap, region.id);
        self.chain = comps.iter().map(|c| c.id).collect();
        // 本周档：最后一块（四象限的位置）先空着，周历（S10b）来了换进去。
        let shown = &comps[..comps.len() - usize::from(self.week && !comps.is_empty())];
        let rects: Vec<_> = shown.iter().map(|c| extent(c, theme)).collect();
        let content = rects.iter().map(|b| b[3]).fold(0.0, f64::max);
        let geo = |scroll: f32| place::places(theme, f.area, d, f.cfg.width, content, scroll);
        let over = f.input.pointer.filter(|q| ui.top(*q) == USER_PAGE && inside(f.area, *q));
        self.pointer(f, over);
        if over.is_some() {
            self.scroll += f.input.wheel;
        }
        self.scroll = self.scroll.clamp(0.0, geo(self.scroll).max_scroll);
        let p = geo(self.scroll);

        ui.clipped(f.area, 0.0, |ui| {
            // 顶行：页名 + 右边两档。
            let mid = (p.head[1] + p.head[3]) / 2.0;
            let line = st.title.size * st.title.line_height * d;
            let mut out = Vec::new();
            text_line(&mut out, theme, &mut self.measure, [p.head[0], mid - line / 2.0], p.head[2] - p.head[0], &region.name, &st.title, d);
            ui.prims(out);
            let s = theme.ui_style("plan_switch", &[]).size.map(|v| v * d);
            let at = [p.head[2] - s[0], mid - s[1] / 2.0, p.head[2], mid + s[1] / 2.0];
            ui.segmented(id("mode"), at, &MODES, usize::from(self.week));
            self.mode_at = Some(at);
            self.blocks.clear();
            self.pills.clear();
            let lift = self.drag.as_ref().filter(|dr| dr.moved).zip(f.input.pointer).map(|(dr, q)| (dr.node, [q[0] - dr.from[0], q[1] - dr.from[1]]));
            let mut out = Vec::new();
            for (c, b) in shown.iter().zip(&rects) {
                let r = p.block(*b);
                let Some(kind) = components::find(&c.kind) else { continue };
                self.blocks.push((c.id, r));
                if r[3] < f.area[1] || r[1] > f.area[3] {
                    continue;
                }
                let cx = BuildCx { theme, rect: r, k: p.k, dpr: d, seed: c.id.seed(), feed: f.feeds.get(&c.id).map(|x| &**x), lift };
                kind.build(&c.data, &cx, &mut out);
                self.pills.extend(kind.hits(&c.data, &cx));
            }
            ui.prims(out);
        });
        self.drag.is_some()
    }

    /// 这一帧的按下、拖动、松手（按上一帧画出来的块和点按处认）。
    fn pointer(&mut self, f: &In, over: Option<[f32; 2]>) {
        let input = f.input;
        if input.pressed
            && let Some(q) = over
            && let Some(block) = self.block_at(q)
            && let Some(node) = components::hits_at(&self.pills, q).find_map(|(_, h)| if let Hit::Card(n) = h { Some(*n) } else { None })
        {
            self.drag = Some(Drag { node, block, from: q, moved: false });
        }
        if let (Some(dr), Some(q)) = (self.drag.as_mut(), input.pointer) {
            dr.moved |= ((q[0] - dr.from[0]).hypot(q[1] - dr.from[1]) as f64) > f.theme.edit.slop * f.dpr as f64;
        }
        if input.released
            && let Some(dr) = self.drag.take()
            && let Some(q) = input.pointer
        {
            if dr.moved {
                self.drop(&dr, q);
            } else {
                self.click(&dr);
            }
        }
    }

    fn block_at(&self, q: [f32; 2]) -> Option<usize> {
        self.blocks.iter().position(|(_, r)| inside(*r, q))
    }

    /// 松手：落在别的卡的目标上 = 挂到它下面；落在自己那块里 = 那块的落点。别处什么也不做。
    fn drop(&mut self, dr: &Drag, q: [f32; 2]) {
        let node = dr.node;
        if let Some(to) = components::parent_in(&self.pills, q).filter(|&to| to != node) {
            self.asks.push(Request::Reparent { nodes: vec![node], to });
        } else if inside(self.blocks[dr.block].1, q)
            && let Some(props) = components::drop_in(&self.pills, q)
        {
            self.asks.push(Request::SetProps { nodes: vec![node], props });
        }
    }

    /// 没拖：最后一块的卡点开；前面的块点中一张目标，下一块只亮它下面的。
    fn click(&mut self, dr: &Drag) {
        let depth = self.chain.len();
        if dr.block + 1 >= depth {
            self.opened = Some(dr.node);
            return;
        }
        self.picked.resize(depth - 1, None);
        let at = &mut self.picked[dr.block];
        *at = if *at == Some(dr.node) { None } else { Some(dr.node) };
        self.picked[dr.block + 1..].fill(None);
        self.focus = (1..depth).map(|j| (self.chain[j], self.picked[j - 1])).collect();
    }

    /// 这一帧的控件事件：顶行的两档。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            if let Event::Picked(i, n) = *e
                && i == id("mode")
            {
                self.week = n == 1;
            }
        }
    }
}
