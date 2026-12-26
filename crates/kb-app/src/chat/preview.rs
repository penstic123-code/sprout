//! 消息里嵌的白板预览：同一个 kb-scene 换一个视口，把那块区域画进预览卡的大小里。
//! 预览画 CanvasRef 里那个版本当时的样子：不是最新版就让命令线程取 `read_canvas`（带 LRU，在后台），
//! 取回来之前 art 给 None（界面先显示安静的底），取到后按（区域、版本、主题版本、尺寸）缓存图元，
//! 一帧没用到的丢掉；所以静止时不重画。显示最新版时用界面手里的快照，白板一变预览跟着变。
//! 画一张预览要按整份快照建白板缓存（和数据量成正比），所以在后台线程上画（background.rs），一次一张；
//! 画好之前先显示同一区域、同一尺寸上一次的画面，没有就是安静的底。
//!
//! 没有画成纹理再贴：DrawList 还没有图片图元；预览本来就小，矢量图元直接叠进聊天栏、裁在卡片里，
//! 和白板走同一个渲染器，结果一样，少一次拷贝。
//!
//! 组件卡（ComponentRef）同一套做法：按（组件、版本）取，不是最新版就让命令线程取 `read_component`；
//! 画法是 kb-scene 的组件注册表，和白板上的组件同一段代码，也在后台画、按同一把钥匙缓存（解析和关系白板的布局都不落在界面线程上）。

use std::{collections::{HashMap, HashSet}, sync::Arc};

use kb_domain::{Component, Id, Instance, Node, Region, Relation, Snapshot, Stroke};
use kb_layout::space::{Geometry, Spaces};
use kb_scene::{Board, Ui, Viewport, components::{self, BuildCx}, draw::Prim};
use kb_theme::Theme;
use serde_json::Value;

use crate::{background::Latest, region_crop::{crop, fingerprint}};

/// 历史快照 / 历史组件卡缓存上限，避免长对话反复滚动时内存无限增长。
const PAST_CAP: usize = 64;
const CARDS_CAP: usize = 128;

/// （区域或组件、版本、主题版本、尺寸）。
type Key = (Id, u64, u64, [u32; 2]);

#[derive(Default)]
pub struct Previews {
    cache: HashMap<Key, (Arc<Vec<Prim>>, bool)>,
    /// 单调递增访问序号：历史快照和组件卡缓存满时按最久未用淘汰一半（LRU）。
    tick: u64,
    /// 取回来的历史版本（区域、版本）。同一个（区域、版本）的内容永远不变，所以不会过期。
    past: HashMap<(Id, u64), (Arc<Snapshot>, u64)>,
    /// 已经发出请求的，和这一帧新想要的（窗口发给命令线程）。
    asked: HashSet<(Id, u64)>,
    wanted: Vec<(Id, u64)>,
    /// 组件卡：取回来的历史版本（那时还没有这个组件就是 None）、已经发出的、这一帧新想要的。
    cards: HashMap<(Id, u64), (Option<Arc<Component>>, u64)>,
    cards_asked: HashSet<(Id, u64)>,
    cards_wanted: Vec<(Id, u64)>,
    /// 区域最新版的裁剪：（整库 rev, 裁出的快照, 内容指纹）。
    crops: HashMap<Id, (u64, Arc<Snapshot>, u64)>,
    /// 后台在画的那张（一次一张）和画好的结果。
    drawing: Option<Key>,
    work: Latest<(Key, Arc<Vec<Prim>>)>,
    /// 送给后台画用的主题（换主题时复制一份）。
    theme: Option<Arc<Theme>>,
    /// 窗口传来的 `[space]`（和白板同一份）；没传（离屏截图）就用默认。
    space: Option<kb_scene::space::Config>,
}

fn evict_lru<V>(map: &mut HashMap<(Id, u64), (V, u64)>, asked: &mut HashSet<(Id, u64)>) {
    let mut stamps: Vec<u64> = map.values().map(|(_, s)| *s).collect();
    if stamps.is_empty() {
        return;
    }
    let mid = stamps.len() / 2;
    let (_, &mut cutoff, _) = stamps.select_nth_unstable(mid);
    map.retain(|k, (_, s)| {
        let keep = *s >= cutoff;
        if !keep {
            asked.remove(k);
        }
        keep
    });
}

