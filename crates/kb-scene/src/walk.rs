//! 这一帧画什么（design/map.md「唯一的判断」）：从当前空间出发一次遍历，看得见什么只在这里判一次，输入只有缩放和区域大小（加窗口大小）。
//! 画面、区域名、连线（lift.rs）、命中、位置栏一律照它的输出，自己不再判。只是规则，不画（board.rs 照结果画）。
//! 从外往里对每个框问：
//! 1. 框里的卡读得出吗（框里多半的卡标题 `Space::title` × 有效缩放 ≥ [lod] read，带回差 band；主人 2026-11-27 "细节实在看不清了才收起"，
//!    另受同屏总量上限 [frame] budget）？读得出 → 打开（`Role::Open`）：画卡，里面的框回到第 1 问。
//! 2. 读不出时，窗口装得下整个框吗（只比大小，不看框在屏上哪，回差 [frame] fit_band）？装不下 → 只当背景（`Role::Back`）：
//!    出底板不出名字、不算层数，里层框接着问第 2 问。
//! 3. 装得下 → 从它起画 [frame] levels 层的底板和名字（`Role::Shown`，数是它下面还能画几层），更深的不画（`Role::Gone`）。
//! 底板和名字出现、消失各走一段固定时长的淡入淡出（[motion] unfold，不跟缩放量走）。区域名的字号只在换字号档时变（`Walk::names`），
//! 两档之间名字、省略号、让行挪位都和框一起按缩放放大缩小，所以不用另存"上次排好的版面"。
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

/// 这一帧要画的一张卡：第几个实例、中心在当前空间的哪（含拖动、展开的散开）、所在那一层的比例、各层展开进度乘出来的透明度、那一层的级别。
pub struct Pick {
    pub item: usize,
    pub at: [f64; 2],
    pub k: f64,
    pub alpha: f32,
    pub lvl: Lod,
}

/// 唯一的判断给一个框定的角色（见模块说明）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// 打开：画卡，有名字。
    Open,
    /// 收着、画底板和名字；数是它下面还能再画几层框。
    Shown(u32),
    /// 比窗口大、卡又读不出：只当背景的底板，没名字、不接线，名字进位置栏。
    Back,
    /// 超出层数不画；表里还有它只因为正在淡出。
    Gone,
}

impl Role {
    /// 地图上写着名字（也就能当连线的一头、能点名字）。
    pub fn named(self) -> bool {
        matches!(self, Role::Open | Role::Shown(_))
    }
}

/// 这一帧要画的一个框的底板（从外往里）：`item` 同上，`space` 是它里面那个空间，
/// `parent` 是装它的框在表里的下标（直接在当前空间里的是 None），`at`、`k` 是它的中心和它所在那一层的比例，
/// `xf`、`lvl` 是它里面到当前空间的换算和里面那一层的级别。`show`、`name`：底板和名字此刻的透明度；
/// `rank`：外面有几层框写着名字（定名字字号级）；`deep`：外面实际套着几层框（定底色深浅，不随缩放变）。
#[derive(Clone, Copy)]
pub struct Ground {
    pub item: usize,
    pub space: usize,
    pub parent: Option<usize>,
    pub at: [f64; 2],
    pub k: f64,
    pub xf: Xf,
    pub lvl: Lod,
    pub role: Role,
    pub show: f32,
    pub name: f32,
    pub rank: u32,
    pub deep: u32,
}

