//! 编辑页的开关、一半 / 铺满、滚动（design/editor.md「打开、关上、占多大」）。页上打字的接线在 page_typing.rs。
//! 双击卡片（canvas.rs）→ `open`（页取回来就在第一块开头打字）：纸从那张卡此刻在屏幕上的矩形长成整页（[motion.page]），关上（工具条、Esc）缩回那张卡再消失；
//! 一半 / 铺满切换走 [motion.page_half]。白板不卸载：一半时左边照常能拖能缩放，单选白板上另一张卡就换成那张；点关系里的名字换成那张卡。
//! 页上写什么（解析正文、读照片文件头）在后台取（background.rs，界面线程不读盘）；版面在 kb-scene page/，纸放哪只有 page::layout::paper 一处。
//! 画在 kb-ui 的 PAGE 层（layers.rs）：整张纸登记进命中表，纸上的点按、滚轮不给白板。

use std::{collections::HashSet, path::Path, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::{Board, draw::Rect, page::{self, Doc, Sheet, layout}};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Input, Ui, id::Id as UiId};

use crate::{background::Keyed, ops::Request, crumbs, layers::PAGE, page_keys::End, page_typing::Typing};

/// 页上那份东西是给谁算的：笔记、快照版本、主题版本。
type Key = (Id, u64, u64);

#[derive(Default)]
pub struct PageView {
    open: Option<Open>,
    /// 纸的屏幕矩形、纸上内容的透明度：只有这里过渡（kb-motion）。
    rect: Motion<[f32; 4]>,
    alpha: Motion<f32>,
    /// 后台取的页（笔记不在了是 None）。
    docs: Keyed<Key, Option<Arc<Doc>>>,
    /// 交给后台用的主题（主题版本变了才再拷一份）。
    theme: Option<Arc<Theme>>,
    /// 页上打字：换笔记、关页、点到页外先写回再收掉。
    typing: Typing,
}

struct Open {
    node: Id,
    /// 白板上那张卡：纸从它长出来、缩回它；没有（关系里点开的、不在白板上的笔记）就从页中间长出来。
    inst: Option<Id>,
    half: bool,
    closing: bool,
    /// 纸的目标变了时用哪段过渡（[motion.<名>]）。
    spec: &'static str,
    scroll: f32,
    doc: Option<Arc<Doc>>,
    /// doc 是给哪个 key 算的；asked 是交出去还没回来的。
    key: Option<Key>,
    asked: Option<Key>,
    /// 上一帧画出来的内容高度、关系名字的位置（滚动上限、点名字）。
    height: f32,
    links: Vec<(Rect, Id)>,
    /// 上一帧白板的选中：变成另一张卡才换页。
    picked: HashSet<Id>,
}

/// 一帧要的东西。area：白板露出来的那块（屏幕像素）；root：知识库文件夹（照片从这里读）。
pub struct In<'a> {
    pub theme: &'a Theme,
    pub snap: &'a Arc<Snapshot>,
    pub board: &'a Board,
    pub area: Rect,
    pub input: &'a Input,
    pub selected: &'a HashSet<Id>,
    pub root: Option<&'a Path>,
    pub now: f64,
    pub reduced: bool,
    pub dpr: f32,
}

fn id(part: &str) -> UiId {
    UiId::new("page").part(part)
}