impl Previews {
    /// rev 是嵌入时的版本；latest = 改画最新版。历史版本还没取回来时返回 None。
    /// size 是物理像素；margin 是四周留空（物理像素），bottom 是下边额外留给角标的高度。
    pub fn art(&mut self, live: &Arc<Snapshot>, theme: &Theme, region: Id, rev: u64, latest: bool, size: [f32; 2], margin: f32, bottom: f32, dpr: f64) -> Option<Arc<Vec<Prim>>> {
        let past = if latest || rev >= live.rev {
            None
        } else if let Some((p, st)) = self.past.get_mut(&(region, rev)) {
            self.tick = self.tick.wrapping_add(1);
            *st = self.tick;
            Some(p.clone())
        } else {
            if self.asked.insert((region, rev)) {
                self.wanted.push((region, rev));
            }
            return None;
        };
        // 最新版：先裁到这块区域（整库的画法和数据量成正比），按裁出来的内容指纹缓存，库里别处改了不重画。
        let (snap, version) = match past {
            Some(p) => {
                let rev = p.rev;
                (p, rev)
            }
            None => self.cropped(live, region),
        };
        let key = (region, version, theme.version, size.map(|v| v as u32));
        let space = self.space.unwrap_or_else(crate::vault::default_space);
        self.cached(key, theme, || move |theme: &Theme| draw(&snap, theme, space, region, size, margin, bottom, dpr))
    }

    /// 区域在界面手里这份快照里的裁剪和指纹；整库 rev 没变就不重裁。
    fn cropped(&mut self, live: &Arc<Snapshot>, region: Id) -> (Arc<Snapshot>, u64) {
        if self.crops.len() >= PAST_CAP {
            self.crops.clear();
        }
        if self.crops.get(&region).is_none_or(|c| c.0 != live.rev) {
            let sub = crop(live, region);
            let fp = fingerprint(&sub);
            // 内容指纹没变就沿用旧的那份（Arc 不换），上面的键也不变。
            self.crops.insert(region, (live.rev, Arc::new(sub), fp));
        }
        let (_, sub, fp) = &self.crops[&region];
        (sub.clone(), *fp)
    }

    /// 一块白板最新的样子：区域的根空间，或某个框里面（选白板弹层的大预览）。
    pub fn space(&mut self, live: &Arc<Snapshot>, theme: &Theme, at: kb_domain::board::Space, size: [f32; 2], margin: f32, dpr: f64) -> Option<Arc<Vec<Prim>>> {
        let Some(frame) = at.parent() else { return self.art(live, theme, at.region(), live.rev, true, size, margin, 0.0, dpr) };
        let (region, snap) = (at.region(), live.clone());
        let space = self.space.unwrap_or_else(crate::vault::default_space);
        self.cached((frame, live.rev, theme.version, size.map(|v| v as u32)), theme, || {
            move |theme: &Theme| draw(&Arc::new(inside(&snap, frame)), theme, space, region, size, margin, 0.0, dpr)
        })
    }

    /// 组件卡的画面（原点在左上角）。rev 是嵌入时的版本；已是最新版就用界面手里的快照，否则等命令线程取回来。
    pub fn card(&mut self, live: &Snapshot, theme: &Theme, id: Id, rev: u64, size: [f32; 2], dpr: f32) -> Option<Arc<Vec<Prim>>> {
        let past;
        let (comp, at) = if rev >= live.rev {
            (live.components.get(&id)?, live.rev)
        } else if let Some((c, st)) = self.cards.get_mut(&(id, rev)) {
            self.tick = self.tick.wrapping_add(1);
            *st = self.tick;
            past = c.clone()?;
            (&*past, rev)
        } else {
            if self.cards_asked.insert((id, rev)) {
                self.cards_wanted.push((id, rev));
            }
            return None;
        };
        self.cached((id, at, theme.version, size.map(|v| v as u32)), theme, || {
            let comp = comp.clone();
            move |theme: &Theme| draw_card(&comp, theme, size, dpr)
        })
    }

