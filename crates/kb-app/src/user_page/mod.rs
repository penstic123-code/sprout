//! 自建页面（design/views.md「页面」，restyle-v3.md 第 5 节主人定）：主页就是第一张；盖住白板露出来的那块（同闪卡页，聊天面板留着）。
//! 页面是带 `page` 标记的区域，块是组件表里的行（视图……），画法和白板上同一个 kb-scene 组件，只是相机固定比例、竖着滚。
//! 拖一块换位置（日历、时间线画面空处的拖动是翻页，挪块靠标题行，见 views.md VW5）、拉右下角改大小：吸格子、压到的往下推（arrange.rs），松手发一个 batch 的 move；加块、拿掉块走 update_page。
//! 第一次打开主页、库里还没有照 home 模板建的页面，就发一次 update_page { template: "home" }（默认页是数据，assets/pages/home.toml）。
//! 数据只经命令写、只从快照读；摆放在 place.rs（唯一的函数）。
//! 版面固定的系统页（日程 `plan`，`UserPages::fixed`）走同一个循环：块不拖不改大小不加不删、没有页底一行，
//! 改成按住一块里的卡拖（卡跟手浮起，松手落在别的卡的目标上 = 挂到它下面，落在自己那块里 = 那块的落点，落点的认法同白板）；
//! 点卡不直接打开，交给页面自己的规则（`take_clicked`，日程的点亮一串在 plan_page/）。
//! 自建页（非固定）：页底“加一块”开选面板弹窗（picker.rs）；指着一块右上的 ⋯ 开块菜单（menu.rs：切换内容（同一个弹窗）、拿掉）；
//! 多页（我的页面 / 新页面 / 页名改名 / 删页）2026-12-01 主人定归档（用处不大），代码在 git 标签 `archive/user-pages`；库里已有的别的页面区域留在数据里、界面进不去（design/views.md「页面」）。
//! 点进度行 = 聚焦那个组件（交 `Effect::Go`，白板镜头去它所在的区域）；点待确认行的确认 / 不要 = 那行先往右淡出（theme `[motion] row_leave`）、淡完才发命令。

mod arrange;
mod menu;
mod picker;
pub(crate) mod place;
pub(crate) mod touch;

use kb_ui::geom::contains;
use std::collections::HashMap;

use kb_command::page_template;
use kb_domain::{Component, Id, Region, RelationKind, Snapshot, view::{Show, Source, Span, View}};
use kb_scene::{
    components::{self, BuildCx, Hit},
    draw::{Prim, Rect},
};
use kb_motion::Motion;
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Ui};
use serde_json::json;

use arrange::{Box4, Mode};
use menu::{BlockMenu, Chosen};
use picker::{Picked, Picker};
use place::Places;
use crate::panel_rows::{self, Material};
use touch::{is_blank, ItemMenu, Touch};

use crate::{comps::Parsed, layers::COVER, measure::Measure, ops::Request, overlays::{Effect, Overlay, PageIn}, paint};

/// 页面里控件的 id。
fn id(name: &str) -> kb_ui::Id {
    kb_ui::Id::new("user_page").part(name)
}

/// 点了确认 / 不要、正往右淡出的待确认行：淡完（`sent`）才发 accept / decline，命令回来后行不在来源里了就收掉。
struct Leaving {
    message: Id,
    index: usize,
    accept: bool,
    sent: bool,
}

impl Leaving {
    /// 过渡表里的 key（消息 id + 第几块）。
    fn key(&self) -> u64 {
        (self.message.0 as u64) ^ ((self.message.0 >> 64) as u64) ^ (self.index as u64).rotate_left(32)
    }
}

/// 按住的那一块。
struct Drag {
    block: Id,
    mode: Mode,
    /// 按下时的指针（物理像素）和有没有拖动（超过 [edit] slop）。
    press: crate::press::Press,
    /// 固定页拖卡时：卡片中心减去按下处（松手按卡中心算落点，不跳）。
    grab: [f32; 2],
    start: Box4,
    /// 按下处的页面坐标：手里那块 = 按下时的块挪过（指针此刻的页面坐标 − 它），拖动中滚了页也钉在手底下。
    at: [f64; 2],
    /// 按下时指着的组件里的地方（列表的方框、一行卡）：没拖就当点了它。
    hit: Option<Hit>,
    /// 按在日历、时间线的画面空处（视图组件 id）：拖动是翻页（`components::pager_at`），块和卡都不跟着走。
    turn: Option<Id>,
}

impl Drag {
    /// 手里正拖着东西（块、卡）：翻页的拖动手里什么也没有。
    fn carrying(&self) -> bool {
        self.press.moved && self.turn.is_none()
    }

    /// 手里那块此刻的样子（还没吸格子）：预览和松手同一个。
    fn held(&self, p: &Places, q: [f32; 2]) -> Box4 {
        let w = p.page(q);
        arrange::raw(self.mode, self.start, [w[0] - self.at[0], w[1] - self.at[1]])
    }
}

/// 从外部（例如白板经顶部导航胶囊）拖入一叠卡时，落点命中目标卡还是块/槽位属性。
pub enum ExternalDrop {
    Parent(Id),
    Props(Vec<(String, String)>),
}

