//! 编辑页上打字的接线（design/editor.md「所见即所得的编辑」）：点字、拖选、双击选词交给 page_edit.rs 的 Session，
//! 停手 `[ui.page_edit] save_idle` 写回，换笔记 / 关页 / 点到页外先写回再收掉；`[[` 补全的小菜单；egui 那一趟的键盘交给 page_keys.rs。
//! 字在屏幕哪儿只读上一帧画出来的 slots（kb-scene page::Drawn），这里不排版面。补全菜单放哪只有 `menu_rect` 一处（版面以后要重做）。

use std::{sync::Arc, time::Duration};

use kb_domain::Snapshot;
use kb_scene::{draw::Rect, page::{Doc, Overlay, Slot}};
use kb_text::Typesetter;
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui, id::Id as UiId};

use crate::{
    interact::{DOUBLE_CLICK, DOUBLE_SLOP},
    ops::Request,
    page_edit::{Session, editable},
    page_keys::{self, End},
};

#[derive(Default)]
pub struct Typing {
    /// 排版上下文：第一次打字时才建（注册字体要一会儿）。
    ts: Option<Typesetter>,
    session: Option<Session>,
    /// 上一帧每块正文那段字的排法和位置。
    slots: Vec<Slot>,
    /// 等着发给命令线程的写回。
    out: Vec<Request>,
    /// 双击卡片打开的：页取回来就从第一块能打字的块开头打字。
    armed: bool,
    drag: bool,
    /// 上一次按下的时刻和位置（认双击选词）。
    click: Option<(f64, [f32; 2])>,
    /// `[[` 补全此刻列出的卡名。
    hits: Vec<String>,
    /// 上一帧光标的屏幕矩形（输入法候选框跟着它）、补全菜单的矩形（点在菜单上不算点字）。
    caret: Option<Rect>,
    menu: Option<Rect>,
    now: f64,
}

fn id() -> UiId {
    UiId::new("page").part("complete")
}

fn inside(r: Rect, p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] <= r[2] && p[1] >= r[1] && p[1] <= r[3]
}

/// 屏幕上的点 → 这段字里的排版坐标。
fn local(s: &Slot, p: [f32; 2]) -> [f32; 2] {
    [(p[0] - s.text.origin[0]) / s.text.scale, (p[1] - s.text.origin[1]) / s.text.scale]
}

impl Typing {
    /// 页一取回来就开始打字（双击卡片打开时）。
    pub fn arm(&mut self) {
        self.armed = true;
    }

    /// 正在打字：白板的快捷键这时一律不管。
    pub fn active(&self) -> bool {
        self.session.is_some()
    }

    /// 写回没写的，收掉这次编辑。
    pub fn end(&mut self) {
        if let Some(s) = self.session.as_mut() {
            self.out.extend(s.commit());
        }
        (self.session, self.armed, self.drag, self.caret, self.menu) = (None, false, false, None, None);
        self.hits.clear();
    }

