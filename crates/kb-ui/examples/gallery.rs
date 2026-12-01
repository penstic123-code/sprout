//! 离屏示例：把所有控件的所有状态画成一张 PNG（shots/ui/），不开窗口。检查控件的样子用。
//! 每一格是一个独立的小界面：先静止一帧，再喂入"悬停 / 按下 / Tab 聚焦"之类的输入，等过渡走完，取最后一帧。
//! 用法：cargo run -p kb-ui --example gallery

use std::path::Path;

use kb_render::{Renderer, device, readback};
use kb_scene::DrawList;
use kb_scene::draw::Prim;
use kb_ui::{Flags, Icon, Id, Input, Key, Rect, Ui, UiState};

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Rest,
    Hover,
    Press,
    Focus,
    Selected,
    Disabled,
    /// 菜单点开、面板收起这类"点了一下之后"的样子。
    Clicked,
}

const LOOKS: [Look; 6] = [Look::Rest, Look::Hover, Look::Press, Look::Focus, Look::Selected, Look::Disabled];

type Draw = dyn Fn(&mut Ui, Rect, Flags);

struct Row {
    part: &'static str,
    /// 这一行画哪几种状态，其余留空。
    looks: &'static [Look],
    draw: Box<Draw>,
}

fn center(r: Rect) -> [f32; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

/// 一格的输入时间线：（秒, 输入）。过渡走完后的最后一帧才是要画的。
fn timeline(look: Look, at: [f32; 2]) -> Vec<(f64, Input)> {
    let rest = Input::default();
    let over = Input { pointer: Some(at), ..Input::default() };
    let steps = match look {
        Look::Hover => vec![over.clone()],
        Look::Press => vec![Input { down: true, pressed: true, ..over.clone() }, Input { down: true, ..over }],
        Look::Focus => vec![Input { keys: vec![Key::Tab], ..rest.clone() }, rest.clone()],
        Look::Clicked => vec![Input { down: true, pressed: true, ..over.clone() }, Input { released: true, ..over.clone() }, over],
        _ => vec![rest.clone()],
    };
    let mut out = vec![(0.0, rest)];
    out.extend(steps.into_iter().enumerate().map(|(i, s)| (1.0 + i as f64, s)));
    // 末尾再放两帧让过渡走完。
    let last = out.last().unwrap().1.clone();
    let held = Input { pressed: false, released: false, keys: vec![], ..last };
    let t = out.last().unwrap().0;
    out.extend([(t + 1.0, held.clone()), (t + 2.0, held)]);
    out
}

fn cell(theme: &kb_theme::Theme, dpr: f32, rect: Rect, look: Look, point: [f32; 2], draw: &Draw) -> Vec<Prim> {
    let mut st = UiState::default();
    let flags = Flags { selected: look == Look::Selected, disabled: look == Look::Disabled };
    let mut items = Vec::new();
    for (t, input) in timeline(look, point) {
        let mut ui = Ui::new(theme, &mut st, &input, dpr, t);
        draw(&mut ui, rect, flags);
        items = ui.finish().list.items;
    }
    items
}

fn rows() -> Vec<Row> {
    let id = Id::new("w");
    let row = |part, looks, draw: Box<Draw>| Row { part, looks, draw };
    vec![
        row("button", &LOOKS, Box::new(move |ui, r, f| ui.button(id, r, None, "按钮", f))),
        row("button", &LOOKS, Box::new(move |ui, r, f| ui.button(id, r, Some(Icon::Plus), "新建", f))),
        row("ink_button", &LOOKS, Box::new(move |ui, r, f| ui.button_as(id, r, None, "开始", "ink_button", f))),
        row("round_button", &LOOKS, Box::new(move |ui, r, f| ui.icon_button_as(id, r, Icon::Plus, "round_button", f))),
        row("square_button", &LOOKS, Box::new(move |ui, r, f| ui.icon_button_as(id, r, Icon::Search, "square_button", f))),
        row("icon_button", &LOOKS, Box::new(move |ui, r, f| ui.icon_button(id, r, Icon::Settings, f))),
        row("chip", &LOOKS, Box::new(move |ui, r, f| ui.button_as(id, r, None, "读书", "chip", f))),
        row("segmented", &[Look::Rest, Look::Hover, Look::Press, Look::Focus], Box::new(move |ui, r, _| ui.segmented(id, r, &["四象限", "本周"], 0))),
        row("toggle", &LOOKS, Box::new(move |ui, r, f| ui.toggle(id, r, f.selected, f.disabled))),
        row("check", &LOOKS, Box::new(move |ui, r, f| ui.check(id, r, f.selected, f.disabled))),
        row("button", &[Look::Rest, Look::Hover, Look::Clicked, Look::Disabled], Box::new(move |ui, r, f| ui.menu(id, r, [0.0, 0.0, 4000.0, 4000.0], &["最近", "最早", "标题"], Some(0), f.disabled))),
    ]
}

fn main() {
    let theme = kb_theme::load(&[]).expect("默认主题有错");
    let (dev, queue) = device::headless();
    let mut renderer = Renderer::new(&dev);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shots/ui");
    std::fs::create_dir_all(&dir).unwrap();

    for (name, dpr) in [("gallery", 1.0_f32), ("gallery@1.5x", 1.5)] {
        let s = |v: f32| v * dpr;
        let sizes = |part: &str| theme.ui.parts[part].size.unwrap().map(|v| v * dpr);
        let (margin, col_w, row_h) = (s(32.0), s(200.0), s(64.0));
        let rows = rows();
        let mut items: Vec<Prim> = Vec::new();

        for (ri, row) in rows.iter().enumerate() {
            // 宽由调用方按内容给的部件（主题里宽写 0）：分段、片给一个示例宽。
            let [w, h] = match (row.part, sizes(row.part)) {
                ("segmented", [_, h]) => [s(150.0), h],
                (_, [w, h]) if w == 0.0 => [s(64.0), h],
                (_, size) => size,
            };
            // 菜单弹出时要往下伸，给它的触发器宽一点。
            let w = if ri == rows.len() - 1 { s(140.0) } else { w };
            for (ci, look) in LOOKS.iter().enumerate() {
                let want = if row.looks.contains(look) { Some(*look) } else if *look == Look::Press && row.looks.contains(&Look::Clicked) { Some(Look::Clicked) } else { None };
                let Some(look) = want else { continue };
                let (x, y) = (margin + ci as f32 * col_w, margin + ri as f32 * row_h + (row_h - h) / 2.0);
                let rect = [x, y, x + w, y + h];
                items.extend(cell(&theme, dpr, rect, look, center(rect), &*row.draw));
            }
        }

        // 列表（滚动过一点）在下面一排。
        let top = margin + rows.len() as f32 * row_h + s(130.0);
        let list_size = sizes("list");
        let list_rect = [margin, top, margin + list_size[0], top + list_size[1]];
        let wheel_at = center(list_rect);
        let list = |ui: &mut Ui, r: Rect, _: Flags| ui.list(Id::new("l"), r, 5000, Some(2), &|i| format!("第 {} 条", i + 1));
        let mut st = UiState::default();
        for t in 0..3 {
            let input = Input { pointer: Some(wheel_at), wheel: if t == 1 { s(95.0) } else { 0.0 }, ..Input::default() };
            let mut ui = Ui::new(&theme, &mut st, &input, dpr, t as f64);
            list(&mut ui, list_rect, Flags::default());
            if t == 2 {
                items.extend(ui.finish().list.items);
            } else {
                ui.finish();
            }
        }

        let (w, h) = (((margin * 2.0) + 6.0 * col_w) as u32, (top + list_size[1] + margin) as u32);
        let list = DrawList { background: theme.global.background.0, items };
        let tex = readback::target(&dev, w, h, wgpu::TextureFormat::Rgba8Unorm);
        renderer.render(&dev, &queue, &list, &tex.create_view(&Default::default()), [w, h]);
        let px = readback::read(&dev, &queue, &tex);
        readback::save_png(&dir.join(format!("{name}.png")), w, h, &px);
        println!("{name}.png {w}x{h}");
    }
}