/// 过渡表里同一个框的几条轨道、字号档轨道的键盐（框里内容的轨道直接用实例种子）。
const SHOW: u64 = 0x9e37_79b9_7f4a_7c15;
const NAME: u64 = 0xc2b2_ae3d_27d4_eb4f;
const NAME_STEP: u64 = 0x1656_67b1_9e37_79f9;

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
    /// 每个框上一次问到的答案（卡读不出, 窗口装不下），回差用。框出了画面也不清：平移不该改变判断。
    asked: HashMap<Id, (bool, bool)>,
    /// 区域名的（字号档, 换档前那一档）。
    step: Option<(i32, i32)>,
    names: [(f32, f32); 2],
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

    /// 区域名这一帧按哪几档写：(缩放是这一档起点的几倍, 透明度)。平时第二项透明度是 0；换档的那一小段新旧两档交叉淡化。
    pub fn names(&self) -> [(f32, f32); 2] {
        self.names
    }

    /// 缩放换没换字号档（带回差 [frame.name] band，单位是一档），换了从旧档淡到新档。
    fn name_step(&mut self, i: &Input) {
        let n = &i.theme.frame.name;
        let (zoom, step) = (i.view.zoom, f64::from(n.step));
        let at = zoom.ln() / step.ln();
        let band = f64::from(n.band);
        let now = at.floor() as i32;
        let (cur, old) = match self.step {
            Some((c, o)) if at >= f64::from(c) - band && at < f64::from(c) + 1.0 + band => (c, o),
            // 一步跨了不止一档（飞过去、跳转）直接换：差得远的旧字号叠上来是一个巨大的残影。
            Some((c, _)) if (now - c).abs() == 1 => (now, c),
            Some(_) => (now, now),
            None => (now, now),
        };
        self.step = Some((cur, old));
        let (key, spec) = (NAME_STEP ^ cur as u64, i.theme.transition("unfold"));
        let mix = if cur == old { self.unfold.drive(key, 1.0, spec, i.now) } else { self.unfold.drive_from(key, 0.0, 1.0, spec, i.now) };
        let rel = |s: i32| (zoom / step.powi(s)) as f32;
        self.names = [(rel(cur), mix), (rel(old), 1.0 - mix)];
    }

    /// 挑出这一帧要画的：`picks`（卡）和 `opened`（内容看得见的框，从外往里）。两张表由调用方复用；框的底板另在 `grounds`。
    pub fn run(&mut self, i: &Input, picks: &mut Vec<Pick>, opened: &mut Vec<Open>) {
        self.grounds.clear();
        self.name_step(i);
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
            let outer = c.parent.map(|o| self.grounds[o]);
            let prev = self.asked.get(&inst.id).copied().unwrap_or_default();
            let unread = lod::step(zoom * size * sp.spaces[space].title, &[i.theme.lod.read as f64], i.theme.lod.band as f64, usize::from(!prev.0)) == 0;
            // 框和窗口比大小：宽、高两边里超得多的那个比值。
            let over = (item.size[0] * parent.size * zoom / i.view.size[0]).max(item.size[1] * parent.size * zoom / i.view.size[1]);
            let large = lod::step(over, &[1.0], f64::from(fr.fit_band), usize::from(prev.1)) == 1;
            self.asked.insert(inst.id, (unread, large));
            // 第 1 问只问直接在当前空间里的、或外面打开着的。读得出、还没超上限就打开，把里面看得见的子项算进上限；
            // 装不下就不开、之后不再开别的框。
            let mut queried = false;
            let mut open = false;
            if outer.is_none_or(|o| o.role == Role::Open) && !full && !unread {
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
            let role = match outer.map(|o| o.role) {
                _ if open => Role::Open,
                Some(Role::Shown(left)) if left > 0 => Role::Shown(left - 1),
                Some(Role::Shown(_) | Role::Gone) => Role::Gone,
                _ if large => Role::Back,
                _ => Role::Shown((fr.levels as u32).saturating_sub(1)),
            };
            let seed = inst.id.seed();
            let p = self.unfold.drive(seed, f32::from(u8::from(open)), spec, i.now);
            let show = self.unfold.drive(seed ^ SHOW, f32::from(u8::from(role != Role::Gone)), spec, i.now);
            let name = self.unfold.drive(seed ^ NAME, f32::from(u8::from(role.named())), spec, i.now);
            let prev = self.levels.get(&inst.id).copied().unwrap_or(Lod::Label);
            let lvl = lod::level(zoom * size, &i.theme.lod, prev);
            self.levels_next.insert(inst.id, lvl);
            // 子项位置不动，随进度 p 淡入淡出（和卡片的换档过渡一致）；底板和名字不跟着它淡。
            let xf = Xf { s: size, t: [at[0] - size * origin[0], at[1] - size * origin[1]], size, alpha: parent.alpha * p, open };
            let content = xf.alpha > 0.0;
            // 不画、也淡完了的框到此为止（它刚记下了 0，下回换档从 0 淡入）。
            if role == Role::Gone && show <= 0.0 && !content {
                continue;
            }
            let g = self.grounds.len();
            let rank = outer.map_or(0, |o| o.rank + u32::from(o.role.named()));
            let deep = outer.map_or(0, |o| o.deep + 1);
            self.grounds.push(Ground { item: c.item, space, parent: c.parent, at, k: parent.size, xf, lvl, role, show, name, rank, deep });
            if content {
                opened.push(Open { item: c.item, frame: inst.id, space, lvl, xf });
            }
            if !queried {
                query(&mut kids);
            }
            self.place(i, &kids, &xf, lvl, Some(g), content, picks, &drag);
        }
        self.kids = kids;
        std::mem::swap(&mut self.shown, &mut self.shown_next);
        self.shown_next.clear();
        std::mem::swap(&mut self.levels, &mut self.levels_next);
        self.levels_next.clear();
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