fn contains(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

/// 右上角工具条的两个键：关上、一半 / 铺满（纸的屏幕矩形 rect）。
fn tools(ui: &Ui, theme: &Theme, rect: Rect, d: f32) -> [Rect; 2] {
    let r = &theme.ui.page;
    let [w, h] = ui.size("icon_button");
    let (x, y) = (rect[2] - r.tools[0] * d - w, rect[1] + r.tools[1] * d);
    let x2 = x - r.tool_gap * d - w;
    [[x, y, x + w, y + h], [x2, y, x2 + w, y + h]]
}

impl PageView {
    /// 打开白板上这张卡的页（已经开着就换成它，不再长一遍）。
    pub fn open(&mut self, inst: Id, snap: &Snapshot) {
        if let Some(i) = snap.instance(inst) {
            self.show(i.node, Some(inst));
            self.typing.arm();
        }
    }

    /// 正在页上打字：白板的快捷键这时一律不管。
    pub fn typing(&self) -> bool {
        self.typing.active()
    }

    /// 要发给命令线程的写回。
    pub fn take_requests(&mut self) -> Vec<Request> {
        self.typing.take_requests()
    }

    /// 关窗口前：没写回的字全交出来。
    pub fn quit(&mut self) -> Vec<Request> {
        self.typing.quit()
    }

    /// 命令线程回了一次写回（没写进去时草稿留着再写）。
    pub fn rewrote(&mut self, node: Id, ok: bool) {
        self.typing.rewrote(node, ok);
    }

    /// 停手写回的时刻（并进下一次重画）。
    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.typing.wake(theme, now)
    }

    /// egui 那一趟的键盘、输入法：返回要不要重画、让编辑结束的那个键（撤销 / 重做由调用方接着发）。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        self.typing.keys(ctx, dpr)
    }

    fn show(&mut self, node: Id, inst: Option<Id>) {
        self.typing.forget();
        match &mut self.open {
            Some(o) if !o.closing => {
                (o.node, o.inst, o.scroll, o.doc, o.key) = (node, inst, 0.0, None, None);
                o.links.clear();
            }
            _ => {
                let picked = inst.into_iter().collect();
                self.open = Some(Open { node, inst, half: false, closing: false, spec: "page", scroll: 0.0, doc: None, key: None, asked: None, height: 0.0, links: Vec::new(), picked });
            }
        }
    }

    /// 关上（缩回那张卡）；返回刚才是不是开着。
    pub fn close(&mut self) -> bool {
        self.typing.end();
        match &mut self.open {
            Some(o) if !o.closing => {
                (o.closing, o.spec) = (true, "page");
                true
            }
            _ => false,
        }
    }

    /// 工具条的两个键：一半 / 铺满、关上（kb-ui 的事件在这一帧摆完之后才有）。
    pub fn handle(&mut self, events: &[Event]) {
        self.typing.handle(events);
        for e in events {
            let Event::Clicked(i) = *e else { continue };
            if i == id("close") {
                self.close();
            } else if i == id("half") {
                self.toggle_half();
            }
        }
    }

    /// 一半 ↔ 铺满。
    pub fn toggle_half(&mut self) {
        if let Some(o) = self.open.as_mut() {
            (o.half, o.spec) = (!o.half, "page_half");
        }
    }

    /// 画这一帧（PAGE 层）；返回还要不要接着画（过渡在走、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let Some(o) = self.open.as_mut() else { return false };
        // 白板上的选中换成了另一张卡（一半时左边露着白板）：页跟着换。
        if *f.selected != o.picked {
            o.picked = f.selected.clone();
            if let ([inst], true) = (&o.picked.iter().copied().collect::<Vec<_>>()[..], o.half && !o.closing)
                && Some(*inst) != o.inst
                && let Some(i) = f.snap.instance(*inst)
            {
                let node = i.node;
                self.show(node, Some(*inst));
            }
        }
        let Some(o) = self.open.as_mut() else { return false };
        // 页上写什么：快照、主题、笔记变了就交后台重取，取回之前照旧画上一份。
        let want = (o.node, f.snap.rev, f.theme.version);
        if o.key != Some(want) && o.asked != Some(want) {
            if self.theme.as_ref().is_none_or(|t| t.version != f.theme.version) {
                self.theme = Some(Arc::new(f.theme.clone()));
            }
            let (snap, theme, root) = (f.snap.clone(), self.theme.clone().expect("刚拷过"), f.root.map(Path::to_path_buf));
            let (node, inst) = (o.node, o.inst);
            o.asked = Some(want);
            self.docs.submit(want, move || {
                // 路径小字：从这张卡往上找它的各层框，名字和嵌套空间的面包屑同一份（crumbs::names）。
                let mut path: Vec<Id> = std::iter::successors(inst.and_then(|i| snap.instance(i)), |i| i.parent.and_then(|p| snap.instance(p))).map(|i| i.id).collect();
                path.reverse();
                // 照片的画面比例只读文件头（几 KB），比例先定，后台解码完版面不跳。
                let mut aspect = |src: &str| root.as_ref().and_then(|r| image::image_dimensions(r.join(src)).ok()).map(|(w, h)| w as f32 / h as f32);
                Doc::build(&snap, &theme, node, inst, crumbs::names(&snap, &path), &mut aspect).map(Arc::new)
            });
        }
        if let Some(doc) = self.docs.take(&want) {
            let Some(doc) = doc else {
                // 笔记被删了：页直接收掉。
                self.typing.forget();
                self.open = None;
                return true;
            };
            (o.doc, o.key, o.asked) = (Some(doc), Some(want), None);
        }

        // 纸在哪：停下来的位置只有 layout::paper 一处算；长出来、缩回去对着那张卡此刻在屏幕上的矩形。
        let d = f.dpr;
        let settled = layout::paper(&f.theme.ui.page, f.area, o.half, d);
        let mid = [(settled[0] + settled[2]) / 2.0, (settled[1] + settled[3]) / 2.0];
        let from = o.inst.and_then(|i| f.board.bounds(&HashSet::from([i]))).unwrap_or([mid[0], mid[1], mid[0], mid[1]]);
        let goal = if o.closing { from } else { settled };
        let spec = f.theme.transition(o.spec);
        (self.rect.reduced, self.alpha.reduced) = (f.reduced, f.reduced);
        let rect = self.rect.drive_from(0, from, goal, spec, f.now);
        let alpha = self.alpha.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        if o.closing && rect == goal {
            self.typing.forget();
            (self.open, self.rect, self.alpha) = (None, Motion::default(), Motion::default());
            return true;
        }

        // 纸上的滚轮翻页（上一帧的内容高度定上限），点关系里的名字换成那张卡。
        let screen_h = f.area[3];
        let over = f.input.pointer.filter(|&p| contains(rect, p) && ui.top(p) == PAGE);
        if over.is_some() {
            o.scroll += f.input.wheel;
        }
        o.scroll = o.scroll.clamp(0.0, (o.height - (rect[3].min(screen_h) - rect[1])).max(0.0));
        let on_link = |p: [f32; 2]| o.links.iter().find(|(r, _)| contains(*r, p)).map(|&(_, n)| n);
        let hit = over.filter(|_| f.input.released).and_then(on_link);
        let tools = tools(ui, f.theme, rect, d);
        // 点到页外：写回、收掉这次编辑；纸上除了工具条、关系名字都能点字。
        if f.input.pressed && over.is_none() {
            self.typing.end();
        }
        if let Some(doc) = o.doc.as_ref().filter(|_| !o.closing) {
            self.typing.before(doc, f.snap, f.theme, f.now);
            let text = over.filter(|&p| on_link(p).is_none() && !tools.iter().any(|&t| contains(t, p)));
            self.typing.pointer(doc, f.input, text);
        }
        let overlay = self.typing.overlay();
        let typing = &mut self.typing;

        let (half, closing, scroll) = (o.half, o.closing, o.scroll);
        ui.layer(PAGE, |ui| {
            if let Some(doc) = &o.doc {
                let mut items = Vec::new();
                let drawn = page::paint(&mut items, f.theme, doc, &Sheet { rect, settled, half, scroll, alpha, dpr: d, screen_h, edit: overlay.as_ref() }, typing.text());
                ui.prims(items);
                (o.height, o.links) = (drawn.height, drawn.links);
                typing.after(ui, f.theme, drawn.slots, d);
            }
            ui.claim(rect);
            if !closing {
                ui.icon_button(id("close"), tools[0], Icon::Close, Flags::default());
                ui.icon_button(id("half"), tools[1], Icon::Half, Flags { selected: half, disabled: false });
            }
        });
        if let Some(node) = hit {
            let inst = f.snap.instances.iter().find(|i| i.node == node).map(|i| i.id);
            self.show(node, inst);
        }
        self.rect.sweep() | self.alpha.sweep() | self.docs.busy()
    }
}
