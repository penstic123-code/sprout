//! 「移到…」弹层右边那一片：小文件夹一块一块从左到右、从上到下铺开，放不下就滚动。第一块可以不是文件夹（"放在这里"）。
//! 只管摆和画，每块登记一次点击；铺哪些、点了算什么在 mover.rs。尺寸和样子全在主题 `[ui.recall_mover*]`。

use kb_scene::draw::{Align, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Cursor, Flags, Icon, Ui, geom};

use crate::{
    measure::Measure,
    paint::{self, sheet, text},
};

pub enum Face<'a> {
    /// 内嵌的一格：图标 + 字（搬进打开着的这一层本身）。
    Here(Icon),
    /// 一个卡包：它的区域色名。
    Deck(&'a str),
}

pub struct Tile<'a> {
    pub name: &'a str,
    pub face: Face<'a>,
    /// 现在就在这儿：右上打勾。
    pub current: bool,
}

pub fn id(n: usize) -> kb_ui::Id {
    kb_ui::Id::new("recall_mover_tile").child(n)
}

/// 一块多大、块之间（也是四周）空多少、一行最多几块（物理像素）。
fn cell(theme: &Theme, d: f32) -> ([f32; 2], f32, usize) {
    let s = theme.ui_style("recall_mover_tile", &[]);
    (s.size.map(|v| v * d), s.padding * d, (s.band as usize).max(1))
}

/// count 块摆开想要多大（弹层按它定大小）。
pub fn natural(theme: &Theme, d: f32, count: usize) -> [f32; 2] {
    let ([w, h], gap, most) = cell(theme, d);
    let cols = count.clamp(1, most);
    let rows = count.div_ceil(cols).max(1);
    [cols as f32 * (w + gap) + gap, rows as f32 * (h + gap) + gap]
}

/// 在 view 里铺开 tiles；reveal：这一帧把打勾的那一块滚到看得见（刚打开时）。
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, theme: &Theme, m: &mut Measure, d: f32, view: Rect, scroll: kb_ui::Id, tiles: &[Tile], reveal: bool) {
    let ([w, h], gap, _) = cell(theme, d);
    let cols = (((view[2] - view[0] - gap) / (w + gap)) as usize).max(1);
    let content = tiles.len().div_ceil(cols) as f32 * (h + gap) + gap;
    if reveal && let Some(i) = tiles.iter().position(|t| t.current) {
        let top = (i / cols) as f32 * (h + gap);
        ui.scroll_into(scroll, top, top + h + 2.0 * gap, view[3] - view[1]);
    }
    ui.scroll(scroll, view, content, |ui, top| {
        for (i, tile) in tiles.iter().enumerate() {
            let x = view[0] + gap + (i % cols) as f32 * (w + gap);
            let y = view[1] + gap + (i / cols) as f32 * (h + gap) - top;
            let r = [x, y, x + w, y + h];
            // 弹出层的点击不受滚动框裁剪：滚出去的部分自己裁掉。
            let seen = geom::intersect(r, view);
            if seen[2] <= seen[0] || seen[3] <= seen[1] {
                continue;
            }
            let hot = ui.hit(id(i), seen, "recall_mover_tile", Flags::default(), Cursor::Hand);
            let r = paint::raised(r, &hot, d);
            match tile.face {
                Face::Here(icon) => here(ui, theme, r, icon, tile.name, d),
                Face::Deck(color) => folder(ui, theme, m, r, color, tile.name, &hot, d),
            }
            if tile.current {
                mark(ui, theme, r, d);
            }
        }
    });
}

/// 小文件夹：后片卡包色带页签，前片一张白纸写名字。
#[allow(clippy::too_many_arguments)]
fn folder(ui: &mut Ui, theme: &Theme, m: &mut Measure, r: Rect, color: &str, name: &str, hot: &kb_theme::NodeStyle, d: f32) {
    let back = paint::style(theme, &["recall_mover_back"], Some(color));
    let front = paint::lifted(paint::style(theme, &["recall_mover_front"], None), hot);
    let [tw, th] = back.size.map(|v| v * d);
    let radius = back.radius * d;
    let mut out = Vec::new();
    let tab = [r[0], r[1], r[0] + tw, r[1] + th + radius * 2.0];
    out.push(Prim::Fill { rect: tab, radius, corner: kb_scene::sheet::corner(back.corner, radius, tab, 0.0), color: back.fill.0 });
    sheet(&mut out, [r[0], r[1] + th, r[2], r[3]], &back, d);
    let face = [r[0], r[1] + back.band * d, r[2], r[3]];
    sheet(&mut out, face, &front, d);
    let pad = front.padding * d;
    let avail = face[2] - face[0] - pad * 2.0;
    let t = &front.title;
    let lines = ((paint::width(m, theme, name, t) * d / avail).ceil() as usize).clamp(1, (t.max_lines as usize).max(1));
    let y = (face[1] + face[3] - lines as f32 * t.line(d)) / 2.0;
    text(&mut out, theme, [face[0] + pad, y], avail, name, t, d, Align::Center);
    ui.prims(out);
}

fn here(ui: &mut Ui, theme: &Theme, r: Rect, icon: Icon, name: &str, d: f32) {
    let s = paint::style(theme, &["recall_mover_here"], None);
    let side = ui.size("icon")[0];
    let (gap, line) = (s.padding * d, s.title.line(d));
    let top = (r[1] + r[3] - side - gap - line) / 2.0;
    let mut out = Vec::new();
    sheet(&mut out, r, &s, d);
    text(&mut out, theme, [r[0], top + side + gap], r[2] - r[0], name, &s.title, d, Align::Center);
    ui.prims(out);
    let x = (r[0] + r[2] - side) / 2.0;
    ui.icon([x, top, x + side, top + side], icon, "recall_mover_here");
}

fn mark(ui: &mut Ui, theme: &Theme, r: Rect, d: f32) {
    let s = paint::style(theme, &["recall_mover_mark"], None);
    let [w, h] = s.size.map(|v| v * d);
    let pad = s.padding * d;
    let at = [r[2] - pad - w, r[1] + pad, r[2] - pad, r[1] + pad + h];
    let mut out = Vec::new();
    sheet(&mut out, at, &s, d);
    ui.prims(out);
    let side = s.band * d;
    let [x, y] = [(at[0] + at[2] - side) / 2.0, (at[1] + at[3] - side) / 2.0];
    ui.icon([x, y, x + side, y + side], Icon::Check, "recall_mover_mark");
}
