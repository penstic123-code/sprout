//! 连线这一遍：当前空间和每个展开的框里的线，两头都是这一帧画出来的矩形。
//! 线画在两头的代表之间（lift.rs）：悬停的框的合并线拆回真实的线（space.md 规则 4、8）；关系线和合并线一起按预算挑（budget.rs），
//! 留下的才换走法、画弯线（line-bend.md）、批注和把手；树状图另画父子线（tree_lines.rs）。返回这一帧的线供命中。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Bend, Id, RelationKind, RelationStatus, Snapshot};
use kb_motion::{Motion, ease::lerp};
use kb_theme::{EdgeStyle, Lod};

use super::{
    Cx, Layers,
    drawn::Drawn,
    hits::{EdgeDest, EdgeTag},
};
use crate::{
    budget::{self, Candidate},
    draw::{Point, Prim, Rect, contains, overlaps},
    edge::{self, End},
    edge_hit::{self, EdgeLine},
    lift::{Kind, Lift, Lifted},
    route,
    space::{Shown, style_of},
};

/// 一个候选画的是什么（和预算的候选同下标）。
enum Wanted<'a> {
    /// 关系线：关系、两头、线型、换代表的结果。
    Real(usize, &'a End, &'a End, EdgeStyle, &'a Lifted),
    /// 合并线：两头、合了几条、换代表的结果。
    Bundle(&'a End, &'a End, u32, &'a Lifted),
}

/// snap 是缓存那份快照（线的命中记着它，`EdgeLine.rel` 指它）。
/// chalk：深色材质的框（空间号 → 粉笔白，board/cards.rs `chalk`），框里的线换成它，透明度照原样。
/// far_t：与卡片同步的近看 ↔ 远看连续过渡进度（0 = 近看，1 = 远看）。
/// 返回（这一帧画出来的线，R7 屏幕边缘去处签）。
#[allow(clippy::too_many_arguments)]
pub fn paint(cx: &Cx, lift: &Lift, drawn: &Drawn, shown: &Shown, snap: &Arc<Snapshot>, chalk: &HashMap<usize, kb_theme::Rgba>, far_t: f32, edge_sel: &mut Motion<f32>, layers: &mut Layers) -> (edge_hit::Lines, Vec<EdgeTag>) {
    let (sp, theme, ui, view, dpr) = (cx.sp, cx.theme, cx.ui, cx.view, cx.dpr);
    let far = far_t >= 0.5;
    // R7：选中对象 + 停满 [edge] hover_delay 的悬停对象，扫过不闪。
    let focus_items: HashSet<usize> = ui.selected.iter().chain(cx.active_hover.iter()).filter_map(|id| sp.at.get(id).copied()).collect();
    let near: HashSet<Id> = focus_items.iter().map(|&k| sp.items[k].node).collect();
    let dim_others = !near.is_empty() || ui.selected_edge.is_some();
    let dim = theme.edge.dim_alpha;
    // 全景的候选通常和可见卡片数接近。空白板或没有线时不分配。
    let estimate = drawn.touched().len().next_power_of_two().min(lift.line_count());
    let mut wanted = Vec::with_capacity(estimate);
    let mut candidates = Vec::with_capacity(estimate);
    let real_of = |k: usize| sp.ancestors(k).find(|&x| drawn.get(x).is_some());
    // 走法是 lift.rs 平移好的，存的是线所在空间的局部坐标：换到当前空间再到屏幕。
    // 树状图里被拉出来的空间位置是临时的，没有走法（route::line 按两头直接走）。
    let path_of = |l: &Lifted| -> Option<Vec<Point>> {
        let place = shown.place_in(l.space).filter(|_| !l.path.is_empty())?;
        Some(l.path.iter().map(|p| view.to_screen(place.map([p[0] as f64, p[1] as f64])).map(|x| x as f32)).collect())
    };
    // 折线的圆角和没有走法时拐弯处的距离是世界单位，跟着缩放。
    let zf = cx.zoom as f32;
    let (corner, stub) = (theme.edge.corner * zf * dpr, theme.edge.stub * zf * dpr);
    // 远看（中间档、地图档）所有线按 far_t 连续向浅墨与细线（[edge.far]）过渡，与卡片交叉淡化同步、避免跨阈值突跳。
    let fl = &theme.edge.far;
    let restyle = |s: EdgeStyle| {
        if far_t <= 0.0 {
            s
        } else {
            EdgeStyle { color: lerp(&s.color, &fl.color, far_t), width: lerp(&s.width, &fl.width, far_t), ..s }
        }
    };
    let bundle_style = if far_t <= 0.0 {
        theme.edge.bundle.clone()
    } else {
        kb_theme::Bundle {
            color: lerp(&theme.edge.bundle.color, &fl.color, far_t),
            width: lerp(&theme.edge.bundle.width, &fl.width, far_t),
            deepen: lerp(&theme.edge.bundle.deepen, &0.0, far_t),
            weight: theme.edge.bundle.weight,
        }
    };
    // 只从这一帧画出来的子项找它是 a 端的线，不扫全部。
    for l in drawn.touched().iter().flat_map(|&k| lift.from(k, sp.items[k].space)) {
        let (Some(a), Some(b)) = (drawn.get(l.a), drawn.get(l.b)) else { continue };
        match &l.kind {
            Kind::Real { rel: r, style, sure } => {
                let rel = &snap.relations[*r];
                let picked = ui.selected_edge.is_some_and(|k| k.is(rel));
                candidates.push(Candidate {
                    a: a.at,
                    b: b.at,
                    near: picked || near.contains(&rel.from) || near.contains(&rel.to),
                    suggested: rel.status == RelationStatus::Suggested,
                    confirmed: *sure,
                    weight: style.weight,
                    reach: 0.0,
                    tie: (0, 0),
                });
                wanted.push(Wanted::Real(*r, a, b, *style, l));
            }
            Kind::Bundle { rels, top } => {
                let rels = lift.rels(rels);
                let hot = focus_items.contains(&l.a) || focus_items.contains(&l.b);
                if hot {
                    let mut split = false;
                    for &r in rels {
                        let rel = &snap.relations[r];
                        let ends = (sp.owner.get(&rel.from).and_then(|&k| real_of(k)), sp.owner.get(&rel.to).and_then(|&k| real_of(k)));
                        if let (Some(x), Some(y)) = ends
                            && x != y
                            && (x != l.a || y != l.b)
                            && (x != l.b || y != l.a)
                            && let Some(style) = style_of(theme, rel)
                            && let (Some(ea), Some(eb)) = (drawn.get(x), drawn.get(y))
                        {
                            candidates.push(Candidate { a: ea.at, b: eb.at, near: true, suggested: false, confirmed: true, weight: style.weight, reach: 0.0, tie: (0, 0) });
                            wanted.push(Wanted::Real(r, ea, eb, style, l));
                            split = true;
                        }
                    }
                    if split {
                        continue;
                    }
                }
                if *top || hot {
                    let span = |r: Rect| (r[2] - r[0]) + (r[3] - r[1]);
                    candidates.push(Candidate { a: a.at, b: b.at, near: hot, suggested: false, confirmed: true, weight: bundle_style.weight, reach: span(a.rect).min(span(b.rect)), tie: (l.a, l.b) });
                    wanted.push(Wanted::Bundle(a, b, rels.len() as u32, l));
                }
            }
        }
    }
    // 走法只给留下的线换到屏幕：候选是看得见的卡上所有的线（远看几千条），预算只留一两百条（near 绝不截断）。
    let (mut bundles, reals): (Vec<usize>, Vec<usize>) = budget::pick(&candidates, theme.edge.budget as usize).into_iter().partition(|&i| matches!(wanted[i], Wanted::Bundle(..)));
    // 合并线先画（垫在关系线下面），彼此按候选的先后：名次变了叠放不跟着换。
    bundles.sort_unstable();
    for i in bundles {
        let Wanted::Bundle(a, b, count, l) = &wanted[i] else { continue };
        let is_near = candidates[i].near;
        let bstyle = if dim_others && !is_near {
            kb_theme::Bundle { color: bundle_style.color.with_alpha(bundle_style.color.0[3] * dim), ..bundle_style.clone() }
        } else {
            bundle_style.clone()
        };
        if let Some((pts, _)) = route::line(path_of(l).as_deref(), a.rect, b.rect, stub, None) {
            let seed = snap.instances[sp.items[l.a].inst].id.seed() ^ snap.instances[sp.items[l.b].inst].id.seed();
            edge::bundle(layers.lines_in(far, l.space, cx.cur), a, b, &pts, *count, &bstyle, &theme.pencil, zf, dpr, seed, corner);
        }
    }
    let mut edge_lines = Vec::new();
    for i in reals {
        let Wanted::Real(r, a, b, style, l) = &wanted[i] else { continue };
        let is_near = candidates[i].near;
        let path = path_of(l);
        let rel = &snap.relations[*r];
        let seed = rel.from.seed() ^ rel.to.seed().rotate_left(17);
        // 手动弯法（design/line-bend.md）：正在拖的线挪到界面给的点，其余按快照里记在两头中心弦上的弯法；没弯过的照后台走法。
        let dragging = ui.bend.filter(|(k, _)| matches!(rel.kind, RelationKind::Semantic(_)) && k.is(rel)).map(|(_, p)| p);
        let stored = snap.bends.get(&Bend::id_of(rel.from, rel.to, &rel.kind)).and_then(|bd| bd.at).map(|at| Bend::point(a.at, b.at, at));
        let bend = dragging.or(stored);
        let Some((pts, through)) = route::line(path.as_deref(), a.rect, b.rect, stub, bend) else { continue };
        let lines = layers.lines_in(far, l.space, cx.cur);
        let selected = ui.selected_edge.is_some_and(|k| matches!(rel.kind, RelationKind::Semantic(_)) && k.is(rel));
        let sel_key = Bend::id_of(rel.from, rel.to, &rel.kind).seed();
        let sel_t = if matches!(rel.kind, RelationKind::Semantic(_)) {
            edge_sel.drive(sel_key, if selected { 1.0 } else { 0.0 }, theme.transition("hover"), cx.now)
        } else {
            0.0
        };
        let st = restyle(*style);
        let st = chalk.get(&l.space).map_or(st, |c| EdgeStyle { color: c.with_alpha(st.color.0[3]), ..st });
        let st = if sel_t > 0.0 {
            EdgeStyle { color: lerp(&st.color, &theme.edit.marquee.color, sel_t), width: lerp(&st.width, &(st.width + st.dot * 0.5), sel_t), ..st }
        } else if dim_others && !is_near {
            EdgeStyle { color: st.color.with_alpha(st.color.0[3] * dim), ..st }
        } else {
            st
        };
        edge::paint(lines, a, b, &pts, &st, &theme.pencil, zf, dpr, seed, corner);
        // 批注、命中和弯线把手只给语义关系：connect 能改的只有它（包含的批注写不进库，引用来自正文，空间父子来自位置）。
        let RelationKind::Semantic(_) = &rel.kind else { continue };
        let mut line = EdgeLine { rel: *r, path: pts, ends: [a.at, b.at], through, handle: through, bent: bend.is_some() };
        let fade = a.opacity.min(b.opacity) * if dim_others && !is_near { dim } else { 1.0 };
        let desk = theme.global.background;
        let note = if ui.note_edit.is_some_and(|k| k.is(rel)) {
            edge::note(lines, None, line.mid(), &theme.edge, desk, fade, zf, dpr)
        } else {
            cx.basis.notes.get(r).and_then(|n| edge::note(lines, Some(n), line.mid(), &theme.edge, desk, fade, zf, dpr))
        };
        // 批注盖着曲线中点：把手挪到批注外面（连命中范围一起让开），批注那块归写批注（design/line-bend.md）。
        if let Some(rect) = note {
            line.handle = line.past(rect, theme.edge.handle_hit * dpr);
        }
        // 把手：选中该线、鼠标靠近或正在拖时出一个小墨点，画在最上层；建议线没有（中点放确认 / 拒绝按钮）。
        let h = line.handle;
        let near_h = ui.cursor.is_some_and(|c| (c[0] - h[0]).hypot(c[1] - h[1]) <= theme.edge.handle_hit * dpr);
        if rel.status != RelationStatus::Suggested && (selected || dragging.is_some() || (cx.level == Lod::Card && near_h)) {
            let k = theme.edge.handle_radius * dpr;
            let color = if sel_t > 0.0 { lerp(&theme.edge.handle_color, &theme.edit.marquee.color, sel_t) } else { theme.edge.handle_color };
            layers.top.push(Prim::Fill { rect: [h[0] - k, h[1] - k, h[0] + k, h[1] + k], radius: k, corner: 1.0, color: color.alpha(fade) });
        }
        edge_lines.push(line);
    }
    let tags = if !focus_items.is_empty() && ui.focus.is_none() {
        offscreen_tags(cx, &focus_items, drawn, snap, chalk, far_t, layers)
    } else {
        Vec::new()
    };
    (edge_hit::Lines { lines: edge_lines, tolerance: theme.edge.hover * dpr, handle_hit: theme.edge.handle_hit * dpr, snap: Some(snap.clone()) }, tags)
}

/// R7 屏外关系短线与屏幕边缘去处签：同地图屏外画指向目标交点的短线 + 去处签；跨地图只出去处签不画长线。
fn offscreen_tags(cx: &Cx, focus_items: &HashSet<usize>, drawn: &Drawn, snap: &Snapshot, chalk: &HashMap<usize, kb_theme::Rgba>, far_t: f32, layers: &mut Layers) -> Vec<EdgeTag> {
    let (sp, theme, view, dpr) = (cx.sp, cx.theme, cx.view, cx.dpr);
    let margin = theme.edge.edge_margin * dpr;
    let inner = [cx.screen[0] + margin, cx.screen[1] + margin, cx.screen[2] - margin, cx.screen[3] - margin];
    if inner[2] <= inner[0] || inner[3] <= inner[1] {
        return Vec::new();
    }
    let stub_len = theme.edge.edge_stub * dpr;
    let bucket_step = (theme.ui_style("edge_tag", &[]).size[1] * dpr).max(1.0);
    let mut grouped: HashMap<(u8, Option<String>, i32), EdgeTag> = HashMap::new();
    let mut seen_nodes: HashSet<(usize, Id)> = HashSet::new();
    for &src_k in focus_items {
        let Some(src_end) = drawn.get(src_k) else { continue };
        let src_node = sp.items[src_k].node;
        for rel in &snap.relations {
            if rel.status != RelationStatus::Confirmed || rel.kind.is_structure() || rel.from == rel.to {
                continue;
            }
            let other_node = if rel.from == src_node {
                rel.to
            } else if rel.to == src_node {
                rel.from
            } else {
                continue;
            };
            if !seen_nodes.insert((src_k, other_node)) {
                continue;
            }
            // 另一头在这一帧已经在屏上画出来了，不需要去处签。
            if let Some(&ok) = sp.owner.get(&other_node)
                && let Some(vis) = sp.ancestors(ok).find(|&x| drawn.get(x).is_some())
                && drawn.get(vis).is_some_and(|e| overlaps(e.rect, cx.screen, 0.0))
            {
                continue;
            }
            let Some(other_n) = snap.nodes.get(&other_node).filter(|n| !n.status.retired()) else { continue };
            // 判断另一头在同地图还是另一张地图：先找同地图的实例，再找任意已摆实例。
            let same_map = |inst: &kb_domain::Instance| -> bool {
                if cx.cur == 0 {
                    kb_domain::board::on_map(snap, inst)
                } else {
                    sp.at.get(&inst.id).is_some_and(|&k| sp.ancestors(k).any(|a| sp.items[a].frame == Some(cx.cur)))
                }
            };
            let mut inst_same = None;
            let mut inst_any = None;
            for k in sp.node_items(other_node) {
                let Some(i) = snap.instance(snap.instances[sp.items[k].inst].id) else { continue };
                if same_map(i) {
                    inst_same = Some(i);
                    break;
                }
                if inst_any.is_none() && (!kb_domain::shelf::holds(i) || kb_domain::board::map_of(snap, i).is_some()) {
                    inst_any = Some(i);
                }
            }
            let inst_any = inst_same.or(inst_any);
            let Some(other_inst) = inst_any else { continue };
            let is_frame = sp.at.get(&other_inst.id).is_some_and(|&k| sp.items[k].frame.is_some()) || kb_domain::board::is_board(other_n);
            let label = dest_label(snap, other_inst, other_n, theme);
            if inst_same.is_some()
                && let Some(&ok) = sp.at.get(&other_inst.id)
            {
                let world = sp.pos_in(snap, ok, cx.cur);
                let to = view.to_screen(world).map(|v| v as f32);
                let Some((edge_pt, side)) = clip_ray(src_end.at, to, inner) else { continue };
                // 画一截指向目标的边缘短线 + 端点小圆点。
                let dx = to[0] - src_end.at[0];
                let dy = to[1] - src_end.at[1];
                let len = dx.hypot(dy);
                if len > 0.0
                    && let Some(raw_st) = style_of(theme, rel)
                {
                    let fl = &theme.edge.far;
                    let st = if far_t <= 0.0 {
                        raw_st
                    } else {
                        EdgeStyle { color: lerp(&raw_st.color, &fl.color, far_t), width: lerp(&raw_st.width, &fl.width, far_t), ..raw_st }
                    };
                    let st = chalk.get(&sp.items[src_k].space).map_or(st, |c| EdgeStyle { color: c.with_alpha(st.color.0[3]), ..st });
                    let ux = dx / len;
                    let uy = dy / len;
                    let start = [edge_pt[0] - ux * stub_len, edge_pt[1] - uy * stub_len];
                    layers.top.push(Prim::Line { points: vec![start, edge_pt], color: st.color.0, width: st.width * dpr });
                    let dot = st.dot * dpr;
                    if dot > 0.0 {
                        layers.top.push(Prim::Fill { rect: [edge_pt[0] - dot, edge_pt[1] - dot, edge_pt[0] + dot, edge_pt[1] + dot], radius: dot, corner: 1.0, color: st.color.0 });
                    }
                }
                let coord = if side < 2 { edge_pt[1] } else { edge_pt[0] };
                let key = (side, None, (coord / bucket_step).round() as i32);
                let dest = EdgeDest { node: other_node, inst: Some(other_inst.id), is_frame, map_name: None, label };
                push_dest(&mut grouped, key, edge_pt, side, dest);
            } else {
                // 跨地图：不画长线，只出屏幕边缘去处签。
                let map_name = other_map_name(snap, other_inst, cx.cur);
                let edge_pt = [inner[2], src_end.at[1].clamp(inner[1], inner[3])];
                let side = 1u8;
                let key = (side, Some(map_name.clone()), (edge_pt[1] / bucket_step).round() as i32);
                let dest = EdgeDest { node: other_node, inst: Some(other_inst.id), is_frame, map_name: Some(map_name), label };
                push_dest(&mut grouped, key, edge_pt, side, dest);
            }
        }
    }
    let mut tags: Vec<EdgeTag> = grouped.into_values().collect();
    tags.sort_by(|a, b| a.side.cmp(&b.side).then(a.at[1].total_cmp(&b.at[1])).then(a.at[0].total_cmp(&b.at[0])));
    tags
}

fn push_dest(grouped: &mut HashMap<(u8, Option<String>, i32), EdgeTag>, key: (u8, Option<String>, i32), at: Point, side: u8, dest: EdgeDest) {
    let entry = grouped.entry(key).or_insert_with(|| EdgeTag { at, side, dests: Vec::new() });
    if !entry.dests.iter().any(|d| d.node == dest.node) {
        entry.dests.push(dest);
    }
}

/// 目的地路径文案："父区域 › 卡名"，没有父区域就只写卡名。
fn dest_label(snap: &Snapshot, inst: &kb_domain::Instance, node: &kb_domain::Node, theme: &kb_theme::Theme) -> String {
    let title = theme.shown_title(&node.title).0;
    let parent = inst
        .parent
        .and_then(|p| snap.instance(p))
        .and_then(|pi| snap.nodes.get(&pi.node))
        .map(|pn| theme.shown_title(&pn.title).0)
        .filter(|s| !s.is_empty());
    match parent {
        Some(p) => format!("{p} › {title}"),
        None => title.to_string(),
    }
}

/// 跨地图的目标所在地图名：在架子上取最外层框标题，否则在主地图上写"主地图"。
fn other_map_name(snap: &Snapshot, inst: &kb_domain::Instance, cur: usize) -> String {
    if cur != 0 && kb_domain::board::on_map(snap, inst) {
        return "主地图".to_string();
    }
    kb_layout::space::ancestors(snap, inst.id)
        .last()
        .and_then(|top| snap.nodes.get(&top.node))
        .map(|n| n.title.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or("另一张地图")
        .to_string()
}

/// 射线 `from -> to` 与矩形 `r` 边缘的交点及所在边（0=左, 1=右, 2=上, 3=下）；`to` 在 `r` 内时返回 None。
fn clip_ray(from: Point, to: Point, r: Rect) -> Option<(Point, u8)> {
    if contains(r, to) {
        return None;
    }
    let start = [from[0].clamp(r[0], r[2]), from[1].clamp(r[1], r[3])];
    let (dx, dy) = (to[0] - start[0], to[1] - start[1]);
    let mut best_t = f32::INFINITY;
    let mut hit: Option<(Point, u8)> = None;
    let mut try_hit = |t: f32, pt: Point, side: u8| {
        if t >= 0.0 && t <= 1.0 && t < best_t {
            best_t = t;
            hit = Some((pt, side));
        }
    };
    if dx < 0.0 {
        let t = (r[0] - start[0]) / dx;
        let y = start[1] + dy * t;
        if y >= r[1] && y <= r[3] {
            try_hit(t, [r[0], y], 0);
        }
    } else if dx > 0.0 {
        let t = (r[2] - start[0]) / dx;
        let y = start[1] + dy * t;
        if y >= r[1] && y <= r[3] {
            try_hit(t, [r[2], y], 1);
        }
    }
    if dy < 0.0 {
        let t = (r[1] - start[1]) / dy;
        let x = start[0] + dx * t;
        if x >= r[0] && x <= r[2] {
            try_hit(t, [x, r[1]], 2);
        }
    } else if dy > 0.0 {
        let t = (r[3] - start[1]) / dy;
        let x = start[0] + dx * t;
        if x >= r[0] && x <= r[2] {
            try_hit(t, [x, r[3]], 3);
        }
    }
    hit
}
