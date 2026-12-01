//! 聚焦看（ui-redesign.md「白板编辑规矩」聚焦看、restyle-v3.md B4c）：打开卡的第二级——单击选中 → 双击 / 回车 / 右键"打开" = 聚焦看 →
//! 右上"展开"进沉浸编辑页（`PageView::open`，关纸回到这里）。
//! 卡从板上原位飞到露出来的白板中间放大：纸先按停下来的位置排好，飞的途中整块套一层 `Prim::Layer`，只做位移和缩放（FLIP）；
//! 后面压一层墨色罩（不模糊），板上那张先空着（kb-scene `Ui::hidden`）。卡上的字和编辑页同一份排版（kb-scene page `Mode::Focus`）、
//! 同一份打字（page_typing.rs，停手就写回，板上的卡跟着变），页从后台取（page_doc.rs）。点罩子或 Esc 飞回原位（Esc 顺序在 nav.rs `escape`）。
//! 卡放哪只有 `place` 一处，数在 [ui.focus]；时长 [motion] focus_view，插值只在 kb-motion。

use kb_ui::geom::contains;
use std::{path::{Path, PathBuf}, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot, media::Media};
use kb_motion::{Motion, Springs, ease::lerp};
use kb_scene::{draw::{Prim, Rect}, page::{self, Mode, Sheet}, ui::InkTool};
use kb_theme::{FocusRule, Theme};
use kb_ui::{Cursor, Event, Flags, Icon, Input, Layer, Measure as _, Ui, id::Id as UiId};

use crate::{
    float_bar::enter,
    image_pick::ImagePick,
    ink_pop::Pick,
    measure::Measure,
    ops::Request,
    page_doc::DocFetch,
    page_ink::{self, PageInk},
    page_keys::End,
    page_pen::{PagePen, PenAction},
    page_typing::{Follow, Typing},
    page_view::Origin,
    sketch::Sketcher,
};

#[derive(Default)]
pub struct FocusView {
    open: Option<Open>,
    /// 卡飞出 / 飞回的物理弹簧（0 = 原位，1 = 放大停稳，走 [motion.spring.open]）。
    open_spring: Springs,
    last_now: Option<f64>,
    /// 罩子淡入淡出、正反面翻转进度（0 = 正面，1 = 背面）、卡片切换滑入淡出进度（0 → 1）：只有这里过渡（kb-motion）。
    veil: Motion<f32>,
    flip: Motion<f32>,
    slide: Motion<f32>,
    /// 卡片通过连接切换或返回上一张时的过渡状态（旧卡截留图元 + 方向）。
    card_slide: Option<CardSlide>,
    /// 最近一帧静止画出的卡片原始图元（供切卡 / 点返回时截留旧卡，不重排）。
    last_card: Vec<Prim>,
    slide_seq: u64,
    fetch: DocFetch,
    typing: Typing,
    /// 页上照片的位置（page::paint 每帧清空重填）、这一帧的图元：都复用，飞的途中不每帧分配。
    photos: Vec<(usize, [f32; 2])>,
    items: Vec<Prim>,
    /// 滚动位置条的悬停签量字用（kb-ui rail）。
    measure: Measure,
    /// 聚焦看上的笔迹 / 插图请求（排在打字写回后面发）。
    out: Vec<Request>,
    /// 底部工具条「附件」钮开着的选文件框。
    picking: ImagePick,
    /// 聚焦看复用编辑页的画笔与手绘层（page_pen.rs / page_ink.rs）。
    ink: PageInk,
    pen: PagePen,
    tool: InkTool,
    pen_at: [f32; 2],
}

/// 聚焦看里点出的外层动作（由白板页执行）。
pub enum Action {
    /// 右上「展开」进沉浸编辑页。
    Expand(Id, Id),
    /// 跳转并定位到当前这张卡在白板上的位置。
    Jump(Id),
    /// 背面点「添加连接」叫出搜索浮层，选定卡片后与源卡建线。
    Connect(Id),
}

