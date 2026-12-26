//! 框和卡这一遍：先画展开的框（框底 / 目录卡的纸交叉淡入淡出、框的名字），再画挑出来的每一项，三条路：
//! 收起的框（近看是目录卡、叠纸，远看是盖满框位置的一叠纸，cover.rs）、远看的卡（中间档、地图档还是这张卡，只换纸上的字，glance.rs）、
//! 近看的卡（目标样式交给 kb-motion 过渡，node.rs）。画的同时记下每项画在哪（drawn.rs）和命中框。
//! 跨帧留着样式过渡和几样缓存（样式、封面照、收起的一叠上的微缩、远看标题），主题、后台缓存或预览换了一起清。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_motion::{Motion, ease::lerp};
use kb_theme::{Lod, NodeStyle, Rgba};

use super::{Cx, Layers, drawn::Drawn};
use crate::{marks, order::order};
use crate::{
    cull::Key,
    draw::{Prim, Rect, centre, overlaps},
    edge::End,
    frame::{self, Pivot},
    glance,
    lod::Far,
    looks::Looks,
    node::{self, NodeView},
    painter::Painter,
    slots::{self, FootHits},
    space::Shown,
    surface,
    ui::EditBox,
    walk::Pick,
};

#[derive(Default)]
pub struct Cards {
    motion: Motion<NodeStyle>,
    /// 近看 ↔ 远看（Far::Near ↔ Far::Middle/Map）平滑交叉淡化进度（0 = 近看，1 = 远看）。
    far_mix: Motion<f32>,
    /// 本帧算出的近看 ↔ 远看进度，供连线层同步连续过渡。
    last_far_t: f32,
    /// 展开白板在当前空间世界坐标下的边界过渡：卡片放到边缘触发白板扩大时平滑展开，平移/缩放与手动拖手柄无滞后。
    frame_rects: Motion<[f32; 4]>,
    frame_cur: Option<Option<Id>>,
    /// 目标样式的缓存（looks.rs）；键 =（主题版本、后台缓存的 key）和预览的 `serial`（0 = 没有），变了才清。
    looks: Looks,
    key: Option<(u64, Key)>,
    preview: u64,
    /// 上一帧那份"解不开的图"（按指针比）：变了封面照要重挑。
    missing: usize,
    /// 每个空间收起时的默认封面照（板内第一张有效图，没有是 None）：画到这张卡时才找一次。
    covers: HashMap<usize, Option<Arc<str>>>,
    /// 排好的标题（glance.rs `Titles`）：卡和封面一处，打开的框名一处。
    titles: glance::Titles,
    names: glance::Titles,
}

/// 这一遍报给白板的：命中框（实例、展开的区域的名字那一行）、正在编辑的卡的位置。
pub struct Laid {
    pub rects: Vec<(Id, Rect)>,
    /// 和 `rects` 末尾的卡一一对应（前面是展开的框身）：画那张卡之前 `layers.items` 有多长。组件按 (z, id) 插进卡中间时（comps.rs）从这里找位置。
    pub start: Vec<usize>,
    pub names: Vec<(Id, Rect)>,
    pub edit: Option<EditBox>,
}

impl Laid {
    /// `rects` 里画出来的卡（按 (z, id) 从下到上），不含展开的框身。
    pub fn cards(&self) -> &[(Id, Rect)] {
        &self.rects[self.rects.len() - self.start.len()..]
    }
}

impl Cards {
    /// 看得见的这几个空间里，哪些的框材质要换墨（黑板的粉笔白）：笔迹（ink）和连线（edges）按它换色。
    /// 读样式缓存这一头（含浮条预览），不读后台建的空间，所以悬停预览一换框皮肤，这一帧就跟着换。
    pub fn chalk(&self, cx: &Cx, spaces: impl Iterator<Item = usize>) -> HashMap<usize, Rgba> {
        spaces
            .filter_map(|s| {
                let owner = cx.sp.spaces[s].owner?;
                let inst = cx.snap.instances[cx.sp.items[owner].inst].id;
                Some((s, self.looks.chalk(cx.theme, cx.basis, inst)?))
            })
            .collect()
    }

