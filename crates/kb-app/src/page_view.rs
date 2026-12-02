//! 编辑页的开关、滚动（design/editor.md「打开、关上、占多大」）：沉浸——打开时导航、对话栏、白板都退下（board_page.rs 按 `zen` 收起它们），
//! 桌面上只剩一张纸；纸外的返回 + 路径、"⋯"、状态行在 page_shell.rs。页上打字的接线在 page_typing.rs。
//! 打开只有一个入口 `open(笔记, 从哪来)`：白板上双击卡、聚焦看的"展开"（B4c）、关系里点名字、"＋"建好的收集盒新纸都走它（新纸再记一下 `created`：
//! 离开时发 `Request::Discard`，命令线程看它还空着——标题、正文都空、没有笔迹——就删掉、不留撤销项，和白板上新建的卡同一条规则）；
//! 打开时纸从下面浮上来、桌面淡入（[motion.page]），关上（返回钮、Esc）反过来。白板不卸载，关上回到原来的视图。
//! 页上写什么（解析正文、读照片文件头）在后台取（background.rs，界面线程不读盘）；版面在 kb-scene page/，纸放哪只有 page::layout::paper 一处。
//! 画在 kb-ui 的 PAGE 层（layers.rs）：整窗登记进命中表，点按、滚轮都不给白板；聊天叫出来时画在它上面一层。
//! 滚动：滚轮直接到；打字时光标走近纸的上沿或纸底淡出带，页沿 [motion] page_scroll 滑过去（`follow`），光标始终看得见。
//! 插图（E4）：拖进来、粘贴来、新纸的图片钮选的图片都走 `insert`，落在落点或光标那块后面，发 `Request::Insert`（命令线程用 attach 的 into）。
//! 页上画（E5）：纸下的画笔条（page_pen.rs）选了画笔、橡皮擦，纸上的指针就归页上的笔（page_ink.rs），不点字；选"打字"回到打字。
//! 页上的工具只在页上（白板的工具不跟着变），画笔、颜色、粗细和白板同一份 Sketcher。条拖开的位移记在这里（`pen_at`）。
//! 导入的对话也在这一页上读（一轮一个标题，滚动位置条上一轮一格）。摘录卡页上点它指着的对话 = 回跳（design/reading.md 第 4 节）：
//! 打开那段对话，页滑到摘的那一轮的标题（`open_turn`；标题写法认 kb_domain::excerpt::turn_of）。

use kb_ui::geom::contains;
use std::{path::{Path, PathBuf}, sync::Arc, time::Duration};

use kb_domain::{Excerpt, Id, RelationKind, Snapshot, excerpt, media::Media};
use kb_motion::Motion;
use kb_scene::{draw::{Prim, Rect}, page::{self, Mode, Sheet, Slot, layout}, ui::InkTool};
use kb_theme::{Theme, Transition};
use kb_ui::{Cursor, Event, Input, Ui};

use crate::{image_pick::ImagePick, measure::Measure, page_doc::DocFetch, ink_pop::Pick, layers::PAGE, ops::Request, page_ink::{self, PageInk}, page_keys::End, page_pen::{PagePen, PenAction}, page_shell::{self, PageShell, Shell}, page_typing::{Follow, Typing}, sketch::Sketcher};

