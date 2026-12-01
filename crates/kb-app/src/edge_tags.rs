//! 屏幕边缘去处签（design/map.md R7）：选中或激活悬停对象的屏外关系在视口边缘画成纸签（[ui.edge_tag]）。
//! 单条点一下直接压返回栈飞过去；多条合并计条数，点开用 PopMenu 列出全部再点击飞过去。
//! 只管摆签、弹菜单和事件路由；去处数据由 kb-scene `board/edges.rs` 算出（`Hits::edge_tags`）。

use kb_scene::{
    board::{EdgeDest, EdgeTag},
    draw::Rect,
};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Measure as _, Ui, font_of, id::Id as UiId};

use crate::{
    measure::Measure,
    pop_menu::{PopMenu, Row, column},
};

pub struct EdgeTags {
    measure: Measure,
    menu: PopMenu<EdgeDest, ()>,
    /// 本帧画出来的每枚去处签的屏幕矩形（供多条点击时锚定 PopMenu）。
    rects: Vec<Rect>,
}

impl Default for EdgeTags {
    fn default() -> Self {
        Self { measure: Measure::default(), menu: PopMenu::new("edge_tags_menu"), rects: Vec::new() }
    }
}

fn tag_id(i: usize) -> UiId {
    UiId::new("edge_tag").child(i)
}

/// 一条去处的完整展示文案。
fn dest_text(d: &EdgeDest) -> String {
    match &d.map_name {
        Some(map) => format!("→ 另一张地图：{map} › {}", d.label),
        None => format!("→ {}", d.label),
    }
}

/// 一枚边缘去处签的显示文案：单条写完整路径，多条合并写首条并附条数。
fn tag_text(tag: &EdgeTag) -> String {
    let Some(first) = tag.dests.first() else { return String::new() };
    let base = dest_text(first);
    if tag.dests.len() > 1 {
        format!("{base} ({})", tag.dests.len())
    } else {
        base
    }
}

/// 按签靠在哪条边（0=左, 1=右, 2=上, 3=下）对齐到 `area` 内部，不超出视口。
fn place_tag(tag: &EdgeTag, w: f32, h: f32, area: Rect, margin: f32) -> Rect {
    let min_x = area[0] + margin;
    let max_x = (area[2] - margin - w).max(min_x);
    let min_y = area[1] + margin;
    let max_y = (area[3] - margin - h).max(min_y);
    let (x, y) = match tag.side {
        0 => (min_x, (tag.at[1] - h / 2.0).clamp(min_y, max_y)),
        1 => (max_x, (tag.at[1] - h / 2.0).clamp(min_y, max_y)),
        2 => ((tag.at[0] - w / 2.0).clamp(min_x, max_x), min_y),
        _ => ((tag.at[0] - w / 2.0).clamp(min_x, max_x), max_y),
    };
    [x, y, x + w, y + h]
}

impl EdgeTags {
    pub fn close(&mut self) -> bool {
        self.menu.close()
    }

    /// 画全部边缘去处签及展开的多条去处菜单。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, tags: &[EdgeTag], area: Rect, d: f32) {
        self.rects.clear();
        let s = theme.ui_style("edge_tag", &[]);
        let max_w = s.size[0] * d;
        let h = s.size[1] * d;
        let pad = s.padding * d;
        let margin = theme.edge.edge_margin * d;
        let font = font_of(&s.title, &theme.global.font);
        for (i, tag) in tags.iter().enumerate() {
            let text = tag_text(tag);
            let tw = (self.measure.width(&text, font, s.title.size, s.title.weight, s.title.tracking) * d).ceil();
            let w = (tw + pad * 2.0).min(max_w);
            let rect = place_tag(tag, w, h, area, margin);
            ui.button_as(tag_id(i), rect, None, &text, "edge_tag", Flags::default());
            ui.claim(rect);
            self.rects.push(rect);
        }
        self.menu.frame(ui, theme, d, area);
    }

    /// 处理点击：单条签直接返回目标；多条签展开 `PopMenu`；点菜单项返回所选目标。
    pub fn handle(&mut self, events: &[Event], tags: &[EdgeTag]) -> Option<EdgeDest> {
        if let Some((dest, ())) = self.menu.handle(events) {
            return Some(dest);
        }
        for e in events {
            let Event::Clicked(id) = *e else { continue };
            if let Some(i) = (0..tags.len()).find(|&k| id == tag_id(k)) {
                let tag = &tags[i];
                if tag.dests.len() == 1 {
                    self.menu.close();
                    return tag.dests.first().cloned();
                }
                if tag.dests.len() > 1 {
                    let at = self.rects.get(i).copied().unwrap_or([tag.at[0], tag.at[1], tag.at[0], tag.at[1]]);
                    let rows = tag
                        .dests
                        .iter()
                        .map(|d| Row {
                            act: d.clone(),
                            icon: Some(if d.is_frame { Icon::Frame } else { Icon::Doc }),
                            label: dest_text(d),
                            selected: false,
                        })
                        .collect();
                    self.menu.open(at, column(rows), None, ());
                    return None;
                }
            }
        }
        None
    }
}
