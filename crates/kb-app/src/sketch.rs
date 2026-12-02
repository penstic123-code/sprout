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

use crate::{
    ink_pop::{Pick, favorite_of},
    pen::{Pen, Save},
};

pub enum Done {
    /// draw 命令的参数。
    Draw(Value),
    Erase(Vec<Id>),
    /// 套索圈中的卡和笔迹。
    Select(HashSet<Id>, HashSet<Id>),
}

pub struct Sketcher {
    pub tool: InkTool,
    /// 连放：双击"卡片""文字""白板"钮后记下这个工具，建完不退回选取；工具换了（Esc、点别的钮）它就不再算数，工条上再点任何钮（`pick`）都清掉。
    pub keep: Option<InkTool>,
    /// 当前画笔、贴纸、颜色（色板名或 "#rrggbb"；None = 画笔自己的颜色）。
    pub brush: String,
    pub deco: String,
    pub color: Option<String>,
    /// 用户调过的粗细、透明度、橡皮擦大小、收藏、最近用色（设置 [pen]，知识库打开时由 Reply::Opened 送来）。
    pub pen: Pen,
    pub live: Option<Sketch>,
    /// 最后一次真的动了的时刻：停住够久再松手就拉直。
    still: Instant,
}

impl Default for Sketcher {
    fn default() -> Self {
        Sketcher { tool: InkTool::Select, keep: None, brush: "pen".into(), deco: "star".into(), color: None, pen: Pen::default(), live: None, still: Instant::now() }
    }
}

impl Sketcher {
    /// 左键现在归手绘（不是选择，也不是"放一个"的卡片 / 文字：它们按下照走选择的手势，见 `InkTool::places`）。
    /// 放一个之后还拿着这个工具（连放中）。
    pub fn keeping(&self) -> bool {
        self.keep == Some(self.tool)
    }

    pub fn active(&self) -> bool {
        self.tool != InkTool::Select && !self.tool.places()
    }

    /// 小纸里选的画笔、颜色就是开机默认（设置 `[pen] default_brush / default_color`；颜色 None = 画笔自己的墨色，存 "ink"）。
    fn default_brush(&self) -> Save {
        (vec!["default_brush".into()], toml::Value::String(self.brush.clone()))
    }

    fn default_color(&self) -> Save {
        (vec!["default_color".into()], toml::Value::String(self.color.clone().unwrap_or_else(|| "ink".into())))
    }

    /// 工具条上点了工具、画笔、贴纸、颜色，拖了滑杆，点了收藏。选画笔就切到画笔工具，选贴纸就切到贴纸工具。
    /// 返回要写回设置的几项（滑杆只在松手那一帧写，拖动中只改这里的值）。
    pub fn pick(&mut self, i: Pick, theme: &Theme) -> Vec<Save> {
        let done = |d: bool, s: Save| if d { vec![s] } else { Vec::new() };
        self.keep = None;
        match i {
            Pick::Tool(t) => self.tool = t,
            Pick::Brush(b) => {
                (self.brush, self.tool) = (b, InkTool::Brush);
                return vec![self.default_brush()];
            }
            Pick::Deco(d) => (self.deco, self.tool) = (d, InkTool::Deco),
            Pick::Color(c, d) => {
                let save = c.as_deref().filter(|_| d).and_then(|c| self.pen.used(c, theme.stroke.recent as usize));
                self.color = c;
                // 选定的颜色就是开机默认颜色（拖自选色的中途不写）。
                return save.into_iter().chain(d.then(|| self.default_color())).collect();
            }
            Pick::Size(v, d) => return done(d, self.pen.set_size(&self.brush.clone(), v)),
            Pick::Alpha(v, d) => return done(d, self.pen.set_alpha(&self.brush.clone(), v)),
            Pick::Eraser(v, d) => return done(d, self.pen.set_eraser(v)),
            Pick::Favorite(k) => {
                let Some(f) = self.pen.favorites.get(k).cloned() else { return Vec::new() };
                // 换成收藏的笔：这支画笔的粗细、透明度也一起回到收藏时的值（写回设置，下次选这支画笔还是这样）。
                (self.brush, self.color, self.tool) = (f.brush.clone(), f.color, InkTool::Brush);
                return vec![self.pen.set_size(&f.brush, f.size), self.pen.set_alpha(&f.brush, f.alpha), self.default_brush(), self.default_color()];
            }
            Pick::AddFavorite => {
                let f = favorite_of(theme, self);
                if self.pen.favorites.len() < theme.stroke.favorites as usize && !self.pen.favorites.contains(&f) {
                    self.pen.favorites.push(f);
                    return vec![self.pen.save_favorites()];
                }
            }
            Pick::Unfavorite(k) => {
                if k < self.pen.favorites.len() {
                    self.pen.favorites.remove(k);
                    return vec![self.pen.save_favorites()];
                }
            }
        }
        Vec::new()
    }

