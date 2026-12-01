//! 设置页的画法：按小节表（mod.rs `sections`）和摆好的矩形（place.rs）一块块画。只画、不认事件（事件在 mod.rs `handle`）。
//! 四种控件：样张块（kb-ui `tile`：字体块用自己的字写示范、小桌面用那一套桌面自己的颜色、画笔块用那支笔的配方画样条）、
//! 分段（`segmented`）、拨钮（`toggle`，每日整理）、"名字 …… 值"（值是 `menu` 的小纸条，密钥是一行字 + "更换"）。

use kb_scene::{
    draw::{Color, Prim, Rect},
    ink::paint,
    pencil,
};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use crate::overlays::PageIn;
use super::{BACKENDS, BRUSH_NAMES, Block, Ctl, Export, Section, id, place::{Placed, Places}};
use crate::{ai, settings::Look};

/// 画整页；返回密钥输入框的位置（开着时）。
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, p: &PageIn, look: &Look, secs: &[Section], places: &Places, desks: &[[Color; 3]], key_open: bool, export: &Export, m: &mut crate::measure::Measure) -> Option<Rect> {
    let seen = |r: Rect| r[3] > p.area[1] && r[1] < p.area[3];
    let mut key = None;
    if seen(places.back) {
        crate::page_head::back(ui, p.theme, id("back"), places.back, m);
    }
    if seen(places.title) {
        ui.label(places.title, "设置", "settings_title");
    }
    for (s, sp) in secs.iter().zip(&places.sections) {
        if let Some(l) = sp.line.filter(|l| seen([l[0], l[1] - 1.0, l[2], l[3] + 1.0])) {
            ui.divider(l);
        }
        if seen(sp.name) {
            ui.label(sp.name, s.name, "settings_name");
        }
        for (b, at) in s.blocks.iter().zip(&sp.blocks) {
            match (b, at) {
                (Block::Sub(t), Placed::One(r)) if seen(*r) => ui.label(*r, t, "settings_caption"),
                (Block::Tiles(ctl, _), Placed::Tiles(rects)) => {
                    for (k, r) in rects.iter().enumerate().filter(|(_, r)| seen(**r)) {
                        tile(ui, p, look, desks, *ctl, k, *r);
                    }
                }
                (Block::Row(name, ctl), Placed::One(r)) if seen(*r) => {
                    ui.label(*r, name, "settings_label");
                    key = row(ui, p, look, *ctl, *r, key_open, export).or(key);
                }
                _ => {}
            }
        }
    }
    key
}

/// 一块样张块：第 k 项。
fn tile(ui: &mut Ui, p: &PageIn, look: &Look, desks: &[[Color; 3]], ctl: Ctl, k: usize, r: Rect) {
    let theme = p.theme;
    let d = p.dpr;
    let tid = id(&format!("{}:{k}", ctl.name()));
    match ctl {
        Ctl::FontTitle | Ctl::FontBody => {
            let [family, name] = &look.fonts.choices[k];
            let (chosen, part, text) = if ctl == Ctl::FontTitle { (&look.fonts.title, "settings_font_title", "置身事内") } else { (&look.fonts.body, "settings_font_body", "想清楚再写") };
            // 没选（空）时亮第一项：它就是主题自己的字体。
            let on = chosen == family || (chosen.is_empty() && k == 0);
            let font = format!("'{family}', {}", theme.global.font);
            ui.tile(tid, r, "settings_tile", name, on, |ui, inner| ui.sample_text(inner, text, part, &font));
        }
        Ctl::Desk => {
            let [style, name] = &look.styles[k];
            let colors = desks.get(k).copied().unwrap_or_default();
            ui.tile(tid, r, "settings_tile", name, *style == look.style, |ui, inner| ui.prims(desk(theme, inner, d, colors)));
        }
        Ctl::Brush => {
            let brush = &theme.stroke.brushes[k];
            let size = theme.ui_style("settings_stroke", &[]).size.map(|v| v * d);
            let name = BRUSH_NAMES.iter().find(|(k, _)| k == brush).map_or(brush.as_str(), |(_, n)| n);
            ui.tile(tid, r, "settings_tile", name, *brush == look.pen.brush, |ui, inner| {
                ui.prims(stroke(theme, brush, &look.pen.color, centered(inner, size), d, k as u64));
            });
        }
        _ => {}
    }
}

