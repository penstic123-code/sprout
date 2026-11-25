//! 地名（design/visual.md「按层级显示和地图文字」）：每一团的名字标在它的中心，
//! 字号按屏幕像素固定，层级越高字越大、字距越宽。按优先级贪心避让，放不下的不画。
//! 换层、出现、消失都是"目标样式变了"，交给 kb-motion，所以换层是淡入淡出，没有单独的动画代码。
//! 和实验室 lab/map.js 同一个算法。

use std::collections::HashMap;

use kb_domain::Id;
use kb_motion::Motion;
use kb_theme::{LabelStyle, Theme};

use crate::{
    draw::{Align, Point, Prim, Rect, Text},
    cull::Ends,
    edge::End,
    measure,
    tree::Tree,
};

/// 一团地名在哪一槽：0 = 退到背景的上一层，1 = 上层，2 = 下一层……；不在任何槽就是 None。
pub fn slot(level: usize, upper: usize, levels: usize) -> Option<usize> {
    (level + 1).checked_sub(upper).filter(|s| *s <= levels)
}

/// 节点比"下一层"还深：盖 [state.deep]。
pub fn deep(level: usize, upper: usize, levels: usize) -> bool {
    level >= upper + levels
}

/// 这个节点现在可见吗（没被压成淡点）。画节点和连线预算（budget.rs 的候选）都问这一个，不各写一份。
/// 聚焦时一圈都带文字，不按层级缩。
pub fn visible(tree: &Tree, node: Id, upper: usize, levels: usize, focusing: bool) -> bool {
    focusing || !tree.level.get(&node).is_some_and(|l| deep(*l, upper, levels))
}

#[derive(Default)]
pub struct Labels {
    motion: Motion<LabelStyle>,
    /// 每个地名最后一次放下时的（槽, 候选位置），淡出时还画在那里。
    at: HashMap<u64, (usize, usize)>,
    started: bool,
}

/// 这一帧画地名要的东西。
pub struct Input<'a> {
    pub tree: &'a Tree,
    pub upper: usize,
    /// 每个节点画在哪（中心和矩形，屏幕物理像素）。
    pub ends: &'a Ends<'a>,
    /// 没淡成点的节点占的矩形：上层、下一层的地名不能盖住它们。
    pub solid: &'a [Rect],
    pub screen: Rect,
    pub dpr: f32,
    /// 区域 → 色板名。
    pub tint: &'a dyn Fn(Id) -> Option<&'a str>,
    /// 卡上写着标题（不是点级）：名字就是某张卡标题的团不再标地名，同一个名字屏幕上只写一处。
    /// 跨过点级阈值时地名淡出、卡上的字淡入，两边都是 kb-motion 的过渡，所以是一次交叉淡入淡出。
    pub titled: bool,
}

impl Labels {
    /// back：画在节点下面的（退到背景的上一层）；front：画在节点上面的。返回还有没有过渡在跑。
    pub fn frame(&mut self, input: &Input, theme: &Theme, now: f64, back: &mut Vec<Prim>, front: &mut Vec<Prim>) -> bool {
        let levels = theme.map.levels as usize;
        let gap = theme.map.gap * input.dpr;
        let spec = theme.transition("map");
        // 背景槽只和背景槽互相避让，其余槽和没淡成点的节点、彼此避让。
        let (mut taken_back, mut taken_front): (Vec<Rect>, Vec<Rect>) = (Vec::new(), input.solid.to_vec());
        for g in &input.tree.groups {
            let tint = (input.tint)(g.region);
            let named = input.titled && g.node.is_some();
            let shown = slot(g.level, input.upper, levels).filter(|_| !named).and_then(|s| Some((s, theme.map_label(s, tint)?)));
            let Some(spots) = spots(g.members.iter().filter_map(|m| input.ends.get(m))) else { continue };
            let placed = shown.and_then(|(s, style)| {
                let (w, h) = extent(&g.name, &style, input.dpr);
                let taken = if s == 0 { &mut taken_back } else { &mut taken_front };
                // 背景字只放中心；其余先中心，再这团的上方、下方。
                let tries = if s == 0 { 1 } else { spots.len() };
                let (i, r) = (0..tries).map(|i| (i, rect(spots[i], w, h, i, gap))).find(|(_, r)| {
                    overlaps(*r, input.screen) && !taken.iter().any(|t| overlaps(grow(*r, gap), *t))
                })?;
                taken.push(r);
                Some((s, i, style))
            });
            let target = match (placed, self.at.get(&g.key)) {
                (Some((s, i, style)), _) => {
                    // 刚进入某一槽：从透明开始淡入（第一帧直接到位，截图和启动不等动画）。
                    if self.started && !self.at.contains_key(&g.key) {
                        self.motion.drive(g.key, LabelStyle { opacity: 0.0, ..style }, spec, now);
                    }
                    self.at.insert(g.key, (s, i));
                    style
                }
                // 放不下、或者退出了所有槽：在原处淡出。
                (None, Some(&(s, _))) => match theme.map_label(s, tint) {
                    Some(style) => LabelStyle { opacity: 0.0, ..style },
                    None => continue,
                },
                (None, None) => continue,
            };
            let style = self.motion.drive(g.key, target, spec, now);
            let (s, i) = self.at[&g.key];
            if style.opacity <= 0.0 {
                if target.opacity <= 0.0 {
                    self.at.remove(&g.key);
                }
                continue;
            }
            let (w, h) = extent(&g.name, &style, input.dpr);
            let r = rect(spots[i], w, h, i, gap);
            paint(if s == 0 { back } else { front }, &g.name, &style, r, input.dpr);
        }
        self.started = true;
        self.motion.sweep()
    }
}