/// 周历 / 日历新建或兜底写入属性时，若只有纯日期 `due`（无 `T` 时刻）且没有 `importance`，补上默认时刻 `"T09:00"`，避免落进周历不可见。
pub(crate) fn ensure_week_time(props: &mut Vec<(String, String)>, feed: Option<&kb_domain::view::Feed>) {
    let due_key = feed.map_or("due", |x| x.field("due"));
    let imp_key = feed.map_or("importance", |x| x.field("importance"));
    if props.iter().any(|(k, _)| k == imp_key) {
        return;
    }
    if let Some((_, val)) = props.iter_mut().find(|(k, _)| k == due_key)
        && val.len() == 10
        && !val.contains('T')
    {
        val.push_str("T09:00");
    }
}

/// 把 `extra` 合并进 `props`（同键覆盖，新键追加）。
pub(crate) fn merge_props(props: &mut Vec<(String, String)>, extra: Vec<(String, String)>) {
    for (k, v) in extra {
        if let Some((_, cur)) = props.iter_mut().find(|(pk, _)| *pk == k) {
            *cur = v;
        } else {
            props.push((k, v));
        }
    }
}

#[derive(Default)]
pub struct UserPages {
    pub open: bool,
    /// 版面固定的系统页（页面名，如 "plan"）；None = 自建页面。
    fixed: Option<&'static str>,
    /// 固定页里这一帧不画的画法（画法，可选时间跨度；日程的三档各藏另外两档的块）。
    pub hide: Vec<(Show, Option<Span>)>,
    /// 固定页里的点按（点了卡、空处、块上的＋、条目菜单），页面自己的规则取走（`take_touch`）。
    touches: Vec<Touch>,
    /// 条目右键菜单、上一帧画出来的各块右上的＋钮（块 id，下标 = 钮的 id 序号）。
    item_menu: ItemMenu,
    scroll: f32,
    drag: Option<Drag>,
    /// 松手后、新快照回来之前按落点画（版本号 = 发出时的快照），免得弹回去一帧。
    settle: Option<(u64, Vec<(Id, Box4)>)>,
    /// 固定页拖卡松手后、新 feed 回来前保持在松手偏移（块 id、旧 feed 指针、卡 id、偏移、发出时的快照版本），按版本落地精确归位。
    card_settle: Option<(Id, usize, Id, [f32; 2], u64)>,
    /// 主页还没有、已经要过一次了（重开主页时清掉，删了主页再点就再建一次）。
    asked_home: bool,
    /// “加一块”和“切换内容”共用的选面板弹窗（picker.rs）。
    picker: Picker,
    /// “闪卡待复习”“最近在读”的原料，和上次要它时的（快照版本、今天）：回到页面、库或日期变了才重新要。
    pub material: Material,
    asked_material: Option<(u64, String)>,
    /// 上一帧画出来的：各块的屏幕矩形、指着的那块、组件里点得到的地方、。
    blocks: Vec<(Id, Rect)>,
    hover: Option<Id>,
    pills: Vec<(Rect, Hit)>,
    /// 页底各钮（名字、矩形）：截图按它点。
    buttons: Vec<(&'static str, Rect)>,
    asks: Vec<Request>,
    /// 交给白板页面的别的事：点开组件里的一张卡、翻页（`Views::step`，界面状态不进库）、开表格格子、进度行去它所在的白板。
    out: Vec<Effect>,
    /// 各视图块的画法、跨度、标题与是否依赖外部原料（按快照版本解析一次，每帧不再重复跑 serde_json::from_str）。
    shows: Option<(u64, HashMap<Id, (Show, Option<Span>, String, bool)>)>,
    menu: BlockMenu,
    /// 指着的那块右上 ⋯ 钮的左下角（菜单开在那里）。
    more_at: [f32; 2],
    leaving: Vec<Leaving>,
    fade: Motion<f32>,
    measure: Measure,
}

impl UserPages {
    /// 版面固定的系统页（页面名是 `Snapshot::page_from` 认的那个，也是第一次打开时照着建的模板名）。
    pub fn fixed(name: &'static str) -> Self {
        Self { fixed: Some(name), ..Self::default() }
    }

    /// 导航的"主页"。
    pub fn show_home(&mut self) {
        self.open = true;
        self.asked_home = false;
        self.scroll = 0.0;
    }

    /// 固定页里这一帧的点按（点了哪块里的哪张卡、哪处空地、块上的＋、条目菜单的改名和删除）。
    pub fn take_touch(&mut self) -> Vec<Touch> {
        std::mem::take(&mut self.touches)
    }

    /// 上一帧各块的屏幕矩形（按画的顺序）：截图按它指。
    pub fn blocks(&self) -> &[(Id, Rect)] {
        &self.blocks
    }

    /// 上一帧画出来的卡 node 的屏幕矩形。
    pub fn card(&self, node: Id) -> Option<Rect> {
        self.pills.iter().find_map(|(r, h)| (*h == Hit::Card(node)).then_some(*r))
    }

    /// 固定页正拖着卡或松手等待新 feed 落地：调用方隐藏原位选中框，避免残影。
    pub fn dragging_card(&self) -> bool {
        self.drag.as_ref().is_some_and(|d| d.carrying() && self.fixed.is_some()) || self.card_settle.is_some()
    }

    /// 日程里只有整张卡能跨页，改时长的底边和日历翻页保持原操作。
    pub(crate) fn lifting_note(&self) -> bool {
        self.fixed == Some("plan") && self.drag.as_ref().is_some_and(|d| d.carrying() && matches!(d.hit, Some(Hit::Card(_))))
    }

