//! 这一帧画什么（design/map.md R2）：从当前空间出发一次遍历。区域永远在原位画底板和名字（`grounds`）；框里的东西读得出就摊开、一层层往里
//! （`opened`），屏幕上同时画的东西不超过主题 `[frame] budget`。只是规则，不画（board.rs 照结果画）。
//! 摊不摊只有一条规矩，哪一层的框都一样（主人 2026-11-27："细节实在看不清了才收起"）：框里多半的卡标题在屏上
//! 读得出（`Space::title` × 有效缩放 ≥ [lod] read，带回差 band）就摊开，读不出才收起，
//! 不看框自己多大、在第几层——框自己的大小和里面卡的大小没有关系（大框里可以是一张卡），按框的大小判会让子框比它里面的卡更早收起。
//! 收起时里面直接装的卡一张都不挑；里层框照样往里走、只出底板和名字，小到名字写不下就停（frame.rs `name_fits`）。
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
    frame, lod,
    space::{Open, SpaceView, Xf},
    viewport::Viewport,
};

/// 这一帧要画的一张卡：第几个实例、中心在当前空间的哪（含拖动、展开的散开）、所在那一层的比例、各层展开进度乘出来的透明度、那一层的级别。
pub struct Pick {
    pub item: usize,
    pub at: [f64; 2],
    pub k: f64,
    pub alpha: f32,
    pub lvl: Lod,
}

/// 这一帧要画底板和名字的一个框，收没收起都在这张表里（从外往里）：`item` 同上，`space` 是它里面那个空间，
/// `parent` 是装它的框在表里的下标（直接在当前空间里的是 None），`at`、`k` 是它的中心和它所在那一层的比例，
/// `xf`、`lvl` 是它里面到当前空间的换算和里面那一层的级别。
#[derive(Clone, Copy)]
pub struct Ground {
    pub item: usize,
    pub space: usize,
    pub parent: Option<usize>,
    pub at: [f64; 2],
    pub k: f64,
    pub xf: Xf,
    pub lvl: Lod,
}

/// 一帧的输入。`level` 是当前空间那一层的级别（白板定的）；`skip` 是聚焦拉走的成员（另画）；`drag` 是拖动预览。
pub struct Input<'a> {
    pub sp: &'a SpaceView,
    pub snap: &'a Snapshot,
    pub cur: usize,
    pub view: &'a Viewport,
    pub theme: &'a Theme,
    pub level: Lod,
    pub now: f64,
    pub skip: &'a HashSet<usize>,
    pub drag: Option<(&'a HashSet<Id>, [f64; 2])>,
    pub shift: Option<&'a HashMap<Id, [f64; 2]>>,
}

impl Input<'_> {
    /// 实例画在哪（它所在空间的局部坐标）：位置加上它单独的偏移（`Ui::shift`）。
    fn shifted(&self, inst: &kb_domain::Instance) -> [f64; 2] {
        let s = self.shift.and_then(|m| m.get(&inst.id)).copied().unwrap_or_default();
        [inst.pos[0] + s[0], inst.pos[1] + s[1]]
    }
}

/// 跨帧记着的：哪些框摊开（排队时摊开过的排前面）、每个展开的框的级别（换级别要回差）、
/// 每个框的展开进度（kb-motion [motion] unfold）：0 = 只有底板和名字，1 = 里面的内容全显出来。
#[derive(Default)]
pub struct Walk {
    shown: HashSet<Id>,
    shown_next: HashSet<Id>,
    levels: HashMap<Id, Lod>,
    levels_next: HashMap<Id, Lod>,
    pub unfold: Motion<f32>,
    /// 上一帧收成一块的框（回差要上一帧的）。
    blocks: HashSet<Id>,
    blocks_next: HashSet<Id>,
    grounds: Vec<Ground>,
    heap: BinaryHeap<Cand>,
    kids: Vec<usize>,
}

