//! 传送门组件怎么画（design/map.md 第 6 节）：一枚纸质模切贴纸 + 目的地名 + 去处小字。
//! 每帧按 `to` 现查 `cx.snap` 得到目的地名称、区域色板（跟随目的地颜色）、路径以及是否已删/失效；
//! 贴纸复用 `ink::paint::sticker_limited`，下方垫 `sheet::under` 柔影，有封面图时在主题 `window` 裁剪窗里贴图。

use std::{
    cell::RefCell,
    collections::HashMap,
    sync::Arc,
};

use kb_domain::{
    Id, Instance, Snapshot, Status,
    portal::{self, Portal},
};
use kb_theme::Theme;

use crate::{
    components::{BuildCx, Component, Hit},
    draw::{Align, Point, Prim, Rect, centre},
    ink::paint::sticker_limited,
    painter::Painter,
    sheet,
};

pub fn parse(data: &str) -> Option<Arc<dyn Component>> {
    Some(Arc::new(serde_json::from_str::<Portal>(data).ok()?))
}

/// 每帧现查出来的目的地信息。
struct Dest {
    title: String,
    subtitle: String,
    tint: Option<String>,
    broken: bool,
}

#[derive(Default)]
struct TintCache {
    key: (usize, u64, usize, [u32; 4]),
    entries: HashMap<String, Option<String>>,
}

thread_local! {
    static TINT_CACHE: RefCell<TintCache> = RefCell::new(TintCache::default());
}

/// 从样式覆盖文本里取出颜色名（`tint`），按主题与样式文本缓存在线程局部表里避免每帧重解析 TOML。
fn tint_of(theme: &Theme, style: Option<&str>) -> Option<String> {
    let raw = style?;
    let key = (theme as *const Theme as usize, theme.version, theme.tokens.len(), theme.global.background.0.map(f32::to_bits));
    TINT_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.key != key {
            cache.entries.clear();
            cache.key = key;
        }
        if let Some(hit) = cache.entries.get(raw) {
            return hit.clone();
        }
        let parsed = theme.parse_patch(raw).ok().and_then(|p| p.tint);
        if cache.entries.len() >= 1024 {
            cache.entries.clear();
        }
        cache.entries.insert(raw.to_string(), parsed.clone());
        parsed
    })
}

/// 沿父框链拼出路径（"写作 › 大纲"），跳过空名与 "main"。
fn path_of(snap: &Snapshot, inst: &Instance) -> String {
    let mut parts = Vec::new();
    let mut cur = inst.parent;
    let mut guard = 0usize;
    while let Some(pid) = cur {
        guard += 1;
        if guard > 32 {
            break;
        }
        let Some(p) = snap.instance(pid) else { break };
        if let Some(n) = snap.nodes.get(&p.node) {
            let t = n.title.trim();
            if !t.is_empty() {
                parts.push(t.to_string());
            }
        }
        cur = p.parent;
    }
    if let Some(r) = snap.regions.get(&inst.region) {
        let name = r.name.trim();
        if !name.is_empty() && name != "main" && r.id != kb_domain::shelf::ID {
            parts.push(name.to_string());
        }
    }
    parts.reverse();
    parts.join(" › ")
}

/// 按 `to` 现查快照：支持框实例、卡节点、区域。
fn resolve(snap: Option<&Snapshot>, theme: &Theme, to: Id) -> Dest {
    let Some(snap) = snap else {
        return Dest { title: "传送门".into(), subtitle: String::new(), tint: None, broken: false };
    };
    if let Some(inst) = snap.instance(to) {
        let Some(node) = snap.nodes.get(&inst.node) else {
            return Dest { title: "传送门".into(), subtitle: "找不到了".into(), tint: None, broken: true };
        };
        let title = if node.title.trim().is_empty() { "未命名".into() } else { node.title.clone() };
        if matches!(node.status, Status::Trashed { .. }) {
            return Dest { title, subtitle: "已在废纸篓".into(), tint: None, broken: true };
        }
        let region_tint = snap.regions.get(&inst.region).and_then(|r| tint_of(theme, r.style.as_deref()));
        let tint = tint_of(theme, inst.style.as_deref()).or(region_tint);
        let subtitle = if node.kind == "map" { "另一张地图".into() } else { path_of(snap, inst) };
        return Dest { title, subtitle, tint, broken: false };
    }
    if let Some(node) = snap.nodes.get(&to) {
        let title = if node.title.trim().is_empty() { "未命名".into() } else { node.title.clone() };
        if matches!(node.status, Status::Trashed { .. }) {
            return Dest { title, subtitle: "已在废纸篓".into(), tint: None, broken: true };
        }
        let inst = kb_domain::board::placed(snap, to).next();
        let tint = inst.and_then(|i| {
            let rt = snap.regions.get(&i.region).and_then(|r| tint_of(theme, r.style.as_deref()));
            tint_of(theme, i.style.as_deref()).or(rt)
        });
        let subtitle = if node.kind == "map" {
            "另一张地图".into()
        } else {
            inst.map(|i| path_of(snap, i)).unwrap_or_default()
        };
        return Dest { title, subtitle, tint, broken: false };
    }
    if let Some(region) = snap.regions.get(&to) {
        let title = if region.name == "main" { "主地图".into() } else { region.name.clone() };
        let tint = tint_of(theme, region.style.as_deref());
        return Dest { title, subtitle: String::new(), tint, broken: false };
    }
    Dest { title: "传送门".into(), subtitle: "找不到了".into(), tint: None, broken: true }
}