    pub fn press(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        let brush = if self.tool == InkTool::Deco { self.deco.clone() } else { self.brush.clone() };
        // 粗细、透明度是 1 就不带（笔迹里不写这两项）；贴纸不吃滑杆。
        let pen = |v: f32| Some(v).filter(|v| (*v - 1.0).abs() > 1e-3 && self.tool == InkTool::Brush);
        let (size, alpha) = (pen(self.pen.size(&brush, theme)), pen(self.pen.alpha(&brush, theme)));
        self.live = Some(Sketch { tool: self.tool, brush, color: self.color.clone(), size, alpha, points: Vec::new(), erasing: HashSet::new() });
        self.moved(p, pressure, view, board, theme);
    }

    pub fn moved(&mut self, p: [f64; 2], pressure: f64, view: &Viewport, board: &Board, theme: &Theme) {
        let eraser = self.pen.eraser(theme);
        let Some(sk) = self.live.as_mut() else { return };
        let w = view.to_world(p);
        let s = view.scale();
        if sk.tool == InkTool::Eraser {
            sk.erasing.extend(board.strokes_near(w, eraser as f64 * view.dpr / s));
        } else {
            let n = sk.points.len();
            fit::push(&mut sk.points, [w[0], w[1], pressure], theme.stroke.sample as f64 * view.dpr / s);
            if sk.points.len() > n {
                self.still = Instant::now();
            }
        }
    }

    /// 抬笔（`space` 是当前空间，点是当前空间坐标）：
    /// - 落在展开子白板内的画笔 / 贴纸自动归属到该子白板空间并换算到其局部坐标，确保之后挪动子白板时笔迹跟着走；
    /// - 套索按屏幕多边形命中所有可见卡片（含展开子白板内的子卡），且无论是否拖出闭合圈，松手后均自动切回选择工具。
    pub fn release(&mut self, snap: &Snapshot, space: Option<Id>, board: &Board, view: &Viewport, theme: &Theme) -> Option<Done> {
        let used = self.live.as_ref()?.tool;
        let done = self.finish(snap, space, board, view, theme);
        self.after(used, done.as_ref());
        done
    }

    /// 用完回到选取的唯一一处：套索（圈没圈住都回）、贴纸（画出了一张才回，一次贴一张）；画笔、橡皮接着用。
    fn after(&mut self, used: InkTool, done: Option<&Done>) {
        if used == InkTool::Lasso || (used == InkTool::Deco && done.is_some()) {
            self.tool = InkTool::Select;
        }
    }

    /// 放一个（卡片、文字、白板、表格、传送门）点了一下：交出用掉的工具；连放中（`keeping`）工具留着，否则退回选取。
    pub fn placed(&mut self) -> InkTool {
        if self.keeping() { self.tool } else { std::mem::take(&mut self.tool) }
    }

