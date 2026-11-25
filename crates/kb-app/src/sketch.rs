//! 白板上的手绘手势（design/ink.md）：画笔、贴纸、橡皮擦、套索。拖动过程只在这里（ui::Sketch），每帧不写库；
//! 抬笔时按 kb-scene ink 的规则收尾（平滑、按住拉直、形状辅助、圈住的卡），交给调用方一个意图（发一条 draw / erase，或改选中）。
//! 位置进来是屏幕物理像素，存的是世界坐标；压力有就用（触笔），没有就是固定的 1。

use std::{collections::HashSet, time::Instant};

use kb_domain::{Id, Snapshot, shape};
use kb_scene::{
    Board, Viewport,
    ink::{fit, follow, snap},
    ui::{InkTool, Sketch},
};
use kb_theme::Theme;
use serde_json::{Value, json};

use crate::ink_bar::Intent;

pub enum Done {
    /// draw 命令的参数。
    Draw(Value),
    Erase(Vec<Id>),
    Select(HashSet<Id>),
}

pub struct Sketcher {
    pub tool: InkTool,
    /// 当前画笔、贴纸、颜色（色板名；None = 画笔自己的颜色）。
    pub brush: String,
    pub deco: String,
    pub color: Option<String>,
    pub live: Option<Sketch>,
    /// 最后一次真的动了的时刻：停住够久再松手就拉直。
    still: Instant,
}

impl Default for Sketcher {
    fn default() -> Self {
        Sketcher { tool: InkTool::Select, brush: "pen".into(), deco: "star".into(), color: None, live: None, still: Instant::now() }
    }
}

impl Sketcher {
    /// 左键现在归手绘（不是选择）。
    pub fn active(&self) -> bool {
        self.tool != InkTool::Select
    }

    /// 工具条上点了工具、画笔、贴纸或颜色。选画笔就切到画笔工具，选贴纸就切到贴纸工具。
    pub fn pick(&mut self, i: Intent) {
        match i {
            Intent::Tool(t) => self.tool = t,
            Intent::Brush(b) => (self.brush, self.tool) = (b, InkTool::Brush),
            Intent::Deco(d) => (self.deco, self.tool) = (d, InkTool::Deco),
            Intent::Color(c) => self.color = c,
            Intent::NewCard => {}
        }
    }

    pub fn press(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        let brush = if self.tool == InkTool::Deco { self.deco.clone() } else { self.brush.clone() };
        self.live = Some(Sketch { tool: self.tool, brush, color: self.color.clone(), points: Vec::new(), erasing: HashSet::new() });
        self.moved(p, pressure, view, board, theme);
    }

    pub fn moved(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        let Some(sk) = self.live.as_mut() else { return };
        let w = view.to_world(p);
        let s = view.scale();
        if sk.tool == InkTool::Eraser {
            sk.erasing.extend(board.strokes_near(w, theme.stroke.eraser.width as f64 * view.dpr / s));
        } else {
            let n = sk.points.len();
            fit::push(&mut sk.points, [w[0], w[1], pressure], theme.stroke.sample as f64 * view.dpr / s);
            if sk.points.len() > n {
                self.still = Instant::now();
            }
        }
    }

    /// 抬笔（`space` 是当前空间，点已经是它的局部坐标，笔迹就存在这个空间里）：停住够久就拉成直线，否则平滑、拟合，再试形状辅助；首尾相接、圈住了卡就记成语义笔迹。套索改选中。
    pub fn release(&mut self, snap: &Snapshot, space: Option<Id>, view: &Viewport, theme: &Theme) -> Option<Done> {
        let sk = self.live.take()?;
        let st = &theme.stroke;
        let at = |i: &kb_domain::Instance| i.pos;
        let color = sk.color.clone();
        match sk.tool {
            InkTool::Eraser if !sk.erasing.is_empty() => Some(Done::Erase(sk.erasing.into_iter().collect())),
            InkTool::Lasso if sk.points.len() > 2 => Some(Done::Select(follow::enclosed(snap, space, &sk.points, &at).into_iter().collect())),
            InkTool::Deco => {
                let (&a, &b) = (sk.points.first()?, sk.points.last()?);
                // 只点一下：以按下处为中心、默认大小、横着放。
                let short = (b[0] - a[0]).hypot(b[1] - a[1]) < st.deco_size as f64 / 4.0;
                let h = st.deco_size as f64 / 2.0;
                let pts = if short { [[a[0] - h, a[1], 1.0], [a[0] + h, a[1], 1.0]] } else { [a, b] };
                let region = region_at(snap, space, [a[0], a[1]])?;
                Some(Done::Draw(args(json!({ "region": region.to_string(), "parent": space.map(|p| p.to_string()), "name": sk.brush, "points": pts, "color": color }))))
            }
            InkTool::Brush if sk.points.len() > 1 => {
                let held = sk.points.len() > 2 && self.still.elapsed().as_secs_f32() >= st.hold;
                let (first, last) = (sk.points[0], sk.points[sk.points.len() - 1]);
                let mut points = fit::finish(&sk.points, st.smooth as usize, st.tolerance as f64 * view.dpr / view.scale());
                let mut arrow = false;
                if held {
                    points = shape::line([first[0], first[1]], [last[0], last[1]]);
                } else if let Some(s) = snap::snap(&points, st.snap as f64, st.close as f64) {
                    (points, arrow) = (s.points, s.arrow);
                }
                let members = if follow::closed(&points, st.close as f64) { follow::enclosed(snap, space, &points, &at) } else { Vec::new() };
                let region = region_at(snap, space, [points[0][0], points[0][1]])?;
                Some(Done::Draw(args(json!({ "region": region.to_string(), "parent": space.map(|p| p.to_string()), "brush": sk.brush, "color": color, "points": points, "members": members, "arrow": arrow }))))
            }
            _ => None,
        }
    }
}

/// 没选颜色时不带 color 字段（命令的 schema 不收 null）。
fn args(mut v: Value) -> Value {
    if let Some(m) = v.as_object_mut() {
        m.retain(|_, x| !x.is_null());
    }
    v
}

/// 笔迹落在哪块白板：在框里就是框所在的白板（局部坐标和区域边界不是一套）；在根空间是边界包含起点的最小区域，
/// 都不包含就取离起点最近的根空间的卡所在的区域。
fn region_at(snap: &Snapshot, space: Option<Id>, p: [f64; 2]) -> Option<Id> {
    if let Some(frame) = space {
        return snap.instances.iter().find(|i| i.id == frame).map(|i| i.region);
    }
    let area = |b: &[f64; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let inside = snap.regions.values().filter(|r| p[0] >= r.bounds[0] && p[0] <= r.bounds[2] && p[1] >= r.bounds[1] && p[1] <= r.bounds[3]);
    let d2 = |q: [f64; 2]| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
    inside
        .min_by(|a, b| area(&a.bounds).total_cmp(&area(&b.bounds)))
        .map(|r| r.id)
        .or_else(|| snap.instances.iter().filter(|i| i.parent.is_none()).min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region))
        .or_else(|| snap.regions.keys().next().copied())
}