#[derive(Default)]
pub struct PageView {
    open: Option<Open>,
    /// 纸的屏幕矩形、桌面和纸上内容的透明度：只有这里过渡（kb-motion）。
    rect: Motion<[f32; 4]>,
    alpha: Motion<f32>,
    /// 纸外的返回、路径、"⋯"、状态行。
    shell: PageShell,
    /// 后台取的页（page_doc.rs）。
    fetch: DocFetch,
    /// 页上打字：换笔记、关页、点到页外先写回再收掉。
    typing: Typing,
    /// 页往下翻到哪（画出来的值）：目标是 Open::scroll，滚轮直接到，跟光标时滑过去。
    glide: Motion<f32>,
    /// 滚动位置条（kb-ui rail）：悬停签量字用的 measure；上一帧是不是正拖着它（拖着时页不滑，跟手）。
    measure: Measure,
    railed: bool,
    /// 上一帧每张照片在屏幕上的 y（定拖进来的图插在哪）；每帧清空重填。
    photos: Vec<(usize, [f32; 2])>,
    /// 插图的请求（排在打字的写回后面发）。
    out: Vec<Request>,
    /// 新纸的图片钮开着的选文件框：选完从这里收（框在自己的线程上，界面不等它）。
    picking: ImagePick,
    /// 页上的笔：手势和画（page_ink.rs）、纸下的画笔条（page_pen.rs）、页上当前的工具（Select = 打字）、条拖开的位移（屏幕像素）。
    ink: PageInk,
    pen: PagePen,
    tool: InkTool,
    pen_at: [f32; 2],
}

/// 这张纸是从哪儿打开的：路径怎么写、状态行右边放什么。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 白板上的这张卡（实例）：路径是它所在的各层框。
    Card(Id),
    /// 不在白板上的笔记（关系里点开的）：没有路径。
    Note,
    /// "＋"新建、还在收集盒里的纸：路径是"收集盒"，状态行右边三颗记录钮。
    Inbox,
}

struct Open {
    node: Id,
    origin: Origin,
    /// "＋"刚建的空白纸：离开时交给命令线程看还空不空（`leave`）。
    created: bool,
    closing: bool,
    scroll: f32,
    /// 回跳：页取回来就滑到这一轮的标题（对话的第几轮）。
    turn: Option<u32>,
    /// 上一帧画出来的内容高度、关系名字的位置（滚动上限、点名字）。
    height: f32,
    links: Vec<(Rect, Id)>,
}

/// 一帧要的东西。win：窗口大小（屏幕像素）；root：知识库文件夹（照片从这里读）。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub win: [f32; 2],
    pub input: &'a Input,
    pub root: Option<&'a Path>,
    pub now: f64,
    pub reduced: bool,
    pub dpr: f32,
    /// 画笔、颜色、粗细（白板那一份）。
    pub sk: &'a Sketcher,
    /// 音频波形与当前播放进度状态。
    pub sounds: kb_scene::skins::Sounds<'a>,
    /// 自动链接和反链（白板后台缓存那份，`Board::drawn().basis.mentions`；还没建好是 None）：页上画关键词、"被提到"列反链。
    pub mentions: Option<&'a Arc<kb_domain::Mentions>>,
}

impl PageView {
    /// 沉浸打开这篇笔记（已经开着就换成它，不再浮一遍）；页取回来就在第一块开头打字。打开编辑页只有这一个入口。
    pub fn open(&mut self, node: Id, origin: Origin) {
        self.show(node, origin);
        self.typing.arm();
    }

    /// 打开一段对话、页滑到第 turn 轮（回跳）。
    #[cfg(feature = "shots")] // 只有截图用
    pub fn open_turn(&mut self, node: Id, origin: Origin, turn: u32) {
        self.open(node, origin);
        if let Some(o) = self.open.as_mut() {
            o.turn = Some(turn);
        }
    }

    /// 刚开的这张是"＋"刚建的空白纸（Reply::Drafted）：离开时还空着就删掉。
    pub fn created(&mut self) {
        if let Some(o) = self.open.as_mut() {
            o.created = true;
        }
    }

    /// 离开开着的这张纸（换笔记、关上）：没写回的先写回，"＋"刚建的再跟一个 Discard（排在写回后面，命令线程按写完的看空不空）。
    fn leave(&mut self) {
        self.typing.end();
        if let Some(o) = self.open.as_mut().filter(|o| !o.closing && o.created) {
            o.created = false;
            self.out.push(Request::Discard(o.node));
        }
    }

    /// 沉浸着（开着、没在关）：导航、对话栏、白板的控件都退下。
    pub fn zen(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
    }

    /// 正在页上打字：白板的快捷键这时一律不管。
    pub fn typing(&self) -> bool {
        self.typing.active()
    }

