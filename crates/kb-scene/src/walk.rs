//! 这一帧画什么（design/recursive-expand.md 第 1 节）：从当前空间出发一次遍历，框在屏幕上够大就摊开、一层层往里，
//! 屏幕上同时画的东西不超过主题 `[frame] budget`。只是规则，不画（board.rs 照结果画）。
//! 收起的框按短边屏幕像素分三档（design/space.md 规则 7）：小于 `[frame] peek` 是目录卡；peek 到 `[frame] open` 是真微缩
//! ——和摊开走同一条路（里面的子项按同一个换算摆、连线照画），只是框身还是那张纸、里面的框不再往里开；open 以上摊开。
//! 框里的卡标题读不出了（`Space::title` × 有效缩放 < [lod] read，逐框判、带回差），这个框不摊开也不微缩，收成一块（cover.rs），
//! 里面的卡一张都不挑；位置和大小还是框自己的，缩放时不挪。
//! 一个按"上一帧展开过、屏幕面积"排的优先队列：大的先摊开，已展开的排前面；卡数压到上限时收起的总是最小、最新的那几个，不来回闪。
//! 超过上限后不再展开任何框（不跳过一个去试更小的），结果只随缩放单调变。
//! 做法同地形 ROAM（Duchaineau 等，1997）和 Cesium 3D Tiles 的 maximumScreenSpaceError + 上限：按屏幕误差往下细化，带一个总量上限。

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
};

use kb_domain::{Id, Snapshot};
use kb_motion::Motion;
use kb_theme::{Lod, Theme};

use crate::{
    lod,
    space::{Open, SpaceView, Xf},
    viewport::Viewport,
};

/// 这一帧要画的一样东西：第几个实例、中心在当前空间的哪（含拖动、展开的散开）、所在那一层的比例、各层展开进度乘出来的透明度、那一层的级别。
/// `small`：在一个没摊开的框里（微缩、或正在收起）：收起的框的名字跟着纸缩、小到看不清画成淡墨条，不按最小屏幕字号往外写（小框挤在一起会互相压）。
pub struct Pick {
    pub item: usize,
    pub at: [f64; 2],
    pub k: f64,
    pub alpha: f32,
    pub lvl: Lod,
    pub small: bool,
}

/// 一帧的输入。`level` 是当前空间那一层的级别（白板定的）；`skip` 是聚焦拉走的成员（另画）；`drag` 是拖动预览。
/// `far`：远看（中间档、地图档，白板定的）——收起的框画成一块，和摊开的托盘、微缩的纸是两种东西，换的那一帧不过渡。
pub struct Input<'a> {
    pub sp: &'a SpaceView,
    pub snap: &'a Snapshot,
    pub cur: usize,
    pub view: &'a Viewport,
    pub theme: &'a Theme,
    pub level: Lod,
    pub far: bool,
    pub now: f64,
    pub skip: &'a HashSet<usize>,
    pub drag: Option<(&'a HashSet<Id>, [f64; 2])>,
}

/// 跨帧记着的：哪些框摊开、哪些框露出里面（摊开或微缩；回差要上一帧的）、每个展开的框的级别（换级别要回差）、
/// 每个框的两道进度（kb-motion [motion] unfold，一条轨道两个分量）：[目录卡 → 里面的内容, 微缩的纸 → 摊开的框身]。
/// `body` 和 `run` 的 `opened` 一一对应：每个框的框身摊开了几成（0 = 微缩的纸，1 = 摊开的框底），board.rs 照它交叉淡入淡出。
#[derive(Default)]
pub struct Walk {
    open: HashSet<Id>,
    open_next: HashSet<Id>,
    shown: HashSet<Id>,
    shown_next: HashSet<Id>,
    levels: HashMap<Id, Lod>,
    levels_next: HashMap<Id, Lod>,
    pub unfold: Motion<[f32; 2]>,
    /// 上一帧收成一块的框（回差要上一帧的）。
    blocks: HashSet<Id>,
    blocks_next: HashSet<Id>,
    /// 上一帧是不是远看：进出远看的那一帧框直接收拢 / 摊开，不走 unfold 过渡。
    far: bool,
    body: Vec<f32>,
    heap: BinaryHeap<Cand>,
    kids: Vec<usize>,
}

