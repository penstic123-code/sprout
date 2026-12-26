//! 跨页拖放。提示和松手命中共用屏幕上的导航、聊天栏和分栏矩形，单击导航仍走原来的路。
use kb_domain::Id;
use kb_scene::draw::{Point, Rect, contains};
use kb_ui::{Id as UiId, Ui};

use crate::{
    board_page::BoardPage, layers, notice::Receipt, ops::{Destination, Request},
    page::{BOARD, Cx, Nav, Opens},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Board,
    Frame,
    Tray,
    List,
    Inbox,
    Flash,
    Calendar,
    Scheduled,
    Excerpt,
    Capture,
    Answer,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    Board,
    Place,
    Flash,
    Inbox,
    Plan,
    Chat,
    Cancel,
}

#[derive(Default)]
pub struct Zones {
    pub source: Option<Source>,
    pub chat: Option<Rect>,
    pub beside: Option<Rect>,
    pub tray: Option<Rect>,
    pub inbox: Option<Rect>,
}

impl Source {
    fn accepts(self, target: Target) -> bool {
        match target {
            Target::Board => matches!(self, Self::Inbox | Self::Tray | Self::Flash | Self::Scheduled | Self::Excerpt | Self::Capture | Self::Answer),
            Target::Place => matches!(self, Self::Excerpt | Self::Capture | Self::Answer),
            Target::Flash => !matches!(self, Self::Flash | Self::Frame),
            Target::Inbox => matches!(self, Self::Board | Self::Frame | Self::Excerpt | Self::Capture | Self::Answer),
            Target::Plan => !matches!(self, Self::Scheduled | Self::Frame | Self::Excerpt | Self::Capture | Self::Answer),
            Target::Chat => !matches!(self, Self::Capture | Self::Answer),
            Target::Cancel => false,
        }
    }
}

fn landing(nav: &Nav, source: Source, p: Point) -> Option<(Target, Rect)> {
    for (page, goal) in [
        (Opens::Page(BOARD), Target::Board),
        (Opens::Cards, Target::Flash),
        (Opens::Plan, Target::Plan),
        (Opens::Inbox, Target::Inbox),
    ] {
        if let Some(r) = nav.rect_of(page).filter(|r| contains(*r, p)) {
            return Some((if source.accepts(goal) { goal } else { Target::Cancel }, r));
        }
    }
    // 不能把卡移到盖着导航或其他控件的位置。
    if let Some(&r) = nav.rects.iter().find(|r| contains(**r, p)) {
        return Some((Target::Cancel, r));
    }
    let z = &nav.zones;
    for (goal, rect) in [(Target::Chat, z.chat), (Target::Inbox, z.inbox), (Target::Inbox, z.tray), (Target::Place, z.beside)] {
        if source.accepts(goal) && let Some(r) = rect.filter(|r| contains(*r, p)) {
            return Some((goal, r));
        }
    }
    None
}

pub fn target(nav: &Nav, source: Source, p: Point) -> Option<Target> {
    landing(nav, source, p).map(|(t, _)| t)
}

impl BoardPage {
    pub(crate) fn drop_position(&self, cx: &Cx, goal: Target, p: Point) -> Option<serde_json::Value> {
        if goal != Target::Place || self.ui.top(p) != kb_ui::Layer::BASE { return None; }
        let (into, pos) = Self::tray_spot(cx, p)?;
        Some(kb_command::at_args(cx.snap, &cx.cmd.space, pos, into, &[]))
    }

    pub(crate) fn land_selection(&mut self, cx: &mut Cx) {
        let Some((source, p)) = self.overlays.read.take_drop() else { return };
        let Some(goal) = target(cx.nav, source, p) else { return };
        if goal == Target::Chat {
            if let Some(text) = self.overlays.read.quote() {
                cx.chat.quote(&text);
                cx.nav.notice.saved(Receipt::new("已引用到对话草稿", None, &serde_json::Value::Null));
            }
        } else {
            let at = self.drop_position(cx, goal, p);
            self.overlays.read.drop_excerpt(cx.snap, goal, at);
        }
        if let Some(l) = cx.live.as_deref() { l.window.request_redraw(); }
    }