    pub fn set_reduced_motion(&mut self, on: bool) {
        self.motion.reduced = on;
        self.far_mix.reduced = on;
        self.frame_rects.reduced = on;
    }

    /// 帧末丢掉走完的样式过渡；还有在走的返回 true。
    pub fn sweep(&mut self) -> bool {
        self.motion.sweep() | self.far_mix.sweep() | self.frame_rects.sweep()
    }

    /// 本帧近看 ↔ 远看过渡进度（0 = 近看，1 = 远看），供连线层同步连续过渡。
    pub fn far_t(&self) -> f32 {
        self.last_far_t
    }

    /// body：每个展开的框的框身摊开了几成（walk.rs `body`，和 `shown.opened()` 一一对应）。foots：卡页脚的命中框（功能名、"⋯"），这里重填。
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, cx: &Cx, cull: Key, shown: &Shown, body: &[f32], picks: &[Pick], drawn: &mut Drawn, layers: &mut Layers, foots: &mut Vec<(Id, FootHits)>) -> Laid {
        // 样式缓存只认这一份主题和这一份后台缓存（区域覆盖、树配色来自它）；悬停预览变化只局部失效被预览目标，不清空全板缓存与封面照。
        let preview = cx.ui.preview.map_or(0, |p| p.serial);
        let missing = Arc::as_ptr(cx.missing) as usize;
        let key_changed = self.key != Some((cx.theme.version, cull));
        let missing_changed = self.missing != missing;
        if key_changed || missing_changed {
            self.missing = missing;
            self.looks.clear();
            self.looks.preview = cx.ui.preview.map(|p| p.patches.clone()).unwrap_or_default();
            self.covers.clear();
            if key_changed {
                self.titles.clear();
                self.names.clear();
            }
            self.key = Some((cx.theme.version, cull));
            self.preview = preview;
        } else if self.preview != preview {
            let mut dirty: Vec<Id> = self.looks.preview.keys().copied().collect();
            self.looks.preview = cx.ui.preview.map(|p| p.patches.clone()).unwrap_or_default();
            dirty.extend(self.looks.preview.keys().copied());
            self.looks.invalidate_preview(dirty);
            self.preview = preview;
        }
        let n = picks.len();
        let mut laid = Laid { rects: Vec::with_capacity(n), start: Vec::with_capacity(n), names: Vec::new(), edit: None };
        if cx.ui.focus.is_none() {
            // 全景通常一张卡一个填充。给稍后插入的线和箭头预留空间，避免挪动整个图元数组。
            let lines = (cx.theme.edge.budget as usize).min(n);
            layers.items.reserve(n + lines * 2);
        }
        self.opened(cx, shown, body, drawn, layers, &mut laid);
        foots.clear();
        let far_t = self.far_mix.drive(0, if cx.far == Far::Near { 0.0 } else { 1.0 }, cx.theme.transition("lod"), cx.now);
        self.last_far_t = far_t;
        for p in picks {
            let item = &cx.sp.items[p.item];
            let inst = &cx.snap.instances[item.inst];
            let faded = cx.ui.focus.is_some_and(|f| !f.at.contains_key(&inst.id));
            // 聚焦态下非聚焦圈内的卡片与子白板彻底隐形（不画、不占位）。
            if faded {
                continue;
            }
            let fade = 1.0;
            let first = layers.items.len();
            let at = if item.frame.is_some() {
                self.closed(cx, p, fade, drawn, layers)
            } else if far_t >= 1.0 {
                self.far(cx, p, faded, fade, layers)
            } else {
                self.near(cx, p, faded, far_t, layers, foots, &mut laid.edit)
            };
            let Some((rect, end)) = at else { continue };
            if !faded {
                laid.rects.push((inst.id, rect));
                laid.start.push(first);
            }
            drawn.mark(p.item, end);
        }
        laid
    }

    /// 展开的框：框身、名字（缩放只管远近，不进出）。
    fn opened(&mut self, cx: &Cx, shown: &Shown, body: &[f32], drawn: &mut Drawn, layers: &mut Layers, laid: &mut Laid) {
        // 聚焦态下隐去母白板与所有展开的子白板框身/底色，只保留聚焦圈里的卡片与缩略白板。
        if cx.ui.focus.is_some() {
            return;
        }
        let (sp, snap, theme) = (cx.sp, cx.snap, cx.theme);
        // 底纹（视口底层）：当前空间的框铺它的底色和材质纹样，避免粉笔白墨画在默认浅色桌面上隐身；主地图没有框，用它的名片（board::main_hub）。
        // 地图（含主地图）自己没选底纹时就是桌面：每张地图同一条规矩，不借框默认的平纸。
        let backdrop = match sp.spaces[cx.cur].owner {
            Some(owner) => Some(&snap.instances[sp.items[owner].inst]),
            None => kb_domain::board::main_hub(snap),
        };
        if let Some(inst) = backdrop {
            let (look, preview_tint, _) = self.looks.frame_info(theme, cx.basis, inst);
            let tint = match preview_tint {
                Some(t) => t,
                None => sp.spaces[cx.cur].tint.as_deref(),
            };
            let chosen = cx.basis.patches.get(&inst.id).and_then(Option::as_ref).is_some_and(|p| p.frame.is_some());
            let bg = frame::fill_of(look, tint, theme);
            if bg.0[3] > 0.0 && (chosen || !kb_domain::board::is_map_or_main(snap, inst)) {
                layers.bodies.push(Prim::Fill { rect: cx.screen, radius: 0.0, corner: 1.0, color: bg.0 });
                let origin = cx.view.to_screen([0.0, 0.0]).map(|v| v as f32);
                surface::paint(&mut layers.bodies, cx.screen, [0.0, 1.0], &look.surface, surface::Ruler { unit: cx.unit_of(1.0), origin }, cx.dpr, 1.0);
            }
        }
        let cur_id = sp.frame_id(snap, cx.cur);
        if self.frame_cur != Some(cur_id) {
            let reduced = self.frame_rects.reduced;
            self.frame_rects = Motion::default();
            self.frame_rects.reduced = reduced;
            self.frame_cur = Some(cur_id);
        }
        let opened = shown.opened();
        for (o, &q) in opened.iter().zip(body) {
            let (c, xf) = (o.item, &o.xf);
            let item = &sp.items[c];
            let inst = &snap.instances[item.inst];
            // 框的中心和大小在外面那一层：外层的比例（不含它自己的展开插值）；正在改大小时按预览尺寸画。
            let k = o.parent.map_or(1.0, |q| opened[q].xf.size);
            let sizing = cx.ui.size.filter(|(id, _)| *id == inst.id);
            let size = sizing.map_or(item.size, |(_, z)| z);
            let at = xf.map(sp.spaces[o.space].origin);
            let ws = size.map(|v| v * k);
            let world_rect = [
                (at[0] - ws[0] * 0.5) as f32,
                (at[1] - ws[1] * 0.5) as f32,
                (at[0] + ws[0] * 0.5) as f32,
                (at[1] + ws[1] * 0.5) as f32,
            ];
            let dragging = cx.ui.drag.is_some_and(|(ids, _)| sp.ancestors(c).any(|a| ids.contains(&snap.instances[sp.items[a].inst].id)));
            let mut tr = theme.transition("panel");
            if sizing.is_some() || dragging || q < 1.0 {
                tr.ms = 0.0;
            }
            let anim = self.frame_rects.drive(inst.id.seed(), world_rect, tr, cx.now);
            let a = cx.view.to_screen([f64::from(anim[0]), f64::from(anim[1])]);
            let b = cx.view.to_screen([f64::from(anim[2]), f64::from(anim[3])]);
            let rect = [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32];
            let p = xf.alpha;
            let space = item.frame.expect("展开的是框");
            let node = &snap.nodes[&item.node];
            let (hover, selected) = (cx.hovered == Some(inst.id), cx.ui.selected.contains(&inst.id));
            // 框身在展开/收起过渡途中读实时样式（含悬停/选中与浮条预览），与 `closed()` 同一份纸，不跳变。
            let paper = if q < 1.0 {
                self.looks.get(theme, Lod::Card, cx.basis, inst, node, [hover, selected, false]).0
            } else {
                sp.papers[item.paper as usize]
            };
            let (look, preview_tint, hl_tint) = self.looks.frame_info(theme, cx.basis, inst);
            let tint = match preview_tint {
                Some(t) => t,
                None => sp.spaces[space].tint.as_deref(),
            };
            let px = (cx.zoom * k) as f32 * cx.dpr;
            let mut pv = Pivot { id: inst.id, rect, look, name: &node.title, tint, hl_tint, paper: &paper, cover: None, band: band(cx, size), px, unit: cx.unit_of(k), opacity: p, title_alpha: 1.0, dpr: cx.dpr, seed: inst.id.seed() };
            // 框身过渡：展开与收起共享同一份白板颜色与材质；过渡途中先用满不透明度垫好底纸（无半透明发虚），再平滑叠入展开态。
            let parent_alpha = o.parent.map_or(1.0, |i| opened[i].xf.alpha);
            if selected {
                let locked = kb_domain::prop::flag(snap, item.node, kb_domain::prop::LOCKED);
                marks::halo(&mut layers.bodies, theme, rect, theme.frame.radius * rect_unit(rect, item.size), locked, frame::bare(&pv, theme), cx.dpr, p);
            }
            if q < 1.0 {
                pv.opacity = parent_alpha;
                frame::peek(&mut layers.bodies, &pv, theme);
            }
            if q > 0.0 {
                pv.opacity = p;
                frame::open(&mut layers.bodies, &pv, theme);
            }
            layers.trays.push((space, layers.bodies.len()));
            pv.opacity = p;
            laid.names.push((inst.id, frame::tab(&mut layers.tabs, &pv, theme, &mut self.names)));
            laid.rects.push((inst.id, rect));
            drawn.mark(c, End { at: centre(rect), rect, opacity: p });
        }
    }

    /// 收起的框：只画封面（frame.rs `closed`），里面什么都不画；聚焦拉进圈里的框缩成标准卡片大小的封面。
    /// 正在打开 / 收起途中的框，封面的纸已经由打开的那一段画了（drawn 里有它）：这里只写图和标题，不再叠一张半透明的纸。
    fn closed(&mut self, cx: &Cx, p: &Pick, fade: f32, drawn: &Drawn, layers: &mut Layers) -> Option<(Rect, End)> {
        let (sp, snap, basis, theme) = (cx.sp, cx.snap, cx.basis, cx.theme);
        let item = &sp.items[p.item];
        let space = item.frame?;
        let inst = &snap.instances[item.inst];
        // 聚焦态下关联的子白板统一缩成标准卡片尺寸的缩略图，避免巨型白板遮住聚焦圈。
        let in_focus = cx.ui.focus.is_some();
        let size = if in_focus {
            theme.node.get(Lod::Card).size.map_or(item.size, |s| s.map(f64::from))
        } else {
            cx.ui.size.filter(|(id, _)| *id == inst.id).map_or(item.size, |(_, z)| z)
        };
        let rect = cx.to_rect(p.at, size.map(|v| v * p.k));
        if !overlaps(rect, cx.screen, 0.0) {
            return None;
        }
        let node = &snap.nodes[&item.node];
        let (hover, selected) = (cx.hovered == Some(inst.id), cx.ui.selected.contains(&inst.id));
        let (paper, _, _) = self.looks.get(theme, Lod::Card, basis, inst, node, [hover, selected, false]);
        let (look, preview_tint, hl_tint) = self.looks.frame_info(theme, basis, inst);
        // 封面照：按 cover_mode 决定（"mark" / "line" / "text" = 纯文字封面，自定义路径 = 选中的本地图，None = 板内递归第一张有效图）。
        let custom_cover: Option<Arc<str>> = match look.cover_mode.as_deref() {
            Some("mark" | "line" | "text") | None => None,
            Some(path) => {
                let s: Arc<str> = Arc::from(path);
                (!cx.missing.contains(&s)).then_some(s)
            }
        };
        let auto_cover = if look.cover_mode.is_none() {
            self.covers.entry(space).or_insert_with(|| first_image(sp, basis, cx.missing, space, 0)).as_ref()
        } else {
            None
        };
        let cover = custom_cover.as_ref().or(auto_cover);
        let tint = match preview_tint {
            Some(t) => t,
            None => sp.spaces[space].tint.as_deref(),
        };
        // 同层收起白板的标题按同一缩放门槛一起淡出，不再让矮白板先消失、高白板独留。
        let title_alpha = if in_focus {
            1.0
        } else {
            let rep = (sp.spaces[item.space].frame_short * cx.zoom * p.k) as f32;
            let (lo, hi) = (theme.lod.flat, theme.lod.flat * 2.0);
            if hi > lo { ((rep - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 1.0 }
        };
        let pv = Pivot { id: inst.id, rect, look, name: &node.title, tint, hl_tint, paper: &paper, cover, band: band(cx, size), px: (cx.zoom * p.k) as f32 * cx.dpr, unit: cx.unit_of(p.k), opacity: p.alpha * fade, title_alpha, dpr: cx.dpr, seed: inst.id.seed() };
        let dragging = cx.ui.drag.is_some_and(|(ids, _)| ids.contains(&inst.id));
        let out = layers.at(order(hover, selected, dragging));
        if selected {
            let locked = kb_domain::prop::flag(snap, item.node, kb_domain::prop::LOCKED);
            marks::halo(out, theme, rect, paper.radius * pv.unit, locked, frame::bare(&pv, theme), cx.dpr, p.alpha * fade);
        }
        if drawn.get(p.item).is_some() {
            frame::index_card(out, &pv, theme, &mut self.titles);
        } else {
            frame::closed(out, &pv, theme, &mut self.titles);
        }
        Some((rect, End { at: centre(rect), rect, opacity: p.alpha }))
    }

    /// 中间档、地图档（[lod] middle / map）：卡片级的同一张卡（皮肤、卡面、装饰走 node.rs `paint_far`），纸上的字换成放大的标题（glance.rs）。
    /// 短边小到 [lod] flat 的只剩一块平涂的面。
    fn far(&mut self, cx: &Cx, p: &Pick, faded: bool, fade: f32, layers: &mut Layers) -> Option<(Rect, End)> {
        let (sp, snap, basis, theme, dpr) = (cx.sp, cx.snap, cx.basis, cx.theme, cx.dpr);
        let item = &sp.items[p.item];
        let inst = &snap.instances[item.inst];
        let paper = &sp.papers[item.paper as usize];
        let sizing = cx.ui.size.filter(|(id, _)| *id == inst.id).map(|(_, z)| z);
        let rect = cx.to_rect(p.at, sizing.unwrap_or_else(|| sp.sheet(snap, p.item)).map(|v| v * p.k));
        let previewing = self.looks.has_preview(inst.id);
        // 底色全透明就是没有纸（自由文字 bare，同 sheet::paint）：远看整个不画、不占命中（浮条正在预览换面色时走真实样式）。
        if (!previewing && paper.fill.0[3] <= 0.0) || !overlaps(rect, cx.screen, 0.0) {
            return None;
        }
        let end = End { at: centre(rect), rect, opacity: p.alpha };
        let dragging = cx.ui.drag.is_some_and(|(ids, _)| ids.contains(&inst.id));
        // 短边屏上不到 [lod] flat（逻辑像素）：只剩一块平涂的直角面。影、棱、圆角（不到一像素）、字、图在这么小时分辨不出，
        // 一屏几千张时却是开销的大头；这里不查节点、不查皮肤，一张卡一个填充，渲染器再把连着的同色直角填充并成一条路径（restyle-v3.md 2.11）。
        if !previewing && (rect[2] - rect[0]).min(rect[3] - rect[1]) < theme.lod.flat * dpr {
            let out = if dragging { &mut layers.drag } else { &mut layers.items };
            out.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: paper.fill.alpha(p.alpha * fade) });
            return Some((rect, end));
        }
        let node = &snap.nodes[&item.node];
        let content = &basis.contents[&node.id];
        // 卡片级的样子（皮肤、卡面、标题装饰、悬停选中的影和选中框，样式缓存里有）：远看还是这张卡，只换纸上的字（glance.rs）。
        let (hover, selected) = (cx.hovered == Some(inst.id), cx.ui.selected.contains(&inst.id));
        let (mut target, skin, _) = self.looks.get(theme, Lod::Card, basis, inst, node, [hover, selected, faded]);
        target.size = sp.sheet(snap, p.item).map(|v| v as f32);
        if let Some(z) = sizing {
            target.size = z.map(|v| v as f32);
        }
        if target.fill.0[3] <= 0.0 {
            return None;
        }
        // 远看时也要与指针和手柄使用同一尺寸，不能让纸面落在手柄后面。
        let mut tr = theme.transition(cx.cause(inst.id));
        if sizing.is_some() {
            tr.ms = 0.0;
        }
        let mut style = self.motion.drive(inst.id.seed(), target, tr, cx.now);
        style.opacity *= p.alpha;
        let mut quiet = style;
        glance::quiet(&mut quiet);
        // 皮肤写了 far_image 的（照片）远看留照片；图解不开（kb-render 报的）就当没有图，退回纸 + 标题，不留一张白纸。
        let image = content.image_src.as_ref().filter(|s| skin.far_image && !cx.missing.contains(*s));
        let nv = NodeView {
            style: &quiet,
            skin,
            center: centre(rect),
            zoom: (cx.zoom * p.k) as f32,
            dpr,
            content,
            kind_name: "",
            sound: cx.ui.sound.of(content),
            theme,
            seed: inst.id.seed(),
            editing: false,
            missing: false,
        };
        let out = layers.at(order(hover, selected, dragging));
        let card = nv.paint_far(out);
        // 标题的笔和纸同一个尺寸单位（不按 `unit_of` 冻在进地图档那一刻）：标题按纸的单位排一次、跟着纸缩放（glance.rs）。
        let mut pen = Painter::new(out, theme, nv.k(), dpr, inst.id.seed(), style.opacity, centre(rect));
        // 没有标题的卡（引文）写正文第一行：中间档不留空白的纸（样张同）。已带大角标贴纸（skin.mark）的卡不再叠加微小灰圈。
        let todo = (!content.items.is_empty() && skin.mark.is_none()).then(|| content.items.iter().all(|(_, d)| *d));
        let face = glance::Face { title: Some((inst.id, content.far_title())), image, todo };
        glance::paint(&mut pen, (card.0, card.1), card.2, &style, &face, &theme.lod, &mut self.titles);
        Some((card.0, End { at: centre(card.0), rect: card.0, opacity: p.alpha }))
    }

    /// 近看的卡（含近看 ↔ 远看交叉淡化）：目标样式交给 kb-motion 过渡后画；far_t > 0 时在同一张纸上平滑淡出近看文字并淡入远看标题。
    #[allow(clippy::too_many_arguments)]
    fn near(&mut self, cx: &Cx, p: &Pick, faded: bool, far_t: f32, layers: &mut Layers, foots: &mut Vec<(Id, FootHits)>, edit: &mut Option<EditBox>) -> Option<(Rect, End)> {
        let (sp, snap, basis, theme, ui) = (cx.sp, cx.snap, cx.basis, cx.theme, cx.ui);
        let item = &sp.items[p.item];
        let inst = &snap.instances[item.inst];
        // 屏外的先不查样式（按卡的尺寸留一圈边）。
        let pad = sp.config.geometry.slot[0].max(sp.config.geometry.slot[1]);
        let paper = sp.papers[item.paper as usize].size;
        let half = [item.size[0].max(paper[0] as f64), item.size[1].max(paper[1] as f64)];
        if !overlaps(cx.to_rect(p.at, [half[0] * p.k + 2.0 * pad, half[1] * p.k + 2.0 * pad]), cx.screen, 0.0) {
            return None;
        }
        let node = &snap.nodes[&item.node];
        let hover = cx.hovered == Some(inst.id);
        let flags = [hover, ui.selected.contains(&inst.id), faded];
        // 近看档始终按完整卡片级样式（含色带 / 引号 / 行号 / 角标装饰），缩小到远看门槛后直接与 glance 交叉淡化，避免跨阈值时闪烁成无装饰标题样式。
        let (mut target, skin, _) = self.looks.get(theme, Lod::Card, basis, inst, node, flags);
        // 卡的尺寸是空间里量好的那一个（fit.rs：宽是写的或皮肤的，高跟内容或手拉的），点中、选中框也是它。
        if item.frame.is_none() {
            target.size = item.size.map(|v| v as f32);
        }
        // 正在改大小的那张按预览尺寸画（正文跟着重排），松手、快照回来前也是。
        let resizing = ui.size.filter(|(id, _)| *id == inst.id);
        if let Some((_, z)) = resizing {
            target.size = z.map(|v| v as f32);
        }
        let editing = ui.editing == Some(inst.id);
        let typed = ui.typed.filter(|(id, _)| *id == inst.id).map(|(_, c)| c);
        let content = typed.unwrap_or(&basis.contents[&node.id]);
        target.typing = if editing { 1.0 } else { 0.0 };
        let mut nv = NodeView {
            style: &target,
            skin,
            center: cx.view.to_screen(p.at).map(|v| v as f32),
            zoom: (cx.zoom * p.k) as f32,
            dpr: cx.dpr,
            content,
            kind_name: theme.kind_name(&node.kind),
            sound: ui.sound.of(content),
            theme,
            seed: inst.id.seed(),
            editing,
            missing: content.image_src.as_ref().is_some_and(|s| cx.missing.contains(s)),
        };
        // 按目标样式落在屏外的不过渡、不画（kb-motion 在 sweep 时丢掉它，回到画面直接是目标值）。
        if !overlaps(nv.rect(), cx.screen, 0.0) {
            return None;
        }
        // 拖拽改尺寸期间尺寸必须零延迟跟手，避免中心点即时移动而尺寸被弹簧拖后造成锚定角反复晃动。
        let mut tr = theme.transition(cx.cause(inst.id));
        if resizing.is_some() {
            tr.ms = 0.0;
        }
        // 只有纯标题大字卡（或大标题装饰）进出编辑才按 [edit] ease 缓动；普通有正文卡直接到位，收笔零延迟零闪烁。
        let track = self.motion.track(inst.id.seed(), cx.now);
        let morph_title = slots::big_title(skin) || (content.body.is_empty() && target.fill.0[3] > 0.0);
        let easing = morph_title && track.is_some_and(|(to, now)| to.typing != target.typing || (now.typing > 0.0 && now.typing < 1.0));
        if easing {
            tr.ms = theme.edit.ease;
        } else if typed.is_some() || track.is_some_and(|(to, _)| to.typing != target.typing) {
            tr.ms = 0.0;
        }
        let mut style = self.motion.drive(inst.id.seed(), target, tr, cx.now);
        // 它往右、往下长，左上角不动（kb-command grow.rs 同一规矩）：尺寸还在缓时中心跟着缓到的尺寸挪。
        if typed.is_some() {
            let (now, to) = (node::rect(&style, nv.center, nv.zoom, nv.dpr), node::rect(&target, nv.center, nv.zoom, nv.dpr));
            nv.center = [0, 1].map(|a| nv.center[a] + (now[a + 2] - now[a] - (to[a + 2] - to[a])) / 2.0);
        }
        style.opacity *= p.alpha;
        let full = style;
        nv.style = &style;
        let rect = nv.rect();
        if nv.editing {
            *edit = Some(nv.edit_box());
        }
        // 悬停的、选中的卡画在最上层（按过的卡到最上层，ui-redesign.md「白板编辑规矩」移动）；正在拖动的卡单独放进 layers.drag 供界面叠在收集盒托盘上方。
        if ui.hidden != Some(inst.id) {
            let dragging = ui.drag.is_some_and(|(ids, _)| ids.contains(&inst.id));
            let out = layers.at(order(hover, flags[1], dragging));
            let far_image = content.image_src.as_ref().filter(|s| skin.far_image && !cx.missing.contains(*s));
            let hits = if far_t > 0.0 && !nv.editing && far_image.is_some() {
                // 照片卡近看 ↔ 远看过渡：照片从近看高平滑缩至 [frame.cover] top，近看页脚随 (1 - far_t) 淡出、远看标题随 far_t 淡入。
                let mut quiet = full;
                glance::quiet(&mut quiet);
                let qnv = NodeView { style: &quiet, ..nv };
                let card = qnv.paint_far(out);
                let src = far_image.expect("已判断有图");
                let foot_h = if !content.title.is_empty() || !content.date.is_empty() { full.foot.row * qnv.k() } else { 0.0 };
                let near_b = card.0[3] - foot_h;
                let far_b = card.0[1] + (card.0[3] - card.0[1]) * theme.frame.cover.top;
                let photo_b = lerp(&near_b, &far_b, far_t);
                let photo = [card.0[0], card.0[1], card.0[2], photo_b];
                out.push(Prim::Clip { rect: card.0, radius: card.1[0], corner: card.1[1] });
                out.push(Prim::Fill { rect: photo, radius: 0.0, corner: 1.0, color: theme.frame.stack.photo_fill.alpha(full.opacity) });
                out.push(Prim::Image { rect: photo, src: src.clone(), alpha: full.opacity });
                out.push(Prim::Unclip);
                let mut near_pen = Painter::new(out, theme, qnv.k(), cx.dpr, inst.id.seed(), full.opacity * (1.0 - far_t), qnv.center);
                let hits = slots::paint_foot(&mut near_pen, &full, skin, content, card.0, card.1[0]);
                // 标题按远看最后那一截排一次，不跟着照片下沿逐帧重排。
                let area = [card.0[0], far_b, card.0[2], card.0[3]];
                let mut pen = Painter::new(out, theme, qnv.k(), cx.dpr, inst.id.seed(), full.opacity * far_t, qnv.center);
                let face = glance::Face { title: Some((inst.id, content.far_title())), image: None, todo: None };
                glance::paint(&mut pen, (card.0, card.1), area, &full, &face, &theme.lod, &mut self.titles);
                hits
            } else {
                let hits = nv.paint_near(out, 1.0 - far_t);
                if far_t > 0.0 && !nv.editing && full.fill.0[3] > 0.0 {
                    let card = nv.far_box();
                    let mut pen = Painter::new(out, theme, nv.k(), cx.dpr, inst.id.seed(), full.opacity * far_t, nv.center);
                    let todo = (!content.items.is_empty() && skin.mark.is_none()).then(|| content.items.iter().all(|(_, d)| *d));
                    let face = glance::Face { title: Some((inst.id, content.far_title())), image: None, todo };
                    glance::paint(&mut pen, (card.0, card.1), card.2, &full, &face, &theme.lod, &mut self.titles);
                }
                hits
            };
            if !faded {
                foots.push((inst.id, hits));
            }
        }
        Some((rect, End { at: nv.center, rect, opacity: full.opacity }))
    }
}

