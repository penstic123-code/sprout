//! 连线这一遍：当前空间和每个展开的框里的线，两头都是这一帧画出来的矩形。
//! 线画在两头的代表之间（lift.rs）：悬停的框的合并线拆回真实的线（space.md 规则 4、8）；关系线和合并线一起按预算挑（budget.rs），
//! 留下的才换走法、画弯线（line-bend.md）、批注和把手；树状图另画父子线（tree_lines.rs）。返回这一帧的线供命中。

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use kb_domain::{Bend, Id, RelationKind, RelationStatus, Snapshot, Status};
use kb_motion::{Motion, ease::lerp};
use kb_theme::{EdgeStyle, Lod};

use super::{Cx, Layers, drawn::Drawn};
use crate::{
    budget::{self, Candidate},
    draw::{Point, Prim, Rect},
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
#[allow(clippy::too_many_arguments)]
pub fn paint(cx: &Cx, lift: &Lift, drawn: &Drawn, shown: &Shown, snap: &Arc<Snapshot>, chalk: &HashMap<usize, kb_theme::Rgba>, far_t: f32, edge_sel: &mut Motion<f32>, layers: &mut Layers) -> edge_hit::Lines {
    let (sp, theme, ui, view, dpr) = (cx.sp, cx.theme, cx.ui, cx.view, cx.dpr);
    let far = far_t >= 0.5;
    let hovered_item = cx.hovered.and_then(|id| sp.at.get(&id).copied());
    let near: HashSet<Id> = ui.selected.iter().chain(cx.hovered.iter()).filter_map(|id| sp.at.get(id)).map(|&k| sp.items[k].node).collect();
    let confirmed = |id: &Id| snap.nodes.get(id).is_some_and(|n| n.status == Status::Confirmed);
    let mut wanted = Vec::new();
    let mut candidates = Vec::new();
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
            Kind::Real { rel: r, style } => {
                let rel = &snap.relations[*r];
                let picked = ui.selected_edge.is_some_and(|k| k.is(rel));
                candidates.push(Candidate {
                    a: a.at,
                    b: b.at,
                    near: picked || near.contains(&rel.from) || near.contains(&rel.to),
                    suggested: rel.status == RelationStatus::Suggested,
                    confirmed: confirmed(&rel.from) && confirmed(&rel.to),
                    weight: style.weight,
                    reach: 0.0,
                    tie: (0, 0),
                });
                wanted.push(Wanted::Real(*r, a, b, *style, l));
            }
            Kind::Bundle { rels, top } => {
                let rels = lift.rels(rels);
                let hot = hovered_item.is_some_and(|h| h == l.a || h == l.b);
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
    // 走法只给留下的线换到屏幕：候选是看得见的卡上所有的线（远看几千条），预算只留一两百条。
    let (mut bundles, reals): (Vec<usize>, Vec<usize>) = budget::pick(&candidates, theme.edge.budget as usize).into_iter().partition(|&i| matches!(wanted[i], Wanted::Bundle(..)));
    // 合并线先画（垫在关系线下面），彼此按候选的先后：名次变了叠放不跟着换。
    bundles.sort_unstable();
    for i in bundles {
        let Wanted::Bundle(a, b, count, l) = &wanted[i] else { continue };
        if let Some((pts, _)) = route::line(path_of(l).as_deref(), a.rect, b.rect, stub, None) {
            let seed = snap.instances[sp.items[l.a].inst].id.seed() ^ snap.instances[sp.items[l.b].inst].id.seed();
            edge::bundle(layers.lines_in(far, l.space, cx.cur), a, b, &pts, *count, &bundle_style, &theme.pencil, zf, dpr, seed, corner);
        }
    }
    let mut edge_lines = Vec::new();
    for i in reals {
        let Wanted::Real(r, a, b, style, l) = &wanted[i] else { continue };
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
        } else {
            st
        };
        edge::paint(lines, a, b, &pts, &st, &theme.pencil, zf, dpr, seed, corner);
        // 批注、命中和弯线把手只给语义关系：connect 能改的只有它（包含的批注写不进库，引用来自正文，空间父子来自位置）。
        let RelationKind::Semantic(_) = &rel.kind else { continue };
        let mut line = EdgeLine { rel: *r, path: pts, ends: [a.at, b.at], through, handle: through, bent: bend.is_some() };
        let fade = a.opacity.min(b.opacity);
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
        let near = ui.cursor.is_some_and(|c| (c[0] - h[0]).hypot(c[1] - h[1]) <= theme.edge.handle_hit * dpr);
        if rel.status != RelationStatus::Suggested && (selected || dragging.is_some() || (cx.level == Lod::Card && near)) {
            let k = theme.edge.handle_radius * dpr;
            let color = if sel_t > 0.0 { lerp(&theme.edge.handle_color, &theme.edit.marquee.color, sel_t) } else { theme.edge.handle_color };
            layers.top.push(Prim::Fill { rect: [h[0] - k, h[1] - k, h[0] + k, h[1] + k], radius: k, corner: 1.0, color: color.alpha(fade) });
        }
        edge_lines.push(line);
    }
    edge_hit::Lines { lines: edge_lines, tolerance: theme.edge.hover * dpr, handle_hit: theme.edge.handle_hit * dpr, snap: Some(snap.clone()) }
}
