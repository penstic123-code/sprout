//! 聚焦看（ui-redesign.md「白板编辑规矩」聚焦看、restyle-v3.md B4c）：打开卡的第二级——单击选中 → 双击 / 回车 / 右键"打开" = 聚焦看 →
//! 右上"展开"进沉浸编辑页（`PageView::open`，关纸回到这里）。
//! 卡从板上原位飞到露出来的白板中间放大：纸先按停下来的位置排好，飞的途中整块套一层 `Prim::Layer`，只做位移和缩放（FLIP）；
//! 后面压一层墨色罩（不模糊），板上那张先空着（kb-scene `Ui::hidden`）。卡上的字和编辑页同一份排版（kb-scene page `Mode::Focus`）、
//! 同一份打字（page_typing.rs，停手就写回，板上的卡跟着变），页从后台取（page_doc.rs）。点罩子或 Esc 飞回原位（Esc 顺序在 nav.rs `escape`）。
//! 卡放哪只有 `place` 一处，数在 [ui.focus]；时长 [motion] focus_view，插值只在 kb-motion。

use kb_ui::geom::contains;
use std::{path::Path, sync::Arc, time::Duration};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_scene::{draw::{Prim, Rect}, page::{self, Mode, Sheet}};
use kb_theme::{FocusRule, Theme};
use kb_ui::{Event, Icon, Input, Layer, Ui, id::Id as UiId};

use crate::{float_bar::enter, measure::Measure, ops::Request, page_doc::DocFetch, page_keys::End, page_typing::Typing, page_view::Origin};

#[derive(Default)]
pub struct FocusView {
    open: Option<Open>,
    /// 卡此刻的屏幕矩形、罩子的深浅：只有这里过渡（kb-motion）。
    rect: Motion<[f32; 4]>,
    veil: Motion<f32>,
    fetch: DocFetch,
    typing: Typing,
    /// 页上照片的位置（page::paint 每帧清空重填）、这一帧的图元：都复用，飞的途中不每帧分配。
    photos: Vec<(usize, [f32; 2])>,
    items: Vec<Prim>,
    /// 滚动位置条的悬停签量字用（kb-ui rail）。
    measure: Measure,
}

