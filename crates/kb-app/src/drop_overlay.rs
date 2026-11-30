//! 拖文件进窗时的蒙层（ui-redesign.md「导入导出规矩」拖进来）：整窗盖一层桌面色，正中一块托盘，里面一圈虚线，
//! 竖排：收集盒图标的圆钮、"放进收集盒"、几个文件。只画；什么时候出、松手后去哪归 drop_in.rs。数全在主题 `[ui.import_*]`。

use kb_scene::{draw::{Align, Prim, Rect}, pencil::Pen};
use kb_theme::Theme;
use kb_ui::{Icon, Id, Ui};

use crate::{layers::DROP, paint};

/// 画一帧（DROP 层）：win 是窗口物理像素，files 是悬着几个文件。
pub fn frame(ui: &mut Ui, theme: &Theme, win: [f32; 2], d: f32, files: usize) {
    ui.layer(DROP, |ui| {
        ui.pop(Id::new("drop").part("pop"), Some(([0.0, 0.0, win[0], win[1]], "import_veil")), |ui| {
            let (tray, dash, orb, icon) = (theme.ui_style("import_tray", &[]), theme.ui_style("import_dash", &[]), theme.ui_style("import_orb", &[]), theme.ui_style("import_orb_icon", &[]));
            let (title, hint) = (theme.ui_style("import_title", &[]), theme.ui_style("import_hint", &[]));
            let [tw, th] = tray.size.map(|v| (v * d).min(win[0] - 2.0 * tray.padding * d).min(win[1] - 2.0 * tray.padding * d));
            let (cx, cy) = (win[0] / 2.0, win[1] / 2.0);
            let tray_r: Rect = [cx - tw / 2.0, cy - th / 2.0, cx + tw / 2.0, cy + th / 2.0];
            ui.surface(Id::new("drop").part("tray"), tray_r, "import_tray");
            let inset = tray.padding * d;
            let line = [tray_r[0] + inset, tray_r[1] + inset, tray_r[2] - inset, tray_r[3] - inset];
            // 边框只有 Pen::border 一个入口（虚线也是它，dash 是 [实, 空]）。
        let mut edge = Vec::new();
        let pen = Pen { pencil: &theme.pencil, color: dash.stroke.color.0, width: dash.stroke.width * d, dpr: d, seed: 0 };
        pen.border(&mut edge, line, (tray.radius * d - inset).max(0.0), d, false, dash.size);
        ui.prims(edge);
            // 竖排整块在托盘里居中：圆钮、（间距）、标题、（间距）、提示。
            let (diameter, gap, small) = (orb.size[0] * d, orb.padding * d, title.padding * d);
            let (tl, hl) = (title.title.line(d), hint.title.line(d));
            let total = diameter + gap + tl + small + hl;
            let top = cy - total / 2.0;
            let orb_r = [cx - diameter / 2.0, top, cx + diameter / 2.0, top + diameter];
            ui.surface(Id::new("drop").part("orb"), orb_r, "import_orb");
            let side = icon.size[0] * d;
            ui.icon_as([cx - side / 2.0, top + (diameter - side) / 2.0, cx + side / 2.0, top + (diameter + side) / 2.0], Icon::Inbox, "import_orb_icon");
            let mut out = Vec::new();
            let w = line[2] - line[0];
            let at = |y: f32| [line[0], y];
            let ty = top + diameter + gap;
            paint::text(&mut out, theme, at(ty), w, "放进收集盒", &title.title, d, Align::Center);
            paint::text(&mut out, theme, at(ty + tl + small), w, &format!("{files} 个文件"), &hint.title, d, Align::Center);
            ui.prims(out);
            tray_r
        });
    });
}
