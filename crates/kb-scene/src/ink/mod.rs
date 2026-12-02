//! 手绘（design/ink.md）：快照里的笔迹 + 界面里正在画的那一笔 → 图元。规则在 fit.rs（采样、平滑、拟合）、
//! snap.rs（形状辅助）、follow.rs（跟着卡走）、index.rs（空间索引），画法在 paint.rs。拖动中的笔迹只在界面临时状态（ui::Sketch）里，抬笔才发命令。

pub mod export;
pub mod fit;
pub mod follow;
pub mod index;
pub mod paint;
pub mod snap;

use std::{collections::{HashMap, HashSet}, hash::{DefaultHasher, Hash, Hasher}};

use kb_domain::{Id, Snapshot, Stroke};
use kb_theme::{Rgba, Theme};

use crate::{
    draw::{Point, Prim},
    pencil::Pen,
    space::{Shown, SpaceView},
    ui::{InkTool, Sketch},
    viewport::Viewport,
};

/// 一个看得见的空间里的笔迹：点和参照框都是这个空间的局部坐标，索引也是。
/// 换到当前空间是平移加等比缩放（`Place::affine`），每帧现算：展开动画、拖框只换这两个数，缓存不重建。
struct Group {
    /// 哪个空间（`SpaceView::spaces` 下标）与它对应的稳定框 id（None = 根空间）。
    space: usize,
    owner: Option<Id>,
    /// 本空间笔迹内容指纹（不含无关卡片变动）；仅笔迹集合变化或含跟卡笔迹且快照升级时才重建空间索引。
    fingerprint: u64,
    has_follow: bool,
    rev: u64,
    strokes: Vec<Stroke>,
    index: index::Index,
    /// 上一帧的换算 (s, t)：当前空间的点 = 局部点·s + t。橡皮擦按它把当前空间的点换回局部。
    affine: (f64, [f64; 2]),
    /// 这个空间一个单位在当前空间多大（线宽、箭头、字跟着缩，同 `paint::stroke` 的 k）。
    k: f64,
}

/// 一条看得见的笔迹这一帧的样子：摆好的点、屏幕上的曲线（贴纸没有）。
struct Laid<'a> {
    stroke: &'a Stroke,
    pts: Vec<[f64; 3]>,
    line: Option<Vec<[f64; 3]>>,
}

#[derive(Default)]
pub struct Layer {
    /// 看得见、里面有笔迹的空间各一组，按 `shown` 的顺序（从外往里）。
    /// 无关卡片改字/挪动只升 `snap.rev` 不改本空间笔迹时直接复用已有空间索引，避免每敲一字重建整棵 R 树。
    groups: Vec<Group>,
    /// 上一帧选中的笔迹合起来占的外框（当前空间坐标；没选中是 None）：选中浮条摆位置用，不再另算一遍。
    picked_box: Option<[f64; 4]>,
}

fn stroke_fingerprint(snap: &Snapshot, ids: &[Id]) -> (u64, bool) {
    let mut h = DefaultHasher::new();
    let mut has_follow = false;
    ids.len().hash(&mut h);
    for id in ids {
        id.hash(&mut h);
        if let Some(s) = snap.strokes.get(id) {
            s.points.len().hash(&mut h);
            if let Some(p) = s.points.first() {
                p.map(f64::to_bits).hash(&mut h);
            }
            if let Some(p) = s.points.last() {
                p.map(f64::to_bits).hash(&mut h);
            }
            s.color.hash(&mut h);
            s.size.map(f32::to_bits).hash(&mut h);
            s.alpha.map(f32::to_bits).hash(&mut h);
            s.arrow.hash(&mut h);
            s.label.hash(&mut h);
            s.members.hash(&mut h);
            has_follow |= !s.members.is_empty();
        }
    }
    (h.finish(), has_follow)
}

