//! 自建页面（design/views.md「页面」，restyle-v3.md 第 5 节主人定）：主页就是第一张；盖住白板露出来的那块（同闪卡页，聊天面板留着）。
//! 页面是带 `page` 标记的区域，块是组件表里的行（视图……），画法和白板上同一个 kb-scene 组件，只是相机固定比例、竖着滚。
//! 拖一块换位置（日历、时间线画面空处的拖动是翻页，挪块靠标题行，见 views.md VW5）、拉右下角改大小：吸格子、压到的往下推（arrange.rs），松手发一个 batch 的 move；加块、拿掉块、新页面、删页面走 update_page。
//! 第一次打开主页、库里还没有照 home 模板建的页面，就发一次 update_page { template: "home" }（默认页是数据，assets/pages/home.toml）。
//! 数据只经命令写、只从快照读；摆放在 place.rs（唯一的函数）。
//! 版面固定的系统页（日程 `plan`，`UserPages::fixed`）走同一个循环：块不拖不改大小不加不删、没有页底一行，
//! 改成按住一块里的卡拖（卡跟手浮起，松手落在别的卡的目标上 = 挂到它下面，落在自己那块里 = 那块的落点，落点的认法同白板）；
//! 点卡不直接打开，交给页面自己的规则（`take_clicked`，日程的点亮一串在 plan_page/）。
//! 自建页（非固定）：页底“加一块”开选面板弹窗（picker.rs）；指着一块右上的 ⋯ 开块菜单（menu.rs：切换内容（同一个弹窗）、拿掉）；非主页的页名点一下就地改名（rename.rs）；
//! 点进度行 = 聚焦那个组件（交 `Effect::Go`，白板镜头去它所在的区域）；点待确认行的确认 / 不要 = 那行先往右淡出（theme `[motion] row_leave`）、淡完才发命令。

mod arrange;
mod menu;
mod picker;
pub(crate) mod place;
mod rename;
pub(crate) mod touch;

use kb_ui::geom::contains;
use std::collections::HashMap;

use kb_command::page_template;
use kb_domain::{Component, Id, Region, RelationKind, Snapshot, view::{Show, Source, View}};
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
use rename::Rename;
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
    /// 按下时的指针（物理像素）和那块的页面矩形。
    from: [f32; 2],
    /// 固定页拖卡时：卡片中心减去按下处（松手按卡中心算落点，不跳）。
    grab: [f32; 2],
    start: Box4,
    /// 动过 [edit] slop 才算拖，否则松手是一下点击。
    moved: bool,
    /// 按下时指着的组件里的地方（列表的方框、一行卡）：没拖就当点了它。
    hit: Option<Hit>,
    /// 按在日历、时间线的画面空处（视图组件 id）：拖动是翻页（`components::pager_at`），块和卡都不跟着走。
    turn: Option<Id>,
}

impl Drag {
    /// 手里正拖着东西（块、卡）：翻页的拖动手里什么也没有。
    fn carrying(&self) -> bool {
        self.moved && self.turn.is_none()
    }
}