struct Open {
    inst: Id,
    node: Id,
    closing: bool,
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
        (self.rect, self.veil) = (Motion::default(), Motion::default());
        self.open = Some(Open { inst, node, closing: false, from, scroll: 0.0, height: 0.0 });
        self.typing.arm();
    }

    /// 飞回原位；返回刚才是不是开着。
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

    /// 开着、没在飞回：白板的快捷键不管。
    pub fn active(&self) -> bool {
        self.open.as_ref().is_some_and(|o| !o.closing)
    }

    /// 板上空着的那张（飞回途中也空着，落下才露出来）。
    pub fn hidden(&self) -> Option<Id> {
        self.open.as_ref().map(|o| o.inst)
    }

    pub fn typing(&self) -> bool {
        self.typing.active()
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        self.typing.take_requests()
    }

    pub fn quit(&mut self) -> Vec<Request> {
        self.typing.quit()
    }

    pub fn rewrote(&mut self, node: Id, ok: bool) {
        self.typing.rewrote(node, ok);
    }

    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        self.typing.wake(theme, now)
    }

    /// egui 那一趟的键盘、输入法（同编辑页）；打字时按 Esc 也直接飞回（样张：打着字也能 Esc 关）。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        let (any, end) = self.typing.keys(ctx, dpr);
        if matches!(end, Some(End::Esc)) {
            self.close();
        }
        (any, end)
    }

    /// 这一帧点了什么：补全菜单的选项交给打字；"展开"写回、收掉打字，返回（笔记，实例）给调用方开沉浸编辑页。
    pub fn handle(&mut self, events: &[Event]) -> Option<(Id, Id)> {
        self.typing.handle(events);
        let o = self.open.as_ref().filter(|o| !o.closing)?;
        let hit = events.iter().any(|e| matches!(*e, Event::Clicked(i) if i == id().part("expand")));
        hit.then(|| {
            self.typing.end();
            (o.node, o.inst)
        })
    }

    /// 画这一帧（f.layer 层）；返回还要不要接着画（在飞、页还在后台取）。
    pub fn frame(&mut self, ui: &mut Ui, f: &In) -> bool {
        let Some(o) = self.open.as_mut() else { return false };
        if !self.fetch.poll(o.node, Origin::Card(o.inst), f.snap, f.theme, f.root) {
            // 笔记被删了：直接收掉。
            self.typing.forget();
            self.open = None;
            return true;
        }
        // 页取回来才起飞（卡多高要按内容定）。
        let Some(doc) = self.fetch.doc().cloned() else { return true };
        if let Some(c) = f.card {
            o.from = c;
        }
        let (d, r) = (f.dpr, &f.theme.ui.focus);
        let sheet = |rect: Rect, scroll: f32, edit| Sheet { rect, settled: rect, mode: Mode::Focus, scroll, alpha: 1.0, dpr: d, screen_h: f.win[1], edit, folded: None };
        if o.height == 0.0 {
            // 第一次：按原卡比例量一遍内容多高（只这一次），之后用上一帧画出来的。
            let probe = place(r, f.area, o.from, f32::MAX, d);
            o.height = page::paint(&mut self.items, f.theme, &doc, &sheet(probe, 0.0, None), self.typing.text(), &mut self.photos).height;
            self.items.clear();
        }
        let settled = place(r, f.area, o.from, o.height, d);
        let spec = f.theme.transition("focus_view");
        (self.rect.reduced, self.veil.reduced) = (f.reduced, f.reduced);
        let rect = self.rect.drive_from(0, o.from, if o.closing { o.from } else { settled }, spec, f.now);
        let veil = self.veil.drive_from(0, 0.0, if o.closing { 0.0 } else { 1.0 }, spec, f.now);
        if o.closing && veil == 0.0 {
            self.typing.forget();
            (self.open, self.rect, self.veil) = (None, Motion::default(), Motion::default());
            return true;
        }

        // 停稳了才接指针：卡上滚轮在卡里翻、点字；点在罩子上飞回；点到卡外先写回。
        let rest = rect == settled && !o.closing;
        let over = f.input.pointer.filter(|&p| rest && contains(settled, p) && ui.top(p) == f.layer);
        if over.is_some() {
            o.scroll = (o.scroll + f.input.wheel).clamp(0.0, (o.height - (settled[3] - settled[1])).max(0.0));
        }
        let on_veil = f.input.pressed && f.input.pointer.is_some_and(|p| contains(f.area, p) && !contains(settled, p) && ui.top(p) == f.layer);
        if f.input.pressed && over.is_none() {
            self.typing.end();
        }
        if rest {
            self.typing.before(&doc, f.snap, f.theme, f.now);
            // 滚动位置条那一道不算点字。
            let zone = ui.rail_zone(settled, o.height);
            self.typing.pointer(&doc, f.input, over.filter(|&p| !zone.is_some_and(|z| contains(z, p))));
        }
        let overlay = self.typing.overlay(f.theme);

        let (typing, items, photos, measure) = (&mut self.typing, &mut self.items, &mut self.photos, &mut self.measure);
        let mut railed = None;
        ui.layer(f.layer, |ui| {
            let c = r.veil.0;
            ui.prims([Prim::Fill { rect: f.area, radius: 0.0, corner: 1.0, color: [c[0], c[1], c[2], c[3] * veil] }]);
            // 飞的途中：按停下来的位置排好的整块，映到此刻的矩形（只有位移和缩放）。
            let flying = rect != settled;
            if flying {
                let k = [(rect[2] - rect[0]) / (settled[2] - settled[0]), (rect[3] - rect[1]) / (settled[3] - settled[1])];
                let transform = [k[0], 0.0, 0.0, k[1], rect[0] - k[0] * settled[0], rect[1] - k[1] * settled[1]];
                items.push(Prim::Layer { clip: [0.0, 0.0, f.win[0], f.win[1]], alpha: 1.0, transform });
            }
            let folded = typing.folded().clone();
            let drawn = page::paint(items, f.theme, &doc, &Sheet { folded: Some(&folded), ..sheet(settled, o.scroll, overlay.as_ref()) }, typing.text(), photos);
            if flying {
                items.push(Prim::Unlayer);
            }
            ui.prims(items.drain(..));
            if rest {
                railed = ui.rail(id().part("rail"), settled, drawn.height, o.scroll, &drawn.heads, measure);
            }
            o.height = drawn.height;
            typing.after(ui, f.theme, drawn.slots, drawn.head, drawn.folds, [0.0, 0.0, f.win[0], f.win[1]], d);
            if rest {
                enter::button(ui, f.theme, id().part("expand"), settled, Icon::Expand, d);
            }
            ui.claim(f.area);
        });
        if let Some(t) = railed {
            o.scroll = t.clamp(0.0, (o.height - (settled[3] - settled[1])).max(0.0));
        }
        if on_veil {
            self.close();
        }
        self.rect.sweep() | self.veil.sweep() | self.fetch.busy()
    }
}
