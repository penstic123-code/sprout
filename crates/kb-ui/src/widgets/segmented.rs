//! 分段：一条凹下去的槽（部件 segmented：托盘色 + well）等分成几档，当前档凸起（segmented_item 平放，
//! 写了 elev = "flat"，当前 = [ui.state.selected_flat] 的纸 + s-ctl）。选了第几档发 Picked，当前档由调用方持有。
//! 设置、日程、白板聚焦的层数都是这一种。

use kb_scene::draw::{Align, Prim, Rect};

use crate::{
    Event, Flags, Id, geom,
    layout::{self, Axis, Item, Stack},
    ui::Ui,
};

impl Ui<'_> {
    pub fn segmented(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize) {
        self.segmented_dotted(id, rect, labels, current, &[]);
    }

    /// 同 `segmented`，每档字的左边可以有一粒小点（`dots[i]` 是点的部件名，圆点的大小、间距、颜色都在那个部件里：size[0] 直径、padding 离字多远、fill 颜色；
    /// 空串或没给 = 没有点）。带点时各档按"点 + 间距 + 字"的宽分配，避免长标签被截断或把点挤出框外；无点时照旧等分。返回每档的矩形，调用方好在上面挂悬停名。
    pub fn segmented_dotted(&mut self, id: Id, rect: Rect, labels: &[&str], current: usize, dots: &[&str]) -> Vec<Rect> {
        let tray = self.look("segmented", 0);
        let drawn = self.draw_box(id, rect, &tray);
        let inner = geom::inset(drawn, tray.padding * self.dpr);
        let pad = self.look("segmented_item", 0).padding * self.dpr;
        let dot_specs: Vec<_> = (0..labels.len())
            .map(|i| {
                dots.get(i).filter(|p| !p.is_empty()).map(|part| {
                    let dot = self.theme.ui_style(part, &[]);
                    (dot.size[0] * self.dpr, dot.padding * self.dpr, dot.fill.0)
                })
            })
            .collect();
        let tws: Vec<f32> = labels.iter().map(|label| self.text_width("segmented_item", label)).collect();
        let widths: Vec<Item> = if dots.is_empty() {
            vec![Item::Grow(1.0); labels.len()]
        } else {
            dot_specs
                .iter()
                .zip(&tws)
                .map(|(dot, tw)| {
                    let extra = dot.map_or(0.0, |(dia, gap, _)| dia + gap);
                    Item::Grow((tw + extra + 2.0 * pad).max(1.0))
                })
                .collect()
        };
        let cells = layout::stack(inner, Stack { axis: Axis::Row, gap: 0.0, padding: 0.0 }, &widths);
        for (i, (cell, label)) in cells.iter().zip(labels).enumerate() {
            let (r, drawn, s) = self.pressable(id.child(i), *cell, "segmented_item", Flags { selected: i == current, disabled: false });
            let dot = dot_specs[i];
            let extra = dot.map_or(0.0, |(dia, gap, _)| dia + gap);
            let text_rect = [drawn[0] + extra, drawn[1], drawn[2], drawn[3]];
            self.draw_text(text_rect, s.padding * self.dpr, label, &s.title, s.opacity, Align::Center);
            if let Some((dia, gap, color)) = dot {
                let x = (text_rect[0] + text_rect[2] - tws[i]) / 2.0 - gap - dia;
                let y = (drawn[1] + drawn[3] - dia) / 2.0;
                self.prims(vec![Prim::Fill { rect: [x, y, x + dia, y + dia], radius: dia, corner: 1.0, color }]);
            }
            if r.clicked {
                self.emit(Event::Picked(id, i));
            }
        }
        cells
    }
}