    pub(crate) fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    /// 页上有靠原料的面板、或选面板弹窗开着，就向命令线程要一份新的。
    fn ask_material(&mut self, f: &PageIn) {
        let needs = self.picker.is_open()
            || self.shows.as_ref().is_some_and(|(_, m)| self.blocks.iter().any(|(id, _)| m.get(id).is_some_and(|x| x.3)));
        let key = (f.snap.rev, f.today.to_string());
        if needs && self.asked_material.as_ref() != Some(&key) {
            self.asked_material = Some(key);
            self.asks.push(Request::Read("decks", json!({}), DECKS_TAG));
            self.asks.push(Request::Reading(None));
        }
    }

    /// 确认了弹窗：加一块，或把一块换成这一种（原位原大小，拿掉旧的、加上新的是一个 batch，撤销一步回来）。
    fn pick(&mut self, picked: Picked, region: Id, snap: &Snapshot, cfg: &kb_command::PageSettings) {
        let Some(preset) = page_template::presets().get(picked.preset) else { return };
        let b = &preset.block;
        let mut add = json!({ "kind": b.kind, "size": b.size, "data": b.data });
        let mut args = json!({ "page": region });
        if let Some(old) = picked.block {
            let Some(c) = snap.components.get(&old) else { return };
            if let Some(size) = c.size {
                add["size"] = json!(size.map(|v| v / cfg.grid));
                add["at"] = json!([0, 1].map(|a| (c.pos[a] - size[a] / 2.0) / cfg.grid));
            } else {
                add["at"] = json!([0, 1].map(|a| (c.pos[a] / cfg.grid - b.size[a] / 2.0).max(0.0)));
            }
            args["drop"] = json!([old]);
        }
        args["add"] = json!([add]);
        self.asks.push(Request::Page(args));
    }

