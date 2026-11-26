//! 手绘工具条弹出块的离屏截图（`kb-app <库> --shots ink <目录>`，design/editor.md「画笔种类和颜色」）：
//! 画笔块（当前画笔 + 选了颜色、没选颜色各一张）和贴纸块，两种窗口大小。

use kb_scene::ui::InkTool;
use kb_theme::Theme;
use kb_ui::{Input, Ui};

use crate::{
    ink_bar::InkBar,
    shots::{Env, SIZES, Shooter, plain},
    sketch::Sketcher,
};

pub fn run(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut sh = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        let base = Shooter::stage(sh.view(size, 0.8)).draw(&c.snap, &theme, &plain(None), None, 0.0).list;
        for (name, tool, brush, color) in [("brush", InkTool::Brush, "marker", None), ("brush-color", InkTool::Brush, "highlighter", Some("clay")), ("deco", InkTool::Deco, "pen", None)] {
            let mut sk = Sketcher::default();
            (sk.tool, sk.brush, sk.color) = (tool, brush.into(), color.map(String::from));
            let mut bar = InkBar::default();
            bar.open(tool);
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
