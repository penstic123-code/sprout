//! 白板底部工具条的离屏截图（`kb-app <库> --shots toolbar <目录>`，design/ink.md「工具条」）：
//! 只有条（选取是当前工具、上方小签和"区域名 · n 张"）、选中了卡（"框"可点）、"⋯"菜单开着、
//! 画笔小纸（没选颜色、选了颜色 + 调过粗细透明度、调色板展开、有收藏各一张）、橡皮擦小纸、贴纸小纸；两种窗口大小。
//! 白板对着演示库第一个有子项的框（那行字才有区域），条摆在聊天面板展开时白板露出来的那块里（面板本身不画）。

use kb_scene::{DrawList, ui::InkTool};
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    layers,
    pen::Pen,
    shots::{Env, SIZES, Shooter, plain},
    sketch::Sketcher,
    toolbar::{In, Toolbar},
};

/// 一张图：名字、当前工具、画笔、颜色、画笔设置、开着的小纸、调色板展开、"⋯"菜单开着、有选中。
struct Case<'a> {
    name: &'a str,
    tool: InkTool,
    brush: &'a str,
    color: Option<&'a str>,
    pen: toml::Table,
    open: bool,
    expand: bool,
    more: bool,
    selected: bool,
}

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut sh = Shooter::new(&c.snap, c.dir);
    let snap = &c.snap;
    let has_kids = |id| snap.instances.iter().any(|i| i.parent == Some(id));
    let frame = snap.instances.iter().find(|i| i.parent.is_none() && has_kids(i.id)).map(|i| i.pos);
    let toml = |t: &str| t.parse::<toml::Table>().expect("截图用的画笔设置");
    let case = |name, tool, brush, color, pen: &str, open, expand, more, selected| Case { name, tool, brush, color, pen: toml(pen), open, expand, more, selected };
    let tuned = "[pen]\nsize = { highlighter = 1.8 }\nopacity = { highlighter = 0.6 }\nrecent = [\"#3a6ea5\", \"#c2185b\"]";
    let favs = "[pen]\nfavorites = [{ brush = \"pen\", color = \"coral\", size = 1.6, opacity = 1.0 }, { brush = \"marker\", size = 1.0, opacity = 1.0 }, { brush = \"highlighter\", color = \"sun\", size = 1.4, opacity = 0.7 }]";
    let cases = [
        case("bar", InkTool::Select, "pen", None, "", false, false, false, false),
        case("selected", InkTool::Select, "pen", None, "", false, false, false, true),
        case("more", InkTool::Eraser, "pen", None, "", false, false, true, false),
        case("brush", InkTool::Brush, "marker", None, "", true, false, false, false),
        case("brush-color", InkTool::Brush, "highlighter", Some("coral"), tuned, true, false, false, false),
        case("palette", InkTool::Brush, "pen", Some("#3a6ea5"), tuned, true, true, false, false),
        case("favorites", InkTool::Brush, "pen", Some("coral"), favs, true, false, false, false),
        case("eraser", InkTool::Eraser, "pen", None, "[pen]\neraser = 24", true, false, false, false),
        case("deco", InkTool::Deco, "pen", None, "", true, false, false, false),
    ];
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let mut view = sh.view(size, 0.8);
        let (win, d) = ([size.0 as f32, size.1 as f32], size.2 as f32);
        let area = layers::board_area(&theme, false, win, d);
        if let Some(p) = frame {
            // 框的中心对准白板露出来那块的中心。
            view.center_on(p);
            view.pan[0] += area[0] as f64 / 2.0;
        }
        let mut stage = Shooter::stage(view);
        let base = stage.draw(snap, &theme, &plain(None), None, 0.0).list;
        let mid = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
        let region = stage.board.index().region_at(mid);
        let far = stage.board.lod() != kb_theme::Lod::Card;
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
            if c.more {
                bar.show_more();
            }
            let note = bar.note(snap, region);
            let a = In { theme: &theme, area, d, sk: &sk, selected: c.selected, far, note: note.as_deref() };
            shoot(&mut sh, &theme, size, &format!("{tag}-{}", c.name), &base, &mut bar, &a);
        }
    }
}

fn shoot(sh: &mut Shooter, theme: &Theme, size: (u32, u32, f64), name: &str, base: &DrawList, bar: &mut Toolbar, a: &In) {
    let input = Input::default();
    let mut st = kb_ui::UiState::default();
    let mut ui = Ui::new(theme, &mut st, &input, size.2 as f32, 0.0);
    bar.frame(&mut ui, a);
    let mut list = DrawList { background: base.background.clone(), items: base.items.clone() };
    list.items.extend(ui.finish().list.items);
    sh.save(name, &list, [size.0, size.1]);
}
