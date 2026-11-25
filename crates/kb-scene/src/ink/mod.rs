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

/// 一个看得见的空间里的笔迹：点和参照框都是这个空间的局部坐标，索引也是。
/// 换到当前空间是平移加等比缩放（`Place::affine`），每帧现算：展开动画、拖框只换这两个数，缓存不重建。
struct Group {
    parent: Option<Id>,
    strokes: Vec<Stroke>,
    index: index::Index,
    /// 上一帧的换算 (s, t)：当前空间的点 = 局部点·s + t。橡皮擦按它把当前空间的点换回局部。
    affine: (f64, [f64; 2]),
}

#[derive(Default)]
pub struct Layer {
    /// 按（快照版本、看得见的空间）缓存：键没变就不重建。
    key: Option<(u64, ShownKey)>,
    groups: Vec<Group>,
}

impl Layer {
    /// 画全部笔迹和正在画的一笔。`at` 给实例现在的卡片矩形（当前空间的坐标，拖动预览时和快照不同）：跟着卡的笔迹按它走。
    /// 笔迹按自己的空间存局部坐标；`shown` 里看得见的换算到当前空间，别处的不进索引、不画。
    pub fn frame(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme, sketch: Option<&Sketch>, shown: &Shown, at: &dyn Fn(Id) -> Option<[f64; 4]>, out: &mut Vec<Prim>) {
        if self.key.as_ref().is_none_or(|(rev, k)| *rev != snap.rev || !shown.is(k)) {
            self.groups = std::iter::once(shown.cur_id())
                .chain(shown.open_frames().map(Some))
                .map(|parent| Group { parent, strokes: snap.strokes.values().filter(|s| s.parent == parent).cloned().collect(), index: index::Index::default(), affine: (1.0, [0.0, 0.0]) })
                .collect();
            self.key = Some((snap.rev, shown.key()));
            // 索引按建的这一刻跟着卡的位置（换回局部坐标）；之后卡再动，画的时候照样跟，只是橡皮擦按这一份找。
            for g in &mut self.groups {
                g.affine = shown.place(g.parent).expect("键里的空间都看得见").affine();
                let local = local_at(g.affine, at);
                let pts: Vec<(Id, Vec<[f64; 3]>)> = g.strokes.iter().map(|s| (s.id, follow::place(s, &local))).collect();
                g.index = index::Index::new(pts.iter().map(|(id, p)| (*id, p.as_slice())));
            }
        }
        let tl = view.to_world([0.0, 0.0]);
        let br = view.to_world(view.size);
        let erasing = sketch.map(|s| &s.erasing);
        let fade = |id: &Id| if erasing.is_some_and(|e| e.contains(id)) { theme.stroke.eraser.color.0[3] } else { 1.0 };
        // 压在下面的画笔（荧光笔、水彩）先画。跟着卡的笔迹位置会变，不靠缓存的索引剔除。
        let under = |s: &Stroke| s.deco.is_none() && paint::brush(theme, &s.tool).under;
        let mut seen = Vec::with_capacity(self.groups.len());
        for g in &mut self.groups {
            let place = shown.place(g.parent).expect("键里的空间都看得见");
            g.affine = place.affine();
            let (lo, hi) = (to_local(g.affine, tl), to_local(g.affine, br));
            seen.push((g.index.within([lo[0], lo[1], hi[0], hi[1]]), place.scale(), place.alpha()));
        }
        for low in [true, false] {
            for (g, (seen, k, alpha)) in self.groups.iter().zip(&seen) {
                let local = local_at(g.affine, at);
                let (s, t) = g.affine;
                for st in g.strokes.iter().filter(|st| under(st) == low && (!st.members.is_empty() || seen.binary_search(&st.id).is_ok())) {
                    let pts: Vec<[f64; 3]> = follow::place(st, &local).into_iter().map(|p| [p[0] * s + t[0], p[1] * s + t[1], p[2]]).collect();
                    paint::stroke(out, st, &pts, theme, view, *k, fade(&st.id) * alpha);
                }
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
        let mut ids: Vec<Id> = self.groups.iter().flat_map(|g| g.index.near(to_local(g.affine, p), r / g.affine.0)).collect();
        ids.sort();
        ids.dedup();
        ids
    }
}

/// 当前空间的点 → 局部点（`affine` 的反函数）。
fn to_local((s, t): (f64, [f64; 2]), p: [f64; 2]) -> [f64; 2] {
    [(p[0] - t[0]) / s, (p[1] - t[1]) / s]
}

/// 成员现在的卡片矩形换到局部坐标：跟卡的规则（平移加缩放下不变）就在局部坐标里算。
fn local_at<'a>(affine: (f64, [f64; 2]), at: &'a dyn Fn(Id) -> Option<[f64; 4]>) -> impl Fn(Id) -> Option<[f64; 4]> + 'a {
    move |id| {
        let r = at(id)?;
        let (a, b) = (to_local(affine, [r[0], r[1]]), to_local(affine, [r[2], r[3]]));
        Some([a[0], a[1], b[0], b[1]])
    }
}