#[derive(Default)]
pub struct UserPages {
    pub open: bool,
    /// 版面固定的系统页（页面名，如 "plan"）；None = 主页和自建页面。
    fixed: Option<&'static str>,
    /// 固定页里这一帧不画的画法（日程的两档各藏另一档的块）。
    pub hide: Vec<Show>,
    /// 固定页里的点按（点了卡、空处、块上的＋、条目菜单），页面自己的规则取走（`take_touch`）。
    touches: Vec<Touch>,
    /// 条目右键菜单、上一帧画出来的各块右上的＋钮（块 id，下标 = 钮的 id 序号）。
    item_menu: ItemMenu,
    pluses: Vec<(Id, Rect)>,
    /// 看的是哪张页面；None = 主页。
    current: Option<Id>,
    scroll: f32,
    drag: Option<Drag>,
    /// 松手后、新快照回来之前按落点画（版本号 = 发出时的快照），免得弹回去一帧。
    settle: Option<(u64, Vec<(Id, Box4)>)>,
    /// 固定页拖卡松手后、新 feed 回来前保持在松手偏移（块 id、旧 feed 指针、卡 id、偏移、发出时的快照版本），按版本落地精确归位。
    card_settle: Option<(Id, usize, Id, [f32; 2], u64)>,
    /// 主页还没有、已经要过一次了（重开主页时清掉，删了主页再点就再建一次）。
    asked_home: bool,
    /// 点了"新页面"：那时已有的页面；新快照里多出来的那张就打开它。
    asked_new: Option<Vec<Id>>,
    /// “加一块”和“切换内容”共用的选面板弹窗（picker.rs）。
    picker: Picker,
    /// “闪卡待复习”“最近在读”的原料，和上次要它时的（快照版本、今天）：回到页面、库或日期变了才重新要。
    pub material: Material,
    asked_material: Option<(u64, String)>,
    /// 上一帧画出来的：各块的屏幕矩形、指着的那块、组件里点得到的地方、页底各页的 id（点击按它认）。
    blocks: Vec<(Id, Rect)>,
    hover: Option<Id>,
    pills: Vec<(Rect, Hit)>,
    chips: Vec<Id>,
    /// 页底各钮（名字、矩形）：截图按它点。
    buttons: Vec<(&'static str, Rect)>,
    asks: Vec<Request>,
    /// 交给白板页面的别的事：点开组件里的一张卡、翻页（`Views::step`，界面状态不进库）、开表格格子、进度行去它所在的白板。
    out: Vec<Effect>,
    /// 各视图块的画法（按快照版本解析一次，每帧判藏不藏不再解析 JSON）。
    shows: Option<(u64, HashMap<Id, (Show, String)>)>,
    menu: BlockMenu,
    /// 正在改名的页名；`title` 是上一帧页名的矩形（改名时是输入框，egui 那一趟用；主页和固定页没有）。
    rename: Option<Rename>,
    title: Option<Rect>,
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
        self.current = None;
        self.asked_home = false;
        self.scroll = 0.0;
    }

    fn end_rename(&mut self, commit: bool) {
        if let Some(r) = self.rename.take()
            && commit
            && let Some(req) = r.commit()
        {
            self.asks.push(req);
        }
    }

    /// 固定页里这一帧的点按（点了哪块里的哪张卡、哪处空地、块上的＋、条目菜单的改名和删除）。
    pub fn take_touch(&mut self) -> Vec<Touch> {
        std::mem::take(&mut self.touches)
    }