/// 一行右边的控件（右对齐，宽取 `[ui.settings_row]` size[0]）；密钥那一行开着时返回输入框的位置。
fn row(ui: &mut Ui, p: &PageIn, look: &Look, ctl: Ctl, r: Rect, key_open: bool, export: &Export) -> Option<Rect> {
    let d = p.dpr;
    let rs = p.theme.ui_style("settings_row", &[]);
    let (w, gap) = (rs.size[0] * d, rs.padding * d);
    let h = ui.size("button")[1];
    let y = (r[1] + r[3] - h) / 2.0;
    let ctl_rect = [r[2] - w, y, r[2], y + h];
    let (ai, area) = (p.ai, p.area);
    let menu = |ui: &mut Ui, shown: Vec<String>, current: Option<usize>| {
        let names: Vec<&str> = shown.iter().map(String::as_str).collect();
        ui.menu(id(ctl.name()), ctl_rect, area, &names, current, names.is_empty());
    };
    match ctl {
        Ctl::Size => {
            let sizes = &look.fonts.sizes;
            let labels: Vec<&str> = sizes.iter().map(|(l, _)| l.as_str()).collect();
            let current = sizes.iter().enumerate().min_by(|a, b| (a.1.1 - look.fonts.size).abs().total_cmp(&(b.1.1 - look.fonts.size).abs())).map_or(1, |(i, _)| i);
            ui.segmented(id(ctl.name()), ctl_rect, &labels, current);
        }
        Ctl::Ink => {
            let colors = &p.theme.stroke.colors;
            let dot = ui.size("ink_dot");
            let dy = (r[1] + r[3] - dot[1]) / 2.0;
            for (k, name) in colors.iter().enumerate() {
                let x = r[2] - (colors.len() - k) as f32 * (dot[0] + gap / 2.0) + gap / 2.0;
                let c = ink_color(p.theme, name, &look.pen.brush);
                ui.swatch(id(&format!("ink:{name}")), [x, dy, x + dot[0], dy + dot[1]], c, Flags { selected: *name == look.pen.color, disabled: false });
            }
        }
        Ctl::Backend => menu(ui, BACKENDS.iter().map(|(l, _)| l.to_string()).collect(), BACKENDS.iter().position(|(_, b)| *b == ai.backend)),
        Ctl::Chat | Ctl::RoutineModel => {
            let current = if ctl == Ctl::Chat { &ai.model } else { &ai.routine };
            menu(ui, ai.choices.iter().map(|c| ai.label(c).to_string()).collect(), ai.choices.iter().position(|c| c == current));
        }
        Ctl::Routine => {
            let [tw, th] = ui.size("toggle");
            let ty = (r[1] + r[3] - th) / 2.0;
            ui.toggle(id(ctl.name()), [r[2] - tw, ty, r[2], ty + th], !ai.organize.is_empty(), false);
        }
        Ctl::Organize => {
            let times = ai::organize_choices(&ai.times, &ai.organize);
            let shown = times.iter().map(|t| format!("每天 {t}")).collect();
            menu(ui, shown, times.iter().position(|t| *t == ai.organize));
        }
        Ctl::Key => {
            let btn = ui.size("icon_button");
            let by = (r[1] + r[3] - btn[1]) / 2.0;
            if key_open || ai.key_tail.is_none() {
                // 输入框 + 存（+ 已有密钥时可以不换了）。
                let cancel = ai.key_tail.is_some();
                let mut x = r[2];
                if cancel {
                    ui.icon_button(id("key-cancel"), [x - btn[0], by, x, by + btn[1]], Icon::Close, Flags::default());
                    x -= btn[0] + gap / 2.0;
                }
                ui.icon_button(id("key-save"), [x - btn[0], by, x, by + btn[1]], Icon::Check, Flags::default());
                x -= btn[0] + gap / 2.0;
                let field = [x - w, y, x, y + h];
                ui.surface(id("key-frame"), field, "input");
                return Some(field);
            }
            let bw = ui.size("button")[0];
            ui.button_as(id("key-change"), [r[2] - bw, y, r[2], y + h], None, "更换", "button", Flags::default());
            ui.label([r[2] - bw - gap - w, r[1], r[2] - bw - gap, r[3]], "已存在本机", "settings_value");
        }
        Ctl::ExportWhat => export.what_row(ui, ctl_rect, ctl.name()),
        Ctl::ExportDir => export.dir_row(ui, p, r, ctl_rect),
        Ctl::ExportRun => export.run_row(ui, p, r),
        _ => {}
    }
    None
}

/// 小桌面：一块桌面色，上面一张白卡、一张便签（颜色是那一套桌面自己的，`desk_colors`）。块和卡的大小、圆角取 `[ui.settings_desk*]`。
fn desk(theme: &Theme, inner: Rect, d: f32, [desk, card, sticky]: [Color; 3]) -> Vec<Prim> {
    let (ds, cs, ss) = (theme.ui_style("settings_desk", &[]), theme.ui_style("settings_desk_card", &[]), theme.ui_style("settings_desk_sticky", &[]));
    let corner = theme.global.corner;
    let r = centered(inner, ds.size.map(|v| v * d));
    let (m, [cw, ch], [sw, sh]) = (cs.padding * d, cs.size.map(|v| v * d), ss.size.map(|v| v * d));
    let cy = (r[1] + r[3]) / 2.0;
    let c = [r[0] + m, cy - ch / 2.0, r[0] + m + cw, cy + ch / 2.0];
    let sx = c[2] + ss.padding * d;
    vec![
        Prim::Fill { rect: r, radius: ds.radius * d, corner, color: desk },
        Prim::Fill { rect: c, radius: cs.radius * d, corner, color: card },
        Prim::Fill { rect: [sx, cy - sh / 2.0, sx + sw, cy + sh / 2.0], radius: ss.radius * d, corner, color: sticky },
    ]
}

/// 一支笔的样条：用它自己的配方画，颜色取默认颜色（墨色 = 画笔自己的颜色），透明度乘配方的 alpha（同手绘工具条的小纸）。
fn stroke(theme: &Theme, brush: &str, color: &str, r: Rect, d: f32, seed: u64) -> Vec<Prim> {
    let mut out = Vec::new();
    if let Some(b) = theme.brush.get(brush) {
        let [cr, cg, cb, ca] = ink_color(theme, color, brush);
        pencil::sample(&mut out, r, b, [cr, cg, cb, ca * b.alpha], d, seed);
    }
    out
}

/// 笔迹同一条取色规则（paint::ink）：色板名取线色；墨色（不在色板里）用画笔自己的颜色。
fn ink_color(theme: &Theme, name: &str, brush: &str) -> Color {
    paint::ink(theme, Some(name), theme.brush.get(brush).map(|b| b.color).unwrap_or_default()).0
}

fn centered(cell: Rect, size: [f32; 2]) -> Rect {
    let (cx, cy) = ((cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0);
    [cx - size[0] / 2.0, cy - size[1] / 2.0, cx + size[0] / 2.0, cy + size[1] / 2.0]
}