/// 大小为 size（父级单位，整个框）的框顶上的名字版面 [宽, 高]：几何只问 kb-layout（改大小的预览尺寸也走它）。
fn band(cx: &Cx, size: [f64; 2]) -> [f32; 2] {
    let body = cx.sp.config.geometry.body(size);
    [size[0] as f32, (size[1] - body[1]) as f32]
}

/// 递归查找白板 `space` 内第一张可解码的图片（先看直接子卡，再看子白板），保证父白板也能拿到板内首图。
fn first_image(sp: &crate::space::SpaceView, basis: &crate::basis::Basis, missing: &std::collections::HashSet<Arc<str>>, space: usize, depth: usize) -> Option<Arc<str>> {
    if depth > 8 {
        return None;
    }
    let children = &sp.spaces[space].children;
    for &c in children {
        if let Some(src) = basis.contents.get(&sp.items[c].node).and_then(|ct| ct.image_src.as_ref()).filter(|s| !missing.contains(*s)) {
            return Some(src.clone());
        }
    }
    for &c in children {
        if let Some(sub) = sp.items[c].frame
            && let Some(src) = first_image(sp, basis, missing, sub, depth + 1)
        {
            return Some(src);
        }
    }
    None
}

/// 一块框此刻一个样式单位占多少屏幕像素（屏上宽 / 局部宽）。
fn rect_unit(rect: Rect, size: [f64; 2]) -> f32 {
    if size[0] > 0.0 { (rect[2] - rect[0]) / size[0] as f32 } else { 0.0 }
}