/// 卡片之间跳转 / 返回时的平滑滑入淡出状态（旧卡截留图元，不每帧重排）。
struct CardSlide {
    outgoing: Vec<Prim>,
    /// +1.0 = 前往连接卡（旧卡向左淡出，新卡从右滑入）；-1.0 = 返回上一张（旧卡向右淡出，上一张从左滑入）。
    dir: f32,
    /// 等新卡文档从后台取回后再起跑，避免加载耗时吞掉动画前半段。
    started: bool,
    key: u64,
}

struct Open {
    inst: Id,
    node: Id,
    /// 通过背面关联打开下级卡片时压栈（返回按钮退回上一张卡）。
    history: Vec<(Id, Id, Rect)>,
    /// 当前已经排版显示出的文档节点（切换关联卡时用于检测新文档到达并重置高度）。
    shown_doc: Option<Id>,
    closing: bool,
    launched: bool,
    /// 是否翻到背面查看相连卡片。
    flipped: bool,
    /// 点了切过去看那张卡的热区：背面是相连卡片的名字，正面是正文里认出的别的卡的标题（自动链接）。
    links: Vec<(Rect, Id)>,
    /// 背面连接展示区域底边屏幕 y（用于在其下方放置「添加连接」按钮）。
    back_bottom: f32,
    /// 卡在板上的屏幕矩形（每帧按白板画出来的更新，看不见了就留最后一次）：从这里飞出来、飞回这里。
    from: Rect,
    scroll: f32,
    /// 上一帧画出来的内容高度（卡多高、滚多远）；0 = 还没量。
    height: f32,
}

/// 一帧要的东西。area：白板露出来的那块（屏幕像素）；card：这张卡这一帧画在板上的哪里。
/// layer：画在哪一层——平常是 COVER；从播放里打开时是播放那一层（play_view.rs），area 是整窗、card 是播放中间那张，关掉落回那里。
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
    pub card: Option<Rect>,
    pub layer: Layer,
    /// 画笔、颜色、粗细（白板那一份，和沉浸编辑页共用）。
    pub sk: &'a Sketcher,
    /// 音频波形与当前播放进度状态。
    pub sounds: kb_scene::skins::Sounds<'a>,
    /// 自动链接和反链（白板后台缓存那份，`Board::drawn().basis.mentions`；还没建好是 None）：页上画关键词、"被提到"列反链。
    pub mentions: Option<&'a Arc<kb_domain::Mentions>>,
}

fn id() -> UiId {
    UiId::new("focus_view")
}