/// 队列里一个待定的框：外面那个框（`grounds` 下标，None 是当前空间）。`was_shown`：上一帧摊开着。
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
    /// 上一次 `run` 里要画底板和名字的框（从外往里）。
    pub fn grounds(&self) -> &[Ground] {
        &self.grounds
    }

    /// 挑出这一帧要画的：`picks`（卡）和 `opened`（内容看得见的框，从外往里）。两张表由调用方复用；框的底板另在 `grounds`。
    pub fn run(&mut self, i: &Input, picks: &mut Vec<Pick>, opened: &mut Vec<Open>) {
        self.grounds.clear();
        let (sp, fr) = (i.sp, &i.theme.frame);
        let (zoom, scale) = (i.view.zoom, sp.config.geometry.scale);
        // 所有层级白板的展开 / 收起统一走 [motion] unfold 平滑交叉淡化过渡（不再在远看区屏蔽动效）。
        let spec = i.theme.transition("unfold");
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
        self.place(i, &kids, &Xf::IDENTITY, i.level, None, true, picks, &drag);
        while let Some(c) = self.heap.pop() {
            let parent = c.parent.map_or(Xf::IDENTITY, |o| self.grounds[o].xf);
            let item = &sp.items[c.item];
            let inst = &i.snap.instances[item.inst];
            let space = item.frame.expect("队列里只有框");
            let d = drag(&inst.id);
            let p0 = parent.map(i.shifted(inst));
            let at = [p0[0] + d[0], p0[1] + d[1]];
            let size = parent.size * scale;
            // 展开后的子项：视口换算进框的局部坐标查（按展开后的位置；正在散开的也按它，同收起前一帧）。
            let origin = sp.spaces[space].origin;
            let down = |w: [f64; 2]| [origin[0] + (w[0] - at[0]) / size, origin[1] + (w[1] - at[1]) / size];
            let query = |kids: &mut Vec<usize>| {
                let (a, b) = (down(lo), down(hi));
                kids.clear();
                kids.extend(sp.within(space, [a[0] - pad, a[1] - pad], [b[0] + pad, b[1] + pad]));
                if let Some((ids, _)) = i.drag {
                    kids.extend(ids.iter().filter_map(|id| sp.at.get(id).copied()).filter(|&k| sp.items[k].space == space));
                }
                kids.sort_unstable();
                kids.dedup();
                kids.retain(|k| !i.skip.contains(k));
            };
            // 框里多半的卡标题在屏上多大：小于 read（带回差 band）就收起。外面那层摊开着、还没超上限、读得出就摊开，
            // 把里面看得见的子项算进上限，装不下就收起、之后不再展开别的框。
            let was = self.blocks.contains(&inst.id);
            let block = lod::step(zoom * size * sp.spaces[space].title, &[i.theme.lod.read as f64], i.theme.lod.band as f64, usize::from(!was)) == 0;
            if block {
                self.blocks_next.insert(inst.id);
            }
            let mut queried = false;
            let mut open = false;
            if parent.open && !full && !block {
                query(&mut kids);
                queried = true;
                if used - 1 + kids.len() <= fr.budget as usize {
                    used = used - 1 + kids.len();
                    open = true;
                    self.shown_next.insert(inst.id);
                } else {
                    full = true;
                }
            }
            let p = self.unfold.drive(inst.id.seed(), f32::from(u8::from(open)), spec, i.now);
            let prev = self.levels.get(&inst.id).copied().unwrap_or(Lod::Label);
            let lvl = lod::level(zoom * size, &i.theme.lod, prev);
            self.levels_next.insert(inst.id, lvl);
            // 子项位置不动，随进度 p 淡入淡出（和卡片的换档过渡一致）；底板和名字不跟着淡。
            let xf = Xf { s: size, t: [at[0] - size * origin[0], at[1] - size * origin[1]], size, alpha: parent.alpha * p, open };
            let g = self.grounds.len();
            self.grounds.push(Ground { item: c.item, space, parent: c.parent, at, k: parent.size, xf, lvl });
            let content = xf.alpha > 0.0;
            if content {
                opened.push(Open { item: c.item, frame: inst.id, space, lvl, xf });
            }
            // 内容看不见的框只往里走子框，名字写不下就到此为止。
            let width = (item.size[0] * parent.size * zoom * i.view.dpr) as f32;
            if content || frame::name_fits(width, &i.theme.frame, i.view.dpr as f32) {
                if !queried {
                    query(&mut kids);
                }
                self.place(i, &kids, &xf, lvl, Some(g), content, picks, &drag);
            }
        }
        self.kids = kids;
        std::mem::swap(&mut self.shown, &mut self.shown_next);
        self.shown_next.clear();
        std::mem::swap(&mut self.levels, &mut self.levels_next);
        self.levels_next.clear();
        std::mem::swap(&mut self.blocks, &mut self.blocks_next);
        self.blocks_next.clear();
    }

    /// 一个空间里看得见的子项：框进队列等着定展开还是收起；卡在内容看得见（`cards`）时才画。
    #[allow(clippy::too_many_arguments)]
    fn place(&mut self, i: &Input, kids: &[usize], xf: &Xf, lvl: Lod, at: Option<usize>, cards: bool, picks: &mut Vec<Pick>, drag: &dyn Fn(&Id) -> [f64; 2]) {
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
            if !cards {
                continue;
            }
            let (q, d) = (xf.map(i.shifted(inst)), drag(&inst.id));
            picks.push(Pick { item: k, at: [q[0] + d[0], q[1] + d[1]], k: xf.size, alpha: xf.alpha, lvl });
        }
    }
}