    fn finish(&mut self, snap: &Snapshot, space: Option<Id>, board: &Board, view: &Viewport, theme: &Theme) -> Option<Done> {
        let sk = self.live.take()?;
        let st = &theme.stroke;
        let at = |i: &kb_domain::Instance| i.pos;
        let color = sk.color.clone();
        let resolve_target = |first: [f64; 3]| -> Option<Id> {
            let screen = view.to_screen([first[0], first[1]]).map(|v| v as f32);
            crate::board_page::BoardPage::frame_at_board(board, screen, &HashSet::new()).or(space)
        };
        let to_target = |pts: &[[f64; 3]], target: Option<Id>| -> Vec<[f64; 3]> {
            if target == space {
                return pts.to_vec();
            }
            let Some(c) = board.drawn() else { return pts.to_vec() };
            pts.iter()
                .map(|p| {
                    let q = c.spaces.convert(space, target, [p[0], p[1]]);
                    [q[0], q[1], p[2]]
                })
                .collect()
        };
        match sk.tool {
            InkTool::Eraser if !sk.erasing.is_empty() => Some(Done::Erase(sk.erasing.into_iter().collect())),
            InkTool::Lasso => {
                if sk.points.len() > 2 {
                    let poly: Vec<[f64; 3]> = sk
                        .points
                        .iter()
                        .map(|p| {
                            let q = view.to_screen([p[0], p[1]]);
                            [q[0], q[1], p[2]]
                        })
                        .collect();
                    let picked: HashSet<Id> = board
                        .index()
                        .cards()
                        .filter(|(_, r)| follow::inside(&poly, [f64::from((r[0] + r[2]) / 2.0), f64::from((r[1] + r[3]) / 2.0)]))
                        .map(|(id, _)| id)
                        .collect();
                    // 笔迹：落在圈里的点占一半以上才算圈中（`[stroke] lasso_cover`）。
                    let cover = f64::from(st.lasso_cover);
                    let strokes: HashSet<Id> = board
                        .placed_strokes(None, view)
                        .into_iter()
                        .filter(|p| {
                            let n = p.pts.iter().filter(|q| follow::inside(&poly, view.to_screen([q[0], q[1]]))).count();
                            !p.pts.is_empty() && n as f64 >= cover * p.pts.len() as f64
                        })
                        .map(|p| p.stroke.id)
                        .collect();
                    Some(Done::Select(picked, strokes))
                } else {
                    None
                }
            }
            InkTool::Deco => {
                let (&a, &b) = (sk.points.first()?, sk.points.last()?);
                let target = resolve_target(a);
                let raw = to_target(&[a, b], target);
                let (a, b) = (raw[0], raw[1]);
                let pts = snap::deco_ends(theme, a, b);
                let region = snap.region_at(target, [a[0], a[1]])?;
                Some(Done::Draw(args(json!({ "region": region.to_string(), "parent": target.map(|p| p.to_string()), "name": sk.brush, "points": pts, "color": color }))))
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
                let target = resolve_target(points[0]);
                let points = to_target(&points, target);
                let members = if follow::closed(&points, st.close as f64) { follow::enclosed(snap, target, &points, &at) } else { Vec::new() };
                let region = snap.region_at(target, [points[0][0], points[0][1]])?;
                Some(Done::Draw(args(json!({ "region": region.to_string(), "parent": target.map(|p| p.to_string()), "brush": sk.brush, "color": color, "size": sk.size, "alpha": sk.alpha, "points": points, "members": members, "arrow": arrow }))))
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

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Instance, Node, Region, Snapshot, Status};
    use kb_scene::{Board, Ui, space::Config};

    use super::*;

    /// 地图上落笔：笔迹归起点下面最里层的区域（同新建卡的命中），不在任何区域里归根空间。区域挪动时笔迹跟着走靠的就是这个归属。
    #[test]
    fn stroke_belongs_to_the_innermost_region_under_its_start() {
        let theme = kb_theme::load(&[]).unwrap();
        let region = Id(1);
        let node = |id, kind: &str| (Id(id), Node { id: Id(id), kind: kind.into(), status: Status::Confirmed, title: "区域".into(), body: String::new(), aliases: Vec::new() });
        let inst = |id, n, parent: Option<u128>, pos, size| Instance { id: Id(id), node: Id(n), region, parent: parent.map(Id), pos, size: Some(size), style: None, pad: None, z: None };
        let snap = Arc::new(Snapshot {
            regions: [(region, Region { id: region, name: "main".into(), bounds: [0.0; 4], style: None, page: None })].into(),
            nodes: [node(10, "group"), node(20, "group"), node(30, "note")].into(),
            instances: vec![inst(100, 10, None, [0.0, 0.0], [6000.0, 4400.0]), inst(200, 20, Some(100), [0.0, 0.0], [2000.0, 1500.0]), inst(300, 30, Some(200), [0.0, 0.0], [260.0, 200.0])],
            ..Snapshot::default()
        });
        let cfg = Config { geometry: kb_layout::space::Geometry { slot: [260.0, 240.0], pad: 40.0, scale: 1.0, pads: [24.0, 64.0], title_band: 0.1, title_max: 0.25 }, lines: 3 };
        let mut board = Board::new(cfg);
        let empty = HashSet::new();
        let view = Viewport { pan: [500.0, 400.0], zoom: 0.12, dpr: 1.0, size: [1000.0, 800.0] };
        let _ = board.frame(&snap, &view, None, &theme, &Ui { selected: &empty, ..Ui::default() }, 1.0);
        // 里层区域的身子、外层区域的身子、两个都够不着的地方。
        for (start, want) in [([560.0, 430.0], Some(Id(200))), ([760.0, 400.0], Some(Id(100))), ([990.0, 790.0], None)] {
            let mut pen = Sketcher { tool: InkTool::Brush, ..Sketcher::default() };
            pen.press(start, 1.0, &view, &board, &theme);
            pen.moved([start[0] + 30.0, start[1] + 10.0], 1.0, &view, &board, &theme);
            let Some(Done::Draw(a)) = pen.release(&snap, None, &board, &view, &theme) else { panic!("该画出一笔") };
            assert_eq!(a["parent"].as_str().map(str::to_string), want.map(|f: Id| f.to_string()), "起点 {start:?}：{a}");
        }
        // 区域里的笔迹（点是区域的局部坐标）打开时画在区域里，橡皮在屏上它画出来的地方擦得到。
        let mut inked = (*snap).clone();
        let c = board.drawn().unwrap().spaces.convert(None, Some(Id(200)), [0.0, 0.0]);
        let mut s = kb_domain::Stroke::new(Id(400), region, "pen", vec![[c[0] - 50.0, c[1], 1.0], [c[0] + 50.0, c[1], 1.0]]);
        s.parent = Some(Id(200));
        inked.strokes.insert(s.id, s);
        inked.rev += 1;
        let inked = Arc::new(inked);
        let view = Viewport { zoom: 1.0, ..view };
        let mut board = Board::new(cfg);
        let _ = board.frame(&inked, &view, None, &theme, &Ui { selected: &empty, ..Ui::default() }, 9.0);
        assert_eq!(board.strokes_near([0.0, 0.0], 10.0), [Id(400)]);
    }
}
