//! 浮窗的外壳：标题栏（左边白板名 / 切换器 / 卡片历史返回，右边按钮）、纸面、分隔线、右下角抓手、演示蒙层与点格底纹。
//! 按钮：关闭、放大（真全屏 / 还原，保持完全可编辑与按钮一致）、最小化（右边竖排小条，`draw_tray`）；
//! 卡片窗多「关联翻转」（以及有历史时的返回/定位、有对话来源时的回原对话），演示窗有内容时多「保留」。尺寸来自主题 `[ui.window]`。

use kb_scene::{
    Viewport,
    board::Frame,
    draw::{Prim, Rect},
    sheet,
    surface::{self, Ruler},
};
use kb_ui::{Cursor, Flags, Icon, Ui};

use super::{
    In,
    body_card::{CardBody, DrawnOverlay},
    place::Limits,
    win::{FloatWin, bar_id, win_id},
};
use crate::measure::Measure;

/// 这一帧标题栏和内容区的矩形（物理像素）。
pub(super) struct Bar {
    pub canvas: Rect,
    pub grip: Rect,
    /// 标题栏里能拖动窗口的那一段（按钮和切换器之外）。
    pub head: Rect,
    pub close: Rect,
    pub full: Rect,
    pub min: Rect,
    pub keep: Option<Rect>,
    /// 卡片窗：翻转看背面关联（左紧挨最小化）、有 AI 对话来源时的回原对话、浏览关联卡时的返回与在白板上看。
    pub flip: Option<Rect>,
    pub flipped: bool,
    pub chat: Option<Rect>,
    pub back: Option<Rect>,
    pub jump: Option<Rect>,
    /// 演示窗 / 读书白板的切换钮；别的窗没有，写纯标题字。
    pub switch: Option<Rect>,
    pub title_r: Rect,
    pub text: String,
}

impl Bar {
    /// 排标题栏：按钮从右往左（关闭、放大/还原、最小化、关联/保留、回原对话），左边是返回/定位或切换钮或标题字。
    pub fn layout(ui: &mut Ui, f: &In, w: &FloatWin, panel: Rect, lim: &Limits, text: String) -> Self {
        let rule = &f.theme.ui.window;
        let [x0, y0, x1, y1] = panel;
        let (pad, gap, head_h) = (lim.pad, lim.gap, lim.head_h);
        let icon_sz = ui.size("enter_btn");
        let btn_h = ui.size("button")[1];
        let btn_y = y0 + (head_h - icon_sz[1]) * 0.5;
        let at_r = |right: f32| [right - icon_sz[0], btn_y, right, btn_y + icon_sz[1]];
        let at_l = |left: f32| [left, btn_y, left + icon_sz[0], btn_y + icon_sz[1]];

        let close = at_r(x1 - pad * 0.5);
        let full = at_r(close[0] - gap);
        let min = at_r(full[0] - gap);
        let mut right_cur = min[0];

        let keep = w.demo_node(f.snap).map(|_| {
            let r = at_r(right_cur - gap);
            right_cur = r[0];
            r
        });
        let (flip, flipped, chat, back, jump) = if let Some(card) = w.card() {
            let fl = at_r(right_cur - gap);
            right_cur = fl[0];
            let ch = card.chat_session.map(|_| {
                let r = at_r(right_cur - gap);
                right_cur = r[0];
                r
            });
            let (bk, jp) = if !card.history.is_empty() {
                let b = at_l(x0 + pad * 0.5);
                let j = at_l(b[2] + gap);
                (Some(b), Some(j))
            } else {
                (None, None)
            };
            (Some(fl), card.flipped, ch, bk, jp)
        } else {
            (None, false, None, None, None)
        };

        let right_edge = right_cur - gap;
        let switch = w.picker_mode().map(|_| {
            let btn_w = (ui.text_width("button", &text) + ui.size("icon")[0] + pad * 2.0)
                .min((x1 - x0) * rule.title_max)
                .min((right_edge - x0 - pad * 0.5).max(icon_sz[0]));
            [x0 + pad * 0.5, y0 + (head_h - btn_h) * 0.5, x0 + pad * 0.5 + btn_w, y0 + (head_h + btn_h) * 0.5]
        });
        let left_start = jump.map_or(x0 + pad * 0.5, |r| r[2] + gap);
        let drag_left = switch.map_or(jump.map_or(x0, |r| r[2] + gap), |r| r[2] + gap);
        Self {
            canvas: [x0, y0 + head_h, x1, y1],
            grip: [x1 - lim.grip, y1 - lim.grip, x1, y1],
            head: [drag_left, y0, right_edge.max(drag_left), y0 + head_h],
            close,
            full,
            min,
            keep,
            flip,
            flipped,
            chat,
            back,
            jump,
            switch,
            title_r: [left_start, y0, right_edge.max(left_start), y0 + head_h],
            text,
        }
    }
}

/// 窗内容区里画什么。
pub(super) enum Inside<'a> {
    Empty,
    Board(Frame),
    /// 卡片图元（已在屏幕物理坐标下排好，连同卡片本体的交互叠层一起画）。
    Card(&'a mut Vec<Prim>, &'a mut CardBody, DrawnOverlay),
}