    /// 卡已在库中，松手时只随身带 id。对话只挂到草稿，不替用户发送。
    pub(crate) fn drop_cards(&mut self, cx: &mut Cx, nodes: Vec<Id>, goal: Target) {
        if nodes.is_empty() { return; }
        let to = match goal {
            Target::Flash => Destination::Flash,
            Target::Plan => Destination::Plan,
            Target::Board => Destination::Board,
            Target::Chat => {
                cx.chat.attach_cards(nodes);
                cx.nav.notice.saved(Receipt::new("已加入对话草稿", None, &serde_json::Value::Null));
                if let Some(l) = cx.live.as_deref() { l.window.request_redraw(); }
                return;
            }
            _ => return,
        };
        cx.out.send(Request::Deliver { nodes, to });
    }
}

/// 距离导航只剩一条顶栏的高度时，跟手预览逐渐收回指尖。由距离驱动，反向拖回也不滞后。
pub fn ghost(ui: &mut Ui, f: &crate::overlays::PageIn, p: Point, prims: Vec<kb_scene::draw::Prim>) {
    use kb_scene::draw::Prim;
    let edge = layers::nav_strip(f.theme, f.win, f.dpr)[3];
    let t = ((p[1] - edge) / edge.max(f32::EPSILON)).clamp(0.0, 1.0);
    if t <= 0.0 { return; }
    ui.through(|ui| {
        if t >= 1.0 || f.reduced {
            ui.prims(prims);
            return;
        }
        let alpha = kb_motion::ease::apply(f.theme.transition("pop").ease, t);
        let scale = kb_motion::ease::lerp(&0.5, &1.0, alpha);
        let transform = [scale, 0.0, 0.0, scale, p[0] * (1.0 - scale), p[1] * (1.0 - scale)];
        ui.prims([Prim::Layer { clip: [0.0, 0.0, f.win[0], f.win[1]], alpha, transform }]);
        ui.prims(prims);
        ui.prims([Prim::Unlayer]);
    });
}

/// 一次只在指针下的有效目标旁提示，布局宽度不变，也不拦截点击。
pub fn hint(ui: &mut Ui, nav: &Nav, pass: &layers::Pass) -> bool {
    let (Some(source), Some(p)) = (nav.zones.source, pass.input.pointer) else { return false };
    if !pass.input.down { return false; }
    let landing = landing(nav, source, p);
    let guiding = landing.is_none() && matches!(source, Source::Answer | Source::Excerpt | Source::Capture)
        && p[1] > layers::nav_strip(pass.theme, pass.win, pass.dpr)[3];
    let (goal, rect) = landing.unwrap_or((Target::Cancel, [p[0], p[1], p[0], p[1]]));
    let text = match goal {
        Target::Flash => "松开制卡",
        Target::Board if source == Source::Inbox => "放到白板 · 停留选位置",
        Target::Board => "放到白板",
        Target::Plan if matches!(source, Source::Board | Source::Tray) => "待安排 · 停留选日期",
        Target::Plan => "加入待安排",
        Target::Inbox if matches!(source, Source::Excerpt | Source::Capture | Source::Answer) => "存到收集盒",
        Target::Inbox => "移到收集盒",
        Target::Chat => "加入对话草稿",
        Target::Place => "放在这里",
        Target::Cancel if guiding => "拖到白板或闪卡",
        Target::Cancel => return false,
    };
    let style = pass.theme.ui_style("drop_hint", &[]);
    let (gap, h) = (style.padding * pass.dpr, style.size[1] * pass.dpr);
    let w = (ui.text_width("drop_hint", text) + gap * 2.0).min((pass.win[0] - gap * 2.0).max(0.0));
    let pill = !guiding && rect[3] - rect[1] <= layers::nav_strip(pass.theme, pass.win, pass.dpr)[3];
    let anchor = if pill { kb_ui::geom::centre(rect) } else { p };
    let x = (anchor[0] - w / 2.0).clamp(gap, (pass.win[0] - gap - w).max(gap));
    let y = if pill && rect[3] + gap + h < pass.win[1] {
        rect[3] + gap / 2.0
    } else if anchor[1] - gap - h > gap {
        (if pill { rect[1] } else { anchor[1] }) - gap - h
    } else {
        anchor[1] + gap
    };
    let box_r = [x, y, x + w, y + h];
    let id = UiId::new("drop_hint");
    ui.through(|ui| {
        ui.pop(crate::notice::bubble(), None, |ui| {
            if pill { ui.surface(id.part("ring"), rect, "drop_target"); }
            ui.surface(id.part("paper"), box_r, "drop_hint");
            ui.label_centered(box_r, text, "drop_hint");
            box_r
        });
    });
    true
}
