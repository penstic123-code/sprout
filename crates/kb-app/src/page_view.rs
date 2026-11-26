//! 编辑页的开关、滚动（design/editor.md「打开、关上、占多大」）：沉浸——打开时导航、对话栏、白板都退下（board_page.rs 按 `zen` 收起它们），
//! 桌面上只剩一张纸；纸外的返回 + 路径、"⋯"、状态行在 page_shell.rs。页上打字的接线在 page_typing.rs。
//! 打开只有一个入口 `open(笔记, 从哪来)`：白板上双击卡、聚焦看的"展开"（B4c）、关系里点名字、"＋"建好的收集盒新纸都走它；
//! 打开时纸从下面浮上来、桌面淡入（[motion.page]），关上（返回钮、Esc）反过来。白板不卸载，关上回到原来的视图。
//! 页上写什么（解析正文、读照片文件头）在后台取（background.rs，界面线程不读盘）；版面在 kb-scene page/，纸放哪只有 page::layout::paper 一处。
//! 画在 kb-ui 的 PAGE 层（layers.rs）：整窗登记进命中表，点按、滚轮都不给白板；聊天叫出来时画在它上面一层。

use std::{path::Path, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::{draw::{Prim, Rect}, page::{self, Doc, Sheet, layout}};
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui};

use crate::{background::Keyed, crumbs, layers::PAGE, ops::Request, page_keys::End, page_shell::{self, PageShell, Shell}, page_typing::Typing};

/// 页上那份东西是给谁算的：笔记、快照版本、主题版本。
type Key = (Id, u64, u64);

#[derive(Default)]
pub struct PageView {
    open: Option<Open>,
    /// 纸的屏幕矩形、桌面和纸上内容的透明度：只有这里过渡（kb-motion）。
    rect: Motion<[f32; 4]>,
    alpha: Motion<f32>,
    /// 纸外的返回、路径、"⋯"、状态行。
    shell: PageShell,
    /// 后台取的页（笔记不在了是 None）。
    docs: Keyed<Key, Option<Arc<Doc>>>,
    /// 交给后台用的主题（主题版本变了才再拷一份）。
    theme: Option<Arc<Theme>>,
    /// 页上打字：换笔记、关页、点到页外先写回再收掉。
    typing: Typing,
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
    closing: bool,
    scroll: f32,
    doc: Option<Arc<Doc>>,
    /// doc 是给哪个 key 算的；asked 是交出去还没回来的。
    key: Option<Key>,
    asked: Option<Key>,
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
}