    /// 缓存里有就用；没有就交给后台画（一次一张，`job` 只在真要画时才做出画法），画好之前先给同一个东西、同一尺寸上一次的画面。
    fn cached<F: FnOnce(&Theme) -> Vec<Prim> + Send + 'static>(&mut self, key: Key, theme: &Theme, job: impl FnOnce() -> F) -> Option<Arc<Vec<Prim>>> {
        if let Some((art, used)) = self.cache.get_mut(&key) {
            *used = true;
            return Some(art.clone());
        }
        if self.drawing.is_none() {
            let theme = match &self.theme {
                Some(t) if t.version == theme.version => t.clone(),
                _ => self.theme.insert(Arc::new(theme.clone())).clone(),
            };
            self.drawing = Some(key);
            let paint = job();
            self.work.submit_waking(move || (key, Arc::new(paint(&theme))), crate::background::ui_wake());
        }
        let (_, (art, used)) = self.cache.iter_mut().find(|(k, _)| k.0 == key.0 && k.3 == key.3)?;
        *used = true;
        Some(art.clone())
    }

    pub fn take_wanted_cards(&mut self) -> Vec<(Id, u64)> {
        std::mem::take(&mut self.cards_wanted)
    }

    pub fn loaded_card(&mut self, id: Id, rev: u64, comp: Option<Component>) {
        if self.cards.len() >= CARDS_CAP {
            evict_lru(&mut self.cards, &mut self.cards_asked);
        }
        self.tick = self.tick.wrapping_add(1);
        self.cards.insert((id, rev), (comp.map(Arc::new), self.tick));
    }

    /// 这一帧新想要的历史版本（取走；窗口把它们发给命令线程）。
    pub fn take_wanted(&mut self) -> Vec<(Id, u64)> {
        std::mem::take(&mut self.wanted)
    }

    /// 命令线程取回了一个历史版本。
    pub fn loaded(&mut self, region: Id, rev: u64, snap: Snapshot) {
        if self.past.len() >= PAST_CAP {
            evict_lru(&mut self.past, &mut self.asked);
        }
        self.tick = self.tick.wrapping_add(1);
        self.past.insert((region, rev), (Arc::new(snap), self.tick));
    }

    pub fn set_space(&mut self, space: kb_scene::space::Config) {
        self.space = Some(space);
    }

    /// 每帧开头：收后台画好的那张放进缓存。
    pub fn poll(&mut self) {
        if let Some(done) = self.work.take() {
            let (k, art) = Arc::unwrap_or_clone(done);
            self.cache.insert(k, (art, false));
            self.drawing = None;
        }
    }

    /// 后台还在画一张，且得自己轮询（窗口里画好会叫醒重画）。
    pub fn busy(&self) -> bool {
        crate::background::polling() && self.drawing.is_some()
    }

    pub fn sweep(&mut self) {
        self.cache.retain(|_, (_, used)| std::mem::take(used));
    }
}

/// read_canvas 的结果 → 只含这一块白板的快照（够 kb-scene 画）。
pub fn from_view(v: &Value, rev: u64) -> Option<Snapshot> {
    let part = |k: &str| v.get(k).cloned();
    let region: Region = serde_json::from_value(part("region")?).ok()?;
    let instances: Vec<Instance> = serde_json::from_value(part("instances")?).ok()?;
    let nodes: Vec<Node> = serde_json::from_value(part("nodes")?).ok()?;
    let relations: Vec<Relation> = serde_json::from_value(part("relations")?).ok()?;
    let components: Vec<Component> = serde_json::from_value(part("components")?).ok()?;
    let strokes: Vec<Stroke> = serde_json::from_value(part("strokes")?).ok()?;
    Some(Snapshot {
        rev,
        nodes: nodes.into_iter().map(|n| (n.id, n)).collect(),
        instances,
        regions: HashMap::from([(region.id, region)]),
        relations,
        components: components.into_iter().map(|c| (c.id, c)).collect(),
        strokes: strokes.into_iter().map(|s| (s.id, s)).collect(),
        // 聊天里的白板预览只画卡和线，不读属性；线按自动走线画（read_canvas 不带弯法）。
        props: HashMap::new(),
        updated: HashMap::new(),
        bends: HashMap::new(),
    })
}

