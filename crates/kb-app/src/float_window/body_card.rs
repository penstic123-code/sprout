//! 浮窗里的单张卡片（全程序打开 / 编辑卡片的唯一入口）：
//! 支持所见即所得 Markdown 编辑（`Typing`）、手绘批注与底部画笔条（`PageInk` / `PagePen`）、
//! 插入媒体附件、正面自动链接与背面关联翻转（含历史返回、定位到白板、回原对话、添加连接）。
//! 直接按屏幕物理坐标 `canvas` 排版与命中，使光标、输入法、选区、画笔和链接零偏差。

use std::{path::PathBuf, time::Duration};

use kb_domain::{Excerpt, Id, RelationKind, Snapshot, excerpt, media::Media};
use kb_motion::Motion;
use kb_scene::{
    draw::{Prim, Rect},
    page::{self, Mode as PageMode, Sheet, Slot},
    ui::InkTool,
};
use kb_theme::Theme;
use kb_ui::{Cursor, Event, Flags, Icon, Ui, geom::contains};

use super::{In, win::win_id};
use crate::{
    image_pick::ImagePick,
    ink_pop::Pick,
    measure::Measure,
    ops::Request,
    page_doc::{DocFetch, Origin},
    page_ink::{self, PageInk},
    page_keys::End,
    page_pen::{PagePen, PenAction},
    page_typing::{Follow, Typing},
    sketch::Sketcher,
};

/// 卡片内容区触发的外层动作（交给浮窗管理器 / 白板页执行）。
pub(super) enum CardAction {
    Jump(Id),
    Connect(Id),
    Chat(Id),
}

pub(super) struct CardBody {
    pub node: Id,
    pub inst: Option<Id>,
    pub origin: Origin,
    /// 回跳：页取回来就滑到这一轮的标题（导入对话的第几轮）。
    pub turn: Option<u32>,
    /// 卡片来源的 AI 对话 id（frontmatter `chat_session`；None = 无来源入口）。
    pub chat_session: Option<Id>,
    /// 通过关联 / 自动链接跳转过来的上一张卡栈。
    pub history: Vec<(Option<Id>, Id, Origin)>,
    pub fetch: DocFetch,
    pub typing: Typing,
    pub pictures: super::picture::Pictures,
    pub scroll: f32,
    pub content_h: f32,
    pub photos: Vec<(usize, [f32; 2])>,
    pub ink: PageInk,
    pub pen: PagePen,
    pub tool: InkTool,
    pub pen_at: [f32; 2],
    pub picking: ImagePick,
    pub flipped: bool,
    pub flip: Motion<f32>,
    /// 正面自动链接 / 背面关联卡的屏幕命中框。
    pub links: Vec<(Rect, Id)>,
    pub back_bottom: f32,
    /// 笔迹 / 插图写回请求队列。
    pub out: Vec<Request>,
}

impl CardBody {
    pub fn new(node: Id, inst: Option<Id>, origin: Origin, turn: Option<u32>) -> Self {
        let mut typing = Typing::default();
        typing.arm();
        Self {
            node,
            inst,
            origin,
            turn,
            chat_session: None,
            history: Vec::new(),
            fetch: DocFetch::default(),
            typing,
            pictures:Default::default(),
            scroll: 0.0,
            content_h: 0.0,
            photos: Vec::new(),
            ink: PageInk::default(),
            pen: PagePen::default(),
            tool: InkTool::Select,
            pen_at: [0.0; 2],
            picking: ImagePick::default(),
            flipped: false,
            flip: Motion::default(),
            links: Vec::new(),
            back_bottom: 0.0,
            out: Vec::new(),
        }
    }

    pub fn reset_tools(&mut self) {
        self.pictures.clear();
        self.tool = InkTool::Select;
        self.ink.cancel();
        self.pen.close_pop();
        self.pen.clear_hits();
    }

    pub fn release_held(&mut self) {
        self.pictures.cancel();
        self.ink.cancel();
    }

    /// 卡片内部的分层 Esc：先关画笔小纸 → 再放下画笔回选取；都收完了返回 false（由外层关窗）。
    pub fn escape_inner(&mut self) -> bool {
        if self.pictures.esc(){return true}
        if self.pen.pop_open() {
            self.pen.close_pop();
            return true;
        }
        if self.tool != InkTool::Select {
            self.reset_tools();
            return true;
        }
        false
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        let mut out = self.typing.take_requests();
        out.append(&mut self.out);
        out
    }