/// 画一个浮窗：蒙层、纸面、内容、分隔线、标题栏控件、抓手。`picker_on_me` = 选白板弹层正开在这个窗的切换钮下。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    ui: &mut Ui,
    f: &In,
    wid: u64,
    is_demo: bool,
    fullscreen: bool,
    moving: bool,
    resizing: bool,
    panning: bool,
    head_rect: Rect,
    bar: &Bar,
    panel: Rect,
    veil: f32,
    view: Option<Viewport>,
    inside: Inside,
    picker_on_me: bool,
    measure: &mut Measure,
) {
    let (d, rule) = (f.dpr, &f.theme.ui.window);
    // 蒙层只盖白板区，聊天栏照常可点（见 `FloatWindows::press_at`）。
    let full: Rect = f.area;
    let [x0, y0, x1, _] = panel;
    let canvas = bar.canvas;
    let paper = f.theme.ui_style("page_paper", &[]);
    let desk = f.theme.global.background.0;
    let ai_demo_look = f.theme.frame_looks.get("ai_demo");
    let round = sheet::radius(&paper, d, panel);
    let shape = sheet::corner(paper.corner, round, panel, f.theme.lod.corner * d);
    let tag_at = |r: Rect| [(r[0] + r[2]) * 0.5, y0 - rule.gap * d];
    let is_card = matches!(inside, Inside::Card(..));

    ui.layer(f.layer, |ui| {
        if resizing {
            ui.cursor_hold(Cursor::ResizeNwSe);
        } else if moving || panning {
            ui.cursor_hold(Cursor::Grabbing);
        }
        if !fullscreen {
            ui.cursor_over(bar.grip, Cursor::ResizeNwSe);
            ui.cursor_over(head_rect, Cursor::Grab);
        }
        if is_demo && veil > 0.0 {
            ui.prims([Prim::Fill { rect: full, radius: 0.0, corner: 1.0, color: rule.veil.alpha(veil) }]);
        }
        ui.surface(win_id(wid, "panel"), panel, "page_paper");

        // 内容区按纸圆角裁剪，底部两角与纸面贴齐。演示窗的画布底沿用 [frame.look.ai_demo] 的淡紫；卡片窗沿用纸底避免加载闪烁。
        let canvas_bg = if is_demo {
            ai_demo_look
                .and_then(|l| match l.fill {
                    kb_theme::ColorRef::Rgba(c) => Some(c.0),
                    kb_theme::ColorRef::Slot(_) => None,
                })
                .unwrap_or(desk)
        } else if is_card {
            paper.fill.0
        } else {
            desk
        };
        ui.prims([Prim::Clip { rect: panel, radius: round, corner: shape }, Prim::Fill { rect: canvas, radius: 0.0, corner: 1.0, color: canvas_bg }]);
        // 演示窗底纹：淡紫点格，跟着白板的平移缩放走。
        if is_demo && let Some(look) = ai_demo_look {
            let (unit, origin) = view.map_or((d, [0.0, 0.0]), |v| ((v.zoom * v.dpr) as f32, [v.pan[0] as f32, v.pan[1] as f32]));
            let mut dots = Vec::new();
            surface::paint(&mut dots, canvas, [0.0, 1.0], &look.surface, Ruler { unit, origin }, d, 1.0);
            ui.prims(dots);
        }
        let local = [0.0, 0.0, canvas[2] - canvas[0], canvas[3] - canvas[1]];
        let layered = |items: Vec<Prim>| {
            let mut prims = Vec::with_capacity(items.len() + 2);
            prims.push(Prim::Layer { clip: local, alpha: 1.0, transform: [1.0, 0.0, 0.0, 1.0, canvas[0], canvas[1]] });
            prims.extend(items);
            prims.push(Prim::Unlayer);
            prims
        };
        let card_overlay = match inside {
            Inside::Board(fr) => {
                ui.prims(layered(fr.list.items));
                None
            }
            Inside::Card(prims, card, ov) => {
                ui.prims([Prim::Clip { rect: canvas, radius: 0.0, corner: 1.0 }]);
                ui.prims(prims.drain(..));
                ui.prims([Prim::Unclip]);
                Some((card, ov))
            }
            Inside::Empty => None,
        };
        ui.prims([Prim::Unclip]);

        // 标题栏分隔线
        let sep_c = paper.stroke.color.0;
        ui.prims([Prim::Fill { rect: [x0, canvas[1] - d, x1, canvas[1]], radius: 0.0, corner: 1.0, color: sep_c }]);
        if let Some(br) = bar.back {
            ui.icon_button_as(win_id(wid, "back"), br, Icon::Back, "enter_btn", Flags::default());
            ui.hover_tag(win_id(wid, "back_tag"), br, tag_at(br), "返回", "toolbar_tag", measure);
        }
        if let Some(jr) = bar.jump {
            ui.icon_button_as(win_id(wid, "jump"), jr, Icon::Enter, "enter_btn", Flags::default());
            ui.hover_tag(win_id(wid, "jump_tag"), jr, tag_at(jr), "在白板上看", "toolbar_tag", measure);
        }
        if let Some(sw_r) = bar.switch {
            ui.drop_trigger(win_id(wid, "switch"), sw_r, &bar.text, picker_on_me, false);
        } else {
            ui.label(bar.title_r, &bar.text, "page_paper");
        }

        // 标题栏右侧按钮：回原对话 / 关联翻转 / 保留 / 最小化 / 放大还原 / 关闭
        if let Some(cr) = bar.chat {
            ui.icon_button_as(win_id(wid, "chat"), cr, Icon::Chat, "enter_btn", Flags::default());
            ui.hover_tag(win_id(wid, "chat_tag"), cr, tag_at(cr), f.theme.toolbar.tag("focus_chat"), "toolbar_tag", measure);
        }
        if let Some(fr) = bar.flip {
            ui.icon_button_as(win_id(wid, "flip"), fr, Icon::Link, "enter_btn", Flags { selected: bar.flipped, ..Flags::default() });
            ui.hover_tag(win_id(wid, "flip_tag"), fr, tag_at(fr), if bar.flipped { "回正面" } else { "关联" }, "toolbar_tag", measure);
        }
        if let Some(kr) = bar.keep {
            ui.icon_button_as(win_id(wid, "keep"), kr, Icon::Check, "enter_btn", Flags::default());
            ui.hover_tag(win_id(wid, "keep_tag"), kr, tag_at(kr), "保留", "toolbar_tag", measure);
        }
        ui.icon_button_as(win_id(wid, "min"), bar.min, Icon::Minimize, "enter_btn", Flags::default());
        ui.hover_tag(win_id(wid, "min_tag"), bar.min, tag_at(bar.min), "最小化", "toolbar_tag", measure);
        let (full_icon, full_tip) = if fullscreen { (Icon::Shrink, "还原") } else { (Icon::Expand, "放大") };
        ui.icon_button_as(win_id(wid, "full"), bar.full, full_icon, "enter_btn", Flags::default());
        ui.hover_tag(win_id(wid, "full_tag"), bar.full, tag_at(bar.full), full_tip, "toolbar_tag", measure);
        ui.icon_button_as(win_id(wid, "close"), bar.close, Icon::Close, "enter_btn", Flags::default());

        // 卡片交互叠层（滚动条、`[[` 补全菜单、底部画笔条、背面「添加连接」）摆在裁切外，防止弹层被窗口边截断。
        if let Some((card, ov)) = card_overlay {
            card.draw_overlay(ui, f, wid, canvas, ov, measure);
        }

        // 右下角缩放斜线抓手（全屏时隐藏）
        if !fullscreen {
            let gx = bar.grip[2] - rule.grip_inset * d;
            let gy = bar.grip[3] - rule.grip_inset * d;
            let (gl, gs, gw) = (rule.grip_long * d, rule.grip_short * d, rule.grip_width * d);
            let grip_c = f.theme.ui_style("scroll", &[]).fill.0;
            ui.prims([
                Prim::Line { points: vec![[gx - gl, gy], [gx, gy - gl]], color: grip_c, width: gw },
                Prim::Line { points: vec![[gx - gs, gy], [gx, gy - gs]], color: grip_c, width: gw },
            ]);
        }

        // 纸面自己登记（surface）；演示窗另把整窗压住，指针不落到纸外的白板。
        if is_demo {
            ui.claim(full);
        }
    });
}