/// 只看框里面：框的直接内容提到根层（局部坐标就当根坐标），更深的照旧挂在它们的框下；别的实例去掉。
fn inside(snap: &Snapshot, frame: Id) -> Snapshot {
    let mut out = snap.clone();
    let mut keep = HashSet::from([frame]);
    loop {
        let before = keep.len();
        let more: Vec<Id> = snap.instances.iter().filter(|i| !keep.contains(&i.id) && i.parent.is_some_and(|p| keep.contains(&p))).map(|i| i.id).collect();
        keep.extend(more);
        if keep.len() == before {
            break;
        }
    }
    out.instances.retain(|i| i.id != frame && keep.contains(&i.id));
    for i in out.instances.iter_mut().filter(|i| i.parent == Some(frame)) {
        i.parent = None;
    }
    out
}

/// 视口对准区域里所有实例的外接框（按卡的整块算，不只是中心点），放得下为止（不超过主题的缩放范围，也不超过 max_zoom）。
pub fn fit(snap: &Snapshot, theme: &Theme, geometry: Geometry, region: Id, size: [f64; 2], margin: f64, bottom: f64, dpr: f64, max_zoom: f64) -> Viewport {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    // 框里的实例 pos 是框的局部坐标：换算到根空间（取景看的是根空间）再取外接框。
    let spaces = Spaces::of(snap, geometry);
    for i in snap.instances.iter().filter(|i| i.region == region) {
        let p = spaces.convert(i.parent, None, i.pos);
        let [hw, hh] = kb_layout::space::footprint(i.size, geometry.slot).map(|v| v / 2.0);
        b = [b[0].min(p[0] - hw), b[1].min(p[1] - hh), b[2].max(p[0] + hw), b[3].max(p[1] + hh)];
    }
    let empty = b[0] > b[2];
    let room = [(size[0] - 2.0 * margin).max(1.0), (size[1] - 2.0 * margin - bottom).max(1.0)];
    let zoom = if empty || (b[2] - b[0]).max(b[3] - b[1]) <= 0.0 {
        theme.view.zoom_start
    } else {
        (room[0] / (b[2] - b[0])).min(room[1] / (b[3] - b[1])) / dpr
    };
    let mut v = Viewport { pan: [0.0, 0.0], zoom: zoom.min(max_zoom).clamp(theme.view.zoom_min, theme.view.zoom_max), dpr, size };
    let center = if empty { [0.0, 0.0] } else { [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0] };
    v.center_on(center);
    // 下边让出角标的位置：内容整体往上挪一半。
    v.pan[1] -= bottom / 2.0;
    v
}

/// 一张组件卡：解析、画（聊天里不点，落点不要）。
fn draw_card(comp: &Component, theme: &Theme, size: [f32; 2], dpr: f32) -> Vec<Prim> {
    let mut out = Vec::new();
    if let Some(c) = components::parse(&comp.kind, &comp.data) {
        let cx = BuildCx { theme, rect: [0.0, 0.0, size[0], size[1]], k: dpr, dpr, seed: comp.id.seed(), id: comp.id, snap: None, feed: None, lift: None, grip: false, leave: &[], pointer: None, reserve: 0.0 };
        c.paint(&cx, &mut out, &mut Vec::new());
    }
    out
}

fn draw(snap: &Arc<Snapshot>, theme: &Theme, space: kb_scene::space::Config, region: Id, size: [f32; 2], margin: f32, bottom: f32, dpr: f64) -> Vec<Prim> {
    // 预览停在标签级以下：卡片级的字在小卡里看不清。
    let cap = theme.lod.label_to_card - theme.lod.hysteresis;
    let view = fit(snap, theme, space.geometry, region, size.map(f64::from), margin as f64, bottom as f64, dpr, cap);
    let ui = Ui::default();
    let mut board = Board::new(space);
    board.frame(snap, &view, None, theme, &ui, 0.0).list.items
}