impl Layer {
    /// 画全部笔迹和正在画的一笔。`at` 给实例现在的卡片矩形（当前空间的坐标，拖动预览时和快照不同）：跟着卡的笔迹按它走。
    /// 笔迹按自己的空间存局部坐标（后台已按空间分好，`Space::strokes`）；`shown` 里看得见的换算到当前空间，别处的不进索引、不画。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, snap: &Snapshot, sp: &SpaceView, view: &Viewport, theme: &Theme, sketch: Option<&Sketch>, shown: &Shown, at: &dyn Fn(Id) -> Option<[f64; 4]>, chalk: &HashMap<usize, Rgba>, picked: &HashSet<Id>, out: &mut Vec<Prim>) {
        let mut old = std::mem::take(&mut self.groups);
        for space in shown.spaces().filter(|&s| !sp.spaces[s].strokes.is_empty()) {
            let place = shown.place_in(space).expect("shown 里的空间都看得见");
            let owner = sp.frame_id(snap, space);
            let (fingerprint, has_follow) = stroke_fingerprint(snap, &sp.spaces[space].strokes);
            if let Some(i) = old.iter().position(|g| g.owner == owner && g.fingerprint == fingerprint && (!g.has_follow || g.rev == snap.rev)) {
                let mut g = old.swap_remove(i);
                g.space = space;
                self.groups.push(g);
                continue;
            }
            // 新出现的空间或笔迹集合已变：索引按建的这一刻跟着卡的位置（换回局部坐标）；之后卡再动，画的时候照样跟，只是橡皮擦按这一份找。
            let strokes: Vec<Stroke> = sp.spaces[space].strokes.iter().map(|id| snap.strokes[id].clone()).collect();
            let affine = place.affine();
            let local = local_at(affine, at);
            let pts: Vec<(Id, Vec<[f64; 3]>)> = strokes.iter().map(|s| (s.id, follow::place(s, &local))).collect();
            let index = index::Index::new(pts.iter().map(|(id, p)| (*id, p.as_slice())));
            self.groups.push(Group { space, owner, fingerprint, has_follow, rev: snap.rev, strokes, index, affine, k: place.scale() });
        }
        let tl = view.to_world([0.0, 0.0]);
        let br = view.to_world(view.size);
        let erasing = sketch.map(|s| &s.erasing);
        let fade = |id: &Id| if erasing.is_some_and(|e| e.contains(id)) { theme.stroke.eraser.color.0[3] } else { 1.0 };
        // 压在下面的画笔（荧光笔、水彩）先画。跟着卡的笔迹位置会变，不靠缓存的索引剔除。
        let under = |s: &Stroke| s.deco.is_none() && paint::brush(theme, &s.tool).under;
        let mut seen = Vec::with_capacity(self.groups.len());
        for g in &mut self.groups {
            let place = shown.place_in(g.space).expect("shown 里的空间都看得见");
            g.affine = place.affine();
            g.k = place.scale();
            let (lo, hi) = (to_local(g.affine, tl), to_local(g.affine, br));
            seen.push((g.index.within([lo[0], lo[1], hi[0], hi[1]]), place.scale(), place.alpha()));
        }
        // 看得见的笔迹这一帧摆到哪：每条只算一次，光晕、笔画共用（选中的离开画面也要算进选中框）。
        let mut picked_box = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let laid: Vec<Vec<Laid>> = self
            .groups
            .iter()
            .zip(&seen)
            .map(|(g, (seen, k, _))| {
                let local = local_at(g.affine, at);
                let mut v = Vec::new();
                for st in &g.strokes {
                    let is_picked = picked.contains(&st.id);
                    let visible = !st.members.is_empty() || seen.binary_search(&st.id).is_ok();
                    if !is_picked && !visible {
                        continue;
                    }
                    let pts = placed_pts(st, g.affine, &local);
                    if is_picked {
                        export::reach(st, &pts, *k, theme, &mut picked_box);
                    }
                    if visible {
                        let line = paint::line(theme, view, st, &pts);
                        v.push(Laid { stroke: st, pts, line });
                    }
                }
                v
            })
            .collect();
        self.picked_box = (picked_box[0] <= picked_box[2]).then_some(picked_box);
        // 选中的笔迹先铺光晕（垫在所有笔迹下面）。
        for (laid, (_, k, alpha)) in laid.iter().zip(&seen) {
            for l in laid.iter().filter(|l| picked.contains(&l.stroke.id) && l.stroke.deco.is_none()) {
                if let Some(line) = &l.line {
                    paint::halo(out, l.stroke, line, theme, view, *k, fade(&l.stroke.id) * alpha);
                }
            }
        }
        for low in [true, false] {
            for ((g, laid), (_, k, alpha)) in self.groups.iter().zip(&laid).zip(&seen) {
                // 深色材质（黑板）上没挑颜色的笔迹用粉笔白（board/cards.rs `chalk`）。
                let surface = chalk.get(&g.space).copied();
                for l in laid.iter().filter(|l| under(l.stroke) == low) {
                    paint::draw(out, l.stroke, &l.pts, l.line.as_deref(), theme, view, *k, fade(&l.stroke.id) * alpha, surface);
                }
            }
        }
        let Some(sk) = sketch else { return };
        match sk.tool {
            InkTool::Brush if sk.points.len() > 1 => {
                let mut s = Stroke::new(Id(0), Id(0), &sk.brush, sk.points.clone());
                (s.color, s.size, s.alpha) = (sk.color.clone(), sk.size, sk.alpha);
                paint::stroke(out, &s, &s.points, theme, view, 1.0, 1.0, None);
            }
            InkTool::Deco if !sk.points.is_empty() => {
                let pts = snap::deco_ends(theme, sk.points[0], sk.points[sk.points.len() - 1]).to_vec();
                let mut s = Stroke::new(Id(0), Id(0), &sk.brush, pts);
                s.deco = Some(sk.brush.clone());
                s.color = sk.color.clone();
                paint::stroke(out, &s, &s.points, theme, view, 1.0, 1.0, None);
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

    /// 看得见的笔迹此刻在当前空间里的样子（ids 给了就只要这几条）：套索圈笔迹、存为图片用。`at` 同 `frame`。
    pub fn placed<'a>(&'a self, ids: Option<&HashSet<Id>>, at: &dyn Fn(Id) -> Option<[f64; 4]>) -> Vec<export::Placed<'a>> {
        let mut out = Vec::new();
        for g in &self.groups {
            let local = local_at(g.affine, at);
            for st in g.strokes.iter().filter(|st| ids.is_none_or(|i| i.contains(&st.id))) {
                out.push(export::Placed { stroke: st, pts: placed_pts(st, g.affine, &local), k: g.k });
            }
        }
        out
    }

