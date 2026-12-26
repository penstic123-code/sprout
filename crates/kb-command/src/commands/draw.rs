//! draw：在白板上画一条笔迹（design/ink.md「AI 画画」）。手画抬笔后落库走它（直接给 points），AI 用高层的 shape：
//! 给卡画下划线、圈、框，从一处到另一处画箭头（可带手写字），贴贴纸，画标准形状或自由路径。
//! 和卡有关的都记成 fit 笔迹：anchor 是成员卡片矩形的并，画的时候九宫格映射到卡现在的矩形，卡动了跟着走。
//! 命令层不知道卡在屏幕上多大（那是主题和排版的事），没有 size 时按标称大小算，映射时边距保持不变，所以框总是贴着卡。

use std::sync::LazyLock;

use kb_domain::{page_anchor::PageAnchor, shape, Change, Id, Instance, Snapshot, Stroke};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id, notes::node_id};

pub struct Draw;

/// 框、圈、下划线离卡的空隙，箭头两头离卡边的空隙（世界单位）。
const GAP: f64 = 12.0;

/// 画笔、色板、贴纸名单：assets/draw.toml 是唯一来源（kb-theme 加载时核对主题里每个名字都有）；
/// 写进 schema 的枚举，AI 写错的名字在校验时就报错，不会存成笔迹再静默当 pen 画。
#[derive(Deserialize)]
struct DrawNames {
    brushes: Vec<String>,
    colors: Vec<String>,
    decos: Vec<String>,
    sticker: Stickers,
}

/// 贴纸怎么贴：[sticker] 是默认，[sticker.<名>] 只写和默认不同的（大小、贴在卡的哪里、斜多少）。
#[derive(Deserialize)]
struct Stickers {
    size: f64,
    at: String,
    tilt: f64,
    #[serde(flatten)]
    named: std::collections::HashMap<String, Sticker>,
}

#[derive(Deserialize)]
struct Sticker {
    size: Option<f64>,
    at: Option<String>,
    tilt: Option<f64>,
}

impl Stickers {
    /// (大小, 默认贴的位置, 斜度)。
    fn of(&self, name: &str) -> (f64, &str, f64) {
        let n = self.named.get(name);
        (n.and_then(|n| n.size).unwrap_or(self.size), n.and_then(|n| n.at.as_deref()).unwrap_or(&self.at), n.and_then(|n| n.tilt).unwrap_or(self.tilt))
    }
}

static LIST: LazyLock<DrawNames> = LazyLock::new(|| toml::from_str(include_str!("../../../../assets/draw.toml")).expect("draw.toml"));

fn draw_names() -> &'static DrawNames {
    &LIST
}

