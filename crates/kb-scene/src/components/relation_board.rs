//! 关系白板组件怎么画（roadmap P6 包 ②）：一组节点（胶囊，复用卡片皮肤 pill）和带类型的连线，
//! 位置由 kb-layout 的布局算（数据里只存布局名）。连线样式取主题 `[edge.<关系类型>]`，没有就用 `[edge.semantic]`，
//! 类型名写在线中间；组件自己的底和字取 `[component.relation_board]`，它的 `scale` 是节点相对皮肤的缩放。
//! 节点多到放不下时整体（间距和节点）一起缩小，不会叠在一起。引用了卡片的节点看上去是正式的，只有标签的是草稿样（虚线、淡）。
//! 白板上的组件和聊天里的预览卡都走这里，只是尺寸单位不同。布局在解析时算一次（解析在后台，见 components/mod.rs），每帧只摆进矩形。

use std::{collections::HashMap, sync::Arc};

use kb_domain::{
    relation_board::{self, RelationBoard},
    Id,
};
use kb_layout::{Edge, Input, Node};
use kb_theme::{Lod, NodePatch, Theme};

use crate::{
    components::{BuildCx, Component, Hit},
    content::Content,
    draw::{Align, Prim, Rect, centre},
    edge::{self, End},
    node::NodeView,
    painter::Painter,
    path, route,
};

/// 解析好的关系白板：数据和单位间距下每个节点的位置（和 rb.nodes 同序）。
struct Board {
    rb: RelationBoard,
    pos: Vec<[f64; 2]>,
}

/// 单位布局间距换算成屏幕距离：水平是胶囊宽的几倍、垂直是胶囊高的几倍。
const GAP: f32 = 1.25;
const GAP_Y: f32 = 2.2;

pub fn parse(data: &str) -> Option<Arc<dyn Component>> {
    let rb: RelationBoard = serde_json::from_str(data).ok()?;
    let pos = positions(&rb);
    Some(Arc::new(Board { rb, pos }))
}

/// 单位间距下每个节点的位置（和 rb.nodes 同序）。没有这种布局时退回第一种。
fn positions(rb: &RelationBoard) -> Vec<[f64; 2]> {
    let n = rb.nodes.len();
    // 初值：圆上等分，确定的；第一个节点在圆心（放射布局的中心）。
    let r = (n as f64).sqrt() * 0.6;
    let init: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            if i == 0 {
                [0.0, 0.0]
            } else {
                let a = (i - 1) as f64 / (n - 1) as f64 * std::f64::consts::TAU;
                [r * a.cos(), r * a.sin()]
            }
        })
        .collect();
    let id = |i: usize| Id(i as u128 + 1);
    let index = |k: &str| rb.nodes.iter().position(|x| x.key == k);
    let mut kinds: Vec<&str> = Vec::new();
    let mut edges = Vec::new();
    for l in &rb.links {
        let (Some(a), Some(b)) = (index(&l.from), index(&l.to)) else { continue };
        // 同一种关系类型一个方向组（放射布局按它分扇区）。
        let lane = kinds.iter().position(|k| *k == l.kind).unwrap_or_else(|| {
            kinds.push(&l.kind);
            kinds.len() - 1
        });
        edges.push(Edge { a: id(a), b: id(b), weight: 1.0, lane: lane as u32 });
    }
    let input = Input {
        nodes: init.iter().enumerate().map(|(i, &pos)| Node { id: id(i), pos, pinned: rb.layout == "radial" && i == 0 }).collect(),
        edges,
        spacing: 1.0,
    };
    let layout = kb_layout::get(&rb.layout).or_else(|| kb_layout::get(relation_board::LAYOUTS[0])).expect("默认布局已注册");
    let moved: HashMap<Id, [f64; 2]> = layout.run(&input).into_iter().collect();
    (0..n).map(|i| moved.get(&id(i)).copied().unwrap_or(init[i])).collect()
}

/// 排好的一个节点：它在屏幕上的矩形和中心。
struct Placed {
    center: [f32; 2],
    rect: Rect,
}