    /// 正看着的页面（没有就是 None：主页还没建好）。
    fn region<'s>(&self, snap: &'s Snapshot) -> Option<&'s Region> {
        if let Some(name) = self.fixed {
            return snap.page_from(name);
        }
        snap.page_from("home")
    }

    /// 同 `frame`；`head` 在顶行里画页面自己的控件（收到顶行的屏幕矩形，物理像素）。
    pub fn frame_with(&mut self, ui: &mut Ui, f: &PageIn, head: impl FnOnce(&mut Ui, Rect)) -> bool {
        let (theme, d) = (f.theme, f.dpr);
        let Some(region) = self.region(f.snap) else {
            if !self.asked_home {
                self.asked_home = true;
                self.asks.push(Request::Page(json!({ "template": self.fixed.unwrap_or("home") })));
            }
            return false;
        };
        let home = self.fixed.is_none() && f.snap.page_from("home").map(|r| r.id) == Some(region.id);
        if self.shows.as_ref().is_none_or(|(rev, _)| *rev != f.snap.rev) {
            let shows = f
                .snap
                .components
                .values()
                .filter(|c| c.kind == kb_domain::view::KIND)
                .filter_map(|c| {
                    serde_json::from_str::<View>(&c.data)
                        .ok()
                        .map(|v| (c.id, (v.show, v.span, v.title, matches!(v.source, Source::Decks | Source::Reading))))
                })
                .collect();
            self.shows = Some((f.snap.rev, shows));
        }
        let mut comps: Vec<&Component> = f.snap.components.values().filter(|c| c.region == region.id && !self.hidden(c)).collect();
        by_place(&mut comps);
        let mut rects: Vec<(Id, Box4)> = comps.iter().map(|c| (c.id, extent(c, theme, f.comps))).collect();
        match &self.settle {
            Some((rev, after)) if *rev == f.snap.rev => rects.iter_mut().for_each(|(id, b)| *b = after.iter().find(|(a, _)| a == id).map_or(*b, |(_, n)| *n)),
            _ => self.settle = None,
        }
        // 主页上内容是空的列表块收成一行矮条（只改画出来的高度，真拖着东西时恢复原样，免得把矮条写进页面）。
        // 只按下没拖（点日历的一格）不算拖：否则一按下空块就弹回整高、松手又收回去，邻块跟着跳。
        if home && !self.drag.as_ref().is_some_and(Drag::carrying) {
            let empty = |id: Id| match (self.shows.as_ref().and_then(|(_, m)| m.get(&id)), f.feeds.get(&id)) {
                (Some(&(Show::Heatmap, ..)), Some(feed)) => feed.heat.as_ref().is_none_or(|h| h.days.iter().all(|n| *n == 0)),
                (Some(&(Show::List | Show::Todo | Show::Proposals | Show::Bars | Show::Gallery, ..)), Some(feed)) => feed.rows.is_empty(),
                _ => false,
            };
            arrange::squeeze(&mut rects, &empty, f64::from(theme.ui_style("user_page_empty", &[]).size[1]));
        }
        if let Some((block, ptr, _, _, rev)) = self.card_settle {
            let cur = f.feeds.get(&block).map_or(0, |x| std::sync::Arc::as_ptr(x) as usize);
            if cur != ptr || f.feeds_rev > rev {
                self.card_settle = None;
            }
        }
        // 先用上一帧的版面接这一帧的指针（立即模式：点到的是看到的）。
        let geo = |scroll: f32, content: f64| place::places(theme, f.area, d, f.cfg.width, content, scroll);
        let content = rects.iter().map(|(_, b)| b[3]).fold(0.0, f64::max);
        let mut p = geo(self.scroll, content);
        let modal = self.picker.is_open();
        let over = f.input.pointer.filter(|q| !modal && ui.top(*q) == COVER && contains(f.area, *q));
        if modal {
            if f.input.pressed {
                self.picker.eat(f.input.pointer);
            }
        } else {
            self.pointer(f, &p, over, &rects);
        }
        // 拖着：手里那块跟着手，落点吸格子，压到的往下推（预览和松手是同一个函数）；固定页拖的是卡，块不动。
        let mut ghost = None;
        if let Some(dr) = self.drag.as_ref().filter(|dr| dr.carrying() && self.fixed.is_none())
            && let Some(q) = f.input.pointer
        {
            let held = dr.held(&p, q);
            let target = arrange::snap(held, f.cfg);
            let others: Vec<(Id, Box4)> = rects.iter().filter(|(id, _)| *id != dr.block).copied().collect();
            let pushed = arrange::settle(target, &others);
            // 拖整块：那块跟着手、落点垫淡底；拉角：那块直接按吸好的大小画（内容跟着重排，看得出落下的样子）。
            let (shown, under) = match dr.mode {
                Mode::Move => (held, Some(target)),
                Mode::Resize => (target, None),
            };
            rects = pushed.into_iter().chain([(dr.block, shown)]).collect();
            ghost = under;
        }
        let content = rects.iter().map(|(_, b)| b[3]).chain(ghost.map(|g| g[3])).fold(0.0, f64::max);
        if over.is_some() {
            self.scroll += f.input.wheel;
        }
        p = geo(self.scroll, content);
        self.scroll = self.scroll.clamp(0.0, p.max_scroll);
        p = geo(self.scroll, content);

        let leave = self.leave(f);
        ui.clipped(f.area, 0.0, |ui| {
            self.head(ui, f, &p, region, home);
            head(ui, p.head);
            self.draw_blocks(ui, f, &p, &rects, ghost, over, &leave);
            if self.fixed.is_none() {
                self.row(ui, f, &p);
            }
        });
        self.menu.frame(ui, theme, d, f.area);
        self.item_menu.frame(ui, theme, d, f.area);
        if !self.picker.is_open() {
            self.cursors(ui, f);
        }
        self.ask_material(f);
        let previewing = self.picker.frame(ui, f, &self.material);
        previewing || self.drag.as_ref().is_some_and(|dr| dr.press.moved) || self.fade.sweep()
    }

    /// 往右淡出的待确认行此刻走了多少；走完的这一帧发命令；行已经不在来源里（命令回来了）的收掉。
    fn leave(&mut self, f: &PageIn) -> Vec<(Id, usize, f32)> {
        self.fade.reduced = f.reduced;
        let spec = f.theme.transition("row_leave");
        let mut out = Vec::new();
        for l in &mut self.leaving {
            let t = self.fade.drive_from(l.key(), 0.0, 1.0, spec, f.now);
            if t >= 1.0 && !std::mem::replace(&mut l.sent, true) {
                self.asks.push(Request::resolve((l.message, l.index), l.accept));
                // 确认和忽略都能撤（accept / decline 同在撤销栈里）：状态条给撤销图标。
                self.out.push(Effect::Notice(if l.accept { "已确认" } else { "已忽略" }.into()));
            }
            out.push((l.message, l.index, t));
        }
        self.leaving.retain(|l| f.feeds.values().any(|feed| feed.rows.iter().any(|r| r.id == l.message && r.index == Some(l.index))));
        out
    }

    /// 指针：拖块时握拳、改大小是斜双箭头；指着改大小角是斜双箭头，指着组件里能点的地方是手（块本身是卡：箭头）。
    /// 在画完之后调：块上的钮先报过了。
    fn cursors(&self, ui: &mut Ui, f: &PageIn) {
        match self.drag.as_ref() {
            Some(dr) if dr.turn.is_some() => ui.cursor_hold(Cursor::Grabbing),
            Some(dr) if matches!(dr.mode, Mode::Resize) => ui.cursor_hold(Cursor::ResizeNwSe),
            Some(dr) if dr.press.moved => ui.cursor_hold(Cursor::Grabbing),
            _ => {}
        }
        if self.fixed.is_none()
            && let Some((_, r)) = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h))
        {
            ui.cursor_over(grip_rect(f.theme, *r, f.dpr), Cursor::ResizeNwSe);
        }
        for (r, hit) in &self.pills {
            if !is_blank(Some(hit)) {
                ui.cursor_over(*r, Cursor::Hand);
            }
        }
        // 能拖着翻页的画面空处是张开的手（上面能点的地方先报过了，它们算数）。
        for (r, hit) in &self.pills {
            if matches!(hit, Hit::Pager(_)) {
                ui.cursor_over(*r, Cursor::Grab);
            }
        }
    }

    /// 这一帧的按下、拖动、松手（按上一帧画出来的块和组件里的点按处认）。
    fn pointer(&mut self, f: &PageIn, p: &Places, over: Option<[f32; 2]>, rects: &[(Id, Box4)]) {
        let input = f.input;
        if !input.down && !input.pressed && !input.released { self.drag = None; }
        // 块菜单开着时按下归它（点纸外 = 收起，不再开始拖块）。
        if input.pressed
            && let Some(q) = over
            && !self.menu.eat(q)
            && !self.item_menu.eat(q)
        {
            if self.fixed.is_some() {
                // 固定页：按在哪一块、哪处（卡、方框）上；只有卡拖得动。
                if let Some(&(b, _)) = self.blocks.iter().rev().find(|(_, r)| contains(*r, q)) {
                    let hit = components::hits_at(&self.pills, q).next().map(|(_, h)| h.clone());
                    self.press(b, Mode::Move, p.page(q), q, rects, hit);
                }
            } else {
            let close = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h)).map(|(_, r)| corner_button(f.theme, *r, f.dpr));
            let grip = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h)).map(|(b, r)| (*b, grip_rect(f.theme, *r, f.dpr)));
            if close.is_some_and(|c| contains(c, q)) {
                // 拿掉钮自己收点击（handle）。
            } else if let Some((b, _)) = grip.filter(|(_, g)| contains(*g, q)) {
                self.press(b, Mode::Resize, p.page(q), q, rects, None);
            } else if let Some(&(b, _)) = self.blocks.iter().rev().find(|(_, r)| contains(*r, q)) {
                let hit = self.pills.iter().rev().find(|(r, _)| contains(*r, q)).map(|(_, h)| h.clone());
                self.press(b, Mode::Move, p.page(q), q, rects, hit);
            }
            }
        }
        // 固定页右键点在一张卡上：开条目菜单。
        if input.context
            && self.fixed.is_some()
            && let Some(q) = over
            && let Some(Hit::Card(node)) = components::hits_at(&self.pills, q).next().map(|(_, h)| h.clone())
        {
            self.item_menu.show(node, q);
        }
        if let (Some(dr), Some(q)) = (self.drag.as_mut(), input.pointer) {
            dr.press.track(q, f.theme, f.dpr);
        }
        if input.released
            && let Some(dr) = self.drag.take()
        {
            match (dr.press.moved, input.pointer) {
                (true, Some(q)) if dr.turn.is_some() => {
                    let by = [q[0] - dr.press.from[0], q[1] - dr.press.from[1]];
                    if let (Some(view), Some(nav)) = (dr.turn, components::view::turn(by, f.theme.week.turn * f.dpr)) {
                        self.out.push(Effect::Page(view, nav));
                    }
                }
                (true, Some(q)) if self.fixed == Some("plan") && over.is_none() => {
                    if let Some(Hit::Card(node)) = dr.hit {
                        self.out.push(Effect::DropCards(crate::cross_drop::Source::Scheduled, vec![node], q));
                    }
                }
                (true, Some(q)) if self.fixed.is_some() => {
                    if let Some(Hit::Card(node)) = dr.hit {
                        let at = [q[0] + dr.grab[0], q[1] + dr.grab[1]];
                        if self.drop_card(f.snap, node, dr.block, at) {
                            let ptr = f.feeds.get(&dr.block).map_or(0, |x| std::sync::Arc::as_ptr(x) as usize);
                            self.card_settle = Some((dr.block, ptr, node, [q[0] - dr.press.from[0], q[1] - dr.press.from[1]], f.snap.rev));
                        }
                    } else if let Some(Hit::Grip(node)) = dr.hit {
                        self.drop_card(f.snap, node, dr.block, q);
                    }
                }
                (true, Some(q)) => {
                    let target = arrange::snap(dr.held(p, q), f.cfg);
                    let others: Vec<(Id, Box4)> = rects.iter().filter(|(id, _)| *id != dr.block).copied().collect();
                    let after: Vec<(Id, Box4)> = arrange::settle(target, &others).into_iter().chain([(dr.block, target)]).collect();
                    // 只发真动了的：没挪的块不进这次撤销。
                    let moves: Vec<(Id, [f64; 2], [f64; 2])> = after
                        .iter()
                        .filter(|(id, b)| rects.iter().find(|(r, _)| r == id).is_none_or(|(_, old)| old != b))
                        .map(|(id, b)| (*id, [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0], [b[2] - b[0], b[3] - b[1]]))
                        .collect();
                    if !moves.is_empty() {
                        self.asks.push(Request::Blocks(moves));
                        self.settle = Some((f.snap.rev, after));
                    }
                }
                // 没拖 = 点了它：固定页的卡交给页面自己的规则，待确认的确认 / 不要先淡出，别的和白板同一份（`Effect::of_hit`）。
                (false, _) => match dr.hit {
                    Some(Hit::Card(node)) if self.fixed.is_some() => self.touches.push(Touch::Card { block: dr.block, node }),
                    ref h if self.fixed.is_some() && is_blank(h.as_ref()) => {
                        if let Some(q) = input.pointer {
                            let drop_props = components::drop_in(&self.pills, q)
                                .or_else(|| h.as_ref().and_then(|hit| hit.drop_props(q)))
                                .unwrap_or_default();
                            self.touches.push(Touch::Blank { block: dr.block, at: q, drop_props });
                        }
                    }
                    Some(Hit::Answer(message, index, accept)) => {
                        if !self.leaving.iter().any(|l| (l.message, l.index) == (message, index)) {
                            self.leaving.push(Leaving { message, index, accept, sent: false });
                        }
                    }
                    Some(h) => self.out.extend(Effect::of_hit(&h, f.snap)),
                    None => {}
                },
                _ => {}
            }
        }
    }

    /// 固定页里松手：落在别的卡的目标上 = 挂到它下面；落在自己那块里 = 那块的落点；别处或无实际变更时什么也不做。
    /// 返回是否发出了写入命令（用于在 feed 刷新前保持卡片在松手处）。
    fn drop_card(&mut self, snap: &Snapshot, node: Id, block: Id, q: [f32; 2]) -> bool {
        if let Some(to) = components::parent_in(&self.pills, q).filter(|&to| to != node) {
            if snap.relations.iter().any(|r| r.live() && r.from == to && r.to == node && matches!(r.kind, RelationKind::Contains)) {
                return false;
            }
            self.asks.push(Request::Reparent { nodes: vec![node], to });
            true
        } else if self.blocks.iter().any(|(b, r)| *b == block && contains(*r, q))
            && let Some(props) = components::drop_in(&self.pills, q)
        {
            let cur = snap.props.get(&node);
            let changed = props.iter().any(|(k, v)| cur.and_then(|list| list.iter().find(|(ck, _)| ck == k).map(|(_, cv)| cv.as_str())).unwrap_or("") != v.as_str());
            if !changed {
                return false;
            }
            self.asks.push(Request::SetProps { nodes: vec![node], props });
            true
        } else {
            false
        }
    }

    /// 这一帧画着的各块和块名（按位置排）：日程页顶行"＋"问加到哪一块（热力图不新建卡片）。
    pub fn titled_blocks(&self) -> Vec<(Id, String)> {
        let titles = self.shows.as_ref().map(|(_, m)| m);
        self.blocks
            .iter()
            .filter_map(|(b, _)| titles?.get(b).filter(|&&(show, sp, _, _)| show != Show::Heatmap && !hide_matches(&self.hide, show, sp)).map(|(_, _, t, _)| (*b, t.clone())))
            .collect()
    }

    /// 从页面外（如白板经顶部导航胶囊）拖卡进来，在屏幕坐标 `q` 落点该写什么：先查是否落在接受子卡的目标卡上，否则查所在可见块（`fresh` 合并组件槽位 `drop_in` 属性）。
    pub fn external_drop_at(&self, f: &PageIn, q: [f32; 2]) -> Option<ExternalDrop> {
        if let Some(to) = components::parent_in(&self.pills, q) {
            return Some(ExternalDrop::Parent(to));
        }
        let &(block_id, _) = self.blocks.iter().rev().find(|(_, r)| r[3] >= f.area[1] && r[1] <= f.area[3] && contains(*r, q))?;
        let mut props = f.feeds.get(&block_id).map(|x| x.fresh.clone()).unwrap_or_default();
        if let Some(drop_props) = components::drop_in(&self.pills, q) {
            merge_props(&mut props, drop_props);
        }
        (!props.is_empty()).then_some(ExternalDrop::Props(props))
    }


    /// 固定页里这一块这一帧不画（`hide` 里有它的画法与跨度）。
    fn hidden(&self, c: &Component) -> bool {
        self.shows.as_ref().and_then(|(_, m)| m.get(&c.id)).is_some_and(|&(s, sp, _, _)| hide_matches(&self.hide, s, sp))
    }

    /// at：按下处的页面坐标；q：按下处的屏幕位置。
    fn press(&mut self, block: Id, mode: Mode, at: [f64; 2], q: [f32; 2], rects: &[(Id, Box4)], hit: Option<Hit>) {
        if let Some(&(_, start)) = rects.iter().find(|(id, _)| *id == block) {
            let grab = match &hit {
                Some(Hit::Card(node)) => self.card(*node).map_or([0.0, 0.0], |r| [(r[0] + r[2]) / 2.0 - q[0], (r[1] + r[3]) / 2.0 - q[1]]),
                _ => [0.0, 0.0],
            };
            self.card_settle = None;
            // 拉改大小角照旧；别的按下落在能翻页的画面空处就是翻页（挪块靠标题行）。
            let turn = matches!(mode, Mode::Move).then(|| components::pager_at(&self.pills, q)).flatten();
            self.drag = Some(Drag { block, mode, press: crate::press::Press::at(q), grab, start, at, hit, turn });
        }
    }

    /// 顶行：主页是日期 + 周几，固定页是页名。
    fn head(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, region: &Region, home: bool) {
        let (theme, d) = (f.theme, f.dpr);
        let st = theme.ui_style("user_page", &[]);
        let mut out = Vec::new();
        let line = |t: &kb_theme::TextStyle| t.line(d);
        let base = (p.head[1] + p.head[3]) / 2.0;
        let title = if home { crate::dates::words(f.today).0 } else { region.name.clone() };
        let w = paint::text_line(&mut out, theme, &mut self.measure, [p.head[0], base - line(&st.title) / 2.0], p.head[2] - p.head[0], &title, &st.title, d);
        if home {
            let day = crate::dates::words(f.today).1;
            let gap = st.padding * d / 4.0;
            paint::text_line(&mut out, theme, &mut self.measure, [p.head[0] + w + gap, base - line(&st.minor) / 2.0], p.head[2] - p.head[0] - w - gap, &day, &st.minor, d);
        }
        ui.prims(out);
    }

    /// 各块：组件照白板上的画法画进格子里；指着的那块右上一颗拿掉钮、右下一个改大小的角标；拖着时落点垫一块淡底。
    #[allow(clippy::too_many_arguments)]
    fn draw_blocks(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, rects: &[(Id, Box4)], ghost: Option<Box4>, over: Option<[f32; 2]>, leave: &[(Id, usize, f32)]) {
        let (theme, d) = (f.theme, f.dpr);
        if let Some(g) = ghost {
            let s = theme.ui_style("user_page_ghost", &[]);
            ui.prims([Prim::Fill { rect: p.block(g), radius: s.radius * d, corner: s.corner, color: s.fill.0 }]);
        }
        self.blocks.clear();
        self.pills.clear();
        let held = self.drag.as_ref().filter(|dr| dr.carrying() && self.fixed.is_none()).map(|dr| dr.block);
        // 固定页拖卡：那张卡跟手浮起（拖底边的是周历事件改结束）；松手后新 feed 回来前保持在松手位置，不弹回原点。
        let lift = self
            .drag
            .as_ref()
            .filter(|dr| dr.carrying() && self.fixed.is_some())
            .zip(f.input.pointer)
            .and_then(|(dr, q)| match dr.hit {
                Some(Hit::Card(node)) => Some((node, [q[0] - dr.press.from[0], q[1] - dr.press.from[1]], false)),
                Some(Hit::Grip(node)) => Some((node, [q[0] - dr.press.from[0], q[1] - dr.press.from[1]], true)),
                _ => None,
            })
            .or_else(|| self.card_settle.map(|(_, _, node, by, _)| (node, by, false)));
        // 手里那块最后画（压在别的上面）。
        let order = rects.iter().filter(|(id, _)| Some(*id) != held).chain(rects.iter().filter(|(id, _)| Some(*id) == held));
        let mut out = Vec::new();
        for (bid, b) in order {
            let r = p.block(*b);
            self.blocks.push((*bid, r));
            if r[3] < f.area[1] || r[1] > f.area[3] {
                continue;
            }
            // 还没解析好（刚加的块、后台还在算）或数据坏了的块：占着位置，不画。
            let Some(comp) = f.comps.get(bid) else { continue };
            let feed = f.feeds.get(bid).map(|x| &**x);
            // 自建页指着的块右上有 ⋯ 钮：标题行右边的字一直给它留着位置（指上去时字不跳）。
            let reserve = if self.fixed.is_none() { r[2] - corner_button(theme, r, d)[0] } else { 0.0 };
            let pointer = over.filter(|_| self.drag.is_none());
            let cx = BuildCx { theme, rect: r, k: p.k, dpr: d, seed: bid.seed(), id: *bid, snap: None, feed, lift: lift.map(|(n, by, _)| (n, by)), grip: lift.is_some_and(|l| l.2), leave, pointer, reserve };
            comp.paint(&cx, &mut out, &mut self.pills);
        }
        ui.prims(out);
        // 待确认行的 ✓ ✗：名字悬停才出，落在钮下面。
        let tag = ui.size("toolbar_tag")[1];
        for (n, (r, h)) in self.pills.iter().enumerate() {
            if let Hit::Answer(.., accept) = h {
                let name = theme.toolbar.tag(if *accept { "accept" } else { "reject" });
                ui.hover_tag(id("answer").child(n), *r, [(r[0] + r[2]) / 2.0, r[3] + tag], name, "toolbar_tag", &mut self.measure);
            }
        }
        // 指着哪块（拖着时就是手里那块）：只有它露出两样小东西，平时页面上什么钮都没有。
        self.hover = self.drag.as_ref().map(|dr| dr.block).or_else(|| over.and_then(|q| self.blocks.iter().rev().find(|(_, r)| contains(*r, q)).map(|(b, _)| *b)));
        if self.fixed.is_some() {
            self.hover = None;
        }
        if let Some((_, r)) = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h)).copied() {
            if self.drag.is_none() {
                let more = corner_button(theme, r, d);
                self.more_at = [more[0], more[3]];
                ui.icon_button_as(id("more"), more, Icon::More, "user_page_close", Flags::default());
            }
            let g = grip_rect(theme, r, d);
            let s = theme.ui_style("user_page_grip", &[]);
            // 两条短线拼成一个直角，贴着右下角：拉它改大小。
            let line = |a: [f32; 2], b: [f32; 2]| Prim::Line { points: vec![a, b], color: s.stroke.color.0, width: s.stroke.width * d };
            ui.prims([line([g[0], g[3]], [g[2], g[3]]), line([g[2], g[1]], [g[2], g[3]])]);
        }
    }

    /// 页底一行：右边"加一块"（开选面板弹窗）。
    fn row(&mut self, ui: &mut Ui, f: &PageIn, p: &Places) {
        self.buttons.clear();
        if let Some(r) = place::flow(f.theme, &mut self.measure, p.row, p.row[2], &[("加一块", true)], true, f.dpr).first() {
            ui.button(id("add"), *r, Some(Icon::Plus), "加一块", Flags::default());
            self.buttons.push(("add", *r));
        }
    }

    /// 这一帧的点击：加一块、块菜单、拿掉块。
    fn clicks(&mut self, events: &[Event], snap: &Snapshot, cfg: &kb_command::PageSettings) {
        let Some(region) = self.region(snap).map(|r| r.id) else { return };
        // 弹窗开着时点击全归它（底下的钮收不到）。
        if self.picker.is_open() {
            if let Some(picked) = self.picker.handle(events) {
                self.pick(picked, region, snap, cfg);
            }
            return;
        }
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("add") => self.picker.add(),
                Event::Clicked(i) if i == id("more") => {
                    if let Some(b) = self.hover {
                        self.menu.show(b, self.more_at);
                    }
                }
                _ => {}
            }
        }
        match self.menu.handle(events) {
            Some(Chosen::Switch(block)) => {
                let now = snap.components.get(&block).and_then(picker::preset_of);
                self.picker.switch(block, now);
            }
            Some(Chosen::Drop(block)) => self.asks.push(Request::Page(json!({ "page": region, "drop": [block] }))),
            None => {}
        }
        match self.item_menu.handle(events) {
            Some(Ok(t)) => self.touches.push(t),
            Some(Err(node)) => self.out.push(Effect::Open(node, crate::page_doc::Origin::Note)),
            None => {}
        }
    }
}