fn strs(v: &'static [String]) -> Vec<&'static str> {
    v.iter().map(String::as_str).collect()
}

#[derive(Deserialize)]
struct Args {
    region: Option<String>,
    /// 画在哪个空间（框的实例 id，root = 根空间）；省略 = 根空间。点和 pos 是那个空间的局部坐标。连着卡画的，空间取自卡。
    parent: Option<String>,
    shape: Option<String>,
    brush: Option<String>,
    color: Option<String>,
    size: Option<f32>,
    alpha: Option<f32>,
    #[serde(default)]
    points: Vec<Vec<f64>>,
    #[serde(default)]
    members: Vec<Id>,
    target: Option<String>,
    from: Option<String>,
    to: Option<String>,
    from_xy: Option<[f64; 2]>,
    to_xy: Option<[f64; 2]>,
    note: Option<String>,
    name: Option<String>,
    at: Option<String>,
    pos: Option<[f64; 2]>,
    #[serde(default)]
    arrow: bool,
    /// 画在编辑页上的挂点（kb_domain::page_anchor）：points 是相对挂点的页面单位，不进任何白板。
    page: Option<PageAnchor>,
}

impl Command for Draw {
    fn name(&self) -> &'static str {
        "draw"
    }

    fn schema(&self) -> Value {
        let xy = json!({ "type": "array", "items": { "type": "number" }, "description": "[x, y]" });
        obj(
            "在白板上手绘，强调、连线、批注，克制着用；画在卡上的笔迹跟卡走。shape：underline/circle/box 画在 target 卡上；arrow 从 from 到 to（或 from_xy/to_xy）；sticker 把 name 贴纸贴在 target 的 at 角或 pos；line/rect/ellipse 用 points 两点（起止或对角）；path 自由笔迹 points；不写按 points 原样画（带 name 是两点间的贴纸）。坐标是 parent 空间里的局部坐标。",
            &[
                ("shape", one_of("画什么", &["underline", "circle", "box", "arrow", "sticker", "line", "rect", "ellipse", "path"])),
                ("target", id("卡片 id 或标题（underline / circle / box / sticker）")),
                ("from", id("箭头起点卡")),
                ("to", id("箭头终点卡")),
                ("from_xy", pair("代替 from")),
                ("to_xy", pair("代替 to")),
                ("note", string("末端旁的手写字，几个字")),
                ("name", one_of("贴纸名", &strs(&draw_names().decos))),
                ("at", one_of("贴在卡哪里", &["top_left", "top_right", "bottom_left", "bottom_right", "top"])),
                ("pos", pair("贴纸中心，代替 target")),
                ("points", array("点 [x, y] 或 [x, y, 压力 0–1]", xy)),
                ("brush", one_of("画笔；可省略", &strs(&draw_names().brushes))),
                ("color", string(&format!("ink、{} 或 #rrggbb，一般省略；只影响荧光笔、水彩、贴纸平涂", draw_names().colors.join("、")))),
                ("size", json!({ "type": "number", "description": "画笔粗细的倍数，一般省略" })),
                ("alpha", json!({ "type": "number", "description": "0–1，一般省略" })),
                ("parent", id("框实例 id，root 或省略 = 根空间；连着卡画的取卡所在空间")),
                ("region", id("白板（区域、子白板或地图的 id 或名字），省略取卡所在的")),
                ("members", array("跟着的实例 id（手画的圈）", json!({ "type": "string", "description": "实例 id" }))),
                ("arrow", json!({ "type": "boolean", "description": "末端画箭头" })),
                ("page", json!({ "type": "object", "description": "编辑页手画：{ note, at, home }，points 相对挂点；给了不画进白板" })),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let snap = cx.snap;
        // 卡的外框按量出来的真大小（measure.rs；框按几何）；用到才量。
        let spaces = std::cell::OnceCell::new();
        let rect = |i: &Instance| bounds(i, spaces.get_or_init(|| cx.geo().spaces(snap)).size(i.id));
        if let Some(b) = a.brush.as_deref()
            && !draw_names().brushes.iter().any(|n| n == b)
        {
            return Err(format!("不认识的画笔：{b}"));
        }
        if let Some(p) = a.from_xy {
            super::check_pos(p)?;
        }
        if let Some(p) = a.to_xy {
            super::check_pos(p)?;
        }
        if let Some(p) = a.pos {
            super::check_pos(p)?;
        }
        if let Some(v) = a.size
            && (!v.is_finite() || v <= 0.0)
        {
            return Err("粗细必须是有限正数".into());
        }
        if let Some(v) = a.alpha
            && !(0.0..=1.0).contains(&v)
        {
            return Err("透明度必须在 0 到 1 之间".into());
        }
        // 白板按 target.rs 认（区域、子白板、地图）；认不出报错。
        let board = a.region.as_deref().map(|r| crate::target::find(snap, cx.settings, r)?.ok_or_else(|| crate::target::unknown(r))).transpose()?;
        let card = |s: &str| instance(snap, s, board);
        let pts: Vec<[f64; 3]> = a
            .points
            .iter()
            .map(|p| match p.as_slice() {
                [x, y] if x.is_finite() && y.is_finite() => Ok([*x, *y, 1.0]),
                [x, y, z] if x.is_finite() && y.is_finite() && z.is_finite() => Ok([*x, *y, *z]),
                [_, _] | [_, _, _] => Err("点的坐标必须是有限数".to_string()),
                _ => Err("点要写成 [x, y] 或 [x, y, 压力]".to_string()),
            })
            .collect::<Result<_, _>>()?;
        let two = || match pts.as_slice() {
            [p, q, ..] => Ok(([p[0], p[1]], [q[0], q[1]])),
            _ => Err("要两个点".to_string()),
        };
        let mut cards: Vec<&Instance> = Vec::new();
        let mut s = Stroke::new(new_id(), Id(0), a.brush.as_deref().unwrap_or("pen"), Vec::new());
        match a.shape.as_deref() {
            None => {
                if pts.len() < 2 {
                    return Err("笔迹至少要两个点".into());
                }
                if let Some(name) = a.name.as_deref()
                    && !draw_names().decos.iter().any(|n| n == name)
                {
                    return Err(format!("不认识的贴纸：{name}"));
                }
                s.points = pts.clone();
                // 手放的贴纸：两点就是贴纸的横轴。
                s.deco = a.name.clone();
            }
            Some(sh @ ("underline" | "circle" | "box")) => {
                let i = card(a.target.as_deref().ok_or("要写 target")?)?;
                let r = rect(i);
                s.points = match sh {
                    "underline" => shape::line([r[0], r[3] + GAP / 2.0], [r[2], r[3] + GAP / 2.0]),
                    "box" => shape::rect(grow(r, GAP)),
                    // 椭圆要把矩形的四个角也圈进去：半轴是半宽、半高乘 √2。
                    _ => {
                        let (mx, my, hx, hy) = ((r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0, (r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0);
                        let k = std::f64::consts::SQRT_2;
                        shape::ellipse([mx - hx * k - GAP, my - hy * k - GAP, mx + hx * k + GAP, my + hy * k + GAP])
                    }
                };
                if sh == "underline" && a.brush.is_none() {
                    s.tool = "marker".into();
                }
                cards.push(i);
            }
            Some("arrow") => {
                let from = a.from.as_deref().map(card).transpose()?;
                let to = a.to.as_deref().map(card).transpose()?;
                let end = |i: Option<&Instance>, xy: Option<[f64; 2]>| i.map(|i| center(rect(i))).or(xy).ok_or("箭头要写 from / to（或 from_xy / to_xy）".to_string());
                let (mut p, mut q) = (end(from, a.from_xy)?, end(to, a.to_xy)?);
                // 连卡时两头停在卡边外 GAP 处，不压在卡上。
                if let Some(i) = from {
                    p = exit(rect(i), p, q);
                }
                if let Some(i) = to {
                    q = exit(rect(i), q, p);
                }
                // 手画的箭头微微弯：中点往一侧偏杆长的一成。
                let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                let mid = [(p[0] + q[0]) / 2.0 - dy * 0.1, (p[1] + q[1]) / 2.0 + dx * 0.1];
                s.points = vec![[p[0], p[1], 1.0], [mid[0], mid[1], 1.0], [q[0], q[1], 1.0]];
                s.arrow = true;
                cards.extend(from.into_iter().chain(to));
            }
            Some("sticker") => {
                let name = a.name.clone().ok_or("要写贴纸名 name")?;
                if !draw_names().decos.contains(&name) {
                    return Err(format!("不认识的贴纸：{name}"));
                }
                let (size, home, tilt) = draw_names().sticker.of(&name);
                let c = match (a.target.as_deref(), a.pos) {
                    (Some(t), _) => {
                        let i = card(t)?;
                        cards.push(i);
                        corner(rect(i), a.at.as_deref().unwrap_or(home))
                    }
                    (None, Some(p)) => p,
                    _ => return Err("贴纸要写 target 或 pos".into()),
                };
                // 胶带斜一点贴，像手贴的。
                let (ux, uy) = (tilt.cos() * size / 2.0, tilt.sin() * size / 2.0);
                s.points = vec![[c[0] - ux, c[1] - uy, 1.0], [c[0] + ux, c[1] + uy, 1.0]];
                s.deco = Some(name);
            }
            Some("line") => {
                let (p, q) = two()?;
                s.points = shape::line(p, q);
            }
            Some(sh @ ("rect" | "ellipse")) => {
                let (p, q) = two()?;
                let r = [p[0].min(q[0]), p[1].min(q[1]), p[0].max(q[0]), p[1].max(q[1])];
                s.points = if sh == "rect" { shape::rect(r) } else { shape::ellipse(r) };
            }
            Some("path") => {
                if pts.len() < 2 {
                    return Err("path 至少要两个点".into());
                }
                s.points = smooth(&pts);
            }
            Some(other) => return Err(format!("不认识的 shape：{other}")),
        }
        s.arrow |= a.arrow;
        s.label = a.note.filter(|n| !n.is_empty());
        s.color = a.color.filter(|c| c != "ink");
        // 颜色不在 schema 里枚举（还能写 #rrggbb），名字在这里核对：AI 写错的名字报错，不存成笔迹再静默画成墨色。
        if let Some(c) = s.color.as_deref().filter(|c| !draw_names().colors.iter().any(|n| n == c) && !hex(c)) {
            return Err(format!("不认识的颜色：{c}"));
        }
        s.size = a.size.filter(|v| *v > 0.0);
        s.alpha = a.alpha.map(|v| v.clamp(0.0, 1.0));
        // 空间：连着卡的取卡所在的空间（几张卡要在同一个空间，坐标才是一套）；否则看 parent 参数。
        if let Some(first) = cards.first() {
            if cards.iter().any(|i| i.parent != first.parent) {
                return Err("两头要在同一个空间".into());
            }
            s.parent = first.parent;
        }
        let frame = match (cards.is_empty(), a.parent.as_deref()) {
            (true, Some(p)) => super::frame(snap, p, None)?,
            _ => None,
        };
        s.parent = frame.map_or(s.parent, |f| Some(f.id));
        if let Some(page) = a.page {
            // 编辑页上的笔迹：不在任何白板上，挂在笔记上（region 用 Id(0)，stroke 表不改）。
            if !snap.nodes.contains_key(&page.note) {
                return Err("找不到这篇笔记".into());
            }
            s.page = Some(page);
            let id = s.id;
            return Ok(Plan::write(vec![Change::Stroke { before: None, after: Some(s) }], json!({ "stroke": id })));
        }
        s.region = match (cards.first(), frame, board) {
            (Some(i), _, _) => i.region,
            (None, Some(f), _) => f.region,
            (None, None, Some(b)) => {
                s.parent = b.parent();
                b.region()
            }
            // 没给白板：落在用户眼前那块，没开软件是主地图（target.rs）；笔迹不随它建区域。
            (None, None, None) => match crate::target::space(cx, None, None)? {
                (b, made) if made.is_empty() => {
                    s.parent = b.parent();
                    b.region()
                }
                _ => return Err("还没有白板".into()),
            },
        };
        let union = |b: [f64; 4], r: [f64; 4]| [b[0].min(r[0]), b[1].min(r[1]), b[2].max(r[2]), b[3].max(r[3])];
        if !cards.is_empty() {
            s.members = cards.iter().map(|i| i.id).collect();
            // 参照框按卡的真大小，画的时候再按真实矩形映射。
            s.anchor = cards.iter().map(|i| rect(i)).reduce(union);
            s.fit = true;
        } else if !a.members.is_empty() {
            // 手画的圈：成员中心的外接框。
            let found: Vec<&Instance> = a.members.iter().filter_map(|m| snap.instance(*m)).collect();
            s.anchor = found.iter().map(|i| [i.pos[0], i.pos[1], i.pos[0], i.pos[1]]).reduce(union);
            s.members = found.iter().map(|i| i.id).collect();
        }
        let id = s.id;
        Ok(Plan::write(vec![Change::Stroke { before: None, after: Some(s) }], json!({ "stroke": id })))
    }
}

/// "#rrggbb" 或 "#rrggbbaa"。
fn hex(c: &str) -> bool {
    c.strip_prefix('#').is_some_and(|h| matches!(h.len(), 6 | 8) && h.chars().all(|x| x.is_ascii_hexdigit()))
}

/// 参数里的"某张卡"：实例 id，或者卡片 id / 标题（取它在指定区域里的第一个实例，没指定区域就取任一个）。
fn instance<'s>(snap: &'s Snapshot, s: &str, board: Option<kb_domain::board::Space>) -> Result<&'s Instance, String> {
    if let Some(i) = s.parse::<Id>().ok().and_then(|id| snap.instance(id)) {
        return Ok(i);
    }
    let node = node_id(snap, s)?;
    let in_board = |i: &&Instance| board.is_none_or(|b| i.region == b.region() && b.parent().is_none_or(|f| kb_layout::space::ancestors(snap, i.id).any(|x| x.id == f)));
    kb_domain::board::placed(snap, node).find(in_board).ok_or_else(|| format!("这张卡不在白板上：{s}"))
}

fn bounds(i: &Instance, [w, h]: [f64; 2]) -> [f64; 4] {
    [i.pos[0] - w / 2.0, i.pos[1] - h / 2.0, i.pos[0] + w / 2.0, i.pos[1] + h / 2.0]
}

fn center(r: [f64; 4]) -> [f64; 2] {
    [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]
}

fn grow(r: [f64; 4], d: f64) -> [f64; 4] {
    [r[0] - d, r[1] - d, r[2] + d, r[3] + d]
}

/// 从卡中心 p 朝 toward 走，出了卡边再走 GAP 的那一点（最多走到一半，两张卡挨着时不越过对方）。
fn exit(r: [f64; 4], p: [f64; 2], toward: [f64; 2]) -> [f64; 2] {
    let (dx, dy) = (toward[0] - p[0], toward[1] - p[1]);
    let len = dx.hypot(dy).max(1e-9);
    let (hx, hy) = ((r[2] - r[0]) / 2.0, (r[3] - r[1]) / 2.0);
    // 射线碰到矩形边时走了多远：两个方向上各自碰边的距离取小的。
    let t = (if dx != 0.0 { hx / dx.abs() } else { f64::MAX }).min(if dy != 0.0 { hy / dy.abs() } else { f64::MAX }) * len;
    let d = (t + GAP).min(len / 2.0);
    [p[0] + dx / len * d, p[1] + dy / len * d]
}

fn corner(r: [f64; 4], at: &str) -> [f64; 2] {
    match at {
        "top_left" => [r[0], r[1]],
        "bottom_left" => [r[0], r[3]],
        "bottom_right" => [r[2], r[3]],
        "top" => [(r[0] + r[2]) / 2.0, r[1]],
        _ => [r[2], r[1]],
    }
}

/// 自由路径：每点和前后各一个点取平均（两端不动），AI 给的折线变顺；画的时候再按 Catmull-Rom 连成曲线。
fn smooth(p: &[[f64; 3]]) -> Vec<[f64; 3]> {
    (0..p.len()).map(|i| if i == 0 || i + 1 == p.len() { p[i] } else { [0, 1, 2].map(|j| (p[i - 1][j] + p[i][j] + p[i + 1][j]) / 3.0) }).collect()
}
