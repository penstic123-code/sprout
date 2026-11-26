//! 两样贴在窗口左边的东西。`sidebar`：整条面板（聊天栏），收起 / 展开时宽度走 kb-motion；内容按展开时的位置摆，
//! 跟着边缘一起滑出去，裁在此刻的侧栏里，收起与否由调用方持有，外观取部件 chat（靠里的那道竖线也是它的 stroke）。
//! `nav`：最左一条窄导航栏（只有图标，悬停出名字），外观取部件 sidebar、sidebar_item、sidebar_tip。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, Layer, geom, measure::Measure, paint::{fade, font_of}, ui::Ui};

/// 导航栏的一项：名字只在悬停时出现；current 是当前页面。bottom：钉在栏底（设置）。
pub struct NavItem<'a> {
    pub name: &'a str,
    pub icon: Icon,
    pub current: bool,
    pub bottom: bool,
}

impl Ui<'_> {
    /// rect 是展开时占的矩形（左边贴窗口）。body 收到展开时的矩形，已经按滑出的距离平移好。返回此刻实际占的矩形。
    pub fn sidebar(&mut self, id: Id, rect: Rect, folded: bool, body: impl FnOnce(&mut Ui<'_>, Rect)) -> Rect {
        let full = geom::width(rect);
        let w = self.glide(id.part("w"), if folded { 0.0 } else { full });
        let shell = [rect[0], rect[1], rect[0] + w, rect[3]];
        if w <= 0.0 {
            return shell;
        }
        // 贴着白板的那道竖线是部件 chat 自己的边（主题 stroke 的 sides = "right"），不另画。
        self.surface(id, shell, "chat");
        let slid = [rect[0] - (full - w), rect[1], rect[2] - (full - w), rect[3]];
        self.clipped(shell, 0.0, |ui| body(ui, slid));
        shell
    }
}

impl Ui<'_> {
    /// rect 是整条导航栏；m 量名字纸条的宽。点了第 i 项发 `Picked(id, i)`；整条登记在当前层，下面的白板拿不到指针。
    /// 当前项图标变墨、左边一条竖线（部件 sidebar_item_selected 的 lead），不用底色块。
    pub fn nav(&mut self, id: Id, rect: Rect, items: &[NavItem], m: &mut dyn Measure) {
        let d = self.dpr;
        let (bar, item) = (self.look("sidebar", 0), self.look("sidebar_item", 0));
        self.draw_box(id, rect, &bar);
        self.claim(rect);
        let (h, step, edge) = (item.size[1] * d, (item.size[1] + item.padding) * d, bar.padding * d);
        let (mut top, mut bottom) = (rect[1] + edge, rect[3] - edge);
        let mut tip = None;
        // 栏底的项从下往上数，各自保持表里的先后。
        let order = items.iter().enumerate().filter(|(_, it)| !it.bottom).chain(items.iter().enumerate().rev().filter(|(_, it)| it.bottom));
        for (i, it) in order {
            let y = if it.bottom { bottom -= step; bottom + step - h } else { top += step; top - step };
            let row = [rect[0], y, rect[2], y + h];
            let (r, drawn, s) = self.pressable(id.child(i), row, "sidebar_item", Flags { selected: it.current, disabled: false });
            self.draw_icon(it.icon, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
            if r.hover {
                tip = Some((it.name, row));
            }
        }
        if let Some((name, row)) = tip {
            let s = self.look("sidebar_tip", 0);
            let (pad, gap) = (s.padding * d, item.padding * d);
            let w = m.width(name, font_of(&s.title, &self.theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d + 2.0 * pad;
            let h = s.size[1] * d;
            let mid = (row[1] + row[3]) / 2.0;
            let slip = [row[2] + gap, mid - h / 2.0, row[2] + gap + w, mid + h / 2.0];
            self.layer(Layer::POPUP, |ui| {
                ui.draw_box(id.part("tip"), slip, &s);
                ui.draw_text(slip, pad, name, &s.title, s.opacity, Align::Start);
            });
        }
    }
}