/// 在 box 矩形里按 `aspect` 等比居中摆好贴纸的水平端点与实际外框。
pub fn fit_sticker(area: Rect, aspect: f32) -> ([Point; 2], Rect) {
    let (aw, ah) = ((area[2] - area[0]).max(1.0), (area[3] - area[1]).max(1.0));
    let asp = if aspect > 0.0 { aspect } else { 1.0 };
    let w = aw.min(ah / asp);
    let h = w * asp;
    let [cx, cy] = centre(area);
    let ends = [[cx - w / 2.0, cy], [cx + w / 2.0, cy]];
    let box_rect = [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0];
    (ends, box_rect)
}

impl Component for Portal {
    fn size(&self, theme: &Theme) -> [f32; 2] {
        theme.component_style(portal::KIND, "").size
    }

    fn paint(&self, cx: &BuildCx, out: &mut Vec<Prim>, _hits: &mut Vec<(Rect, Hit)>) {
        let dest = resolve(cx.snap, cx.theme, self.to);
        let st = cx.theme.component_style(portal::KIND, if dest.broken { "broken" } else { "" });
        let (r, k) = (cx.rect, cx.k);
        let pad = st.padding * k;
        let sticker_h = (r[3] - r[1]) * st.band;
        let sticker_area = [r[0] + pad, r[1] + pad * 0.5, r[2] - pad, r[1] + sticker_h];

        let deco = cx.theme.deco.get(portal::deco_name(&self.look)).or_else(|| cx.theme.deco.get("portal_arch"));
        if let Some(d) = deco {
            let (ends, sbox) = fit_sticker(sticker_area, d.aspect);
            let short = (sbox[2] - sbox[0]).min(sbox[3] - sbox[1]);
            let flat = short < cx.theme.lod.flat * cx.dpr;
            // 贴纸下方垫贴合剪影轮廓的柔影（取主题 [elev.card] 的位移与影色，不画方框底也不描边）。
            if !flat
                && let Some(silhouette) = d.shapes.first()
            {
                let [p0, p1] = ends;
                let (ax, ay) = (p1[0] - p0[0], p1[1] - p0[1]);
                let asp = d.aspect;
                for sh in [&st.shadow2, &st.shadow] {
                    let dy = sh.dy * k;
                    let col = sh.color.alpha(st.opacity);
                    if col[3] <= 0.0 || dy < 0.5 {
                        continue;
                    }
                    let grow = sh.spread * k;
                    let cx_m = (p0[0] + p1[0]) * 0.5;
                    let cy_m = p0[1];
                    let scale = if ax.abs() > 1.0 { (ax + grow * 2.0) / ax } else { 1.0 };
                    for ring in &silhouette.rings {
                        let pts: Vec<Point> = ring
                            .iter()
                            .map(|&[ux, uy]| {
                                let x = p0[0] + ax * ux - ay * uy * asp;
                                let y = p0[1] + ay * ux + ax * uy * asp;
                                [cx_m + (x - cx_m) * scale, cy_m + (y - cy_m) * scale + dy]
                            })
                            .collect();
                        out.push(Prim::Poly { rings: vec![pts], color: col });
                    }
                }
            }
            let tint = (!dest.broken).then_some(dest.tint.as_deref()).flatten();
            sticker_limited(out, d, cx.theme, tint, ends, k, cx.dpr, cx.seed, st.opacity, flat.then_some(2));

            // 有封面图且不在远看平涂档：在贴纸主题定义的 window 裁剪区里贴图。
            if !flat
                && let Some(src) = self.cover.as_deref().filter(|s| !s.is_empty())
                && let Some([wx0, wy0, wx1, wy1]) = d.window
            {
                let [p0, p1] = ends;
                let w = p1[0] - p0[0];
                let cy = p0[1];
                let asp = d.aspect;
                let win_rect = [p0[0] + w * wx0, cy + w * wy0 * asp, p0[0] + w * wx1, cy + w * wy1 * asp];
                let wr = sheet::radius(&st, k, win_rect);
                sheet::photo(out, win_rect, [wr, 1.0], &Arc::from(src), st.opacity);
            }
        }

        // 贴纸下方写目的地名与去处小字（按 R3 读不出时不写；Align::Center 的 x 为中心线）。
        let min_px = cx.theme.lod.read * cx.dpr;
        if st.title.size * k < min_px {
            return;
        }
        let mid = centre(r);
        let mut pt = Painter::new(out, cx.theme, k, cx.dpr, cx.seed, st.opacity, mid);
        let text_w = (r[2] - r[0] - pad).max(0.0);
        let mut y = r[1] + sticker_h + pad * 0.5;
        let th = pt.text(&dest.title, &st.title, mid[0], y, text_w, Align::Center, st.title.max_lines);
        y += th;
        if !dest.subtitle.is_empty() && st.tag.size * k >= min_px && y < r[3] {
            pt.text(&dest.subtitle, &st.tag, mid[0], y, text_w, Align::Center, st.tag.max_lines);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kb_domain::{Node, Region};

    #[test]
    fn parse_and_paint_portal_resolves_destination_and_broken_state() {
        let theme = kb_theme::load(&[]).unwrap();
        let sz = theme.component_style("portal", "").size;
        let mut snap = Snapshot::default();
        let reg = Region { id: Id(1), name: "写作".into(), bounds: [0.0, 0.0, sz[0] as f64, sz[1] as f64], style: Some("tint = \"sage\"".into()), page: None };
        snap.regions.insert(reg.id, reg);
        let node = Node { id: Id(2), kind: "group".into(), status: Status::Confirmed, title: "大纲".into(), body: String::new(), aliases: vec![] };
        snap.nodes.insert(node.id, node);
        let inst = Instance { id: Id(3), node: Id(2), region: Id(1), parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
        snap.instances.push(inst);

        let json = serde_json::to_string(&Portal { to: Id(3), look: "arch".into(), cover: None }).unwrap();
        let comp = parse(&json).expect("应解析合法传送门");
        assert_eq!(comp.size(&theme), sz);

        let rect = [0.0, 0.0, sz[0], sz[1]];
        let cx = BuildCx {
            theme: &theme,
            rect,
            k: 1.0,
            dpr: 1.0,
            seed: 42,
            id: Id(10),
            snap: Some(&snap),
            feed: None,
            lift: None,
            grip: false,
            leave: &[],
            pointer: None,
            reserve: 0.0,
        };
        let mut out = Vec::new();
        let mut hits = Vec::new();
        comp.paint(&cx, &mut out, &mut hits);
        assert!(out.iter().any(|p| matches!(p, Prim::Poly { .. })), "应画出模切贴纸多边形");
        assert!(out.iter().any(|p| matches!(p, Prim::Text(t) if t.text == "大纲")), "应写出目的地名称");
        assert!(out.iter().any(|p| matches!(p, Prim::Text(t) if t.text == "写作")), "应写出目的地路径");

        // 目的地进废纸篓后应标出"已在废纸篓"。
        snap.nodes.get_mut(&Id(2)).unwrap().status = Status::Trashed { at: 0 };
        let cx2 = BuildCx {
            theme: &theme,
            rect,
            k: 1.0,
            dpr: 1.0,
            seed: 42,
            id: Id(10),
            snap: Some(&snap),
            feed: None,
            lift: None,
            grip: false,
            leave: &[],
            pointer: None,
            reserve: 0.0,
        };
        let mut out2 = Vec::new();
        comp.paint(&cx2, &mut out2, &mut hits);
        assert!(out2.iter().any(|p| matches!(p, Prim::Text(t) if t.text == "已在废纸篓")));

        // tint_of 缓存：同一主题重复读取与跨主题切换都能得到正确色板名。
        assert_eq!(tint_of(&theme, Some("tint = \"sage\"")).as_deref(), Some("sage"));
        assert_eq!(tint_of(&theme, Some("tint = \"sage\"")).as_deref(), Some("sage"));
        let dark = kb_theme::load::from_layers(&[kb_theme::EMBEDDED, kb_theme::style_layer("dark")]).unwrap();
        assert_eq!(tint_of(&dark, Some("tint = \"sky\"")).as_deref(), Some("sky"));
        assert!(!dark.frame.label.color.is_light(), "深色下象牙纸签字色应为深墨");
        assert!(dark.frame.tab.back.is_light(), "深色下区域名字签底色应为亮象牙纸");
        assert!(dark.component_style("portal", "").title.color.is_light(), "深色下传送门标题应为亮色");
        assert_ne!(dark.edit.pill.fill, dark.edit.pill.ink, "深色下尺寸胶囊底与字应有对比");
        assert_ne!(dark.edit.fill, dark.edit.ring, "深色下手柄底与边框应有对比");

        let night = kb_theme::load::from_layers(&[kb_theme::EMBEDDED, kb_theme::style_layer("night")]).unwrap();
        let sticky = night.look(kb_theme::Lod::Card, "sticky", &[], None, None, &[]);
        assert!(!sticky.style.fill.is_light(), "夜读下便签底应为深暖琥珀暗纸");
        assert!(sticky.style.body.color.is_light(), "夜读下便签字应为暖米白");
        assert!(!night.ui_style("read_cover_dark", &[]).title.color.is_light(), "浅色布面封皮字应保持深墨");
        assert!(night.ui_style("read_cover_light", &[]).title.color.is_light(), "深色布面封皮字应保持浅米白");
        assert!(!night.ui_style("toolbar_badge", &[]).title.color.is_light(), "夜读下亮黄徽标字应为深墨");
    }
}
