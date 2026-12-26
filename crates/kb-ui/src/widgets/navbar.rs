//! 顶部导航（design/ui-redesign.md「导航和对话栏」）：一条浮着的胶囊居中，里面一排页面（图标 + 名字，当前项浅底平放、图标带色）；
//! 右上角一排平放的圆钮（搜索、新建、设置、"我"），只有"我"在个人页时拿起来（只写名字的那枚；有图标的都是动作，不拿起）。
//! 外观取部件 nav（胶囊）、nav_item（胶囊里的一项）、nav_corner（右上的圆钮）、nav_strip（整条：size[0] 是圆钮离窗口右边，
//! size[1] 是整条的高，padding 是圆钮之间的空）。点了第 i 项发 `Picked(id, i)`；整条只登记胶囊和圆钮，别处的指针照样给下面。

use kb_scene::draw::{Align, Rect};

use crate::{Event, Flags, Icon, Id, Measure, paint::font_of, ui::Ui};

/// 导航的一项。icon 为 None 时圆钮里写名字；corner：放在右上角的圆钮里，不进胶囊；
/// raised：右上圆钮里是"页"（"我"）不是动作，当前时拿起来（有图标的动作钮不拿起）。图标钮的名字悬停才出。
pub struct NavItem<'a> {
    pub name: &'a str,
    pub icon: Option<Icon>,
    pub current: bool,
    pub corner: bool,
    pub raised: bool,
}

impl Ui<'_> {
    /// strip 是整条（窗口顶上一条，高 = nav_strip 的 size[1]）；m 量胶囊里名字的宽；返回每项画出来的屏幕矩形（下标与 `items` 一一对应）。
    /// icons_only：窄窗口只留图标，名字只在当前项上写（窗口宽阈值归 layers.rs `nav_icons_only`）。
    pub fn navbar(&mut self, id: Id, strip: Rect, items: &[NavItem], icons_only: bool, m: &mut dyn Measure) -> Vec<Rect> {
        let mut rects = vec![[0.0; 4]; items.len()];
        let d = self.dpr;
        let (bar, item, corner, row) = (self.look("nav", 0), self.look("nav_item", 0), self.look("nav_corner", 0), self.look("nav_strip", 0));
        let tint = self.look("nav_tint", 0);
        let icon = self.size("icon")[0];
        let mid = (strip[1] + strip[3]) / 2.0;
        let (pad, ipad, gap) = (bar.padding * d, item.padding * d, item.padding * d / 2.0);
        // 胶囊里每项宽 = 左右留白 + 图标 + 图标和字的空 + 字宽。
        let font = font_of(&item.title, &self.theme.global.font).to_string();
        let pill: Vec<(usize, f32)> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| !it.corner)
            .map(|(i, it)| {
                let text = if icons_only && !it.current { 0.0 } else { gap + m.width(it.name, &font, item.title.size, item.title.weight, item.title.tracking) * d };
                (i, 2.0 * ipad + icon + text)
            })
            .collect();
        let (h, ih) = (bar.size[1] * d, item.size[1] * d);
        let total = pill.iter().map(|p| p.1).sum::<f32>() + 2.0 * pad;
        let x0 = (strip[0] + strip[2] - total) / 2.0;
        let frame = [x0, mid - h / 2.0, x0 + total, mid + h / 2.0];
        self.draw_box(id, frame, &bar);
        let mut x = frame[0] + pad;
        for (i, w) in pill {
            let it = &items[i];
            let cell = [x, mid - ih / 2.0, x + w, mid + ih / 2.0];
            rects[i] = cell;
            let (r, drawn, s) = self.pressable(id.child(i), cell, "nav_item", Flags { selected: it.current, disabled: false });
            let color = s.title.color.alpha(s.title.opacity * s.opacity);
            let left = drawn[0] + s.padding * d;
            if let Some(ic) = it.icon {
                // 当前项的图标带一点色（图标有淡彩层的才看得出）；别的项单色墨。
                let tint = it.current.then(|| tint.title.color.alpha(tint.title.opacity * tint.opacity));
                self.draw_icon_tinted(ic, [left, drawn[1], left + icon, drawn[3]], color, tint, "icon");
            }
            if !icons_only || it.current {
                self.draw_text([left + icon + gap, drawn[1], drawn[2], drawn[3]], 0.0, it.name, &s.title, s.opacity, Align::Start);
            } else {
                self.nav_tag(id.child(i), cell, it.name, m);
            }
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
            x += w;
        }
        // 右上的圆钮从右往左排，各自保持表里的先后。
        let [cw, chh] = corner.size.map(|v| v * d);
        let step = cw + row.padding * d;
        let mut right = strip[2] - row.size[0] * d;
        for (i, it) in items.iter().enumerate().rev().filter(|(_, it)| it.corner) {
            let cell = [right - cw, mid - chh / 2.0, right, mid + chh / 2.0];
            rects[i] = cell;
            let (r, drawn, s) = self.pressable(id.child(i), cell, "nav_corner", Flags { selected: it.current && it.raised, disabled: false });
            match it.icon {
                Some(ic) => self.draw_icon(ic, drawn, s.title.color.alpha(s.title.opacity * s.opacity)),
                None => self.draw_text(drawn, 0.0, it.name, &s.title, s.opacity, Align::Center),
            }
            if it.icon.is_some() {
                self.nav_tag(id.child(i), cell, it.name, m);
            }
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
            right -= step;
        }
        rects
    }

    /// 只有图标的导航钮：指针停一会儿，钮下面出名字（同白板工具条的悬停签）。
    fn nav_tag(&mut self, id: Id, cell: Rect, name: &str, m: &mut dyn Measure) {
        if self.input().down { return; }
        let tag = self.size("toolbar_tag")[1];
        self.hover_tag(id.part("tag"), cell, [(cell[0] + cell[2]) / 2.0, cell[3] + tag], name, "toolbar_tag", m);
    }
}