impl Overlay for UserPages {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.open = false;
        self.drag = None;
        self.card_settle = None;
        self.asked_material = None;
        self.picker.close();
        self.menu.close();
        self.item_menu.close();
    }

    fn back(&mut self) -> bool {
        self.item_menu.close() || self.menu.close() || self.picker.close()
    }

    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.frame_with(ui, f, |_, _| {})
    }

    fn handle(&mut self, events: &[Event], f: &PageIn) {
        self.clicks(events, f.snap, f.cfg);
    }

    fn take(&mut self) -> Vec<Effect> {
        let mut out: Vec<Effect> = self.asks.drain(..).map(Effect::Send).collect();
        out.append(&mut self.out);
        out
    }

    fn undo(&self) -> bool {
        true
    }

    fn reply(&mut self, name: &str, v: &serde_json::Value, tag: u64) {
        match name {
            "decks" if tag == DECKS_TAG => self.material.set_decks(crate::recall_page::DeckList::read(v)),
            "readings" => self.material.set_reading(panel_rows::read_marks(v)),
            _ => {}
        }
    }
}

/// 页面要 `decks` 时带的标签：闪卡页自己的代号从小往大发（它只认自己那个），这个取不到的值不会撞上。
const DECKS_TAG: u64 = u64::MAX;


