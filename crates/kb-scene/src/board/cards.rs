//! 框和卡这一遍：先画展开的框（框底 / 目录卡的纸交叉淡入淡出、框的名字），再画挑出来的每一项，三条路：
//! 收起的框（近看是目录卡、叠纸，远看是盖满框位置的一叠纸，cover.rs）、远看的卡（中间档、地图档还是这张卡，只换纸上的字，glance.rs）、
//! 近看的卡（目标样式交给 kb-motion 过渡，node.rs）。画的同时记下每项画在哪（drawn.rs）和命中框。
//! 跨帧留着样式过渡和几样缓存（样式、封面照、收起的一叠上的微缩、远看标题），主题、后台缓存或预览换了一起清。

use std::{collections::HashMap, sync::Arc};

use kb_domain::Id;
use kb_motion::Motion;
use kb_theme::{Lod, NodeStyle, Rgba};

use super::{Cx, Layers, drawn::Drawn};
use crate::{
    cover,
    cull::Key,
    draw::{Prim, Rect, centre, overlaps},
    edge::End,
    frame::{self, Pivot},
    glance,
    lod::Far,
    mini::{self, Mini},
    looks::Looks,
    node::NodeView,
    painter::Painter,
    slots::FootHits,
    space::Shown,
    ui::EditBox,
    walk::Pick,
};

#[derive(Default)]
pub struct Cards {
    motion: Motion<NodeStyle>,
    /// 目标样式的缓存（looks.rs）；键 =（主题版本、后台缓存的 key）和预览的 `serial`（0 = 没有），变了才清。
    looks: Looks,
    key: Option<(u64, Key)>,
    preview: u64,
    /// 上一帧那份"解不开的图"（按指针比）：变了封面照要重挑。
    missing: usize,
    /// 每个空间目录卡上的封面照（框里第一张图的 src，没有是 None）：画到这张目录卡时才找一次。
    covers: HashMap<usize, Option<Arc<str>>>,
    /// 每个空间收起时顶上那张纸的微缩（mini.rs）：版面只随内容变（后台缓存的 key 跟着快照的版本换），画到这一叠时才算一次。
    minis: HashMap<usize, Mini>,
    /// 中间档标题折好的行（glance.rs）。
    titles: glance::Titles,
}