/// 队列里一个待定的框：外面那个展开的框（`opened` 下标，None 是当前空间）。`was_shown`：上一帧露出了里面（摊开或微缩）。
struct Cand {
    was_shown: bool,
    area: f64,
    item: usize,
    parent: Option<usize>,
}

impl Ord for Cand {
    fn cmp(&self, o: &Self) -> Ordering {
        self.was_shown.cmp(&o.was_shown).then(self.area.total_cmp(&o.area)).then(o.item.cmp(&self.item))
    }
}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl PartialEq for Cand {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Cand {}

impl Walk {
    /// `run` 的 `opened` 里每个框的框身摊开了几成（同下标）。
    pub fn body(&self) -> &[f32] {
        &self.body
    }

    /// 挑出这一帧要画的：`picks`（卡、收起的框、纸形）和 `opened`（摊开、微缩或正在过渡的框，从外往里）。两张表由调用方复用。
    pub fn run(&mut self, i: &Input, picks: &mut Vec<Pick>, opened: &mut Vec<Open>) {
        self.body.clear();
        let (sp, fr) = (i.sp, &i.theme.frame);
        let (zoom, scale) = (i.view.zoom, sp.config.geometry.scale);
        // 远看收起的框是一块（cover.rs），和托盘、微缩的纸不是同一张纸：两种都半透明叠着是一团影，远看（和进出远看那一帧）框的收拢、摊开都不过渡。
        let spec = if i.far || self.far { kb_theme::Transition { ms: 0.0, ..i.theme.transition("unfold") } } else { i.theme.transition("unfold") };
        self.far = i.far;
        // 查询框多留一张卡的边：卡的中心在框外、身子还在屏幕上的也要。局部单位（子项自己的尺寸是局部的）。
        let pad = sp.config.geometry.slot[0].max(sp.config.geometry.slot[1]);
        let (lo, hi) = (i.view.to_world([0.0, 0.0]), i.view.to_world(i.view.size));
        let drag = |id: &Id| match i.drag {
            Some((ids, d)) if ids.contains(id) => d,
            _ => [0.0, 0.0],
        };
        // 当前空间按视口查；拖动中的卡按预览位置画，可能已经从查询框外拖进来。
        let mut kids = std::mem::take(&mut self.kids);
        kids.clear();
        kids.extend(sp.within(i.cur, [lo[0] - pad, lo[1] - pad], [hi[0] + pad, hi[1] + pad]));
        if let Some((ids, _)) = i.drag {
            kids.extend(ids.iter().filter_map(|id| sp.at.get(id).copied()).filter(|&k| sp.items[k].space == i.cur));
        }
        kids.sort_unstable();
        kids.dedup();
        kids.retain(|k| !i.skip.contains(k));
        // 已经算进上限的个数：展开一个框时把它里面看得见的子项一次算进来（它自己那一样换成里面的）。
        let mut used = kids.len();
        let mut full = false;
        self.place(i, &kids, &Xf::IDENTITY, i.level, None, picks, &drag);
        while let Some(c) = self.heap.pop() {
            let (parent, plvl) = c.parent.map_or((Xf::IDENTITY, i.level), |o| (opened[o].xf, opened[o].lvl));
            let item = &sp.items[c.item];
            let inst = &i.snap.instances[item.inst];
            let space = item.frame.expect("队列里只有框");
            let d = drag(&inst.id);
            let p0 = parent.map(inst.pos);
            let at = [p0[0] + d[0], p0[1] + d[1]];
            let size = parent.size * scale;
            // 展开后的子项：视口换算进框的局部坐标查（按展开后的位置；正在散开的也按它，同收起前一帧）。
            let origin = sp.spaces[space].origin;
            let down = |w: [f64; 2]| [origin[0] + (w[0] - at[0]) / size, origin[1] + (w[1] - at[1]) / size];
            let query = |kids: &mut Vec<usize>| {
                let (a, b) = (down(lo), down(hi));
                kids.clear();
                kids.extend(sp.within(space, [a[0] - pad, a[1] - pad], [b[0] + pad, b[1] + pad]).filter(|k| !i.skip.contains(k)));
                kids.sort_unstable();
            };
            // 外面那层摊开着、还没超上限时，按框的短边定档（每道门槛各带回差）：够 open 摊开，够 peek 微缩；
            // 两档都把里面看得见的子项算进上限，装不下就收成目录卡、之后不再展开别的框。
            let h = |was: bool| f64::from(if was { -fr.hysteresis } else { fr.hysteresis });
            let px = item.size[0].min(item.size[1]) * parent.size * zoom;
            let mut queried = false;
            let (mut shown, mut open) = (false, false);
            // 框里多半的卡标题在屏上多大：小于 read（带回差 band）就收成一块。
            let was = self.blocks.contains(&inst.id);
            let block = lod::step(zoom * size * sp.spaces[space].title, &[i.theme.lod.read as f64], i.theme.lod.band as f64, usize::from(!was)) == 0;
            if block {
                self.blocks_next.insert(inst.id);
            }
            // 远看不出微缩（纸上摆着一叠小纸，读作卡叠在一起）：要么摊开，要么收成一块；框里的子框要到 nest 才摊开（[frame] nest）。
            let peek = match (i.far, c.parent) {
                (false, _) => fr.peek,
                (true, None) => fr.open,
                (true, Some(_)) => fr.nest,
            };
            if parent.open && !full && !block && px >= peek as f64 + h(c.was_shown) {
                query(&mut kids);
                queried = true;
                if used - 1 + kids.len() <= fr.budget as usize {
                    used = used - 1 + kids.len();
                    shown = true;
                    open = px >= fr.open as f64 + h(self.open.contains(&inst.id));
                    self.shown_next.insert(inst.id);
                    if open {
                        self.open_next.insert(inst.id);
                    }
                } else {
                    full = true;
                }
            }
            let [p, q] = self.unfold.drive(inst.id.seed(), [f32::from(u8::from(shown)), f32::from(u8::from(open))], spec, i.now);
            if p < 1.0 {
                picks.push(Pick { item: c.item, at, k: parent.size, alpha: parent.alpha * (1.0 - p), lvl: plvl, small: !parent.open });
            }
            if p > 0.0 {
                if !queried {
                    query(&mut kids);
                }
                let prev = self.levels.get(&inst.id).copied().unwrap_or(Lod::Label);
                let lvl = lod::level(zoom * size, &i.theme.lod, prev);
                self.levels_next.insert(inst.id, lvl);
                // 局部点 q → 当前空间：框中心 + 比例 × 进度 ×（q − origin）；子项的大小不乘进度，散开时不缩。
                let s = size * p as f64;
                let xf = Xf { s, t: [at[0] - s * origin[0], at[1] - s * origin[1]], size, alpha: parent.alpha * p, open };
                opened.push(Open { item: c.item, frame: inst.id, space, parent: c.parent, lvl, xf });
                self.body.push(q);
                self.place(i, &kids, &xf, lvl, Some(opened.len() - 1), picks, &drag);
            }
        }
        self.kids = kids;
        std::mem::swap(&mut self.open, &mut self.open_next);
        self.open_next.clear();
        std::mem::swap(&mut self.shown, &mut self.shown_next);
        self.shown_next.clear();
        std::mem::swap(&mut self.levels, &mut self.levels_next);
        self.levels_next.clear();
        std::mem::swap(&mut self.blocks, &mut self.blocks_next);
        self.blocks_next.clear();
    }

    /// 一个展开的空间里看得见的子项：卡直接画，框进队列等着定展开还是收起。
    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, i: &Input, kids: &[usize], xf: &Xf, lvl: Lod, at: Option<usize>, picks: &mut Vec<Pick>, drag: &dyn Fn(&Id) -> [f64; 2]) {
        let sp = i.sp;
        let z = xf.size * i.view.zoom;
        for &k in kids {
            let item = &sp.items[k];
            let inst = &i.snap.instances[item.inst];
            if item.frame.is_some() {
                let area = item.size[0] * item.size[1] * z * z;
                self.heap.push(Cand { was_shown: self.shown.contains(&inst.id), area, item: k, parent: at });
                continue;
            }
            let (q, d) = (xf.map(inst.pos), drag(&inst.id));
            picks.push(Pick { item: k, at: [q[0] + d[0], q[1] + d[1]], k: xf.size, alpha: xf.alpha, lvl, small: !xf.open });
        }
    }
}