    /// 选中的笔迹合起来占的外框（当前空间坐标），是上一帧 `frame` 顺手量的。
    pub fn picked_box(&self) -> Option<[f64; 4]> {
        self.picked_box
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

/// 一条笔迹现在在当前空间里的点：跟卡的按卡现在的位置摆好（局部坐标），再换算到当前空间（`affine`）。画、选中框、存图都取这一份。
fn placed_pts(st: &Stroke, (s, t): (f64, [f64; 2]), local: &dyn Fn(Id) -> Option<[f64; 4]>) -> Vec<[f64; 3]> {
    follow::place(st, local).into_iter().map(|p| [p[0] * s + t[0], p[1] * s + t[1], p[2]]).collect()
}

/// 成员现在的卡片矩形换到局部坐标：跟卡的规则（平移加缩放下不变）就在局部坐标里算。
fn local_at<'a>(affine: (f64, [f64; 2]), at: &'a dyn Fn(Id) -> Option<[f64; 4]>) -> impl Fn(Id) -> Option<[f64; 4]> + 'a {
    move |id| {
        let r = at(id)?;
        let (a, b) = (to_local(affine, [r[0], r[1]]), to_local(affine, [r[2], r[3]]));
        Some([a[0], a[1], b[0], b[1]])
    }
}
