//! 关系白板组件怎么画（roadmap P6 包 ②）：一组节点（胶囊，复用卡片皮肤 pill）和带类型的连线，
//! 位置由 kb-layout 的布局算（数据里只存布局名）。连线样式取主题 `[edge.<关系类型>]`，没有就用 `[edge.semantic]`，
//! 类型名写在线中间；组件自己的底和字取 `[component.relation_board]`，它的 `scale` 是节点相对皮肤的缩放。
//! 节点多到放不下时整体（间距和节点）一起缩小，不会叠在一起。引用了卡片的节点看上去是正式的，只有标签的是草稿样（虚线、淡）。
//! 白板上的组件和聊天里的预览卡都走这里，只是尺寸单位不同。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

use kb_domain::{
    relation_board::{self, RelationBoard},
    Id,
};
use kb_layout::{Edge, Input, Node};
use kb_theme::{Lod, NodePatch, Theme};

use crate::{
    components::{BuildCx, Component, Hit},
    content::Content,
    draw::{Align, Prim, Rect},
    edge::{self, End},
    node::NodeView,
    painter::Painter,
    path, route,
};

pub struct RelationBoardCard;

/// 单位布局间距换算成屏幕距离：水平是胶囊宽的几倍、垂直是胶囊高的几倍。
const GAP: f32 = 1.25;
const GAP_Y: f32 = 2.2;

/// 布局结果的缓存：同一份数据每帧都画，布局是确定的，不必每帧重算。放满就清空（关系白板很少，几十个够用）。
static CACHE: Mutex<Option<HashMap<u64, Arc<Vec<[f64; 2]>>>>> = Mutex::new(None);
const CACHE_MAX: usize = 64;

/// 单位间距下每个节点的位置（和 rb.nodes 同序）。没有这种布局时退回第一种。
fn positions(rb: &RelationBoard) -> Arc<Vec<[f64; 2]>> {
    let mut h = DefaultHasher::new();
    (&rb.layout, rb.nodes.iter().map(|n| &n.key).collect::<Vec<_>>(), rb.links.iter().map(|l| (&l.from, &l.to, &l.kind)).collect::<Vec<_>>()).hash(&mut h);
    let key = h.finish();
    if let Some(p) = CACHE.lock().expect("缓存锁坏了").as_ref().and_then(|c| c.get(&key)) {
        return p.clone();
    }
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
    let out: Arc<Vec<[f64; 2]>> = Arc::new((0..n).map(|i| moved.get(&id(i)).copied().unwrap_or(init[i])).collect());
    let mut cache = CACHE.lock().expect("缓存锁坏了");
    let map = cache.get_or_insert_with(HashMap::new);
    if map.len() >= CACHE_MAX {
        map.clear();
    }
    map.insert(key, out.clone());
    out
}

/// 排好的一个节点：它在屏幕上的矩形和中心。
struct Placed {
    center: [f32; 2],
    rect: Rect,
}

/// 把单位布局放进 cx.rect：整体（间距和节点）同比缩放到放得下为止（不放大），居中。返回每个节点的位置和缩放。
/// pill 是皮肤里胶囊的尺寸（主题单位），scale 是组件主题里的节点缩放。
/// 布局的单位间距是各向同性的，胶囊又宽又扁：水平间距按胶囊宽、垂直间距按胶囊高放大，所以横向铺得开、纵向不浪费。
fn place(rb: &RelationBoard, cx: &BuildCx, pill: [f32; 2], scale: f32) -> (Vec<Placed>, f32) {
    let pos = positions(rb);
    let (r, k) = (cx.rect, cx.k);
    let st = cx.theme.component_style(relation_board::KIND, "");
    let pad = st.padding * k;
    let [pw, ph] = [pill[0] * k * scale, pill[1] * k * scale];
    let (gx, gy) = (pw * GAP, ph * GAP_Y);
    let bound = pos.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]);
    let (bw, bh) = if pos.is_empty() { (0.0, 0.0) } else { ((bound[2] - bound[0]) as f32, (bound[3] - bound[1]) as f32) };
    // 顶上让出标题一行的高度。
    let top = r[1] + pad + st.title.size * st.title.line_height * k;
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
    let (r, g) = (cx.rect, &cx.theme.global);
    let opacity = cx.theme.component_style(relation_board::KIND, "").opacity;
    Painter { out, k: cx.k, dpr: cx.dpr, corner_min: cx.theme.lod.corner * cx.dpr, pencil: &cx.theme.pencil, seed: cx.seed, opacity, anchor: [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0], font: &g.font, font_mono: &g.font_mono, doodles: &cx.theme.doodle, dry: false }
}

/// 胶囊的皮肤覆盖：复用卡片皮肤 pill。
fn pill_patch() -> NodePatch {
    NodePatch { skin: Some("pill".into()), ..Default::default() }
}

impl Component for RelationBoardCard {
    fn kind(&self) -> &'static str {
        relation_board::KIND
    }

    fn size(&self, _data: &str, theme: &Theme) -> [f32; 2] {
        theme.component_style(relation_board::KIND, "").size
    }

    fn build(&self, data: &str, cx: &BuildCx, out: &mut Vec<Prim>) {
        // 数据坏了就不画：命令层写进去的总是合法的，坏数据只可能来自手改的库。
        let Ok(rb) = serde_json::from_str::<RelationBoard>(data) else { return };
        let theme = cx.theme;
        let st = theme.component_style(relation_board::KIND, "");
        let (r, k) = (cx.rect, cx.k);
        let g = &theme.global;
        {
            let mut pt = painter(out, cx);
            let card = path::rect(r, st.radius * k);
            pt.fill(&card, st.fill, st.fill_mode);
            pt.line(&card, st.stroke.color, st.stroke.width * cx.dpr, st.stroke.dash.0, 0);
            let pad = st.padding * k;
            pt.text(&rb.title, &st.title, r[0] + pad, r[1] + pad * 0.6, r[2] - r[0] - 2.0 * pad, Align::Start, st.title.max_lines);
        }
        let patch = pill_patch();
        let look = |label_only: bool| theme.look(Lod::Card, "note", &[&patch], None, label_only.then_some("draft"), &[]);
        let (placed, f) = place(&rb, cx, look(false).style.size, st.scale);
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
            painter(out, cx).text(&l.kind, &st.tag, mid[0], mid[1] - st.tag.size * st.tag.line_height * k, 120.0 * k, Align::Center, 1.0);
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
                wave: &theme.wave,
                font: &g.font,
                font_mono: &g.font_mono,
                pencil: &theme.pencil,
                doodles: &theme.doodle,
                corner_min: theme.lod.corner * cx.dpr,
                seed: cx.seed.wrapping_add(i as u64 + 1),
                editing: false,
            }
            .paint(out);
        }
    }

    fn hits(&self, data: &str, cx: &BuildCx) -> Vec<(Rect, Hit)> {
        let Ok(rb) = serde_json::from_str::<RelationBoard>(data) else { return Vec::new() };
        let patch = pill_patch();
        let base = cx.theme.look(Lod::Card, "note", &[&patch], None, None, &[]).style.size;
        let (placed, _) = place(&rb, cx, base, cx.theme.component_style(relation_board::KIND, "").scale);
        rb.nodes.iter().zip(placed).filter_map(|(n, p)| Some((p.rect, Hit::Card(n.card?)))).collect()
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