    /// 刚打开等待首帧进入打字态（也算占据文本输入，避免快捷键漏给 kb-ui）。
    pub fn armed(&self) -> bool {
        self.typing.armed()
    }

    /// 要发给命令线程的写回、插图（写回在前：插图的块序号按写回之后的正文算）。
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

    /// 把图片、音频或视频插进开着的这张纸（拖进来的、粘贴来的、工具条附件钮或新纸图片钮选的；非媒体跳过）。at：落点（屏幕像素），插在落点所在那块后面；
    /// 没有落点插在光标那块后面，没在打字就接在最后。正在改的先写回再插：页上的块序号就是写回之后正文里的块序号
    /// （写出去读得回同样的块，markdown_write 的往返测试守着），命令线程按顺序先写回、再插。
    pub fn insert(&mut self, files: Vec<PathBuf>, at: Option<[f32; 2]>) {
        let Some(node) = self.open.as_ref().filter(|o| !o.closing).map(|o| o.node) else { return };
        let files: Vec<PathBuf> = files.into_iter().filter(|f| f.file_name().and_then(|n| Media::of(&n.to_string_lossy())).is_some()).collect();
        if files.is_empty() {
            return;
        }
        let after = match at {
            Some(p) => drop_after(self.typing.slots(), &self.photos, p[1]),
            None => self.typing.block(),
        };
        self.typing.end();
        self.out.push(Request::Insert { node, files, after });
    }

    /// 切页：没写回的字交出来，纸还开着（"＋"刚建的空白纸也留着，回来还能写；真关上才 Discard）。
    pub fn flush(&mut self) -> Vec<Request> {
        let mut out = self.typing.flush();
        out.append(&mut self.out);
        out
    }

    /// 关窗口前：没写回的字与待清理空白新纸全交出来。
    pub fn quit(&mut self) -> Vec<Request> {
        self.leave();
        self.take_requests()
    }

    /// 命令线程回了一次写回（没写进去时草稿留着再写）。
    pub fn rewrote(&mut self, node: Id, ok: bool) {
        self.typing.rewrote(node, ok);
    }

    pub fn set_focused(&mut self, focused: bool) {
        self.typing.set_focused(focused);
    }