/// 把单位布局放进 cx.rect：整体（间距和节点）同比缩放到放得下为止（不放大），居中。返回每个节点的位置和缩放。
/// pill 是皮肤里胶囊的尺寸（主题单位），st 是组件自己的样式（scale 是节点缩放）。
/// 布局的单位间距是各向同性的，胶囊又宽又扁：水平间距按胶囊宽、垂直间距按胶囊高放大，所以横向铺得开、纵向不浪费。
fn place(pos: &[[f64; 2]], cx: &BuildCx, st: &kb_theme::NodeStyle, pill: [f32; 2]) -> (Vec<Placed>, f32) {
    let (r, k) = (cx.rect, cx.k);
    let pad = st.padding * k;
    let [pw, ph] = [pill[0] * k * st.scale, pill[1] * k * st.scale];
    let (gx, gy) = (pw * GAP, ph * GAP_Y);
    let bound = pos.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let (bw, bh) = if pos.is_empty() { (0.0, 0.0) } else { ((bound[2] - bound[0]) as f32, (bound[3] - bound[1]) as f32) };
    // 顶上让出标题一行的高度。
    let top = r[1] + pad + st.title.line(k);
    let (aw, ah) = ((r[2] - r[0] - 2.0 * pad).max(1.0), (r[3] - pad - top).max(1.0));
    let f = (aw / (bw * gx + pw)).min(ah / (bh * gy + ph)).clamp(0.05, 1.0);
    let mid = [(bound[0] + bound[2]) as f32 / 2.0, (bound[1] + bound[3]) as f32 / 2.0];
    let c = [(r[0] + r[2]) / 2.0, (top + r[3] - pad) / 2.0];
    let placed = pos
        .iter()
        .map(|p| {
            let center = [c[0] + (p[0] as f32 - mid[0]) * gx * f, c[1] + (p[1] as f32 - mid[1]) * gy * f];
            let (hw, hh) = (pw * f / 2.0, ph * f / 2.0);
            Placed { center, rect: [center[0] - hw, center[1] - hh, center[0] + hw, center[1] + hh] }
        })
        .collect();
    (placed, f)
}

/// 画组件自己的底、线中间的字用的画笔（透明度、纹路种子取组件的）。
fn painter<'a>(out: &'a mut Vec<Prim>, cx: &'a BuildCx) -> Painter<'a> {
    let opacity = cx.theme.component_style(relation_board::KIND, "").opacity;
    Painter::new(out, cx.theme, cx.k, cx.dpr, cx.seed, opacity, centre(cx.rect))
}

impl Component for Board {
    fn size(&self, theme: &Theme) -> [f32; 2] {
        theme.component_style(relation_board::KIND, "").size
    }

    fn paint(&self, cx: &BuildCx, out: &mut Vec<Prim>, hits: &mut Vec<(Rect, Hit)>) {
        let (rb, theme) = (&self.rb, cx.theme);
        let st = theme.component_style(relation_board::KIND, "");
        let (r, k) = (cx.rect, cx.k);
        {
            let mut pt = painter(out, cx);
            let card = path::rect(r, st.radius * k);
            pt.fill(&card, st.fill, st.fill_mode);
            pt.line(&card, st.stroke.color, st.stroke.width * cx.dpr, st.stroke.dash.0, 0);
            let pad = st.padding * k;
            pt.text(&rb.title, &st.title, r[0] + pad, r[1] + pad * 0.6, r[2] - r[0] - 2.0 * pad, Align::Start, st.title.max_lines);
        }
        // 胶囊复用卡片皮肤 pill。
        let patch = NodePatch { skin: Some("pill".into()), ..Default::default() };
        let look = |label_only: bool| theme.look(Lod::Card, "note", &[&patch], None, label_only.then_some("draft"), &[]);
        let (placed, f) = place(&self.pos, cx, &st, look(false).style.size);
        let zoom = k / cx.dpr;
        // 连线先画，压在胶囊下面；两头收到胶囊边上。
        let end = |key: &str| rb.nodes.iter().position(|n| n.key == key).map(|i| End { at: placed[i].center, rect: placed[i].rect, opacity: st.opacity });
        for l in &rb.links {
            let (Some(a), Some(b), Some(style)) = (end(&l.from), end(&l.to), theme.edge.style("semantic", Some(&l.kind))) else { continue };
            let Some((path, _)) = route::line(None, a.rect, b.rect, theme.edge.stub * k, None) else { continue };
            edge::paint(out, &a, &b, &path, style, &theme.pencil, zoom, cx.dpr, cx.seed, theme.edge.corner * k);
            // 关系类型写在折线中间那一段的中点、线的上面一点。
            let i = (path.len() - 1) / 2;
            let mid = [(path[i][0] + path[i + 1][0]) / 2.0, (path[i][1] + path[i + 1][1]) / 2.0];
            painter(out, cx).text(&l.kind, &st.tag, mid[0], mid[1] - st.tag.line(k), 120.0 * k, Align::Center, 1.0);
        }
        for (i, (n, p)) in rb.nodes.iter().zip(&placed).enumerate() {
            let look = look(n.card.is_none());
            let mut style = look.style;
            style.scale *= f * st.scale;
            let content = Content::parse(&n.label, "", 0);
            NodeView {
                style: &style,
                skin: look.skin,
                center: p.center,
                zoom,
                dpr: cx.dpr,
                content: &content,
                kind_name: "",
                sound: Default::default(),
                theme,
                seed: cx.seed.wrapping_add(i as u64 + 1),
                editing: false,
                missing: false,
            }
            .paint(out);
            if let Some(card) = n.card {
                hits.push((p.rect, Hit::Card(card)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layouts_registered() {
        for name in kb_domain::relation_board::LAYOUTS {
            assert!(kb_layout::get(name).is_some(), "布局 {name} 没有注册");
        }
    }
}