/// 卡停下来在哪：按原卡比例浮空等比放大（宽不超 card_w、高不超 max_h 倍白板高），放在露出来的白板正中。
pub(crate) fn place(r: &FocusRule, area: Rect, from: Rect, height: f32, d: f32) -> Rect {
    let (aw, ah) = (area[2] - area[0], area[3] - area[1]);
    let max_w = (r.card_w * d).min(aw - 2.0 * r.side * d).max(0.0);
    let max_h = (ah * r.max_h).max(0.0);
    let (fw, fh) = (from[2] - from[0], from[3] - from[1]);
    let (w, h) = if fw > 1.0 && fh > 1.0 {
        // 保持原卡的宽高比等比放大，若内容更高则在框内滚动。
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

impl FocusView {
    /// 聚焦看这张卡（实例 inst，笔记 node），from 是它此刻在板上的屏幕矩形；页取回来就在第一块开头打字。
    pub fn open(&mut self, inst: Id, node: Id, from: Rect) {
        self.typing.forget();
        self.fetch.clear();
        self.tool = InkTool::Select;
        self.pen.close_pop();
        self.pen.clear_hits();
        (self.open_spring, self.last_now, self.veil, self.flip, self.slide) = (Springs::default(), None, Motion::default(), Motion::default(), Motion::default());
        self.card_slide = None;
        self.last_card.clear();
        self.open = Some(Open { inst, node, history: Vec::new(), shown_doc: None, closing: false, launched: false, flipped: false, links: Vec::new(), back_bottom: 0.0, from, scroll: 0.0, height: 0.0 });
        self.typing.arm();
    }

    /// 聚焦看里的分层 Esc：先关画笔调色浮窗 → 再退回非绘制态 → 最后才飞回关闭聚焦看。
    pub fn escape(&mut self) -> bool {
        if !self.active() {
            return false;
        }
        if self.pen.pop_open() {
            self.pen.close_pop();
            return true;
        }
        if self.tool != InkTool::Select {
            self.tool = InkTool::Select;
            self.pen.close_pop();
            return true;
        }
        self.close()
    }

    /// 飞回原位；返回刚才是不是开着。
    pub fn close(&mut self) -> bool {
        self.typing.end();
        self.tool = InkTool::Select;
        self.pen.close_pop();
        self.pen.clear_hits();
        match &mut self.open {
            Some(o) if !o.closing => {
                o.closing = true;
                true
            }
            _ => false,
        }
    }

    /// 开着、没在飞回：白板的快捷键不管。
    pub fn active(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
    }

    /// 此刻打开的那张卡实例（追踪原位矩形、拦住播放指针用）。
    pub fn inst(&self) -> Option<Id> {
        self.open.as_ref().map(|o| o.inst)
    }

    /// 放大查看卡片时保留白板原卡片留在原地，不再隐去原卡。
    pub fn hidden(&self) -> Option<Id> {
        None
    }

    pub fn typing(&self) -> bool {
        self.typing.active()
    }

    pub fn armed(&self) -> bool {
        self.typing.armed()
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        let mut out = self.typing.take_requests();
        out.append(&mut self.out);
        out
    }

    pub fn take_media(&mut self) -> Vec<(Arc<str>, Media)> {
        self.typing.take_media()
    }

    pub fn take_seeks(&mut self) -> Vec<(Arc<str>, f32)> {
        self.typing.take_seeks()
    }

    /// 把图片、音频或视频插进聚焦看里的这张卡（工具条附件钮选的）。
    pub fn insert(&mut self, files: Vec<PathBuf>) {
        let Some(node) = self.open.as_ref().filter(|o| !o.closing).map(|o| o.node) else { return };
        let files: Vec<PathBuf> = files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).collect();
        if files.is_empty() {
            return;
        }
        let after = self.typing.block();
        self.typing.end();
        self.out.push(Request::Insert { node, files, after });
    }

    /// 切页：没写回的交出来，聚焦看原样留着。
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

    pub fn rewrote(&mut self, node: Id, ok: bool) {
        self.typing.rewrote(node, ok);
    }

    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.typing.wake(theme, now)
    }

    /// egui 那一趟的键盘、输入法（同编辑页）；打字时按 Esc 也直接飞回（样张：打着字也能 Esc 关）。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        if self.typing.armed() {
            crate::egui_layer::blur(ctx);
        }
        let (any, end) = self.typing.keys(ctx, dpr);
        if matches!(end, Some(End::Esc)) {
            self.escape();
        }
        (any, end)
    }

    /// 这一帧点了什么：补全菜单交给打字；底部画笔工具条处理画笔 / 橡皮擦 / 附件；左下连接钮翻面；
    /// 背面「添加连接」叫出搜索；经背面打开的卡带左上「返回」与右上「跳转」；右上「展开」进沉浸编辑页。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &mut Sketcher) -> Option<Action> {
        self.typing.handle(events);
        match self.pen.handle(events, theme, self.tool, sk) {
            Some(PenAction::Attach) => self.picking.open_media(),
            Some(PenAction::Pick(Pick::Tool(t))) => self.tool = t,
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
        let o = self.open.as_mut().filter(|o| !o.closing)?;
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("flip"))) {
            o.flipped = !o.flipped;
            if o.flipped {
                self.typing.end();
                self.tool = InkTool::Select;
                self.pen.close_pop();
                self.pen.clear_hits();
            }
            return None;
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("back"))) {
            if let Some((prev_inst, prev_node, prev_from)) = o.history.pop() {
                self.slide_seq = self.slide_seq.wrapping_add(1);
                self.card_slide = Some(CardSlide { outgoing: std::mem::take(&mut self.last_card), dir: -1.0, started: false, key: self.slide_seq });
                self.slide = Motion::default();
                // 回到上一张卡的背面不走翻面动画，只走平滑的右出左进滑入淡出。
                self.flip = Motion::default();
                (o.inst, o.node, o.from) = (prev_inst, prev_node, prev_from);
                (o.flipped, o.scroll) = (true, 0.0);
                o.links.clear();
                self.tool = InkTool::Select;
                self.pen.close_pop();
                self.pen.clear_hits();
                self.typing.forget();
                self.typing.arm();
            }
            return None;
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("add_link"))) {
            return Some(Action::Connect(o.node));
        }
        if events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("jump"))) {
            let node = o.node;
            self.close();
            return Some(Action::Jump(node));
        }
        let hit = events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("expand")));
        hit.then(|| {
            let (node, inst) = (o.node, o.inst);
            self.typing.end();
            self.tool = InkTool::Select;
            self.pen.close_pop();
            self.pen.clear_hits();
            Action::Expand(node, inst)
        })
    }

    /// 画这一帧（f.layer 层）；返回还要不要接着画（在飞、翻面、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        if let Some(files) = self.picking.take() {
            self.insert(files);
        }
        let Some(o) = self.open.as_mut() else { return false };
        if !self.fetch.poll(o.node, Origin::Card(o.inst), f.snap, f.theme, f.mentions, f.root) {
            // 笔记被删了：直接收掉。
            self.typing.forget();
            self.tool = InkTool::Select;
            self.pen.close_pop();
            self.pen.clear_hits();
            self.card_slide = None;
            self.last_card.clear();
            self.open = None;
            return true;
        }
        // 页取回来才起飞（卡多高要按内容定）；等待文档期间若用户已点到外面（例如聊天框），立即收起武装态以免持续 blur 抢焦。
        let Some(doc) = self.fetch.doc().cloned() else {
            if f.input.pressed && f.input.pointer.is_some_and(|p| ui.top(p) != f.layer) {
                self.typing.end();
            }
            return true;
        };
        let switching = doc.node != o.node;
        if o.shown_doc != Some(doc.node) {
            o.shown_doc = Some(doc.node);
            o.height = 0.0;
            o.scroll = 0.0;
        }
        if let Some(c) = f.card {
            o.from = c;
        }
        let (d, r) = (f.dpr, &f.theme.ui.focus);
        let sheet = |rect: Rect, scroll: f32, edit, pointer| Sheet { rect, settled: rect, mode: Mode::Focus, scroll, alpha: 1.0, dpr: d, screen_h: f.win[1], edit, folded: None, pointer, sounds: f.sounds };
        if o.height == 0.0 {
            // 第一次或切到新笔记：按原卡比例量一遍内容多高（只这一次），之后用上一帧画出来的。
            let probe = place(r, f.area, o.from, f32::MAX, d);
            o.height = page::paint(&mut self.items, f.theme, &doc, &sheet(probe, 0.0, None, None), self.typing.text(), &mut self.photos).height;
            self.items.clear();
        }
        let settled = place(r, f.area, o.from, o.height, d);
        let spec = f.theme.transition("focus_view");
        let flip_spec = f.theme.transition("flip");
        let slide_spec = f.theme.transition("card_slide");
        (self.open_spring.reduced, self.veil.reduced, self.flip.reduced, self.slide.reduced) = (f.reduced, f.reduced, f.reduced, f.reduced);
        let dt = if !o.launched {
            self.open_spring.hold(0, 0.0, 0.0);
            o.launched = true;
            1.0 / 60.0
        } else {
            self.last_now.map_or(1.0 / 60.0, |p| (f.now - p).max(1.0 / 240.0)) as f32
        };
        self.last_now = Some(f.now);
        let t = self.open_spring.drive(0, if o.closing { 0.0 } else { 1.0 }, f.theme.spring("open"), dt);
        let spring_busy = self.open_spring.sweep();
        let rect = lerp(&o.from, &settled, t);
        let veil = self.veil.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        let flip = self.flip.drive(0, if o.flipped { 1.0 } else { 0.0 }, flip_spec, f.now);
        let mut slide_t: Option<(f32, f32)> = None;
        if let Some(sl) = self.card_slide.as_mut() {
            if !switching {
                sl.started = true;
            }
            let s = if sl.started { self.slide.drive_from(sl.key, 0.0, 1.0, slide_spec, f.now) } else { 0.0 };
            slide_t = Some((s, sl.dir));
        }
        let slide_busy = self.slide.sweep();
        if self.card_slide.as_ref().is_some_and(|sl| sl.started) && !slide_busy {
            self.card_slide = None;
            slide_t = None;
        }
        let sliding = self.card_slide.is_some();
        // 遮罩淡到 0 时卡片和罩子已完全不可见，立刻结束关闭态，不苦等弹簧微幅拖尾阻塞整屏输入。
        if o.closing && veil == 0.0 {
            self.typing.forget();
            self.tool = InkTool::Select;
            self.pen.close_pop();
            self.pen.clear_hits();
            self.card_slide = None;
            self.last_card.clear();
            (self.open, self.open_spring, self.last_now, self.veil, self.flip, self.slide) = (None, Springs::default(), None, Motion::default(), Motion::default(), Motion::default());
            return true;
        }

        // 角钮与背面「添加连接」按钮热区：点在钮上不算点正文或关联链接。
        // 返回按钮摆在卡片左边框外侧一点点，避免遮住卡片左上角标题。
        let off = f.theme.ui_style("enter_btn", &[]).padding * d;
        let bsz = ui.size("enter_btn");
        let add_style = f.theme.ui_style("button", &[]);
        let add_pad = add_style.padding * d;
        let add_tw = (self.measure.width("添加连接", kb_ui::font_of(&add_style.title, &f.theme.global.font), add_style.title.size, add_style.title.weight, add_style.title.tracking) * d).ceil();
        let add_w = ui.size("button")[0].max(add_pad * 2.5 + ui.size("icon")[0] + add_tw);
        let add_sz = [add_w, ui.size("button")[1]];
        let (col_left, col_w) = page::layout::column(f.theme, settled[2] - settled[0], Mode::Focus, d);
        let col = [settled[0] + col_left, col_w];
        let flip_rect = [settled[0] + off, settled[3] - off - bsz[1], settled[0] + off + bsz[0], settled[3] - off];
        let expand_rect = [settled[2] - off - bsz[0], settled[1] + off, settled[2] - off, settled[1] + off + bsz[1]];
        let has_history = !o.history.is_empty();
        let back_x = (settled[0] - off - bsz[0]).max(f.area[0] + off * 0.5);
        let back_rect = [back_x, settled[1] + off, back_x + bsz[0], settled[1] + off + bsz[1]];
        let jump_rect = [expand_rect[0] - off / 2.0 - bsz[0], expand_rect[1], expand_rect[0] - off / 2.0, expand_rect[3]];
        let add_rect_at = |bottom: f32| {
            let min_y = settled[1] + off;
            let max_y = (flip_rect[1] - off / 2.0 - add_sz[1]).max(min_y);
            let y = (bottom + off / 2.0).clamp(min_y, max_y);
            [col[0], y, col[0] + add_sz[0], y + add_sz[1]]
        };
        let back = flip >= 0.5;
        let prev_add_rect = add_rect_at(if o.back_bottom > 0.0 { o.back_bottom } else { settled[1] + off });
        let on_btn = |p: [f32; 2]| {
            contains(flip_rect, p)
                || contains(expand_rect, p)
                || (has_history && (contains(back_rect, p) || contains(jump_rect, p)))
                || (back && contains(prev_add_rect, p))
        };
        let on_pen = self.pen.covers_fn();

        // 停稳了才接指针：正面点字或手绘、背面点相连卡片；点在罩子上（非按钮 / 工具条区）飞回；点到卡外先写回。
        let rest = !spring_busy && !o.closing && veil == 1.0 && (flip == 0.0 || flip == 1.0) && !switching && !sliding;
        let over = f.input.pointer.filter(|&p| rest && contains(settled, p) && ui.top(p) == f.layer);
        if over.is_some() && !back {
            o.scroll = (o.scroll + f.input.wheel).clamp(0.0, (o.height - (settled[3] - settled[1])).max(0.0));
        }
        let on_veil = f.input.pressed
            && f.input.pointer.is_some_and(|p| contains(f.area, p) && !contains(settled, p) && !on_btn(p) && !on_pen(p) && ui.top(p) == f.layer);
        if f.input.pressed && (over.is_none() || back) && !f.input.pointer.is_some_and(&on_pen) {
            self.typing.end();
        }
        let mut jump_node = None;
        if rest {
            if back {
                if f.input.released
                    && let Some(p) = over.filter(|&p| !on_btn(p))
                {
                    jump_node = o.links.iter().find(|(lr, _)| contains(*lr, p)).map(|&(_, n)| n);
                }
            } else {
                self.typing.before(&doc, f.snap, f.theme, f.now);
                // 滚动位置条、角钮和浮动工具条不算点字 / 画笔。
                let zone = ui.rail_zone(settled, o.height);
                let canvas = over.filter(|&p| !on_btn(p) && !on_pen(p) && !zone.is_some_and(|z| contains(z, p)));
                let drawing = self.tool != InkTool::Select;
                if drawing && f.input.pressed && canvas.is_some() {
                    self.typing.end();
                    self.pen.close_pop();
                }
                // 正面的 links 是正文里认出的别的卡的标题（自动链接）：点了切到那张卡（同背面点相连卡片），不放光标。
                let mark = |p: [f32; 2]| o.links.iter().find(|(lr, _)| contains(*lr, p)).map(|&(_, n)| n);
                if !drawing && f.input.released {
                    jump_node = canvas.and_then(mark);
                }
                self.typing.pointer(&doc, f.input, canvas.filter(|&p| !drawing && mark(p).is_none()));
                if drawing || self.ink.busy() {
                    let (ts, slots) = self.typing.layout();
                    let frame = page_ink::Frame::new(&doc, None, slots, &self.photos, page::ink_frame(f.theme, &doc, Mode::Focus, settled, settled[2] - settled[0], o.scroll, d));
                    self.out.extend(self.ink.pointer(self.tool, f.input, canvas.filter(|_| drawing), f.sk, f.theme, f.snap, &frame, ts));
                }
            }
        }
        let overlay = (!back && !switching && !sliding).then(|| self.typing.overlay(f.theme)).flatten();

        // 指针：背面指着相连卡片是手；正面指着音视频块是手，能打字是 I 形，拿着笔是十字。
        let on_link = |p: [f32; 2]| o.links.iter().any(|(r, _)| contains(*r, p)) || (!back && self.typing.on_media(p));
        let paper = match self.tool {
            _ if f.input.pointer.is_some_and(on_link) => Cursor::Hand,
            _ if back => Cursor::Arrow,
            InkTool::Select => Cursor::Text,
            _ => Cursor::Cross,
        };

        let (typing, ink, pen, pen_at, tool, items, photos, measure, card_slide, last_card) = (
            &mut self.typing,
            &mut self.ink,
            &mut self.pen,
            &mut self.pen_at,
            self.tool,
            &mut self.items,
            &mut self.photos,
            &mut self.measure,
            &self.card_slide,
            &mut self.last_card,
        );
        let mut railed = None;
        let flying = spring_busy || rect != settled;
        let flipping = flip > 0.0 && flip < 1.0;
        let layered = flying || flipping || veil < 1.0;
        let clip = [0.0, 0.0, f.win[0], f.win[1]];
        ui.layer(f.layer, |ui| {
            let c = r.veil.0;
            ui.prims([Prim::Fill { rect: f.area, radius: 0.0, corner: 1.0, color: [c[0], c[1], c[2], c[3] * veil] }]);
            if let Some((s, dir)) = slide_t {
                // 卡片切换：旧卡朝一侧平滑滑出淡出，新卡从另一侧平滑滑入淡入，不做翻面。
                let dist = (settled[2] - settled[0]) * 0.28;
                if let Some(sl) = card_slide.as_ref()
                    && !sl.outgoing.is_empty()
                {
                    let alpha_out = (1.0 - s) * veil;
                    if alpha_out > 0.0 {
                        let tx = -dir * dist * s;
                        ui.prims([Prim::Layer { clip, alpha: alpha_out, transform: [1.0, 0.0, 0.0, 1.0, tx, 0.0] }]);
                        ui.prims(sl.outgoing.iter().cloned());
                        ui.prims([Prim::Unlayer]);
                    }
                }
                if !switching {
                    let alpha_in = s * veil;
                    if alpha_in > 0.0 {
                        let tx = dir * dist * (1.0 - s);
                        items.push(Prim::Layer { clip, alpha: alpha_in, transform: [1.0, 0.0, 0.0, 1.0, tx, 0.0] });
                        if back {
                            let (links, bottom) = page::paint_back(items, f.theme, &doc, &sheet(settled, 0.0, None, None), typing.text());
                            o.links = links;
                            o.back_bottom = bottom;
                        } else {
                            let folded = typing.folded().clone();
                            let drawn = page::paint(items, f.theme, &doc, &Sheet { folded: Some(&folded), ..sheet(settled, o.scroll, None, None) }, typing.text(), photos);
                            o.links = drawn.marks.clone();
                            let frame = page_ink::Frame::new(&doc, None, &drawn.slots, photos.as_slice(), page::ink_frame(f.theme, &doc, Mode::Focus, settled, settled[2] - settled[0], o.scroll, d));
                            ink.paint(items, f.theme, f.snap, &frame, typing.text().ts(), settled, 1.0, f.win);
                            o.height = drawn.height;
                        }
                        items.push(Prim::Unlayer);
                        ui.prims(items.drain(..));
                    }
                }
            } else {
                // 卡片实体从原位弹性放大到中央并随 veil 淡入淡出，收回时平滑融回原位卡片而不跳变；同卡翻面时绕卡片中心横向翻转。
                if layered {
                    let k = [(rect[2] - rect[0]) / (settled[2] - settled[0]), (rect[3] - rect[1]) / (settled[3] - settled[1])];
                    let fx = (1.0 - 2.0 * flip).abs().max(0.01);
                    let cx = (settled[0] + settled[2]) / 2.0;
                    let ftx = cx * (1.0 - fx);
                    let transform = [k[0] * fx, 0.0, 0.0, k[1], k[0] * ftx + (rect[0] - k[0] * settled[0]), rect[1] - k[1] * settled[1]];
                    items.push(Prim::Layer { clip, alpha: veil, transform });
                }
                if back {
                    let (links, bottom) = page::paint_back(items, f.theme, &doc, &sheet(settled, 0.0, None, over), typing.text());
                    o.links = links;
                    o.back_bottom = bottom;
                    if rest {
                        last_card.clone_from(items);
                    }
                    if layered {
                        items.push(Prim::Unlayer);
                    }
                    ui.prims(items.drain(..));
                } else {
                    let folded = typing.folded().clone();
                    let drawn = page::paint(items, f.theme, &doc, &Sheet { folded: Some(&folded), ..sheet(settled, o.scroll, overlay.as_ref(), over) }, typing.text(), photos);
                    o.links = drawn.marks.clone();
                    let frame = page_ink::Frame::new(&doc, overlay.as_ref(), &drawn.slots, photos.as_slice(), page::ink_frame(f.theme, &doc, Mode::Focus, settled, settled[2] - settled[0], o.scroll, d));
                    ink.paint(items, f.theme, f.snap, &frame, typing.text().ts(), settled, 1.0, f.win);
                    if rest {
                        last_card.clone_from(items);
                    }
                    if layered {
                        items.push(Prim::Unlayer);
                    }
                    ui.prims(items.drain(..));
                    if rest {
                        railed = ui.rail(id().part("rail"), settled, drawn.height, o.scroll, &drawn.heads, measure);
                    }
                    o.height = drawn.height;
                    typing.after(ui, f.theme, drawn.slots, drawn.head, drawn.folds, drawn.checks, drawn.photo_dels, drawn.media_opens, drawn.audio_seeks, [0.0, 0.0, f.win[0], f.win[1]], d);
                }
            }
            if rest {
                if has_history {
                    ui.icon_button_as(id().part("back"), back_rect, Icon::ChevronLeft, "enter_btn", Flags::default());
                    ui.claim(back_rect);
                    ui.icon_button_as(id().part("jump"), jump_rect, Icon::Enter, "enter_btn", Flags::default());
                    ui.claim(jump_rect);
                }
                enter::button(ui, f.theme, id().part("expand"), settled, Icon::Expand, d);
                ui.icon_button_as(id().part("flip"), flip_rect, Icon::Link, "enter_btn", Flags { selected: o.flipped, ..Flags::default() });
                ui.claim(flip_rect);
                if !back {
                    pen.frame(ui, f.theme, settled, f.win, d, f.input, tool, f.sk, pen_at);
                } else {
                    let add_rect = add_rect_at(o.back_bottom);
                    ui.button_as(id().part("add_link"), add_rect, Some(Icon::Plus), "添加连接", "button", Flags::default());
                    ui.claim(add_rect);
                    pen.clear_hits();
                }
            } else {
                pen.clear_hits();
            }
            if rest {
                // 纸上的钮、工具条都摆过了才轮到纸本身。
                ui.cursor_over(settled, paper);
            }
            if !o.closing {
                ui.claim(f.area);
            }
        });
        if let Some(t) = railed {
            o.scroll = t.clamp(0.0, (o.height - (settled[3] - settled[1])).max(0.0));
        }
        // 键盘动过光标时自动滚动跟随，避免长卡片底部打字越出视口并中断系统 IME。
        let mut seeking = false;
        if !back
            && !sliding
            && let Some(f_caret) = self.typing.follow()
        {
            let max_scroll = (o.height - (settled[3] - settled[1])).max(0.0);
            let view_h = (settled[3] - settled[1]).max(1.0);
            let m = f.theme.ui.page_edit.follow * d;
            match f_caret {
                Follow::Rect(c) => {
                    let (top, bottom) = (settled[1] + m, settled[3] - m);
                    if c[3] > bottom {
                        o.scroll += c[3] - bottom;
                    } else if c[1] < top {
                        o.scroll -= top - c[1];
                    }
                    o.scroll = o.scroll.clamp(0.0, max_scroll);
                }
                Follow::Up | Follow::Down => {
                    let before = o.scroll;
                    let step = if matches!(f_caret, Follow::Up) { -view_h * 0.8 } else { view_h * 0.8 };
                    o.scroll = (o.scroll + step).clamp(0.0, max_scroll);
                    if (o.scroll - before).abs() >= 0.5 {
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
        if on_veil {
            self.close();
        }
        spring_busy | self.veil.sweep() | self.flip.sweep() | slide_busy | sliding | self.fetch.busy() | seeking | jump_node.is_some() | on_veil
    }

    /// 聚焦看里切到关联卡片 `target`（不翻面，截留旧卡走左出右进平滑滑入淡出；同时供离屏截图复用）。
    pub(crate) fn navigate(&mut self, target: Id, snap: &Snapshot) {
        let Some(o) = self.open.as_mut() else { return };
        self.slide_seq = self.slide_seq.wrapping_add(1);
        self.card_slide = Some(CardSlide { outgoing: std::mem::take(&mut self.last_card), dir: 1.0, started: false, key: self.slide_seq });
        self.slide = Motion::default();
        // 不做翻面动画：切到新卡正面直接定在 flip = 0.0，只走旧卡向左淡出、新卡从右滑入。
        self.flip = Motion::default();
        o.history.push((o.inst, o.node, o.from));
        o.node = target;
        if let Some(inst) = kb_domain::board::placed(snap, target).next().map(|i| i.id) {
            o.inst = inst;
        }
        (o.flipped, o.scroll) = (false, 0.0);
        o.links.clear();
        self.tool = InkTool::Select;
        self.pen.close_pop();
        self.pen.clear_hits();
        self.typing.forget();
        // 不清旧 doc：保留旧卡画面直到新卡从后台返回，避免切换闪烁；新 doc 到达时由 shown_doc 自动重测高度并起跑滑入动画。
        self.typing.arm();
    }
}