    /// 换了一篇笔记：上一篇的字的位置作废。
    pub fn forget(&mut self) {
        self.end();
        self.slots.clear();
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.out)
    }

    /// 停手写回的时刻还有多久（没有要写的是 None）。
    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        let s = self.session.as_ref().filter(|s| s.dirty() && !s.composing())?;
        Some(Duration::from_secs_f64((s.edited + idle(theme) - now).max(0.0)))
    }

    /// 画这一帧之前：跟上新的 doc、到点写回、算补全列表。
    pub fn before(&mut self, doc: &Arc<Doc>, snap: &Snapshot, theme: &Theme, now: f64) {
        self.now = now;
        if std::mem::take(&mut self.armed) && self.session.is_none() {
            let first = doc.blocks.iter().position(|b| editable(&b.kind)).unwrap_or(doc.blocks.len());
            self.session = Some(Session::new(doc.clone(), first));
        }
        let Some(s) = self.session.as_mut() else { return };
        let ts = self.ts.get_or_insert_with(|| Typesetter::default());
        if !s.sync(ts, doc, &self.slots) {
            // 正文在别处改得对不上了：这次编辑作废（不写回，免得盖掉别人的改动）。
            self.session = None;
            return;
        }
        if s.dirty() && !s.composing() && now - s.edited >= idle(theme) {
            self.out.extend(s.commit());
        }
        let rows = theme.ui.page_edit.complete_rows as usize;
        self.hits = match s.query().map(str::to_lowercase) {
            Some(q) => snap.nodes.values().filter(|n| !n.title.is_empty() && n.title.to_lowercase().contains(&q)).take(rows).map(|n| n.title.clone()).collect(),
            None => Vec::new(),
        };
    }

    pub fn overlay(&self) -> Option<Overlay> {
        self.session.as_ref().map(Session::overlay)
    }

    /// 鼠标：at 是落在纸上能点字的地方的指针（调用方已经去掉工具条、关系名字）。按下放光标、按住拖选、双击选词；
    /// 点在最后一块下面：没在编辑就在末尾接一个空段落，在编辑就把光标放到最后一块末尾。
    pub fn pointer(&mut self, doc: &Arc<Doc>, input: &Input, at: Option<[f32; 2]>) {
        if !input.down {
            self.drag = false;
        }
        let Some(p) = at.filter(|&p| !self.menu.is_some_and(|m| inside(m, p))) else { return };
        let ts = self.ts.get_or_insert_with(|| Typesetter::default());
        if self.drag && input.down && !input.pressed {
            if let Some(s) = self.session.as_mut()
                && let Some(slot) = self.slots.iter().find(|x| x.block == s.block())
            {
                s.point(ts, slot.block, local(slot, p), true, false, &self.slots, &mut self.out);
            }
            return;
        }
        if !input.pressed {
            return;
        }
        let word = self.click.take().is_some_and(|(t, q)| self.now - t <= DOUBLE_CLICK.as_secs_f64() && (p[0] - q[0]).hypot(p[1] - q[1]) <= DOUBLE_SLOP as f32);
        if !word {
            self.click = Some((self.now, p));
        }
        self.drag = true;
        let total = self.session.as_ref().map_or(doc.blocks.len(), Session::total);
        let below = self.slots.last().is_none_or(|l| p[1] > l.rows[1] && l.block + 1 == total);
        // 离指针最近的那块（块和块之间的空归近的那块）。
        let near = self.slots.iter().min_by(|a, b| gap(a, p).total_cmp(&gap(b, p)));
        match (self.session.as_mut(), near) {
            (None, _) if below => self.session = Some(Session::new(doc.clone(), doc.blocks.len())),
            (Some(s), Some(last)) if below => s.point(ts, last.block, [f32::MAX, f32::MAX], false, false, &self.slots, &mut self.out),
            (Some(s), Some(slot)) => s.point(ts, slot.block, local(slot, p), false, word, &self.slots, &mut self.out),
            (None, Some(slot)) if doc.blocks.get(slot.block).is_some_and(|b| editable(&b.kind)) => {
                let mut s = Session::new(doc.clone(), slot.block);
                s.point(ts, slot.block, local(slot, p), false, word, &self.slots, &mut self.out);
                self.session = Some(s);
            }
            _ => {}
        }
    }

    /// 页画完：记下这一帧的字在哪、光标在哪，补全开着就在光标下面摆菜单。
    pub fn after(&mut self, ui: &mut Ui, theme: &Theme, slots: Vec<Slot>, d: f32) {
        self.slots = slots;
        self.caret = self.session.as_ref().and_then(|s| {
            let slot = self.slots.iter().find(|x| x.block == s.block())?;
            let (c, o, k) = (s.caret()?, slot.text.origin, slot.text.scale);
            Some([o[0] + c[0] * k, o[1] + c[1] * k, o[0] + c[2] * k, o[1] + c[3] * k])
        });
        self.menu = None;
        let (Some(s), Some(caret)) = (self.session.as_ref(), self.caret) else { return };
        if self.hits.is_empty() {
            return;
        }
        let r = menu_rect(ui, theme, caret, self.hits.len(), d);
        let pad = theme.ui_style("menu", &[]).padding * d;
        ui.surface(id().part("bg"), r, "menu");
        let hits = &self.hits;
        ui.list(id(), [r[0] + pad, r[1] + pad, r[2] - pad, r[3] - pad], hits.len(), Some(s.pick.min(hits.len() - 1)), &|i| hits[i].clone());
        ui.claim(r);
        self.menu = Some(r);
    }

    /// 补全菜单点了哪张卡。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            if let Event::Picked(i, n) = *e
                && i == id()
                && let (Some(s), Some(title)) = (self.session.as_mut(), self.hits.get(n))
            {
                let ts = self.ts.get_or_insert_with(|| Typesetter::default());
                s.choose(ts, title, self.now);
            }
        }
    }

    /// egui 那一趟：这一帧的键盘、输入法交给 Session。返回有没有事件（要重画）和让编辑结束的那个键；结束时已经写回。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        let Some(s) = self.session.as_mut() else { return (false, None) };
        let ts = self.ts.get_or_insert_with(|| Typesetter::default());
        let caret = self.caret.map(|r| egui::Rect::from_min_max(egui::pos2(r[0] / dpr, r[1] / dpr), egui::pos2(r[2] / dpr, r[3] / dpr)));
        let any = ctx.input(|i| !i.events.is_empty());
        let end = page_keys::keys(ctx, s, ts, &self.slots, &self.hits, caret, self.now, &mut self.out);
        if end.is_some() {
            self.end();
        }
        (any, end)
    }
}

fn idle(theme: &Theme) -> f64 {
    theme.ui.page_edit.save_idle as f64 / 1000.0
}

/// 点到一块的竖直距离（在块里是 0）。
fn gap(s: &Slot, p: [f32; 2]) -> f32 {
    (s.rows[0] - p[1]).max(p[1] - s.rows[1]).max(0.0)
}

/// 补全菜单：光标正下方，宽是菜单的宽，高按行数（换版面只改这里）。
fn menu_rect(ui: &Ui, theme: &Theme, caret: Rect, n: usize, d: f32) -> Rect {
    let pad = (theme.ui_style("menu", &[]).padding + theme.ui_style("list", &[]).padding) * d;
    let h = n as f32 * ui.size("list_item")[1] + pad * 2.0;
    [caret[0], caret[3] + pad, caret[0] + ui.size("menu")[0], caret[3] + pad + h]
}
