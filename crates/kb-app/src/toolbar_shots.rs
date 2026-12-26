//! 白板底部工具条的离屏截图（`kb-app <库> --shots toolbar <目录>`，design/ink.md「工具条」）：
//! 只有条（选取是当前工具、收集盒角上待整理数、上方"区域名 · n 张"）、拿着卡片工具（钮垫底）、指针停在"卡片"钮上（名字签）、卡面菜单开着（当前是便签，钮上卡片垫便签黄）、
//! 托盘升起时（条坐在托盘上面，托盘本身不画）、"⋯"菜单开着、
//! 画笔小纸（没选颜色、选了颜色 + 调过粗细透明度、调色板展开、有收藏各一张）、橡皮擦小纸、贴纸小纸；两种窗口大小。
//! 白板对着演示库第一个有子项的框（那行字才有区域），条摆在聊天面板展开时白板露出来的那块里（面板本身不画）。

use kb_scene::{DrawList, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Input, Ui, geom};

use crate::{
    layers,
    pen::Pen,
    shots::{Env, SIZES, Shooter, plain},
    sketch::Sketcher,
    toolbar::{In, Toolbar},
};

/// 一张图：名字、当前工具、画笔、颜色、画笔设置、开着的小纸、调色板展开、"⋯"菜单开着、看什么（指着卡片钮、卡面菜单、托盘升起）。
struct Case<'a> {
    name: &'a str,
    tool: InkTool,
    brush: &'a str,
    color: Option<&'a str>,
    pen: toml::Table,
    open: bool,
    expand: bool,
    more: bool,
    look: Look,
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Plain,
    Hover,
    Cards,
    Tray,
    /// 自定义编辑态（默认摆法 / 换过的摆法）。
    Edit,
    EditCustom,
    /// 换过的摆法（没在编辑）。
    Custom,
    /// 正拖着白板卡：指针停在"收集盒"钮上高亮并出名字签。
    Drag,
}

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut sh = Shooter::new(&c.snap, c.dir);
    let snap = &c.snap;
    let has_kids = |id| snap.instances.iter().any(|i| i.parent == Some(id));
    let frame = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).map(|i| i.pos);
    let toml = |t: &str| t.parse::<toml::Table>().expect("截图用的画笔设置");
    let case = |name, tool, brush, color, pen: &str, open, expand, more, look| Case { name, tool, brush, color, pen: toml(pen), open, expand, more, look };
    let tuned = "[pen]\nsize = { highlighter = 1.8 }\nopacity = { highlighter = 0.6 }\nrecent = [\"#3a6ea5\", \"#c2185b\"]";
    let favs = "[pen]\nfavorites = [{ brush = \"pen\", color = \"coral\", size = 1.6, opacity = 1.0 }, { brush = \"marker\", size = 1.0, opacity = 1.0 }, { brush = \"highlighter\", color = \"sun\", size = 1.4, opacity = 0.7 }]";
    let cases = [
        case("bar", InkTool::Select, "pen", None, "", false, false, false, Look::Plain),
        case("hover", InkTool::Select, "pen", None, "", false, false, false, Look::Hover),
        case("cards", InkTool::Select, "pen", None, "", false, false, false, Look::Cards),
        case("armed", InkTool::Card, "pen", None, "", false, false, false, Look::Plain),
        case("tray", InkTool::Select, "pen", None, "", false, false, false, Look::Tray),
        case("edit", InkTool::Select, "pen", None, "", false, false, false, Look::Edit),
        case("edit-custom", InkTool::Select, "pen", None, "", false, false, false, Look::EditCustom),
        case("custom", InkTool::Lasso, "pen", None, "", false, false, false, Look::Custom),
        case("drag", InkTool::Select, "pen", None, "", false, false, false, Look::Drag),
        case("more", InkTool::Eraser, "pen", None, "", false, false, true, Look::Plain),
        case("brush", InkTool::Brush, "marker", None, "", true, false, false, Look::Plain),
        case("brush-color", InkTool::Brush, "highlighter", Some("coral"), tuned, true, false, false, Look::Plain),
        case("palette", InkTool::Brush, "pen", Some("#3a6ea5"), tuned, true, true, false, Look::Plain),
        case("favorites", InkTool::Brush, "pen", Some("coral"), favs, true, false, false, Look::Plain),
        case("eraser", InkTool::Eraser, "pen", None, "[pen]\neraser = 24", true, false, false, Look::Plain),
        case("deco", InkTool::Deco, "pen", None, "", true, false, false, Look::Plain),
        case("deco-color", InkTool::Deco, "pen", Some("sky"), "", true, false, false, Look::Plain),
    ];
    // 最小窗口也走一遍，聊天栏拖到最宽（白板露出来的那块最窄）。
    for size in SIZES.into_iter().chain([crate::shots::NARROW]) {
        let tag = crate::shots::tag(size);
        let mut view = sh.view(size, 0.8);
        let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
        let side = if size == crate::shots::NARROW { Some(layers::chat_max(&theme, win[0] / d)) } else { Some(layers::chat_open(&theme)) };
        let area = layers::board_area(&theme, side, win, d);
        if let Some(p) = frame {
            // 框的中心对准白板露出来那块的中心。
            view.center_on(p);
            view.pan[0] += area[0] as f64 / 2.0;
        }
        let mut stage = Shooter::stage(view);
        let base = stage.draw(snap, &theme, &plain(None), 0.0).list;
        for c in &cases {
            let mut sk = Sketcher::default();
            (sk.tool, sk.brush, sk.color, sk.pen) = (c.tool, c.brush.into(), c.color.map(String::from), Pen::read(&c.pen));
            if c.name == "favorites" {
                sk.pen.set_size("pen", 1.6);
            }
            let mut bar = Toolbar::default();
            if c.open {
                bar.open(c.tool);
            }
            if c.expand {
                bar.expand(&theme, &sk);
            }
            let custom = ["lasso".to_string(), "brush".into(), "eraser".into(), "card".into(), "undo".into()];
            if matches!(c.look, Look::EditCustom | Look::Custom) {
                bar.set_layout(Some(&custom));
            }
            if matches!(c.look, Look::Edit | Look::EditCustom) {
                bar.show_edit();
            }
            if c.more {
                bar.show_more();
            }
            let a = In { theme: &theme, area, d, sk: &sk, rise: f32::from(c.look == Look::Tray), dragging: c.look == Look::Drag };
            shoot(&mut sh, &theme, size, &format!("{tag}-{}", c.name), &base, &mut bar, &a, c.look);
        }
    }
}

/// 走三帧再存最后一帧：第一帧摆出条（命中表里才有它、才有"卡片"钮的位置），第二帧指针停上钮开始计时，第三帧过了悬停签的等待。
#[allow(clippy::too_many_arguments)]
fn shoot(sh: &mut Shooter, theme: &Theme, size: (u32, u32, f64), name: &str, base: &DrawList, bar: &mut Toolbar, a: &In, look: Look) {
    let mut st = kb_ui::UiState::default();
    let mut input = Input::default();
    let mut last = None;
    for (k, now) in [0.0, 0.0, 1.0].into_iter().enumerate() {
        if k == 1 {
            match look {
                Look::Hover => input.pointer = Some(geom::centre(bar.card_at())),
                Look::Drag => input.pointer = Some(geom::centre(bar.inbox_at())),
                Look::Cards => bar.show_cards(theme, Some("sticky")),
                _ => {}
            }
        }
        let mut ui = Ui::new(theme, &mut st, &input, size.2 as f32, now);
        bar.frame(&mut ui, a);
        last = Some(ui.finish());
    }
    let mut list = DrawList { background: base.background.clone(), items: base.items.clone() };
    list.items.extend(last.expect("走过三帧").list.items);
    sh.save(name, &list, [size.0, size.1]);
}