    pub fn flush(&mut self) -> Vec<Request> {
        let mut out = self.typing.flush();
        out.append(&mut self.out);
        out
    }

    pub fn quit(&mut self) -> Vec<Request> {
        let mut out = self.typing.quit();
        out.append(&mut self.out);
        out
    }

    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.typing.wake(theme, now)
    }

    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        if self.typing.armed() {
            crate::egui_layer::blur(ctx);
        }
        self.typing.keys(ctx, dpr)
    }

    pub fn insert(&mut self, files: Vec<PathBuf>, at: Option<[f32; 2]>) {
        let files: Vec<PathBuf> = files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).collect();
        if files.is_empty() {
            return;
        }
        let after = match at {
            Some(p) => drop_after(self.typing.slots(), &self.photos, p[1]),
            None => self.typing.block(),
        };
        self.typing.end();
        self.out.push(Request::Insert { node: self.node, files, after });
    }

    /// 跳到另一张关联卡片（压入返回历史，保持同一扇可编辑浮窗）。
    pub fn navigate(&mut self, target: Id, snap: &Snapshot) {
        self.typing.end();
        self.history.push((self.inst, self.node, self.origin));
        self.turn = cited_turn(snap, self.node, target);
        self.node = target;
        self.inst = kb_domain::board::placed(snap, target).next().map(|i| i.id);
        self.origin = self.inst.map_or(Origin::Note, Origin::Card);
        self.flipped = false;
        self.flip = Motion::default();
        self.scroll = 0.0;
        self.links.clear();
        self.reset_tools();
        self.typing.forget();
        self.typing.arm();
    }

    pub fn go_back(&mut self) {
        if let Some((prev_inst, prev_node, prev_origin)) = self.history.pop() {
            self.typing.end();
            (self.inst, self.node, self.origin, self.turn) = (prev_inst, prev_node, prev_origin, None);
            self.flipped = true;
            self.flip = Motion::default();
            self.scroll = 0.0;
            self.links.clear();
            self.reset_tools();
            self.typing.forget();
            self.typing.arm();
        }
    }

    /// 滚轮滚动正文：夹在 [0, 内容高 - 可视高]。
    pub fn wheel(&mut self, canvas: Rect, delta_y: f64, step: f32) {
        if self.flipped || self.pictures.zoom {
            return;
        }
        let view_h = (canvas[3] - canvas[1]).max(1.0);
        let max_s = (self.content_h - view_h).max(0.0);
        self.scroll = (self.scroll - delta_y as f32 * step).clamp(0.0, max_s);
    }

    /// 渲染卡片正面 / 背面图元（屏幕坐标 `canvas`）并处理点击、打字、手绘与自动滚动；
    /// 返回 `(画好了没有, 仍在动画或加载, 笔记是否已被删, 裁切外交互叠层)`。
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        ui: &mut Ui,
        f: &In,
        canvas: Rect,
        grip: Rect,
        active: bool,
        top_card: bool,
        picker_open: bool,
        prims: &mut Vec<Prim>,
    ) -> (bool, bool, bool, Option<DrawnOverlay>) {
        prims.clear();
        self.pictures.poll(&mut self.out);
        if let Some(files) = self.picking.take() {
            self.insert(files, None);
        }
        self.chat_session = chat_session(f.snap, self.node);
        let alive = self.fetch.poll(self.node, self.origin, f.snap, f.theme, f.mentions, f.root);
        if !alive {
            self.typing.gone();
            self.reset_tools();
            return (false, false, true, None);
        }
        let busy = self.fetch.busy();
        let Some(doc) = self.fetch.doc().filter(|d| d.node == self.node).cloned() else {
            return (false, busy, false, None);
        };

        let d = f.dpr;
        self.flip.reduced = f.reduced;
        let flip = self.flip.drive(0, if self.flipped { 1.0 } else { 0.0 }, f.theme.transition("panel"), f.now);
        let flip_busy = self.flip.sweep();
        let back = flip >= 0.5;
        let flipping = flip > 0.0 && flip < 1.0;

        let over = f.input.pointer.filter(|&p| active && !picker_open && contains(canvas, p) && !contains(grip, p));
        let on_pen = self.pen.covers_fn();
        let add_rect = self.back_add_rect(ui, f.theme, canvas, d);
        let on_add = |p: [f32; 2]| back && contains(add_rect, p);

        if f.input.pressed && top_card && (over.is_none() || back) && !f.input.pointer.is_some_and(&on_pen) {
            self.typing.end();
        }

        let mut jump_node = None;
        if !top_card || picker_open || flipping || back || self.tool!=InkTool::Select { self.pictures.clear(); }
        if (active || (top_card && self.pictures.holding())) && !picker_open && !flipping {
            if back {
                if f.input.released
                    && let Some(p) = over.filter(|&p| !on_add(p))
                {
                    jump_node = self.links.iter().find(|(lr, _)| contains(*lr, p)).map(|&(_, n)| n);
                }
            } else {
                self.typing.before(&doc, f.snap, f.theme, f.now);
                let zone = ui.rail_zone(canvas, self.content_h);
                let paper_hit = over.filter(|&p| !on_pen(p) && !zone.is_some_and(|z| contains(z, p)));
                let drawing = self.tool != InkTool::Select;
                if drawing && f.input.pressed && paper_hit.is_some() {
                    self.typing.end();
                    self.pen.close_pop();
                }
                let mark = |p: [f32; 2]| self.links.iter().find(|(lr, _)| contains(*lr, p)).map(|&(_, n)| n);
                if !drawing && f.input.released {
                    jump_node = paper_hit.and_then(mark);
                }
                let at=paper_hit.filter(|&p| !drawing && mark(p).is_none());
                if top_card && !drawing && self.pictures.input(f,&doc,canvas,at,&mut self.typing,&self.photos,&mut self.out) {
                    jump_node=None;
                } else {
                    self.typing.pointer(&doc, f.input, at);
                }
                if drawing || self.ink.busy() {
                    let (ts, slots) = self.typing.layout();
                    let frame = page_ink::Frame::new(&doc, None, slots, &self.photos, page::ink_frame(f.theme, &doc, PageMode::Focus, canvas, canvas[2] - canvas[0], self.scroll, d));
                    self.out.extend(self.ink.pointer(self.tool, f.input, paper_hit.filter(|_| drawing), f.sk, f.theme, f.snap, &frame, ts));
                }
            }
        } else if !back && top_card {
            self.typing.before(&doc, f.snap, f.theme, f.now);
        }

        let overlay = (!back && top_card).then(|| self.typing.overlay(f.theme)).flatten();
        let sheet = Sheet {
            rect: canvas,
            settled: canvas,
            mode: PageMode::Focus,
            scroll: self.scroll,
            alpha: 1.0,
            dpr: d,
            screen_h: f.win[1],
            edit: overlay.as_ref(),
            folded: None,
            pointer: over,
            sounds: f.sounds,
        };

        if flipping {
            let fx = (1.0 - 2.0 * flip).abs().max(f32::EPSILON);
            let cx = (canvas[0] + canvas[2]) * 0.5;
            prims.push(Prim::Layer { clip: canvas, alpha: 1.0, transform: [fx, 0.0, 0.0, 1.0, cx * (1.0 - fx), 0.0] });
        }

        let mut jumped_turn = false;
        let mut drawn_slots = None;
        if back {
            let (links, bottom) = page::paint_back(prims, f.theme, &doc, &Sheet { edit: None, scroll: 0.0, ..sheet }, self.typing.text());
            self.links = links;
            self.back_bottom = bottom;
        } else {
            let folded = self.typing.folded().clone();
            let drawn = page::paint_scaled(prims, f.theme, &doc, &Sheet { folded: Some(&folded), ..sheet }, self.typing.text(), &mut self.photos,self.pictures.scale);
            if top_card { self.pictures.paint(&drawn.hits,prims,f,canvas); }
            self.links = drawn.marks.clone();
            let frame = page_ink::Frame::new(&doc, overlay.as_ref(), &drawn.slots, self.photos.as_slice(), page::ink_frame(f.theme, &doc, PageMode::Focus, canvas, canvas[2] - canvas[0], self.scroll, d));
            self.ink.paint(prims, f.theme, f.snap, &frame, self.typing.text().ts(), canvas, 1.0, f.win);
            self.content_h = drawn.height;
            if let Some(turn) = self.turn.take()
                && let Some(&(y, _)) = drawn.heads.iter().find(|(_, h)| excerpt::turn_of(h) == Some(turn))
            {
                self.scroll = y.clamp(0.0, (self.content_h - (canvas[3] - canvas[1])).max(0.0));
                jumped_turn = true;
            }
            self.scroll = self.scroll.min((self.content_h - (canvas[3] - canvas[1])).max(0.0));
            drawn_slots = Some((drawn.slots, drawn.head, drawn.hits, drawn.heads));
        }

        if flipping {
            prims.push(Prim::Unlayer);
        }

        // 键盘动过光标时自动滚动跟随。
        let mut seeking = false;
        if !back
            && top_card
            && let Some(f_caret) = self.typing.follow()
        {
            let view_h = (canvas[3] - canvas[1]).max(1.0);
            let max_scroll = (self.content_h - view_h).max(0.0);
            let m = f.theme.ui.page_edit.follow * d;
            match f_caret {
                Follow::Rect(c) => {
                    let (top, bottom) = (canvas[1] + m, canvas[3] - m);
                    if c[3] > bottom {
                        self.scroll += c[3] - bottom;
                    } else if c[1] < top {
                        self.scroll -= top - c[1];
                    }
                    self.scroll = self.scroll.clamp(0.0, max_scroll);
                }
                Follow::Up | Follow::Down => {
                    let before = self.scroll;
                    let step = if matches!(f_caret, Follow::Up) { -view_h * 0.5 } else { view_h * 0.5 };
                    self.scroll = (self.scroll + step).clamp(0.0, max_scroll);
                    if (self.scroll - before).abs() >= 0.5 {
                        seeking = true;
                    } else {
                        self.typing.stop_follow();
                    }
                }
            }
        }

        if let Some(target) = jump_node {
            self.navigate(target, f.snap);
        }

        let on_link = |p: [f32; 2]| self.links.iter().any(|(r, _)| contains(*r, p)) || (!back && self.typing.on_media(p));
        let cursor = match self.tool {
            _ if f.input.pointer.is_some_and(on_link) => Cursor::Hand,
            _ if back => Cursor::Arrow,
            InkTool::Select => over.and_then(|p|self.pictures.cursor(p,d)).unwrap_or(Cursor::Text),
            _ => Cursor::Cross,
        };

        let ov = DrawnOverlay { back, top_card, cursor, drawn_slots };
        (true, busy || flip_busy || seeking || jumped_turn || jump_node.is_some() || (top_card && (f.input.pressed || f.input.context)), false, Some(ov))
    }

    /// 裁切之外叠在卡片区上的交互件：滚动位置条、`[[` 补全菜单、底部画笔条、背面「添加连接」钮与指针形状。
    pub fn draw_overlay(&mut self, ui: &mut Ui, f: &In, wid: u64, canvas: Rect, ov: DrawnOverlay, measure: &mut Measure) {
        let d = f.dpr;
        if ov.back {
            let add_rect = self.back_add_rect(ui, f.theme, canvas, d);
            ui.button_as(win_id(wid, "add_link"), add_rect, Some(Icon::Plus), "添加连接", "button", Flags::default());
            self.pen.clear_hits();
        } else {
            if let Some((slots, head, hits, heads)) = ov.drawn_slots {
                if let Some(t) = ui.rail(win_id(wid, "rail"), canvas, self.content_h, self.scroll, &heads, measure) {
                    self.scroll = t.clamp(0.0, (self.content_h - (canvas[3] - canvas[1])).max(0.0));
                }
                if ov.top_card {
                    self.typing.after(ui, f.theme, slots, head, hits, [0.0, 0.0, f.win[0], f.win[1]], d);
                }
            }
            if ov.top_card {
                self.pen.frame(ui, f.theme, canvas, f.win, d, f.input, self.tool, f.sk, &mut self.pen_at);
            } else {
                self.pen.clear_hits();
            }
        }
        if ov.top_card && !ov.back {self.pictures.overlay(ui,f,wid,canvas);}
        ui.cursor_over(canvas, ov.cursor);
    }

    /// 背面「添加连接」按钮矩形。
    fn back_add_rect(&self, ui: &mut Ui, theme: &Theme, canvas: Rect, d: f32) -> Rect {
        let off = theme.ui_style("enter_btn", &[]).padding * d;
        let add_w = ui.size("button")[0].max(ui.labelled_width("button", "添加连接"));
        let add_sz = [add_w, ui.size("button")[1]];
        let (col_left, _) = page::layout::column(theme, canvas[2] - canvas[0], PageMode::Focus, d);
        let x = canvas[0] + col_left;
        let min_y = canvas[1] + off;
        let max_y = (canvas[3] - off - add_sz[1]).max(min_y);
        let bottom = if self.back_bottom > 0.0 { self.back_bottom } else { min_y };
        let y = (bottom + off * 0.5).clamp(min_y, max_y);
        [x, y, x + add_sz[0], y + add_sz[1]]
    }

    /// 处理这一帧发生在卡片内的事件（补全、画笔条、标题栏卡片按钮、背面添加连接）。
    pub fn handle(&mut self, events: &[Event], wid: u64, top_card: bool, theme: &Theme, sk: &mut Sketcher) -> Option<CardAction> {
        if top_card {
            self.pictures.events(events,wid,&mut self.out);
            self.typing.handle(events);
            match self.pen.handle(events, theme, self.tool, sk) {
                Some(PenAction::Attach) => self.picking.open_media(),
                Some(PenAction::Pick(Pick::Tool(t))) => {
                    self.ink.cancel();
                    self.tool = t;
                }
                Some(PenAction::Pick(pick)) => {
                    if matches!(pick, Pick::Brush(_) | Pick::Favorite(_)) {
                        self.tool = InkTool::Brush;
                    }
                    let board = sk.tool;
                    let saves = sk.pick(pick, theme);
                    sk.tool = board;
                    self.out.extend(saves.into_iter().map(|(path, value)| Request::Pen(path, value)));
                }
                None => {}
            }
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == win_id(wid, "flip"))) {
            self.flipped = !self.flipped;
            if self.flipped {
                self.typing.end();
                self.reset_tools();
            }
            return None;
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == win_id(wid, "back"))) {
            self.go_back();
            return None;
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == win_id(wid, "add_link"))) {
            return Some(CardAction::Connect(self.node));
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == win_id(wid, "jump"))) {
            return Some(CardAction::Jump(self.node));
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == win_id(wid, "chat")))
            && let Some(sid) = self.chat_session
        {
            return Some(CardAction::Chat(sid));
        }
        None
    }
}