/// 判断 `show`/`span` 是否命中 `hide` 规则（None 匹配该画法的所有跨度）。
fn hide_matches(hide: &[(Show, Option<Span>)], show: Show, span: Option<Span>) -> bool {
    hide.iter().any(|&(hs, hsp)| hs == show && hsp.is_none_or(|want| span == Some(want)))
}

/// 快照里的块是无序的：按位置排（先上后下、同行先左后右），点亮一串和画的先后才确定（日程的点亮一串也按它）。
pub(crate) fn by_place(comps: &mut [&Component]) {
    comps.sort_by(|a, b| a.pos[1].total_cmp(&b.pos[1]).then(a.pos[0].total_cmp(&b.pos[0])));
}

/// 一块在页面坐标里的矩形：存了大小用存的，没存按主题里这种组件的默认大小（主题单位 = 页面单位；还没解析好的先占 0）。
pub(crate) fn extent(c: &Component, theme: &Theme, parsed: &Parsed) -> Box4 {
    let s = c.size.unwrap_or_else(|| parsed.get(&c.id).map_or([0.0; 2], |k| k.size(theme).map(f64::from)));
    [c.pos[0] - s[0] / 2.0, c.pos[1] - s[1] / 2.0, c.pos[0] + s[0] / 2.0, c.pos[1] + s[1] / 2.0]
}

