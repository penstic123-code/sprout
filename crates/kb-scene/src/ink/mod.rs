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
    space::{Shown, ShownKey},
    ui::{InkTool, Sketch},
    viewport::Viewport,
};

/// 一条看得见的笔迹：点和参照框已经换算到当前空间；`k` 是空间倍率（框里缩小，线宽跟着缩），`alpha` 是框展开的进度。
struct Placed {
    stroke: Stroke,
    k: f64,
    alpha: f32,
}

#[derive(Default)]
pub struct Layer {
    /// 换算好的笔迹和索引一起按（快照版本、看得见的空间）缓存：键没变就不重建。
    key: Option<(u64, ShownKey)>,
    placed: Vec<Placed>,
    index: index::Index,
}

impl Layer {
    /// 画全部笔迹和正在画的一笔。`at` 给实例现在的卡片矩形（当前空间的坐标，拖动预览时和快照不同）：跟着卡的笔迹按它走。
    /// 笔迹按自己的空间存局部坐标；`shown` 里看得见的换算到当前空间，别处的不进索引、不画。
    pub fn frame(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme, sketch: Option<&Sketch>, shown: &Shown, at: &dyn Fn(Id) -> Option<[f64; 4]>, out: &mut Vec<Prim>) {
        if self.key.as_ref().is_none_or(|(rev, k)| *rev != snap.rev || !shown.is(k)) {
            self.placed = snap
                .strokes
                .values()
                .filter_map(|s| {
                    let place = shown.place(s.parent)?;
                    let mut stroke = s.clone();
                    stroke.remap(|q| place.map(q));
                    Some(Placed { stroke, k: place.scale(), alpha: place.alpha() })
                })
                .collect();
            let pts: Vec<(Id, Vec<[f64; 3]>)> = self.placed.iter().map(|p| (p.stroke.id, follow::place(&p.stroke, at))).collect();
            self.index = index::Index::new(pts.iter().map(|(id, p)| (*id, p.as_slice())));
            self.key = Some((snap.rev, shown.key()));
        }
        let tl = view.to_world([0.0, 0.0]);
        let br = view.to_world(view.size);
        let seen = self.index.within([tl[0], tl[1], br[0], br[1]]);
        let erasing = sketch.map(|s| &s.erasing);
        let fade = |id: &Id| if erasing.is_some_and(|e| e.contains(id)) { theme.stroke.eraser.color.0[3] } else { 1.0 };
        // 压在下面的画笔（荧光笔、水彩）先画。跟着卡的笔迹位置会变，不靠缓存的索引剔除。
        let under = |s: &Stroke| s.deco.is_none() && paint::brush(theme, &s.tool).under;
        for low in [true, false] {
            for p in self.placed.iter().filter(|p| under(&p.stroke) == low && (!p.stroke.members.is_empty() || seen.binary_search(&p.stroke.id).is_ok())) {
                paint::stroke(out, &p.stroke, &follow::place(&p.stroke, at), theme, view, p.k, fade(&p.stroke.id) * p.alpha);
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
                paint::stroke(out, &s, &s.points, theme, view, 1.0, 1.0);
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