pub(super) struct DrawnOverlay {
    back: bool,
    top_card: bool,
    cursor: Cursor,
    drawn_slots: Option<(Vec<Slot>, Option<Slot>, Vec<(Rect, page::PageHit)>, Vec<(f32, String)>)>,
}

/// 卡片 frontmatter `chat_session` 属性对应的来源会话 id（非空 ULID）。
fn chat_session(snap: &Snapshot, node: Id) -> Option<Id> {
    let raw = kb_domain::prop::get(snap.props.get(&node)?, "chat_session")?;
    match kb_domain::prop::value(raw) {
        kb_domain::prop::Value::Text(s) | kb_domain::prop::Value::Number(s) => s.trim().parse::<Id>().ok().filter(|&id| id != Id(0)),
        _ => None,
    }
}

/// from 是摘自对话 to 的摘录：摘的是第几轮。
fn cited_turn(snap: &Snapshot, from: Id, to: Id) -> Option<u32> {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    snap.relations.iter().any(|r| r.live() && r.from == from && r.to == to && r.kind == kind).then(|| Excerpt::of(snap.props.get(&from)?)?.turn).flatten()
}

/// 拖进来的图插在页上第几块后面。
fn drop_after(slots: &[Slot], photos: &[(usize, [f32; 2])], y: f32) -> Option<usize> {
    let all = || slots.iter().map(|s| (s.block, s.rows)).chain(photos.iter().copied());
    all().filter(|(_, r)| r[0] <= y).map(|(b, _)| b).max().or_else(|| all().map(|(b, _)| b).min())
}

#[cfg(test)]
mod tests {
    use super::chat_session;
    use kb_domain::{Id, Snapshot, prop};

    #[test]
    fn parses_chat_session_prop() {
        let mut snap = Snapshot::default();
        let node = Id(10);
        assert_eq!(chat_session(&snap, node), None);

        let sid = Id(12345);
        prop::set(snap.props.entry(node).or_default(), "chat_session", Some(format!(" {sid}")));
        assert_eq!(chat_session(&snap, node), Some(sid));

        prop::set(snap.props.entry(node).or_default(), "chat_session", Some(format!(" \"{sid}\"")));
        assert_eq!(chat_session(&snap, node), Some(sid));

        prop::set(snap.props.entry(node).or_default(), "chat_session", Some(format!(" {}", Id(0))));
        assert_eq!(chat_session(&snap, node), None);

        prop::set(snap.props.entry(node).or_default(), "chat_session", Some(" not-an-id".into()));
        assert_eq!(chat_session(&snap, node), None);
    }
}
