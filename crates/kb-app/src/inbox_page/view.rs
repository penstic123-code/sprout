//! 收集盒页的几块静态画法：时间线节点名、抽屉 / 小格的面、昨晚整理一行。只管画，不管状态和点击（点击在 mod.rs 的 `handle`）。

use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_domain::Id;
use kb_ui::{Flags, Icon, Ui};

use super::{Drawer, id, place};
use crate::{measure::Measure, overlays::PageIn, paint};
use super::data::Last;

/// 时间线上的一个时段头：圆点在线上（有今天新卡的是黄点，其余开着墨色深、折着浅）；时段名 + 张数 + 箭头，整行指着垫浅底、点一下折起 / 展开。
pub(super) fn draw_node(ui: &mut Ui, theme: &Theme, m: &mut Measure, d: f32, np: &place::NodePlace, dr: &Drawer, open: bool) {
    let st = paint::style(theme, &["inbox_line"], None);
    let dot_color = if dr.fresh {
        paint::style(theme, &["inbox_dot"], None).fill.0
    } else {
        paint::style(theme, if open { &["inbox_node", "inbox_node_selected"] } else { &["inbox_node"] }, None).fill.0
    };
    ui.prims([Prim::Fill { rect: np.dot, radius: (np.dot[2] - np.dot[0]) / 2.0, corner: 1.0, color: dot_color }]);
    // 右边有"都照建议放好"时整行让出它那一截。先摆钮、后画字：悬停的浅底垫在字下面。
    let pad = st.padding * d;
    let end = if np.all == [0.0; 4] { np.title[2] } else { np.all[0] - pad };
    ui.button_as(id("node").child(np.drawer), [np.title[0], np.title[1], end, np.title[3]], None, "", "hit_row", Flags::default());
    let y = |t: &kb_theme::TextStyle| paint::mid_y(np.title, t, d);
    let side = st.lift * d;
    let mut out = Vec::new();
    let mut x = np.title[0] + pad;
    let room = (end - x - side - pad).max(0.0);
    x += paint::text_line(&mut out, theme, m, [x, y(&st.title)], room, &dr.name, &st.title, d) + pad;
    let count = format!("{} 张", dr.entries.len());
    let room = (end - x - side - pad).max(0.0);
    if room > 0.0 {
        x += paint::text_line(&mut out, theme, m, [x, y(&st.minor)], room, &count, &st.minor, d) + pad;
    }
    let cy = (np.title[1] + np.title[3]) / 2.0;
    let chev = [x, cy - side / 2.0, x + side, cy + side / 2.0];
    ui.prims(out);
    ui.icon(chev, if open { Icon::ChevronUp } else { Icon::ChevronDown }, "inbox_undo");
}

/// 小格的宽：名字量出来加两边内边距，最窄 `[ui.inbox_box]` size[0]（内容定宽，不裁名字）。
pub(super) fn box_width(m: &mut Measure, theme: &Theme, name: &str, d: f32) -> f32 {
    let b = paint::style(theme, &["inbox_box"], None);
    b.size[0].max(paint::width(m, theme, name, &b.title) + 2.0 * b.padding) * d
}

/// 一格抽屉面（节点里的周小格、主题视图的主题格同一副）：一张小纸、只写名字（周的日期范围 / 主题名），有今天记的角上一颗黄点。开着 / 指着由 face 带来的浮起和字色表达（平放的字浅，浮起的字深），不另画扣。
pub(super) fn draw_box(out: &mut Vec<Prim>, theme: &Theme, name: &str, fresh: bool, r: Rect, face: &kb_theme::NodeStyle, d: f32) {
    let r = paint::raised(r, face, d);
    paint::sheet(out, r, face, d);
    let t = &face.title;
    paint::text(out, theme, [r[0], paint::mid_y(r, t, d)], r[2] - r[0], name, t, d, Align::Center);
    if fresh {
        let dot = paint::style(theme, &["inbox_dot"], None);
        let [dw, dh] = dot.size.map(|v| v * d);
        let (cx, cy) = (r[2] - face.padding * d, r[1] + face.padding * d);
        out.push(Prim::Fill { rect: [cx - dw / 2.0, cy - dh / 2.0, cx + dw / 2.0, cy + dh / 2.0], radius: dw / 2.0, corner: 1.0, color: dot.fill.0 });
    }
}

