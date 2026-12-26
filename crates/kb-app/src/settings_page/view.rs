//! 设置页的画法：按小节表（mod.rs `sections`）和摆好的矩形（place.rs）一块块画。只画、不认事件（事件在 mod.rs `handle`）。
//! 四种控件：样张块（kb-ui `tile`：字体块用自己的字写示范、小桌面用那一套桌面自己的颜色）、
//! 分段（`segmented`）、拨钮（`toggle`，每日整理）、"名字 …… 值"（值是 `menu` 的小纸条；AI 连接是带状态点的分段，缺什么补什么的那一行是一颗钮或密钥输入框）。

use kb_scene::draw::{Color, Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Ui};

use crate::overlays::PageIn;
use super::{Block, Ctl, Export, Section, conn::{self, CONNS, Fix}, id, library::Library, place::{Placed, Places}};
use crate::{ai, me_data::{MeData, thousands}, settings::Look};

/// 画整页；返回密钥输入框的位置（开着时）。
#[allow(clippy::too_many_arguments)]
pub fn draw(ui: &mut Ui, p: &PageIn, look: &Look, secs: &[Section], places: &Places, desks: &[[Color; 3]], key_open: bool, export: &Export, lib: &mut Library, stats: Option<&MeData>, m: &mut crate::measure::Measure) -> Option<Rect> {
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
                    key = row(ui, p, look, *ctl, name, *r, key_open, export, lib, stats, m).or(key);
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
        _ => {}
    }
}

/// 一行右边的控件（右对齐，宽取 `[ui.settings_row]` size[0]）；缺的是密钥且输入框开着时返回输入框的位置。
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut Ui, p: &PageIn, look: &Look, ctl: Ctl, name: &str, r: Rect, key_open: bool, export: &Export, lib: &mut Library, stats: Option<&MeData>, m: &mut crate::measure::Measure) -> Option<Rect> {
    let d = p.dpr;
    let rs = p.theme.ui_style("settings_row", &[]);
    let (w, gap) = (rs.size[0] * d, rs.padding * d);
    let h = ui.size("button")[1];
    let y = (r[1] + r[3] - h) / 2.0;
    let ctl_rect = [r[2] - w, y, r[2], y + h];
    let (ai, area) = (p.ai, p.area);
    let menu = |ui: &mut Ui, at: Rect, shown: Vec<String>, current: Option<usize>| {
        let names: Vec<&str> = shown.iter().map(String::as_str).collect();
        ui.menu(id(ctl.name()), at, area, &names, current, names.is_empty());
    };
    // 模型菜单（聊天、整理用两行）排在强度分段的左边，两行的菜单上下对齐；强度分段右缘对齐别的控件。
    let model_rect = [ctl_rect[0] - ui.size("settings_effort")[0] - gap, y, ctl_rect[2] - ui.size("settings_effort")[0] - gap, y + h];
    // 一条分段：宽取部件 size[0]，右对齐；每档悬停出名字（tags[i]）。
    let segment = |ui: &mut Ui, m: &mut crate::measure::Measure, part: &str, at: Rect, key: &str, labels: &[&str], current: usize, dots: &[&str], tags: &[&str]| {
        let rect = [at[2] - ui.size(part)[0], y, at[2], y + h];
        for (k, cell) in ui.segmented_dotted(id(key), rect, labels, current, dots).into_iter().enumerate() {
            let tag = tags.get(k).copied().unwrap_or("");
            ui.hover_tag(id(key).part("tag").child(k), cell, [(cell[0] + cell[2]) / 2.0, cell[1] - gap / 2.0], tag, "toolbar_tag", m);
        }
        rect
    };
    match ctl {
        Ctl::Size => {
            let sizes = &look.fonts.sizes;
            let labels: Vec<&str> = sizes.iter().map(|(l, _)| l.as_str()).collect();
            let current = sizes.iter().enumerate().min_by(|a, b| (a.1.1 - look.fonts.size).abs().total_cmp(&(b.1.1 - look.fonts.size).abs())).map_or(1, |(i, _)| i);
            ui.segmented(id(ctl.name()), ctl_rect, &labels, current);
        }
        Ctl::DragMode => {
            ui.segmented(id(ctl.name()), ctl_rect, &["平移", "框选"], usize::from(look.drag_marquee));
        }
        Ctl::QuickKey => {
            let choices = look.quick_options();
            let current = choices.iter().position(|[k, _]| *k == look.quick_hotkey);
            let shown = choices.into_iter().map(|[_, label]| label).collect();
            menu(ui, ctl_rect, shown, current);
        }
        Ctl::CloseTray => {
            let [tw, th] = ui.size("toggle");
            let ty = (r[1] + r[3] - th) / 2.0;
            ui.toggle(id(ctl.name()), [r[2] - tw, ty, r[2], ty + th], look.close_tray, false);
        }
        Ctl::Conn => {
            let states = CONNS.map(|b| conn::status(b, ai.conns.state(b)));
            let (tags, dots) = (states.map(|s| s.0), states.map(|s| s.1));
            let current = CONNS.iter().position(|b| *b == ai.conns.chosen).unwrap_or(0);
            segment(ui, m, "settings_conn", r, ctl.name(), &CONNS.map(conn::name), current, &dots, &tags);
        }
        Ctl::Chat | Ctl::RoutineModel => {
            let current = if ctl == Ctl::Chat { Some(&ai.model) } else { ai.routine.as_ref() };
            menu(ui, model_rect, ai.choices.iter().map(|c| ai.label(c).to_string()).collect(), ai.choices.iter().position(|c| Some(c) == current));
            // Gemini / DeepSeek 没有强度可选：不画这一条。
            if ctl == Ctl::Chat && !ai.efforts.is_empty() {
                let labels: Vec<&str> = ai.efforts.iter().map(|e| ai.effort_labels.get(e).map_or(e.as_str(), String::as_str)).collect();
                // 强度没选（Codex 用它自己的默认）时没有哪档是凸起的。
                let current = ai.efforts.iter().position(|e| *e == ai.effort).unwrap_or(usize::MAX);
                segment(ui, m, "settings_effort", r, "effort", &labels, current, &[], &[]);
            }
        }
        Ctl::Routine => {
            let [tw, th] = ui.size("toggle");
            let ty = (r[1] + r[3] - th) / 2.0;
            ui.toggle(id(ctl.name()), [r[2] - tw, ty, r[2], ty + th], !ai.organize.is_empty(), false);
        }
        Ctl::Organize => {
            let times = ai::organize_choices(&ai.times, &ai.organize);
            let shown = times.iter().map(|t| format!("每天 {t}")).collect();
            menu(ui, ctl_rect, shown, times.iter().position(|t| *t == ai.organize));
        }
        Ctl::Fix => return fix(ui, p, conn::fix(ai, key_open)?, r, [y, h]),
        Ctl::ExportWhat => export.what_row(ui, ctl_rect, ctl.name()),
        Ctl::ExportDir => export.dir_row(ui, p, r, ctl_rect),
        Ctl::ExportRun => export.run_row(ui, p, r),
        Ctl::Lib => lib.row(ui, p, r, ctl_rect, m),
        Ctl::LibBackup => lib.backup_row(ui, p, r, ctl_rect),
        Ctl::AiSpend | Ctl::NoteStats => {
            let text = stat_text(stats, ctl);
            let min_x = r[0] + ui.text_width("settings_label", name) + gap;
            let vw = ui.text_width("settings_value", &text);
            ui.label([(r[2] - vw).max(min_x), r[1], r[2], r[3]], &text, "settings_value");
        }
        _ => {}
    }
    None
}

