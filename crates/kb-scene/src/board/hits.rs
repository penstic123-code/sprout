//! 上一帧画出来、点得到的东西：卡的命中表、卡页脚的功能名和"⋯"、悬停那张卡的连接点、组件里的落点、连线、提议框。
//! 白板画一帧时一起换上，界面按屏幕点来问；这里只有要把两张表合起来答、或要挑一种落点的问法，单张表直接读字段。

use std::borrow::Cow;

use kb_domain::Id;

use crate::{
    anchor::Anchors,
    components::{self, Hit},
    draw::{Point, Rect, contains},
    edge_hit, hit,
    slots::FootHits,
};

/// 屏幕边缘去处签的一条目的地（design/map.md R7）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EdgeDest {
    /// 目标节点 id。
    pub node: Id,
    /// 目标实例 id（同地图或另一张地图上的实例；没摆上白板时为 None）。
    pub inst: Option<Id>,
    /// 目标是否是框（区域）。
    pub is_frame: bool,
    /// 跨地图时为另一张地图的名字；同地图为 None。
    pub map_name: Option<String>,
    /// 目的地路径（如 "读书 › 某张卡" 或 "某张卡"）。
    pub label: String,
}

/// 屏幕边缘的一枚去处签：合并了指向同一方向 / 同一目的地的屏外关系。
#[derive(Clone, Debug)]
pub struct EdgeTag {
    /// 锚定在屏幕上的位置（物理像素，位于视口内缩 edge_margin 的边缘）。
    pub at: Point,
    /// 贴在哪条边：0=左, 1=右, 2=上, 3=下。
    pub side: u8,
    /// 这枚签包含的全部去处（至少 1 条）。
    pub dests: Vec<EdgeDest>,
}

#[derive(Default)]
pub struct Hits {
    /// 每个实例画在哪（hit.rs）。
    pub index: hit::Index,
    /// 画出来的线（悬停、弯线把手、写批注找它）。
    pub edges: edge_hit::Lines,
    /// R7 选中或激活悬停对象的屏外关系：屏幕边缘去处签列表。
    pub edge_tags: Vec<EdgeTag>,
    /// 悬停那张卡的连接点（只在卡片级、不聚焦时有）：按在点上就是开始拖线。
    pub anchors: Option<Anchors>,
    /// 圈出来的提议框（提议的 key、屏幕矩形）：确认 / 拒绝按钮放在上面。
    pub proposals: Vec<((Id, usize), Rect)>,
    /// 组件里点得到、放得下的地方（后报的在上面）：关系白板的节点、视图的行、翻页钮……表格格子的输入框也按它找位置。
    pub pills: Vec<(Rect, Hit)>,
    /// 画了页脚的卡和页脚里点得到的命中框（功能名、"⋯"；node.rs `paint` 画的时候给）。
    pub(super) foots: Vec<(Id, FootHits)>,
    /// 每个组件在 `pills` 里的段和它前面有几张卡（只用 `spans`，`covers` 已交给 `index`）：被更晚画的卡盖住的落点不算。
    pub(super) over: super::comps::Over,
}

impl Hits {
    /// 这张卡页脚"⋯"的命中框。
    pub fn more_rect(&self, id: Id) -> Option<Rect> {
        self.foots.iter().find(|(i, _)| *i == id).and_then(|(_, f)| f.more)
    }

    /// 屏幕点落在最上面那张卡的页脚"⋯"上：那张卡的实例 id。
    pub fn more_at(&self, p: Point) -> Option<Id> {
        let top = self.index.top(p)?;
        self.foots.iter().find(|(id, f)| *id == top && f.more.is_some_and(|r| contains(r, p))).map(|(id, _)| *id)
    }

    /// 屏幕点落在最上面那张卡的某条待办方框上：（实例 id，清单里第几条）。
    pub fn check_at(&self, p: Point) -> Option<(Id, usize)> {
        let top = self.index.top(p)?;
        self.foots
            .iter()
            .find(|(id, _)| *id == top)
            .and_then(|(_, f)| f.checks.iter().find(|(_, r)| contains(*r, p)).map(|&(i, _)| (top, i)))
    }

