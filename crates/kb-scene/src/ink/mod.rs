//! 手绘（design/ink.md）：快照里的笔迹 + 界面里正在画的那一笔 → 图元。规则在 fit.rs（采样、平滑、拟合）、
//! snap.rs（形状辅助）、follow.rs（跟着卡走）、index.rs（空间索引），画法在 paint.rs。拖动中的笔迹只在界面临时状态（ui::Sketch）里，抬笔才发命令。

pub mod fit;
pub mod follow;
pub mod index;
pub mod paint;
pub mod snap;

use kb_domain::{Id, Snapshot, Stroke};
use kb_theme::Theme;

use crate::{
    draw::{Point, Prim},
    pencil::Pen,
    ui::{InkTool, Sketch},
    viewport::Viewport,
};

#[derive(Default)]
pub struct Layer {
    /// 索引按快照版本缓存。
    key: Option<u64>,
    index: index::Index,
}

impl Layer {
    /// 画全部笔迹和正在画的一笔。`at` 给实例现在的卡片矩形（世界坐标，拖动预览时和快照不同）：跟着卡的笔迹按它走。
    pub fn frame(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme, sketch: Option<&Sketch>, at: &dyn Fn(Id) -> Option<[f64; 4]>, out: &mut Vec<Prim>) {
        if self.key != Some(snap.rev) {
            let placed: Vec<(Id, Vec<[f64; 3]>)> = snap.strokes.values().map(|s| (s.id, follow::place(s, at))).collect();
            self.index = index::Index::new(placed.iter().map(|(id, p)| (*id, p.as_slice())));
            self.key = Some(snap.rev);
        }
        let tl = view.to_world([0.0, 0.0]);
        let br = view.to_world(view.size);
        let seen = self.index.within([tl[0], tl[1], br[0], br[1]]);
        let erasing = sketch.map(|s| &s.erasing);
        let fade = |id: &Id| if erasing.is_some_and(|e| e.contains(id)) { theme.stroke.eraser.color.0[3] } else { 1.0 };
        // 压在下面的画笔（荧光笔、水彩）先画。跟着卡的笔迹位置会变，不靠缓存的索引剔除。
        let under = |s: &Stroke| s.deco.is_none() && paint::brush(theme, &s.tool).under;
        for low in [true, false] {
            for s in snap.strokes.values().filter(|s| under(s) == low && (!s.members.is_empty() || seen.binary_search(&s.id).is_ok())) {
                paint::stroke(out, s, &follow::place(s, at), theme, view, fade(&s.id));
            }
        }
        let Some(sk) = sketch else { return };
        match sk.tool {
            InkTool::Brush | InkTool::Deco if sk.points.len() > 1 => {
                let mut s = Stroke::new(Id(0), Id(0), &sk.brush, sk.points.clone());
                s.color = sk.color.clone();
                if sk.tool == InkTool::Deco {
                    s.deco = Some(sk.brush.clone());
                    s.points = vec![sk.points[0], sk.points[sk.points.len() - 1]];
                }
                paint::stroke(out, &s, &s.points, theme, view, 1.0);
            }
            InkTool::Lasso if sk.points.len() > 1 => {
                let l = &theme.stroke.lasso;
                let dpr = view.dpr as f32;
                let pts: Vec<Point> = sk.points.iter().map(|p| view.to_screen([p[0], p[1]]).map(|v| v as f32)).collect();
                let contour = crate::path::polyline(&pts, true);
                Pen { pencil: &theme.pencil, color: l.color.0, width: l.width * dpr, dpr, seed: 0 }.line(out, &contour, dpr, l.dash, 0, pts[0]);
            }
            _ => {}
        }
    }

    /// 世界点 p 半径 r 内的笔迹（橡皮擦）。按上一次画时的位置。
    pub fn near(&self, p: [f64; 2], r: f64) -> Vec<Id> {
        self.index.near(p, r)
    }
}