/// 这一遍报给白板的：命中框（实例、展开的区域的名字那一行）、正在编辑的卡的位置、该进去的框。
pub struct Laid {
    pub rects: Vec<(Id, Rect)>,
    pub names: Vec<(Id, Rect)>,
    pub edit: Option<EditBox>,
    pub enter: Option<Id>,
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
    }

    /// 帧末丢掉走完的样式过渡；还有在走的返回 true。
    pub fn sweep(&mut self) -> bool {
        self.motion.sweep()
    }

    /// body：每个展开的框的框身摊开了几成（walk.rs `body`，和 `shown.opened()` 一一对应）。foots：卡页脚的命中框（功能名、"⋯"），这里重填。
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, cx: &Cx, cull: Key, shown: &Shown, body: &[f32], picks: &[Pick], drawn: &mut Drawn, layers: &mut Layers, foots: &mut Vec<(Id, FootHits)>) -> Laid {
        // 样式缓存只认这一份主题和这一份后台缓存（区域覆盖、树配色来自它）。框的样子也在里面。
        let preview = cx.ui.preview.map_or(0, |p| p.serial);
        let missing = Arc::as_ptr(cx.missing) as usize;
        if self.key != Some((cx.theme.version, cull)) || self.preview != preview || self.missing != missing {
            self.missing = missing;
            self.looks.clear();
            self.looks.preview = cx.ui.preview.map(|p| p.patches.clone()).unwrap_or_default();
            self.covers.clear();
            self.minis.clear();
            self.titles.clear();
            self.key = Some((cx.theme.version, cull));
            self.preview = preview;
        }
        let mut laid = Laid { rects: Vec::new(), names: Vec::new(), edit: None, enter: None };
        self.opened(cx, shown, body, drawn, layers, &mut laid);
        foots.clear();
        let faded_k = cx.theme.state.get("faded").and_then(|s| s.opacity).unwrap_or(1.0);
        for p in picks {
            let item = &cx.sp.items[p.item];
            let inst = &cx.snap.instances[item.inst];
            let faded = cx.ui.focus.is_some_and(|f| !f.at.contains_key(&inst.id));
            let fade = if faded { faded_k } else { 1.0 };
            let at = if item.frame.is_some() {
                self.closed(cx, p, fade, drawn, layers)
            } else if cx.far != Far::Near {
                self.far(cx, p, faded, fade, &mut layers.items, &mut layers.top)
            } else {
                self.near(cx, p, faded, layers, foots, &mut laid.edit)
            };
            let Some((rect, end)) = at else { continue };
            if !faded {
                laid.rects.push((inst.id, rect));
            }
            drawn.mark(p.item, end);
        }
        laid
    }

    /// 展开的框：框身、名字；当前空间里直接展开的框盖满视口、短边够大时报进入（再往里的框等进去以后成了第一层再说）。
    fn opened(&mut self, cx: &Cx, shown: &Shown, body: &[f32], drawn: &mut Drawn, layers: &mut Layers, laid: &mut Laid) {
        let (sp, snap, theme, screen) = (cx.sp, cx.snap, cx.theme, cx.screen);
        let opened = shown.opened();
        // 名字签先量后画：每个框的（框在屏上的矩形、尺寸单位、名字那一行的矩形），量完再按里外挪开（见下）。
        let mut names: Vec<(Rect, f32, Rect)> = Vec::with_capacity(opened.len());
        let mut scratch = Vec::new();
        for (o, &q) in opened.iter().zip(body) {
            let (c, xf) = (o.item, &o.xf);
            let item = &sp.items[c];
            let inst = &snap.instances[item.inst];
            // 框的中心和大小在外面那一层：外层的比例（不含它自己的展开插值）；正在改大小时按预览尺寸画。
            let k = o.parent.map_or(1.0, |q| opened[q].xf.size);
            let size = cx.ui.size.filter(|(id, _)| *id == inst.id).map_or(item.size, |(_, z)| z);
            let rect = cx.to_rect(xf.map(sp.spaces[o.space].origin), size.map(|v| v * k));
            let p = xf.alpha;
            let space = item.frame.expect("展开的是框");
            let preview_tint = self.looks.preview_tint(inst.id);
            let look = self.looks.frame(theme, cx.basis, inst);
            let tint = preview_tint.as_deref().or(sp.spaces[space].tint.as_deref());
            let paper = &sp.papers[item.paper as usize];
            let count = sp.spaces[space].children.len();
            let no_title = |_: usize| "";
            let mut pv = Pivot { rect, look, name: &snap.nodes[&item.node].title, tint, paper, entries: &[], count, title: &no_title, cover: None, small: false, unit: cx.unit_of(k), opacity: p, dpr: cx.dpr, seed: inst.id.seed() };
            // 框身：摊开的框底和目录卡的纸按 walk.rs 的进度交叉淡入淡出（目录卡的字由收起的那一段写在这张纸上）；名字照总进度画一回。
            if q > 0.0 {
                frame::open(&mut layers.bodies, &pv, theme);
            }
            if q < 1.0 {
                pv.opacity = o.parent.map_or(1.0, |i| opened[i].xf.alpha) * (1.0 - q);
                frame::peek(&mut layers.bodies, &pv, theme);
            }
            layers.trays.push((space, layers.bodies.len()));
            pv.opacity = p;
            scratch.clear();
            names.push((rect, pv.unit, frame::tab(&mut scratch, &pv, theme)));
            laid.rects.push((inst.id, rect));
            drawn.mark(c, End { at: centre(rect), rect, opacity: p });
            let k = ((rect[2] - rect[0]) / screen[2]).min((rect[3] - rect[1]) / screen[3]);
            if o.parent.is_none() && xf.alpha >= 1.0 && rect[0] <= 0.0 && rect[1] <= 0.0 && rect[2] >= screen[2] && rect[3] >= screen[3] && k >= theme.frame.enter {
                laid.enter = Some(inst.id);
            }
        }
        // 子框贴着外框的左上角放时，两个名字签落在同一处、互相压住：外框的名字往上挪到子框名字签的上面（只是画法，位置数据不动）。
        // 从里往外（opened 是从外往里排的）：子框先定好，外框再躲开它挪完的位置；一层层往上让。
        let mut lift = vec![0.0f32; opened.len()];
        for i in (0..opened.len()).rev() {
            for j in (i + 1..opened.len()).filter(|&j| opened[j].parent == Some(i)) {
                let (mine, kid) = (names[i].2, names[j].2);
                let up = mine[3] - lift[i] - (kid[1] - lift[j]);
                if up > 0.0 && overlaps([mine[0], mine[1] - lift[i], mine[2], mine[3] - lift[i]], [kid[0], kid[1] - lift[j], kid[2], kid[3] - lift[j]], 0.0) {
                    lift[i] += up;
                }
            }
        }
        for (i, o) in opened.iter().enumerate() {
            let item = &sp.items[o.item];
            let inst = &snap.instances[item.inst];
            let space = item.frame.expect("展开的是框");
            let preview_tint = self.looks.preview_tint(inst.id);
            let look = self.looks.frame(theme, cx.basis, inst);
            let (r, unit, _) = names[i];
            // 名字签的位置只看框的上边：上边往上挪 lift，签就跟着上去，左右、宽度不变。
            let no_title = |_: usize| "";
            let pv = Pivot { rect: [r[0], r[1] - lift[i], r[2], r[3]], look, name: &snap.nodes[&item.node].title, tint: preview_tint.as_deref().or(sp.spaces[space].tint.as_deref()), paper: &sp.papers[item.paper as usize], entries: &[], count: sp.spaces[space].children.len(), title: &no_title, cover: None, small: false, unit, opacity: o.xf.alpha, dpr: cx.dpr, seed: inst.id.seed() };
            laid.names.push((inst.id, frame::tab(&mut layers.tabs, &pv, theme)));
        }
    }

    /// 收起的框：盖满框的位置。远看（中间档、地图档）画成一块（cover.rs）：框里的卡读不出了才收起，目录卡上的字也一样读不出。
    /// 近看是叠纸；正在目录卡和摊开之间过渡的框，纸已经由展开的那一段画了（drawn 里有它）：这里只写目录，不再叠一张半透明的纸。
    fn closed(&mut self, cx: &Cx, p: &Pick, fade: f32, drawn: &Drawn, layers: &mut Layers) -> Option<(Rect, End)> {
        let (sp, snap, basis, theme) = (cx.sp, cx.snap, cx.basis, cx.theme);
        let item = &sp.items[p.item];
        let space = item.frame?;
        let inst = &snap.instances[item.inst];
        let size = cx.ui.size.filter(|(id, _)| *id == inst.id).map_or(item.size, |(_, z)| z);
        let rect = cx.to_rect(p.at, size.map(|v| v * p.k));
        if !overlaps(rect, cx.screen, 0.0) {
            return None;
        }
        let preview_tint = self.looks.preview_tint(inst.id);
        let look = self.looks.frame(theme, basis, inst);
        let children = &sp.spaces[space].children;
        // 封面照：框里第一张渲染器解得开的图。
        let cover = self.covers.entry(space).or_insert_with(|| children.iter().find_map(|&c| basis.contents.get(&sp.items[c].node)?.image_src.clone().filter(|s| !cx.missing.contains(s)))).as_ref();
        // 索引卡上的子项标题：frame.rs 只为写得下的那几行来取。
        let title_of = |c: usize| snap.nodes[&sp.items[c].node].title.as_str();
        let paper = &sp.papers[item.paper as usize];
        let tint = preview_tint.as_deref().or(sp.spaces[space].tint.as_deref());
        let pv = Pivot { rect, look, name: &snap.nodes[&item.node].title, tint, paper, entries: children, count: children.len(), title: &title_of, cover, small: p.small, unit: cx.unit_of(p.k), opacity: p.alpha * fade, dpr: cx.dpr, seed: inst.id.seed() };
        let out = if cx.hovered == Some(inst.id) { &mut layers.top } else { &mut layers.items };
        if cx.far != Far::Near {
            let m = self.minis.entry(space).or_insert_with(|| mini::build(sp, snap, theme, space, look.cover.sheets.len(), look.cover.mini.most as usize));
            cover::stack(out, &pv, theme, m, &sp.papers);
        } else if drawn.get(p.item).is_some() {
            frame::index_card(out, &pv, theme);
        } else {
            frame::closed(out, &pv, theme);
        }
        Some((rect, End { at: centre(rect), rect, opacity: p.alpha }))
    }

    /// 中间档、地图档（[lod] middle / map）：卡片级的同一张卡（皮肤、卡面、装饰走 node.rs `paint_far`），纸上的字换成放大的标题（glance.rs）。
    /// 短边小到 [lod] flat 的只剩一块平涂的面。
    fn far(&mut self, cx: &Cx, p: &Pick, faded: bool, fade: f32, out: &mut Vec<Prim>, top: &mut Vec<Prim>) -> Option<(Rect, End)> {
        let (sp, snap, basis, theme, dpr) = (cx.sp, cx.snap, cx.basis, cx.theme, cx.dpr);
        let item = &sp.items[p.item];
        let inst = &snap.instances[item.inst];
        let paper = &sp.papers[item.paper as usize];
        let rect = cx.to_rect(p.at, sp.sheet(snap, p.item).map(|v| v * p.k));
        // 底色全透明就是没有纸（自由文字 bare，同 sheet::paint）：远看整个不画、不占命中。
        if paper.fill.0[3] <= 0.0 || !overlaps(rect, cx.screen, 0.0) {
            return None;
        }
        let end = End { at: centre(rect), rect, opacity: p.alpha };
        // 短边屏上不到 [lod] flat（逻辑像素）：只剩一块平涂的直角面。影、棱、圆角（不到一像素）、字、图在这么小时分辨不出，
        // 一屏几千张时却是开销的大头；这里不查节点、不查皮肤，一张卡一个填充，渲染器再把连着的同色直角填充并成一条路径（restyle-v3.md 2.11）。
        if (rect[2] - rect[0]).min(rect[3] - rect[1]) < theme.lod.flat * dpr {
            out.push(Prim::Fill { rect, radius: 0.0, corner: 1.0, color: paper.fill.alpha(p.alpha * fade) });
            return Some((rect, end));
        }
        let node = &snap.nodes[&item.node];
        let content = &basis.contents[&node.id];
        // 卡片级的样子（皮肤、卡面、标题装饰、悬停选中的影和选中框，样式缓存里有）：远看还是这张卡，只换纸上的字（glance.rs）。
        let (hover, selected) = (cx.hovered == Some(inst.id), cx.ui.selected.contains(&inst.id));
        let (mut style, skin, _) = self.looks.get(theme, Lod::Card, basis, inst, node, [hover, selected, faded]);
        if let Some(z) = inst.size {
            style.size = z.map(|v| v as f32);
        }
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
            sound: Default::default(),
            theme,
            seed: inst.id.seed(),
            editing: false,
            missing: false,
        };
        let out = if hover || selected { top } else { out };
        let card = nv.paint_far(out);
        // 标题的笔和纸同一个尺寸单位（不按 `unit_of` 冻在进地图档那一刻）：标题按纸的单位排一次、跟着纸缩放（glance.rs）。
        let mut pen = Painter::new(out, theme, nv.k(), dpr, inst.id.seed(), style.opacity, centre(rect));
        // 没有标题的卡（引文）写正文第一行：中间档不留空白的纸（样张同）。
        let todo = (!content.items.is_empty()).then(|| content.items.iter().all(|(_, d)| *d));
        let face = glance::Face { title: Some((inst.id, content.far_title())), image, todo };
        glance::paint(&mut pen, (card.0, card.1), card.2, &style, &face, &theme.lod, &mut self.titles);
        Some((card.0, End { at: centre(card.0), rect: card.0, opacity: p.alpha }))
    }

    /// 近看的卡：目标样式（级别、类型、区域、状态合并出来的）交给 kb-motion 过渡后画；页脚的"⋯"画的时候一并给出命中框。
    fn near(&mut self, cx: &Cx, p: &Pick, faded: bool, layers: &mut Layers, foots: &mut Vec<(Id, FootHits)>, edit: &mut Option<EditBox>) -> Option<(Rect, End)> {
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
        let card = (p.lvl == Lod::Label).then(|| self.looks.get(theme, Lod::Card, basis, inst, node, flags).0);
        let (mut target, skin, _) = self.looks.get(theme, p.lvl, basis, inst, node, flags);
        if let Some(card) = &card {
            same_paper(&mut target, card);
        }
        // 实例写了尺寸（放进来的照片按比例、自由文字按字、四角缩放）就按它画，否则是皮肤的大小。
        if let Some(z) = inst.size {
            target.size = z.map(|v| v as f32);
        }
        // 正在改大小的那张按预览尺寸画（正文跟着重排），松手、快照回来前也是。
        if let Some((_, z)) = ui.size.filter(|(id, _)| *id == inst.id) {
            target.size = z.map(|v| v as f32);
        }
        let content = &basis.contents[&node.id];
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
            editing: ui.editing == Some(inst.id),
            missing: content.image_src.as_ref().is_some_and(|s| cx.missing.contains(s)),
        };
        // 按目标样式落在屏外的不过渡、不画（kb-motion 在 sweep 时丢掉它，回到画面直接是目标值）。
        if !overlaps(nv.rect(), cx.screen, 0.0) {
            return None;
        }
        let mut style = self.motion.drive(inst.id.seed(), target, theme.transition(cx.cause(inst.id)), cx.now);
        style.opacity *= p.alpha;
        nv.style = &style;
        let rect = nv.rect();
        if nv.editing {
            *edit = Some(nv.edit_box());
        }
        // 悬停的、选中的卡画在最上层（按过的卡到最上层，ui-redesign.md「白板编辑规矩」移动）。聚焦看拿起来的那张不画（也就没有"⋯"），命中框照记。
        if ui.hidden != Some(inst.id) {
            let hits = nv.paint(if hover || flags[1] { &mut layers.top } else { &mut layers.items });
            if !faded {
                foots.push((inst.id, hits));
            }
        }
        Some((rect, End { at: nv.center, rect, opacity: style.opacity }))
    }
}

/// 标签级是同一张纸：纸本身（大小、比例、纸色、圆角、纸边、棱、两层影）取这张卡在卡片级、同样状态下的样子
/// （悬停、选中时纸边和影子的变化也跟着），纸上的字按 [node.label]。换级时纸不变，只是字在变（kb-motion 过渡）。
fn same_paper(t: &mut NodeStyle, card: &NodeStyle) {
    (t.size, t.scale, t.radius, t.fill, t.fill_mode, t.edge, t.bevel, t.shadow, t.shadow2) =
        (card.size, card.scale, card.radius, card.fill, card.fill_mode, card.edge, card.bevel, card.shadow, card.shadow2);
    // 边框、闪卡露出的卡边、页签也是纸的一部分（[border.*] [heading.tab]）。
    (t.stroke, t.peek, t.hl.tab, t.hl.tab_x, t.hl.color) = (card.stroke, card.peek, card.hl.tab, card.hl.tab_x, card.hl.color);
}