    /// 停手写回的时刻（并进下一次重画）。
    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.typing.wake(theme, now)
    }

    /// egui 那一趟的键盘、输入法：返回要不要重画、让编辑结束的那个键（撤销 / 重做由调用方接着发）。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        if self.typing.armed() {
            crate::egui_layer::blur(ctx);
        }
        self.typing.keys(ctx, dpr)
    }

    /// 这次 Ctrl+V 剪贴板里有图片 / 文件：下一趟 egui 键盘不要贴文字那份。
    pub fn drop_text_paste(&mut self) {
        self.typing.drop_text_paste();
    }

    fn show(&mut self, node: Id, origin: Origin) {
        self.leave();
        self.typing.forget();
        self.glide = Motion::default();
        self.fetch.clear();
        match &mut self.open {
            Some(o) if !o.closing => {
                (o.node, o.origin, o.scroll, o.created, o.turn) = (node, origin, 0.0, false, None);
                o.links.clear();
            }
            _ => self.open = Some(Open { node, origin, created: false, closing: false, scroll: 0.0, turn: None, height: 0.0, links: Vec::new() }),
        }
    }

    /// 关上（缩回那张卡）；返回刚才是不是开着。
    pub fn close(&mut self) -> bool {
        self.leave();
        match &mut self.open {
            Some(o) if !o.closing => {
                o.closing = true;
                true
            }
            _ => false,
        }
    }

    /// 外壳上点了什么：返回就关上，图片钮开选文件框（kb-ui 的事件在这一帧摆完之后才有）。
    /// 画笔条上换工具记在页上；小纸里改的画笔、颜色、粗细交给 Sketcher，要存的设置排进请求。
    pub fn handle(&mut self, events: &[Event], theme: &Theme, sk: &mut Sketcher) {
        self.typing.handle(events);
        match self.pen.handle(events, theme, self.tool, sk) {
            Some(PenAction::Attach) => self.picking.open_media(),
            Some(PenAction::Pick(Pick::Tool(t))) => self.tool = t,
            Some(PenAction::Pick(pick)) => {
                if matches!(pick, Pick::Brush(_) | Pick::Favorite(_)) {
                    self.tool = InkTool::Brush;
                }
                // pick 会把白板的工具也换掉：页上的工具只记在页上，白板的放回去。
                let board = sk.tool;
                let saves = sk.pick(pick, theme);
                sk.tool = board;
                self.out.extend(saves.into_iter().map(|(path, value)| Request::Pen(path, value)));
            }
            None => {}
        }
        match PageShell::handle(events) {
            Some(page_shell::Intent::Back) => _ = self.close(),
            Some(page_shell::Intent::Image) => self.picking.open_media(),
            None => {}
        }
    }

    /// 画这一帧（PAGE 层）；返回还要不要接着画（过渡在走、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        // 选文件框选完了：插到光标处。
        if let Some(files) = self.picking.take() {
            self.insert(files, None);
        }
        let Some(o) = self.open.as_mut() else { return false };
        // 页上写什么：快照、主题、笔记变了就交后台重取（page_doc.rs）；笔记被删了页直接收掉。
        if !self.fetch.poll(o.node, o.origin, f.snap, f.theme, f.mentions, f.root) {
            self.typing.gone();
            self.open = None;
            return true;
        }

        // 纸在哪：停下来的位置只有 layout::paper 一处算；打开时从下面 rise 处浮上来，关上沉回去，桌面跟着淡入淡出。
        let d = f.dpr;
        let r = &f.theme.ui.page;
        let settled = layout::paper(r, f.win, false, d);
        let low = [settled[0], settled[1] + r.rise * d, settled[2], settled[3] + r.rise * d];
        let spec = f.theme.transition("page");
        (self.rect.reduced, self.alpha.reduced) = (f.reduced, f.reduced);
        let rect = self.rect.drive_from(0, low, if o.closing { low } else { settled }, spec, f.now);
        let alpha = self.alpha.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        if o.closing && alpha == 0.0 {
            self.typing.forget();
            (self.open, self.rect, self.alpha) = (None, Motion::default(), Motion::default());
            return true;
        }

        // 纸上的滚轮翻页（上一帧的内容高度定上限），点关系里的名字换成那张卡。
        let screen_h = f.win[1];
        let window = [0.0, 0.0, f.win[0], f.win[1]];
        let over = f.input.pointer.filter(|&p| contains(rect, p) && ui.top(p) == PAGE);
        if over.is_some() {
            o.scroll += f.input.wheel;
        }
        let most = |o: &Open| (o.height - (rect[3].min(screen_h) - rect[1])).max(0.0);
        o.scroll = o.scroll.clamp(0.0, most(o));
        // 画出来的滚动：滚轮这一帧直接到；目标是跟光标改的（上一帧末尾）就滑过去。
        self.glide.reduced = f.reduced;
        let glide = f.theme.transition("page_scroll");
        let spec = if f.input.wheel != 0.0 || self.railed { Transition { ms: 0.0, ..glide } } else { glide };
        let shown = self.glide.drive(0, o.scroll, spec, f.now);
        let on_link = |p: [f32; 2]| o.links.iter().find(|(r, _)| contains(*r, p)).map(|&(_, n)| n);
        let hit = over.filter(|_| f.input.released).and_then(on_link);
        // 指着链接、音视频块是手；别处能打字是 I 形，拿着笔是十字。
        let paper = match self.tool {
            _ if f.input.pointer.is_some_and(|p| on_link(p).is_some() || self.typing.on_media(p)) => Cursor::Hand,
            InkTool::Select => Cursor::Text,
            _ => Cursor::Cross,
        };
        // 点到页外：写回、收掉这次编辑；纸上除了关系名字、画笔条都能点字（纸外的钮都不在纸上）。
        // 拿着页上的笔时纸上的指针归笔：起笔先写回、收掉打字（挂点按写回后的块认）。
        if f.input.pressed && over.is_none() {
            self.typing.end();
        }
        // 滚动位置条那一道不算点纸上的字。
        let vis = [rect[0], rect[1], rect[2], rect[3].min(screen_h)];
        let zone = ui.rail_zone(vis, o.height);
        let canvas = over.filter(|&p| !self.pen.covers(p) && !zone.is_some_and(|z| contains(z, p)));
        let drawing = self.tool != InkTool::Select;
        if drawing && f.input.pressed && canvas.is_some() {
            self.typing.end();
            self.pen.close_pop();
        }
        if let Some(doc) = self.fetch.doc().filter(|_| !o.closing) {
            self.typing.before(doc, f.snap, f.theme, f.now);
            let text = canvas.filter(|&p| !drawing && on_link(p).is_none());
            self.typing.pointer(doc, f.input, text);
            if drawing || self.ink.busy() {
                let (ts, slots) = self.typing.layout();
                let frame = page_ink::Frame::new(doc, None, slots, &self.photos, page::ink_frame(f.theme, doc, Mode::Full, rect, settled[2] - settled[0], shown, d));
                self.out.extend(self.ink.pointer(self.tool, f.input, canvas.filter(|_| drawing), f.sk, f.theme, f.snap, &frame, ts));
            }
        }
        let overlay = self.typing.overlay(f.theme);
        let saved = !self.typing.dirty();
        let (typing, shell, ink, pen, pen_at, tool, fetch, measure) = (&mut self.typing, &mut self.shell, &mut self.ink, &mut self.pen, &mut self.pen_at, self.tool, &self.fetch, &mut self.measure);
        let mut railed = None;

        let (closing, scroll, inbox) = (o.closing, shown, o.origin == Origin::Inbox);
        let photos = &mut self.photos;
        ui.layer(PAGE, |ui| {
            // 桌面盖住整窗（白板和它的控件都退到下面），跟着纸淡入淡出。
            let desk = f.theme.global.background.0;
            ui.prims([Prim::Fill { rect: window, radius: 0.0, corner: 1.0, color: [desk[0], desk[1], desk[2], desk[3] * alpha] }]);
            if let Some(doc) = fetch.doc() {
                let mut items = Vec::new();
                let layered = alpha < 1.0;
                if layered {
                    items.push(Prim::Layer { clip: window, alpha, transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] });
                }
                let inner_alpha = if layered { 1.0 } else { alpha };
                let folded = typing.folded().clone();
                let drawn = page::paint(&mut items, f.theme, doc, &Sheet { rect, settled, mode: Mode::Full, scroll, alpha: inner_alpha, dpr: d, screen_h, edit: overlay.as_ref(), folded: Some(&folded), pointer: over, sounds: f.sounds }, typing.text(), photos);
                // 页上的笔迹压在字上面：挂点按这一帧刚排的块算。
                let frame = page_ink::Frame::new(doc, overlay.as_ref(), &drawn.slots, photos.as_slice(), page::ink_frame(f.theme, doc, Mode::Full, rect, settled[2] - settled[0], scroll, d));
                ink.paint(&mut items, f.theme, f.snap, &frame, typing.text().ts(), rect, inner_alpha, f.win);
                if layered {
                    items.push(Prim::Unlayer);
                }
                ui.prims(items);
                railed = ui.rail(kb_ui::id::Id::new("page_rail"), vis, drawn.height, scroll, &drawn.heads, measure);
                // 正文里认出的关键词和关系里的名字点了都打开那张卡，同一条路。
                (o.height, o.links) = (drawn.height, [drawn.links, drawn.marks].concat());
                if let Some(t) = o.turn.take() {
                    o.scroll = drawn.heads.iter().find(|(_, h)| excerpt::turn_of(h) == Some(t)).map_or(o.scroll, |&(y, _)| y);
                }
                typing.after(ui, f.theme, drawn.slots, drawn.head, drawn.hits, [0.0, 0.0, f.win[0], f.win[1]], d);
                if !closing {
                    let count = r.count.replace("{}", &doc.chars.to_string());
                    let status = if saved { r.saved.as_str() } else { "" };
                    shell.frame(ui, f.theme, f.win, rect, d, &Shell { path: &doc.crumbs, inbox, status, count: &count });
                    pen.frame(ui, f.theme, rect, f.win, d, f.input, tool, f.sk, pen_at);
                    // 纸上的钮、工具条都摆过了才轮到纸本身。
                    ui.cursor_over(vis, paper);
                }
            }
            ui.claim(window);
        });
        // 拖、点滚动位置条要去哪：目标直接改，拖着时画出来的也不滑。
        self.railed = railed.is_some() && f.input.down;
        if let Some(t) = railed {
            o.scroll = t.clamp(0.0, most(o));
        }
        // 键盘刚动过光标：光标（按目标滚动算）出了纸上沿或进了纸底淡出带（或滚出视口外），就把目标挪到刚好看得见，下一帧起滑过去。
        let mut seeking = false;
        if let Some(f_caret) = self.typing.follow() {
            let page_h = (rect[3].min(screen_h) - rect[1]).max(1.0);
            let limit = most(o);
            match f_caret {
                Follow::Rect(c) => {
                    let m = f.theme.ui.page_edit.follow * d;
                    let (top, bottom) = (rect[1] + m, rect[3] - r.fade[0] * d - m);
                    let ahead = o.scroll - shown;
                    let (c0, c1) = (c[1] - ahead, c[3] - ahead);
                    if c1 > bottom {
                        o.scroll += c1 - bottom;
                    } else if c0 < top {
                        o.scroll -= top - c0;
                    }
                    o.scroll = o.scroll.clamp(0.0, limit);
                }
                Follow::Up | Follow::Down => {
                    // 等平滑滚动（glide）追上上一步再继续翻页，避免每帧叠加步长过冲并在首尾来回震荡；触顶/触底立即停止防死循环。
                    if (o.scroll - shown).abs() < 1.0 {
                        let before = o.scroll;
                        let step = if matches!(f_caret, Follow::Up) { -page_h * 0.8 } else { page_h * 0.8 };
                        o.scroll = (o.scroll + step).clamp(0.0, limit);
                        if (o.scroll - before).abs() >= 0.5 {
                            seeking = true;
                        } else {
                            self.typing.stop_follow();
                        }
                    }
                }
            }
        }
        let gliding = o.scroll != shown || seeking;
        if let Some(node) = hit {
            let origin = kb_domain::board::placed(f.snap, node).next().map_or(Origin::Note, |i| Origin::Card(i.id));
            let turn = cited_turn(f.snap, o.node, node);
            self.show(node, origin);
            if let Some(o) = self.open.as_mut() {
                o.turn = turn;
            }
        }
        self.rect.sweep() | self.alpha.sweep() | self.glide.sweep() | gliding | self.fetch.busy()
    }
}

/// from 是摘自对话 to 的摘录：摘的是第几轮。
fn cited_turn(snap: &Snapshot, from: Id, to: Id) -> Option<u32> {
    let kind = RelationKind::Semantic(excerpt::RELATION.into());
    snap.relations.iter().any(|r| r.live() && r.from == from && r.to == to && r.kind == kind).then(|| Excerpt::of(snap.props.get(&from)?)?.turn).flatten()
}

/// 拖进来的图插在页上第几块后面：落点上面开始的最后一块（落在一块中间也插在它后面，落在两块之间就在上面那块后面）；
/// 落点在第一块上面插在第一块后面；页上没有块是 None（接在最后）。slots 是正文块、photos 是照片块，都是页上的顺序和屏幕 y。
fn drop_after(slots: &[Slot], photos: &[(usize, [f32; 2])], y: f32) -> Option<usize> {
    let all = || slots.iter().map(|s| (s.block, s.rows)).chain(photos.iter().copied());
    all().filter(|(_, r)| r[0] <= y).map(|(b, _)| b).max().or_else(|| all().map(|(b, _)| b).min())
}
