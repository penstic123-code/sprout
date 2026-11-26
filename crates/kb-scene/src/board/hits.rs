//! 上一帧画出来、点得到的东西：卡的命中表、卡页脚的"⋯"、悬停那张卡的连接点、组件里的落点、连线、提议框。
//! 白板画一帧时一起换上，界面按屏幕点来问；这里只有要把两张表合起来答、或要挑一种落点的问法，单张表直接读字段。

use kb_domain::Id;

use crate::{
    anchor::Anchors,
    components::{self, Hit},
    draw::{Point, Rect, contains},
    edge_hit, hit,
};

#[derive(Default)]
pub struct Hits {
    /// 每个实例画在哪（hit.rs）。
    pub index: hit::Index,
    /// 画出来的线（悬停、弯线把手、写批注找它）。
    pub edges: edge_hit::Lines,
    /// 悬停那张卡的连接点（只在卡片级、不聚焦时有）：按在点上就是开始拖线。
    pub anchors: Option<Anchors>,
    /// 圈出来的提议框（提议的 key、屏幕矩形）：确认 / 拒绝按钮放在上面。
    pub proposals: Vec<((Id, usize), Rect)>,
    /// 组件里点得到、放得下的地方（后报的在上面）：关系白板的节点、视图的行、翻页钮……表格格子的输入框也按它找位置。
    pub pills: Vec<(Rect, Hit)>,
    /// 画了页脚"⋯"的卡和"⋯"的命中框（node.rs `paint` 画的时候给）。
    pub(super) mores: Vec<(Id, Rect)>,
}

impl Hits {
    /// 这张卡页脚"⋯"的命中框。
    pub fn more_rect(&self, id: Id) -> Option<Rect> {
        self.mores.iter().find(|(i, _)| *i == id).map(|(_, r)| *r)
    }

    /// 屏幕点落在最上面那张卡的页脚"⋯"上：那张卡的实例 id。
    pub fn more_at(&self, p: Point) -> Option<Id> {
        let top = self.index.top(p)?;
        self.mores.iter().find(|(id, r)| *id == top && contains(*r, p)).map(|(id, _)| *id)
    }

    /// 屏幕点落在悬停那张卡的某个连接点上：（那张卡的实例 id，连接点）。
    pub fn anchor_at(&self, p: Point) -> Option<(Id, Point)> {
        let a = self.anchors.as_ref()?;
        Some((a.inst, a.at(p)?))
    }

    /// 屏幕点下组件里最上面那处（后画的在上面）。
    pub fn hit_at(&self, p: Point) -> Option<&Hit> {
        components::hits_at(&self.pills, p).next().map(|(_, h)| h)
    }

    /// 屏幕点下组件里引用的那张卡的节点 id（最上面那处是卡时）。
    pub fn pill_at(&self, p: Point) -> Option<Id> {
        self.pill_rect_at(p).map(|(_, id)| id)
    }

    /// 屏幕点下组件里引用的那张卡和它画出来的矩形（拖视图里的行要知道按在卡的哪里）。
    pub fn pill_rect_at(&self, p: Point) -> Option<(Rect, Id)> {
        match components::hits_at(&self.pills, p).next() {
            Some((r, Hit::Card(id))) => Some((*r, *id)),
            _ => None,
        }
    }

    /// 拖着卡在屏幕点松手要写的属性（规则在 `components::drop_in`）。
    pub fn drop_at(&self, p: Point) -> Option<Vec<(String, String)>> {
        components::drop_in(&self.pills, p)
    }

    /// 拖着卡在屏幕点松手要挂到哪张卡下面（规则在 `components::parent_in`）。
    pub fn parent_at(&self, p: Point) -> Option<Id> {
        components::parent_in(&self.pills, p)
    }
}
