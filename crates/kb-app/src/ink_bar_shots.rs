//! 手绘工具条弹出块的离屏截图（`kb-app <库> --shots ink <目录>`，design/editor.md「画笔种类和颜色」）：
//! 画笔块（没选颜色、选了颜色 + 调过粗细透明度、调色板展开、有收藏各一张）、橡皮擦块和贴纸块，两种窗口大小。

use kb_scene::ui::InkTool;
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    ink_bar::InkBar,
    pen::Pen,
    shots::{Env, SIZES, Shooter, plain},
    sketch::Sketcher,
};

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut sh = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let base = Shooter::stage(sh.view(size, 0.8)).draw(&c.snap, &theme, &plain(None), None, 0.0).list;
        let toml = |t: &str| t.parse::<toml::Table>().expect("截图用的画笔设置");
        let tuned = toml("[pen]
size = { highlighter = 1.8 }
opacity = { highlighter = 0.6 }
recent = [\"#3a6ea5\", \"#c2185b\"]");
        let favs = toml("[pen]
favorites = [{ brush = \"pen\", color = \"coral\", size = 1.6, opacity = 1.0 }, { brush = \"marker\", size = 1.0, opacity = 1.0 }, { brush = \"highlighter\", color = \"sun\", size = 1.4, opacity = 0.7 }]");
        let cases: [(&str, InkTool, &str, Option<&str>, &toml::Table, bool); 6] = [
            ("brush", InkTool::Brush, "marker", None, &toml(""), false),
            ("brush-color", InkTool::Brush, "highlighter", Some("coral"), &tuned, false),
            ("palette", InkTool::Brush, "pen", Some("#3a6ea5"), &tuned, true),
            ("favorites", InkTool::Brush, "pen", Some("coral"), &favs, false),
            ("eraser", InkTool::Eraser, "pen", None, &toml("[pen]
eraser = 24"), false),
            ("deco", InkTool::Deco, "pen", None, &toml(""), false),
        ];
        for (name, tool, brush, color, pen, expand) in cases {
            let mut sk = Sketcher::default();
            (sk.tool, sk.brush, sk.color, sk.pen) = (tool, brush.into(), color.map(String::from), Pen::read(pen));
            if name == "favorites" {
                sk.pen.set_size("pen", 1.6);
            }
            let mut bar = InkBar::default();
            bar.open(tool);
            if expand {
                bar.expand(&theme, &sk);
            }
            shoot(&mut sh, &theme, size, &format!("{tag}-{name}"), &base, &mut bar, &sk);
        }
    }
}

fn shoot(sh: &mut Shooter, theme: &Theme, size: (u32, u32, f64), name: &str, base: &kb_scene::DrawList, bar: &mut InkBar, sk: &Sketcher) {
    let dpr = size.2 as f32;
    let input = Input::default();
    let mut st = kb_ui::UiState::default();
    let mut ui = Ui::new(theme, &mut st, &input, dpr, 0.0);
    bar.frame(&mut ui, theme, 0.0, [size.0 as f32, size.1 as f32], dpr, sk);
    let mut list = kb_scene::DrawList { background: base.background.clone(), items: base.items.clone() };
    list.items.extend(ui.finish().list.items);
    sh.save(name, &list, [size.0, size.1]);
}