fn stat_text(stats: Option<&MeData>, ctl: Ctl) -> String {
    match (stats, ctl) {
        (Some(s), Ctl::AiSpend) => format!("${:.2}（对话 {} 次 · 整理 {} 次）", s.month_cost(), s.tasks[0].requests, s.tasks[1].requests),
        (Some(s), Ctl::NoteStats) => format!("共 {} 张 · 本月 {} 张 · 连续 {} 天", thousands(s.total), s.month, s.streak),
        _ => "—".into(),
    }
}

/// 选中的连接缺的那一步：一颗钮（去安装 / 去登录），或密钥输入框（+ 存，已有密钥时还有不换了）；输入框返回它的位置。
fn fix(ui: &mut Ui, p: &PageIn, f: Fix, r: Rect, [y, h]: [f32; 2]) -> Option<Rect> {
    let d = p.dpr;
    let (gap, w) = (p.theme.ui_style("settings_row", &[]).padding * d, p.theme.ui_style("settings_row", &[]).size[0] * d);
    let btn = ui.size("icon_button");
    let by = (r[1] + r[3] - btn[1]) / 2.0;
    match f {
        Fix::Install | Fix::SignIn => {
            let bw = ui.size("button")[0];
            ui.button_as(id("fix"), [r[2] - bw, y, r[2], y + h], None, if f == Fix::Install { "去安装" } else { "去登录" }, "button", Flags::default());
        }
        Fix::Key => {
            let mut x = r[2];
            if p.ai.key_tail.is_some() {
                ui.icon_button(id("key-cancel"), [x - btn[0], by, x, by + btn[1]], Icon::Close, Flags::default());
                x -= btn[0] + gap / 2.0;
            }
            ui.icon_button(id("key-save"), [x - btn[0], by, x, by + btn[1]], Icon::Check, Flags::default());
            x -= btn[0] + gap / 2.0;
            let field = [x - w, y, x, y + h];
            ui.surface(id("key-frame"), field, "input");
            return Some(field);
        }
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

fn centered(cell: Rect, size: [f32; 2]) -> Rect {
    let (cx, cy) = ((cell[0] + cell[2]) / 2.0, (cell[1] + cell[3]) / 2.0);
    [cx - size[0] / 2.0, cy - size[1] / 2.0, cx + size[0] / 2.0, cy + size[1] / 2.0]
}