    /// 上一帧组件报的落点（屏幕像素）。
    pub fn pills(&self) -> &[(Rect, Hit)] {
        &self.pills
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

    /// 上一帧页名（点它改名）的矩形。
    pub fn title_rect(&self) -> Option<Rect> {
        self.title
    }

    /// 上一帧页底叫 name 的钮（"add"、"new"、"page" 是第一张别的页面）。
    pub fn row_button(&self, name: &str) -> Option<Rect> {
        self.buttons.iter().find(|(n, _)| *n == name).map(|(_, r)| *r)
    }

    /// 开着的块菜单那张纸（截图按它点“切换内容”）。
    pub fn menu_paper(&self) -> Option<Rect> {
        self.menu.rect()
    }

    /// 选面板弹窗上一帧第 i 种那一行（截图按它点）、预览是否还在出。
    pub fn picker_item(&self, i: usize) -> Option<Rect> {
        self.picker.item_rect(i)
    }

    pub fn picker_pending(&self) -> bool {
        self.picker.pending()
    }

    /// 页上有靠原料的面板、或选面板弹窗开着，就向命令线程要一份新的。
    fn ask_material(&mut self, f: &PageIn) {
        let needs = self.picker.is_open() || self.blocks.iter().any(|(id, _)| f.snap.components.get(id).is_some_and(needs_material));
        let key = (f.snap.rev, f.today.to_string());
        if needs && self.asked_material.as_ref() != Some(&key) {
            self.asked_material = Some(key);
            self.asks.push(Request::ReadTagged("decks", json!({}), DECKS_TAG));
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

    /// 正看着的页面（没有就是 None：主页还没建好，或看的那张被删了）。
    fn region<'s>(&mut self, snap: &'s Snapshot) -> Option<&'s Region> {
        if let Some(name) = self.fixed {
            return snap.page_from(name);
        }
        if let Some(before) = &self.asked_new
            && let Some(new) = snap.pages().into_iter().find(|r| !before.contains(&r.id))
        {
            (self.current, self.asked_new, self.scroll) = (Some(new.id), None, 0.0);
        }
        match self.current.and_then(|id| snap.regions.get(&id)) {
            Some(r) => Some(r),
            None => {
                self.current = None;
                snap.page_from("home")
            }
        }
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
            let shows = f.snap.components.values().filter(|c| c.kind == kb_domain::view::KIND).filter_map(|c| serde_json::from_str::<View>(&c.data).ok().map(|v| (c.id, (v.show, v.title)))).collect();
            self.shows = Some((f.snap.rev, shows));
        }
        let mut comps: Vec<&Component> = f.snap.components.values().filter(|c| c.region == region.id && !self.hidden(c)).collect();
        by_place(&mut comps);
        let mut rects: Vec<(Id, Box4)> = comps.iter().map(|c| (c.id, extent(c, theme, f.comps))).collect();
        match &self.settle {
            Some((rev, after)) if *rev == f.snap.rev => rects.iter_mut().for_each(|(id, b)| *b = after.iter().find(|(a, _)| a == id).map_or(*b, |(_, n)| *n)),
            _ => self.settle = None,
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
            let held = arrange::raw(dr.mode, dr.start, [((q[0] - dr.from[0]) / p.k) as f64, ((q[1] - dr.from[1]) / p.k) as f64]);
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
        let pages = f.snap.pages();
        ui.clipped(f.area, 0.0, |ui| {
            self.head(ui, f, &p, region, home);
            head(ui, p.head);
            self.draw_blocks(ui, f, &p, &rects, ghost, over, &leave);
            if self.fixed.is_none() {
                self.row(ui, f, &p, region, home, &pages);
            }
        });
        self.menu.frame(ui, theme, d, f.area);
        self.item_menu.frame(ui, theme, d, f.area);
        if !self.picker.is_open() {
            self.cursors(ui, f);
        }
        self.ask_material(f);
        let previewing = self.picker.frame(ui, f, &self.material);
        previewing || self.drag.as_ref().is_some_and(|dr| dr.moved) || self.fade.sweep()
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
            Some(dr) if dr.moved => ui.cursor_hold(Cursor::Grabbing),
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
        // 改名时点输入框外面 = 写下去；块菜单开着时按下归它（点纸外 = 收起，不再开始拖块）。
        if input.pressed && self.rename.is_some() && over.is_some_and(|q| self.title.is_none_or(|t| !contains(t, q))) {
            self.end_rename(true);
        }
        if input.pressed
            && let Some(q) = over
            && !self.menu.eat(q)
            && !self.item_menu.eat(q)
        {
            if self.fixed.is_some() {
                // 固定页：按在哪一块、哪处（卡、方框）上；只有卡拖得动。
                // ＋钮自己收点击（handle），不当成点在空处。
                if self.pluses.iter().any(|(_, r)| contains(*r, q)) {
                } else if let Some(&(b, _)) = self.blocks.iter().rev().find(|(_, r)| contains(*r, q)) {
                    let hit = components::hits_at(&self.pills, q).next().map(|(_, h)| h.clone());
                    self.press(b, Mode::Move, q, rects, hit);
                }
            } else {
            let close = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h)).map(|(_, r)| corner_button(f.theme, *r, f.dpr));
            let grip = self.hover.and_then(|h| self.blocks.iter().find(|(b, _)| *b == h)).map(|(b, r)| (*b, grip_rect(f.theme, *r, f.dpr)));
            if close.is_some_and(|c| contains(c, q)) {
                // 拿掉钮自己收点击（handle）。
            } else if let Some((b, _)) = grip.filter(|(_, g)| contains(*g, q)) {
                self.press(b, Mode::Resize, q, rects, None);
            } else if let Some(&(b, _)) = self.blocks.iter().rev().find(|(_, r)| contains(*r, q)) {
                let hit = self.pills.iter().rev().find(|(r, _)| contains(*r, q)).map(|(_, h)| h.clone());
                self.press(b, Mode::Move, q, rects, hit);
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
            dr.moved |= ((q[0] - dr.from[0]).hypot(q[1] - dr.from[1]) as f64) > f.theme.edit.slop * f.dpr as f64;
        }
        if input.released
            && let Some(dr) = self.drag.take()
        {
            match (dr.moved, input.pointer) {
                (true, Some(q)) if dr.turn.is_some() => {
                    let by = [q[0] - dr.from[0], q[1] - dr.from[1]];
                    if let (Some(view), Some(nav)) = (dr.turn, components::view::turn(by, f.theme.week.turn * f.dpr)) {
                        self.out.push(Effect::Page(view, nav));
                    }
                }
                (true, Some(q)) if self.fixed.is_some() => {
                    if let Some(Hit::Card(node)) = dr.hit {
                        let at = [q[0] + dr.grab[0], q[1] + dr.grab[1]];
                        if self.drop_card(f.snap, node, dr.block, at) {
                            let ptr = f.feeds.get(&dr.block).map_or(0, |x| std::sync::Arc::as_ptr(x) as usize);
                            self.card_settle = Some((dr.block, ptr, node, [q[0] - dr.from[0], q[1] - dr.from[1]], f.snap.rev));
                        }
                    } else if let Some(Hit::Grip(node)) = dr.hit {
                        self.drop_card(f.snap, node, dr.block, q);
                    }
                }
                (true, Some(q)) => {
                    let held = arrange::raw(dr.mode, dr.start, [((q[0] - dr.from[0]) / p.k) as f64, ((q[1] - dr.from[1]) / p.k) as f64]);
                    let target = arrange::snap(held, f.cfg);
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
                            self.touches.push(Touch::Blank { block: dr.block, at: q });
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

    /// 块 block（屏幕矩形 r，页面缩放 k）的＋钮：紧跟在标题和张数后面（右边常有翻页钮、开关，不抢）；样式 `[ui.user_page_plus]`，张数留三位的宽。
    fn plus_at(&mut self, theme: &Theme, block: Id, r: Rect, k: f32, d: f32) -> Rect {
        let Some((show, title)) = self.shows.as_ref().and_then(|(_, m)| m.get(&block)) else { return corner_button(theme, r, d) };
        let st = theme.component_style(kb_domain::view::KIND, show.key());
        let (pad, s) = (st.padding * k, theme.ui_style("user_page_plus", &[]).size.map(|v| v * d));
        let words = crate::paint::width(&mut self.measure, theme, title, &st.title) + crate::paint::width(&mut self.measure, theme, "000", &st.tag);
        let x = r[0] + pad + words * k + pad;
        let mid = r[1] + pad + st.title.line(k) / 2.0;
        [x, mid - s[1] / 2.0, x + s[0], mid + s[1] / 2.0]
    }

    /// 上一帧块 block 的＋钮（截图按它指）。
    pub fn plus_rect(&self, block: Id) -> Option<Rect> {
        self.pluses.iter().find(|(b, _)| *b == block).map(|(_, r)| *r)
    }

    /// 固定页里这一块这一帧不画（`hide` 里有它的画法）。
    fn hidden(&self, c: &Component) -> bool {
        self.shows.as_ref().and_then(|(_, m)| m.get(&c.id)).is_some_and(|(s, _)| self.hide.contains(s))
    }

    fn press(&mut self, block: Id, mode: Mode, q: [f32; 2], rects: &[(Id, Box4)], hit: Option<Hit>) {
        if let Some(&(_, start)) = rects.iter().find(|(id, _)| *id == block) {
            let grab = match &hit {
                Some(Hit::Card(node)) => self.card(*node).map_or([0.0, 0.0], |r| [(r[0] + r[2]) / 2.0 - q[0], (r[1] + r[3]) / 2.0 - q[1]]),
                _ => [0.0, 0.0],
            };
            self.card_settle = None;
            // 拉改大小角照旧；别的按下落在能翻页的画面空处就是翻页（挪块靠标题行）。
            let turn = matches!(mode, Mode::Move).then(|| components::pager_at(&self.pills, q)).flatten();
            self.drag = Some(Drag { block, mode, from: q, grab, start, moved: false, hit, turn });
        }
    }

    /// 顶行：主页是日期 + 周几，别的页是页名 + 右边一颗删页面的钮。
    fn head(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, region: &Region, home: bool) {
        let (theme, d) = (f.theme, f.dpr);
        let st = theme.ui_style("user_page", &[]);
        let mut out = Vec::new();
        let line = |t: &kb_theme::TextStyle| t.line(d);
        let base = (p.head[1] + p.head[3]) / 2.0;
        let title = match (home, &self.rename) {
            (true, _) => date_words(f.today).0,
            (false, Some(r)) => r.text.clone(),
            (false, None) => region.name.clone(),
        };
        let w = paint::text_line(&mut out, theme, &mut self.measure, [p.head[0], base - line(&st.title) / 2.0], p.head[2] - p.head[0], &title, &st.title, d);
        if home {
            let day = date_words(f.today).1;
            let gap = st.padding * d / 4.0;
            paint::text_line(&mut out, theme, &mut self.measure, [p.head[0] + w + gap, base - line(&st.minor) / 2.0], p.head[2] - p.head[0] - w - gap, &day, &st.minor, d);
        }
        ui.prims(out);
        self.title = None;
        if !home && self.fixed.is_none() {
            let s = theme.ui_style("user_page_close", &[]).size.map(|v| v * d);
            let r = [p.head[2] - s[0], base - s[1] / 2.0, p.head[2], base + s[1] / 2.0];
            ui.icon_button_as(id("delete"), r, Icon::Close, "user_page_close", Flags::default());
            // 页名：点它改名（悬停垫一块底）；改名时名字下面一条线，输入框占到删页钮左边。
            let tp = theme.ui_style("user_page_title", &[]);
            let pad = tp.padding * d;
            let (top, bottom) = (base - line(&st.title) / 2.0 - pad / 2.0, base + line(&st.title) / 2.0 + pad / 2.0);
            if self.rename.is_some() {
                let right = r[0] - pad;
                ui.prims([Prim::Line { points: vec![[p.head[0], bottom], [right, bottom]], color: tp.stroke.color.0, width: tp.stroke.width * d }]);
                self.title = Some([p.head[0], top, right, bottom]);
            } else {
                let btn = [p.head[0] - pad, top, (p.head[0] + w + pad).min(r[0] - pad), bottom];
                ui.button_as(id("title"), btn, None, "", "user_page_title", Flags::default());
                self.title = Some(btn);
            }
        }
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
                Some(Hit::Card(node)) => Some((node, [q[0] - dr.from[0], q[1] - dr.from[1]], false)),
                Some(Hit::Grip(node)) => Some((node, [q[0] - dr.from[0], q[1] - dr.from[1]], true)),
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
        // 固定页每块右上一颗安静的＋（在这块里新写一项）；系统页没有块菜单，这个角是空的。
        self.pluses.clear();
        if self.fixed.is_some() {
            let seen: Vec<(Id, Rect)> = self.blocks.iter().filter(|(_, r)| r[3] >= f.area[1] && r[1] <= f.area[3]).copied().collect();
            for (bid, r) in seen {
                let at = self.plus_at(theme, bid, r, p.k, d);
                ui.icon_button_as(id("plus").child(self.pluses.len()), at, Icon::Plus, "user_page_plus", Flags::default());
                self.pluses.push((bid, at));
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

    /// 页底一行：主页左边"我的页面" + 别的页面 + 新页面；右边"加一块"（开选面板弹窗）。
    fn row(&mut self, ui: &mut Ui, f: &PageIn, p: &Places, region: &Region, home: bool, pages: &[&Region]) {
        let (theme, d) = (f.theme, f.dpr);
        let row = p.row;
        self.buttons.clear();
        if home {
            let st = theme.ui_style("user_page_row", &[]);
            let mut out = Vec::new();
            let line = st.title.line(d);
            let w = paint::text_line(&mut out, theme, &mut self.measure, [row[0], (row[1] + row[3] - line) / 2.0], row[2] - row[0], "我的页面", &st.title, d);
            ui.prims(out);
            let others: Vec<&&Region> = pages.iter().filter(|r| r.id != region.id).collect();
            self.chips = others.iter().map(|r| r.id).collect();
            let mut labels: Vec<(&str, bool)> = others.iter().map(|r| (r.name.as_str(), false)).collect();
            labels.push(("新页面", true));
            let gap = st.size[0] * d * 2.0;
            let rs = place::flow(theme, &mut self.measure, row, row[0] + w + gap, &labels, false, d);
            for (i, r) in rs.iter().enumerate().take(others.len()) {
                ui.button(id("page").child(i), *r, None, labels[i].0, Flags::default());
                self.buttons.push(("page", *r));
            }
            if let Some(r) = rs.last() {
                ui.button(id("new"), *r, Some(Icon::Plus), "新页面", Flags::default());
                self.buttons.push(("new", *r));
            }
        }
        if let Some(r) = place::flow(theme, &mut self.measure, row, row[2], &[("加一块", true)], true, d).first() {
            ui.button(id("add"), *r, Some(Icon::Plus), "加一块", Flags::default());
            self.buttons.push(("add", *r));
        }
    }

    /// 这一帧的点击：各页、新页面、加一块、拿掉块、删页面。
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
                Event::Clicked(i) if i == id("new") => {
                    self.asked_new = Some(snap.pages().iter().map(|r| r.id).collect());
                    self.asks.push(Request::Page(json!({})));
                }
                Event::Clicked(i) if (0..self.pluses.len()).any(|n| i == id("plus").child(n)) => {
                    if let Some(&(block, _)) = (0..self.pluses.len()).find(|n| i == id("plus").child(*n)).and_then(|n| self.pluses.get(n)) {
                        self.touches.push(Touch::Plus { block });
                    }
                }
                Event::Clicked(i) if i == id("add") => self.picker.add(),
                Event::Clicked(i) if i == id("more") => {
                    if let Some(b) = self.hover {
                        self.menu.show(b, self.more_at);
                    }
                }
                Event::Clicked(i) if i == id("title") => {
                    if let Some(r) = snap.regions.get(&region) {
                        self.rename = Some(Rename::new(region, &r.name));
                    }
                }
                Event::Clicked(i) if i == id("delete") => {
                    self.asks.push(Request::Act("delete", json!({ "pages": [region] })));
                    (self.current, self.scroll) = (None, 0.0);
                }
                Event::Clicked(i) => {
                    if let Some(n) = (0..self.chips.len()).find(|n| i == id("page").child(*n)) {
                        (self.current, self.scroll) = (Some(self.chips[n]), 0.0);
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
            Some(Err(node)) => self.out.push(Effect::Open(node, crate::page_view::Origin::Note)),
            None => {}
        }
    }
}

impl Overlay for UserPages {
    fn is_open(&self) -> bool {
        self.open
    }

    fn close(&mut self) {
        self.end_rename(true);
        self.open = false;
        self.drag = None;
        self.card_settle = None;
        self.asked_material = None;
        self.picker.close();
        self.menu.close();
        self.item_menu.close();
    }

    fn blur(&mut self) {
        if self.rename.is_some() {
            self.end_rename(true);
        }
    }

    fn back(&mut self) {
        if self.item_menu.close() || self.menu.close() || self.picker.close() {
        } else if self.rename.is_some() {
            self.end_rename(false);
        }
    }

    fn frame(&mut self, ui: &mut Ui, f: &PageIn) -> bool {
        self.frame_with(ui, f, |_, _| {})
    }

    fn handle(&mut self, events: &[Event], f: &PageIn) {
        self.clicks(events, f.snap, f.cfg);
    }

    /// egui 那一趟：改名的输入框。
    fn field(&mut self, ctx: &egui::Context, f: &PageIn) {
        let (Some(r), Some(rect)) = (self.rename.as_mut(), self.title) else { return };
        if let Some(commit) = rename::show(ctx, r, rect, f.theme, f.dpr) {
            self.end_rename(commit);
        }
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
            "decks" if tag == DECKS_TAG => self.material.set_decks(crate::recall_page::Decks::read(v)),
            "readings" => self.material.set_reading(panel_rows::read_marks(v)),
            _ => {}
        }
    }
}

/// 页面要 `decks` 时带的标签：闪卡页自己的代号从小往大发（它只认自己那个），这个取不到的值不会撞上。
const DECKS_TAG: u64 = u64::MAX;

fn needs_material(c: &Component) -> bool {
    c.kind == kb_domain::view::KIND && serde_json::from_str::<View>(&c.data).is_ok_and(|v| matches!(v.source, Source::Decks | Source::Reading))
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

/// "2026-11-25" → ("11 月 25 日", "周三")；读不懂就原样、不写周几。
fn date_words(today: &str) -> (String, String) {
    use chrono::Datelike;
    match chrono::NaiveDate::parse_from_str(today, "%Y-%m-%d") {
        Ok(day) => {
            const WEEK: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];
            (format!("{} 月 {} 日", day.month(), day.day()), WEEK[day.weekday().num_days_from_monday() as usize].to_string())
        }
        Err(_) => (today.to_string(), String::new()),
    }
}