/// 最小化小条：所有最小化的浮窗在可用区右边竖着叠成一列、垂直居中（不压白板底下的工具条），点一下恢复并置顶。`tray` 是 (窗 id, 标题)；返回各项的矩形。
pub(super) fn draw_tray(ui: &mut Ui, f: &In, lim: &Limits, tray: Vec<(u64, String)>) -> Vec<Rect> {
    if tray.is_empty() {
        return Vec::new();
    }
    let bar_style = f.theme.ui_style("window_bar", &[]);
    let bar_sz = ui.size("window_bar");
    let max_bw = f.theme.ui.window.tray_max_w * lim.d;
    let widths: Vec<f32> = tray.iter().map(|(_, t)| (ui.text_width("window_bar", t) + bar_style.padding * lim.d * 2.0).clamp(bar_sz[0] * 0.5, max_bw)).collect();
    let total_h = bar_sz[1] * tray.len() as f32 + lim.gap * (tray.len() - 1) as f32;
    let mut y = ((f.area[1] + f.area[3] - total_h) * 0.5).max(f.area[1] + lim.pad);
    let x1 = f.area[2] - lim.pad;
    let mut rects = Vec::new();
    ui.layer(f.layer, |ui| {
        for ((wid, title), bw) in tray.into_iter().zip(widths) {
            let r: Rect = [x1 - bw, y, x1, y + bar_sz[1]];
            ui.button_as(bar_id(wid), r, None, &title, "window_bar", Flags::default());
            rects.push(r);
            y += bar_sz[1] + lim.gap;
        }
    });
    rects
}