fn contains(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

impl PageView {
    /// 沉浸打开这篇笔记（已经开着就换成它，不再浮一遍）；页取回来就在第一块开头打字。打开编辑页只有这一个入口。
    pub fn open(&mut self, node: Id, origin: Origin) {
        self.show(node, origin);
        self.typing.arm();
    }

    /// 沉浸着（开着、没在关）：导航、对话栏、白板的控件都退下。
    pub fn zen(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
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

    fn show(&mut self, node: Id, origin: Origin) {
        self.typing.forget();
        match &mut self.open {
            Some(o) if !o.closing => {
                (o.node, o.origin, o.scroll, o.doc, o.key) = (node, origin, 0.0, None, None);
                o.links.clear();
            }
            _ => self.open = Some(Open { node, origin, closing: false, scroll: 0.0, doc: None, key: None, asked: None, height: 0.0, links: Vec::new() }),
        }
    }

    /// 关上（缩回那张卡）；返回刚才是不是开着。
    pub fn close(&mut self) -> bool {
        self.typing.end();
        match &mut self.open {
            Some(o) if !o.closing => {
                o.closing = true;
                true
            }
            _ => false,
        }
    }

    /// 外壳上点了什么：返回就关上，别的（"⋯"、记录钮）交给调用方（kb-ui 的事件在这一帧摆完之后才有）。
    pub fn handle(&mut self, events: &[Event]) -> Option<page_shell::Intent> {
        self.typing.handle(events);
        match PageShell::handle(events) {
            Some(page_shell::Intent::Back) => {
                self.close();
                None
            }
            other => other,
        }
    }

    /// 画这一帧（PAGE 层）；返回还要不要接着画（过渡在走、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let Some(o) = self.open.as_mut() else { return false };
        // 页上写什么：快照、主题、笔记变了就交后台重取，取回之前照旧画上一份。
        let want = (o.node, f.snap.rev, f.theme.version);
        if o.key != Some(want) && o.asked != Some(want) {
            if self.theme.as_ref().is_none_or(|t| t.version != f.theme.version) {
                self.theme = Some(Arc::new(f.theme.clone()));
            }
            let (snap, theme, root) = (f.snap.clone(), self.theme.clone().expect("刚拷过"), f.root.map(Path::to_path_buf));
            let (node, origin) = (o.node, o.origin);
            let inst = match origin {
                Origin::Card(i) => Some(i),
                _ => None,
            };
            o.asked = Some(want);
            self.docs.submit(want, move || {
                // 路径小字：从这张卡往上找它的各层框，名字和嵌套空间的面包屑同一份（crumbs::names）。
                let mut path: Vec<Id> = std::iter::successors(inst.and_then(|i| snap.instance(i)), |i| i.parent.and_then(|p| snap.instance(p))).map(|i| i.id).collect();
                path.reverse();
                let crumbs = if origin == Origin::Inbox { vec![crate::page::INBOX.to_string()] } else { crumbs::names(&snap, &path) };
                // 照片的画面比例只读文件头（几 KB），比例先定，后台解码完版面不跳。
                let mut aspect = |src: &str| root.as_ref().and_then(|r| image::image_dimensions(r.join(src)).ok()).map(|(w, h)| w as f32 / h as f32);
                Doc::build(&snap, &theme, node, inst, crumbs, &mut aspect).map(Arc::new)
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
        o.scroll = o.scroll.clamp(0.0, (o.height - (rect[3].min(screen_h) - rect[1])).max(0.0));
        let on_link = |p: [f32; 2]| o.links.iter().find(|(r, _)| contains(*r, p)).map(|&(_, n)| n);
        let hit = over.filter(|_| f.input.released).and_then(on_link);
        // 点到页外：写回、收掉这次编辑；纸上除了关系名字都能点字（纸外的钮都不在纸上）。
        if f.input.pressed && over.is_none() {
            self.typing.end();
        }
        if let Some(doc) = o.doc.as_ref().filter(|_| !o.closing) {
            self.typing.before(doc, f.snap, f.theme, f.now);
            let text = over.filter(|&p| on_link(p).is_none());
            self.typing.pointer(doc, f.input, text);
        }
        let overlay = self.typing.overlay();
        let saved = !self.typing.dirty();
        let (typing, shell) = (&mut self.typing, &mut self.shell);

        let (closing, scroll, inbox) = (o.closing, o.scroll, o.origin == Origin::Inbox);
        ui.layer(PAGE, |ui| {
            // 桌面盖住整窗（白板和它的控件都退到下面），跟着纸淡入淡出。
            let desk = f.theme.global.background.0;
            ui.prims([Prim::Fill { rect: window, radius: 0.0, corner: 1.0, color: [desk[0], desk[1], desk[2], desk[3] * alpha] }]);
            if let Some(doc) = &o.doc {
                let mut items = Vec::new();
                let drawn = page::paint(&mut items, f.theme, doc, &Sheet { rect, settled, half: false, scroll, alpha, dpr: d, screen_h, edit: overlay.as_ref() }, typing.text());
                ui.prims(items);
                (o.height, o.links) = (drawn.height, drawn.links);
                typing.after(ui, f.theme, drawn.slots, d);
                if !closing {
                    let count = r.count.replace("{}", &doc.chars.to_string());
                    let status = if saved { r.saved.as_str() } else { "" };
                    shell.frame(ui, f.theme, f.win, rect, d, &Shell { path: &doc.crumbs, inbox, status, count: &count });
                }
            }
            ui.claim(window);
        });
        if let Some(node) = hit {
            let origin = f.snap.instances.iter().find(|i| i.node == node).map_or(Origin::Note, |i| Origin::Card(i.id));
            self.show(node, origin);
        }
        self.rect.sweep() | self.alpha.sweep() | self.docs.busy()
    }
}