    /// 屏幕点落在最上面那张卡的音视频播放/暂停钮上：那张卡的实例 id。
    pub fn play_at(&self, p: Point) -> Option<Id> {
        let top = self.index.top(p)?;
        self.foots.iter().find(|(id, f)| *id == top && f.play.is_some_and(|r| contains(r, p))).map(|(id, _)| *id)
    }

    /// 屏幕点落在最上面那张录音卡的可拖动波形条上：（实例 id，波形条屏幕矩形）。
    pub fn wave_at(&self, p: Point) -> Option<(Id, Rect)> {
        let top = self.index.top(p)?;
        self.foots
            .iter()
            .find(|(id, _)| *id == top)
            .and_then(|(_, f)| f.wave.filter(|r| contains(*r, p)).map(|r| (top, r)))
    }

    /// 屏幕点落在最上面那张卡的正文双链上：目标节点 id（design/map.md 第 5 节）。
    pub fn link_at(&self, p: Point) -> Option<Id> {
        let top = self.index.top(p)?;
        self.foots
            .iter()
            .find(|(id, _)| *id == top)
            .and_then(|(_, f)| f.links.iter().find(|(_, r)| contains(*r, p)).map(|&(node, _)| node))
    }

    /// 屏幕点落在悬停那张卡（或子白板）的某个连接点上：（实例 id，四边下标 0..4，连接点）。
    pub fn anchor_at(&self, p: Point) -> Option<(Id, usize, Point)> {
        let a = self.anchors.as_ref()?;
        let (side, pt) = a.at_side(p)?;
        Some((a.inst, side, pt))
    }

    /// 组件里点得到的地方，去掉在 p 处被更晚画的卡盖住的（R5：点中的顺序同画的顺序）。多数时候一个组件也没被盖，直接借 `pills`。
    fn pills_at(&self, p: Point) -> Cow<'_, [(Rect, Hit)]> {
        let mut from = 0;
        let mut kept = Vec::new();
        let mut cut = false;
        for &(end, rank) in &self.over.spans {
            if self.index.above(rank, p) {
                cut = true;
            } else {
                kept.extend_from_slice(&self.pills[from..end]);
            }
            from = end;
        }
        if cut { Cow::Owned(kept) } else { Cow::Borrowed(&self.pills) }
    }

    /// 屏幕点下组件里最上面那处（后画的在上面）。
    pub fn hit_at(&self, p: Point) -> Option<Hit> {
        components::hits_at(&self.pills_at(p), p).next().map(|(_, h)| h.clone())
    }

    /// 按在 p 能不能拖着翻页、翻哪个视图（规则在 `components::pager_at`）。
    pub fn pager_at(&self, p: Point) -> Option<Id> {
        components::pager_at(&self.pills_at(p), p)
    }

    /// 屏幕点下组件里引用的那张卡的节点 id（最上面那处是卡时）。
    pub fn pill_at(&self, p: Point) -> Option<Id> {
        self.pill_rect_at(p).map(|(_, id)| id)
    }

    /// 屏幕点下组件里引用的那张卡和它画出来的矩形（拖视图里的行要知道按在卡的哪里）。
    pub fn pill_rect_at(&self, p: Point) -> Option<(Rect, Id)> {
        match components::hits_at(&self.pills_at(p), p).next() {
            Some((r, Hit::Card(id))) => Some((*r, *id)),
            _ => None,
        }
    }

    /// 拖着卡在屏幕点松手要写的属性（规则在 `components::drop_in`）。
    pub fn drop_at(&self, p: Point) -> Option<Vec<(String, String)>> {
        components::drop_in(&self.pills_at(p), p)
    }

    /// 拖着卡在屏幕点松手要挂到哪张卡下面（规则在 `components::parent_in`）。
    pub fn parent_at(&self, p: Point) -> Option<Id> {
        components::parent_in(&self.pills_at(p), p)
    }
}