/// 昨晚整理：一行"昨晚 HH:MM · 放好 n 张 · 每块区域几张（区域实色小签）"，点一下展开逐张（标题、区域签 + 名、撤回钮）。
pub(super) fn draw_last(ui: &mut Ui, theme: &Theme, m: &mut Measure, f: &PageIn, last: &Last, p: &place::Places, open: bool) {
    let d = f.dpr;
    let (st, tag) = (paint::style(theme, &["inbox_last"], None), paint::style(theme, &["inbox_tag"], None));
    let mut out = Vec::new();
    if open {
        out.push(Prim::Fill { rect: p.last_block, radius: st.radius * d, corner: st.corner, color: st.fill.0 });
    }
    ui.prims(std::mem::take(&mut out));
    ui.button_as(id("last"), p.last, None, "", "hit_row", Flags::default());
    let pad = st.padding * d;
    let my = |r: Rect, t: &kb_theme::TextStyle| paint::mid_y(r, t, d);
    // 哪天：今天整理的写"今天"，昨天的写"昨天"，再早写日期。
    let head = last.at.and_then(|t| crate::dates::local(t).map(|l| (t, l))).map_or_else(String::new, |(t, l)| {
        format!("{} {} · 放好 {} 张", crate::dates::day_label(t, f.unix), l.format("%H:%M"), last.placed.len())
    });
    let mut x = p.last[0] + pad;
    let y = my(p.last, &st.minor);
    paint::text(&mut out, theme, [x, y], p.last[2] - x, &head, &st.minor, d, Align::Start);
    x += (paint::width(m, theme, &head, &st.minor) * d) + pad;
    // 每块区域几张（按第一次出现的顺序）。
    let mut regions: Vec<(Id, &str, Option<&str>, usize)> = Vec::new();
    for pl in &last.placed {
        match regions.iter_mut().find(|r| r.0 == pl.region) {
            Some(r) => r.3 += 1,
            None => regions.push((pl.region, &pl.name, pl.tint.as_deref(), 1)),
        }
    }
    let [tw, th] = tag.size.map(|v| v * d);
    let gap = tag.padding * d;
    let chip = |out: &mut Vec<Prim>, tint: Option<&str>, x: f32, cy: f32| {
        let t = paint::style(theme, &["inbox_tag"], tint);
        out.push(Prim::Fill { rect: [x, cy - th / 2.0, x + tw, cy + th / 2.0], radius: th / 2.0, corner: 1.0, color: t.fill.0 });
    };
    let cy = (p.last[1] + p.last[3]) / 2.0;
    let side = paint::style(theme, &["inbox_undo"], None).size[0] * d;
    // 右端那枚展开钮之前放得下几块算几块（窄了不让签压到钮上）。
    let limit = p.last[2] - pad * 2.0 - side;
    for (_, name, tint, n) in &regions {
        let s = format!("{name} {n}");
        let w = tw + gap + paint::width(m, theme, &s, &st.minor) * d;
        if x + w > limit {
            break;
        }
        chip(&mut out, *tint, x, cy);
        paint::text(&mut out, theme, [x + tw + gap, y], w - tw - gap + d, &s, &st.minor, d, Align::Start);
        x += w + pad;
    }
    ui.prims(std::mem::take(&mut out));
    let chev = [p.last[2] - pad - side, cy - side / 2.0, p.last[2] - pad, cy + side / 2.0];
    ui.icon(chev, if open { Icon::ChevronUp } else { Icon::ChevronDown }, "inbox_undo");
    // 清单：每行标题、区域签 + 名、撤回钮；行和行之间一道细线。
    for (i, (pl, r)) in last.placed.iter().zip(&p.last_rows).enumerate() {
        out.push(Prim::Line { points: vec![[r[0], r[1]], [r[2], r[1]]], color: st.sep.color.0, width: st.sep.width * d });
        let undo = [r[2] - side, (r[1] + r[3] - side) / 2.0, r[2], (r[1] + r[3] + side) / 2.0];
        let nw = paint::width(m, theme, &pl.name, &st.minor) * d;
        let nx = undo[0] - pad - nw;
        chip(&mut out, pl.tint.as_deref(), nx - gap - tw, (r[1] + r[3]) / 2.0);
        paint::text(&mut out, theme, [nx, my(*r, &st.minor)], nw + d, &pl.name, &st.minor, d, Align::Start);
        paint::title(&mut out, theme, [r[0], my(*r, &st.title)], nx - gap - tw - pad - r[0], &pl.title, &st.title, d, Align::Start);
        ui.prims(std::mem::take(&mut out));
        ui.icon_button_as(id("undo").child(i), undo, Icon::Back, "inbox_undo", Flags::default());
    }
}
