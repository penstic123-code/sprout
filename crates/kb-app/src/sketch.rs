//! 白板上的手绘手势（roadmap P5 包 ③）：画笔、荧光笔、橡皮擦、套索。拖动过程只在这里（ui::Sketch），每帧不写库；
//! 抬笔时按 kb-scene ink 的规则收尾，交给调用方一个意图（发一条 draw / erase，或改选中）。
//! 位置进来是屏幕物理像素，存的是世界坐标；压力有就用（触笔），没有就是固定的 1。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot, Tool};
use kb_scene::{
    Board, Viewport,
    ink::{fit, follow},
    ui::{InkTool, Sketch},
};
use kb_theme::Theme;

pub enum Done {
    Draw { region: Id, tool: Tool, points: Vec<[f64; 3]>, members: Vec<Id> },
    Erase(Vec<Id>),
    Select(HashSet<Id>),
}

#[derive(Default)]
pub struct Sketcher {
    pub tool: InkTool,
    pub live: Option<Sketch>,
}

impl Sketcher {
    /// 左键现在归手绘（不是选择）。
    pub fn active(&self) -> bool {
        self.tool != InkTool::Select
    }

    pub fn press(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        self.live = Some(Sketch { tool: self.tool, points: Vec::new(), erasing: HashSet::new() });
        self.moved(p, pressure, view, board, theme);
    }

    pub fn moved(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        let Some(sk) = self.live.as_mut() else { return };
        let w = view.to_world(p);
        let s = view.scale();
        if sk.tool == InkTool::Eraser {
            sk.erasing.extend(board.strokes_near(w, theme.stroke.eraser.width as f64 * view.dpr / s));
        } else {
            fit::push(&mut sk.points, [w[0], w[1], pressure], theme.stroke.sample as f64 * view.dpr / s);
        }
    }

    /// 抬笔：笔迹平滑、拟合后落库；首尾相接、圈住了卡就记成语义笔迹。套索改选中。
    pub fn release(&mut self, snap: &Snapshot, view: &Viewport, theme: &Theme) -> Option<Done> {
        let sk = self.live.take()?;
        let st = &theme.stroke;
        let at = |i: &kb_domain::Instance| i.pos;
        match sk.tool {
            InkTool::Eraser if !sk.erasing.is_empty() => Some(Done::Erase(sk.erasing.into_iter().collect())),
            InkTool::Lasso if sk.points.len() > 2 => Some(Done::Select(follow::enclosed(snap, &sk.points, &at).into_iter().collect())),
            InkTool::Pen | InkTool::Highlighter if sk.points.len() > 1 => {
                let tool = if sk.tool == InkTool::Pen { Tool::Pen } else { Tool::Highlighter };
                let points = fit::finish(&sk.points, st.smooth as usize, st.tolerance as f64 * view.dpr / view.scale());
                let members = if follow::closed(&points, st.close as f64) { follow::enclosed(snap, &points, &at) } else { Vec::new() };
                let region = region_at(snap, [points[0][0], points[0][1]])?;
                Some(Done::Draw { region, tool, points, members })
            }
            _ => None,
        }
    }
}

/// 笔迹落在哪块白板：边界包含起点的最小区域；都不包含就取离起点最近的卡所在的区域。
fn region_at(snap: &Snapshot, p: [f64; 2]) -> Option<Id> {
    let area = |b: &[f64; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let inside = snap.regions.values().filter(|r| p[0] >= r.bounds[0] && p[0] <= r.bounds[2] && p[1] >= r.bounds[1] && p[1] <= r.bounds[3]);
    let d2 = |q: [f64; 2]| (q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2);
    inside
        .min_by(|a, b| area(&a.bounds).total_cmp(&area(&b.bounds)))
        .map(|r| r.id)
        .or_else(|| snap.instances.iter().min_by(|a, b| d2(a.pos).total_cmp(&d2(b.pos))).map(|i| i.region))
        .or_else(|| snap.regions.keys().next().copied())
}