/// 指着的块右上角的拿掉钮。
pub(crate) fn corner_button(theme: &Theme, r: Rect, d: f32) -> Rect {
    let s = theme.ui_style("user_page_close", &[]);
    let ([w, h], m) = (s.size.map(|v| v * d), s.padding * d);
    [r[2] - m - w, r[1] + m, r[2] - m, r[1] + m + h]
}

/// 指着的块右下角的改大小角标（也是抓它的范围）。
pub(crate) fn grip_rect(theme: &Theme, r: Rect, d: f32) -> Rect {
    let s = theme.ui_style("user_page_grip", &[]);
    let ([w, h], m) = (s.size.map(|v| v * d), s.padding * d);
    [r[2] - m - w, r[3] - m - h, r[2] - m, r[3] - m]
}

#[cfg(test)]
mod tests {
    use super::ensure_week_time;

    #[test]
    fn ensure_week_time_fills_default_clock_only_for_pure_date_without_importance() {
        let mut props = vec![("due".into(), "2026-12-15".into())];
        ensure_week_time(&mut props, None);
        assert_eq!(props, vec![("due".into(), "2026-12-15T09:00".into())]);

        let mut timed = vec![("due".into(), "2026-12-15T14:30".into())];
        ensure_week_time(&mut timed, None);
        assert_eq!(timed, vec![("due".into(), "2026-12-15T14:30".into())]);

        let mut todo = vec![("due".into(), "2026-12-15".into()), ("importance".into(), "0.70".into())];
        ensure_week_time(&mut todo, None);
        assert_eq!(todo, vec![("due".into(), "2026-12-15".into()), ("importance".into(), "0.70".into())]);
    }
}