/// 一团的候选位置：成员的平均中心；成员矩形外接框的上边、下边。没有成员在板上就是 None。
fn spots<'a>(members: impl Iterator<Item = &'a End>) -> Option<[Point; 3]> {
    let (mut sum, mut n) = ([0.0f32; 2], 0.0f32);
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for e in members {
        sum = [sum[0] + e.at[0], sum[1] + e.at[1]];
        n += 1.0;
        b = [b[0].min(e.rect[0]), b[1].min(e.rect[1]), b[2].max(e.rect[2]), b[3].max(e.rect[3])];
    }
    (n > 0.0).then(|| {
        let c = [sum[0] / n, sum[1] / n];
        [c, [c[0], b[1]], [c[0], b[3]]]
    })
}

/// 第 i 个候选位置上的地名矩形：中心对准；上方的在上边再往上空 gap，下方的在下边再往下空 gap。
fn rect(p: Point, w: f32, h: f32, i: usize, gap: f32) -> Rect {
    let cy = match i {
        1 => p[1] - h / 2.0 - gap,
        2 => p[1] + h / 2.0 + gap,
        _ => p[1],
    };
    [p[0] - w / 2.0, cy - h / 2.0, p[0] + w / 2.0, cy + h / 2.0]
}

/// 地名的宽高（屏幕物理像素）：每个字的估宽加字距，高是一个字号。
fn extent(name: &str, s: &LabelStyle, dpr: f32) -> (f32, f32) {
    let n = name.chars().count() as f32;
    ((measure::width(name, s.size) + s.tracking * (n - 1.0).max(0.0)) * dpr, s.size * dpr)
}

/// 逐字摆放：draw::Text 没有字距，所以每个字一个 Text，按估宽加字距往右排。
fn paint(out: &mut Vec<Prim>, name: &str, s: &LabelStyle, r: Rect, dpr: f32) {
    let [cr, cg, cb, ca] = s.color.0;
    let color = [cr, cg, cb, ca * s.opacity];
    let mut x = r[0];
    let mut buf = [0u8; 4];
    for c in name.chars() {
        let ch: &str = c.encode_utf8(&mut buf);
        let w = measure::width(ch, s.size);
        out.push(Prim::Text(Text {
            text: ch.to_string(),
            font: s.font.0.to_string(),
            origin: [x, r[1]],
            size: s.size,
            weight: s.weight,
            line_height: 1.0,
            max_width: w,
            max_lines: 1,
            align: Align::Start,
            color,
            scale: dpr,
            turn: 0.0,
        }));
        x += (w + s.tracking) * dpr;
    }
}

fn grow(r: Rect, d: f32) -> Rect {
    [r[0] - d, r[1] - d, r[2] + d, r[3] + d]
}

fn overlaps(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && a[2] > b[0] && a[1] < b[3] && a[3] > b[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_text_layers_and_deep() {
        // 上层是第 1 层、带字两层：第 0 层退成背景字，1、2 层带字，3 层以下是淡点。
        assert_eq!([0, 1, 2, 3].map(|l| slot(l, 1, 2)), [Some(0), Some(1), Some(2), None]);
        assert_eq!(slot(0, 2, 2), None, "更上面的不再画");
        assert!(deep(3, 1, 2) && !deep(2, 1, 2));
    }
}
