//! 导入、导出的进度行（ui-redesign.md「导入导出规矩」进度行）：字（"导入 n / 总数"）、细进度条、× 取消，一行。
//! 收集盒顶行下面的导入进度和设置页导出一节跑着的那一态共用这一个画法。出错时只剩一句原因和 ×（点掉）。
//! 只画；× 的点击由调用方按 `stop` 认。数在主题 `[ui.import_row]` `[ui.import_track]` `[ui.import_bar]`。

use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Flags, Icon, Id, Ui};

use crate::transfer::Phase;

pub struct In<'a> {
    pub theme: &'a Theme,
    pub d: f32,
    pub phase: &'a Phase,
    /// 动词："导入" / "导出"。
    pub verb: &'a str,
    /// × 的 id。
    pub stop: Id,
    /// 靠右排（设置页的值在右边）还是靠左排（收集盒）。
    pub right: bool,
}

/// 在 r（整行，物理像素）里画；闲着或做完的态不画。
pub fn frame(ui: &mut Ui, r: Rect, p: &In) {
    let (row, track, bar) = (p.theme.ui_style("import_row", &[]), p.theme.ui_style("import_track", &[]), p.theme.ui_style("import_bar", &[]));
    let d = p.d;
    let (pad, cy) = (row.padding * d, (r[1] + r[3]) / 2.0);
    let btn = ui.size("icon_button");
    let stop = |x1: f32| [x1 - btn[0], cy - btn[1] / 2.0, x1, cy + btn[1] / 2.0];
    match p.phase {
        Phase::Running { done, total } => {
            let (lw, bw) = (row.size[0] * d, track.size[0] * d);
            let width = lw + pad + bw + pad + btn[0];
            let x0 = if p.right { r[2] - width } else { r[0] };
            let text = [x0 - pad, r[1], x0 + lw, r[3]];
            ui.label(text, &format!("{} {done} / {total}", p.verb), "import_row");
            let h = track.size[1] * d;
            let bx = x0 + lw + pad;
            let t = [bx, cy - h / 2.0, bx + bw, cy + h / 2.0];
            let done_w = (bw * p.phase.fraction()).max(h).min(bw);
            let corner = p.theme.global.corner;
            let fill = |rect: Rect, color| Prim::Fill { rect, radius: h / 2.0, corner, color };
            ui.prims([fill(t, track.fill.0), fill([t[0], t[1], t[0] + done_w, t[3]], bar.fill.0)]);
            ui.icon_button(p.stop, stop(t[2] + pad + btn[0]), Icon::Close, Flags::default());
        }
        Phase::Failed(why) => {
            let x1 = r[2];
            let b = stop(x1);
            ui.label([r[0] - pad, r[1], b[0] - pad, r[3]], why, "import_row");
            ui.icon_button(p.stop, b, Icon::Close, Flags::default());
        }
        Phase::Idle | Phase::Exported(_) => {}
    }
}
