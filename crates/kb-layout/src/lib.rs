//! 布局（docs/design/extending.md）：纯函数，节点和边进，坐标出。不碰快照、不写库；
//! 调用方（kb-app）把结果用 batch(move…) 提交，或者只放在内存里（聚焦的临时位置）。
//! 加一种布局 = 新建一个文件 + 在 LAYOUTS 里加一行。

use kb_domain::Id;

mod force;
pub mod formation;
pub mod place;
mod radial;
pub mod room;
pub mod space;
pub mod tree;

/// 一个要摆的节点（通常是一个实例）。pos 是世界坐标；增量布局拿它当初值。
pub struct Node {
    pub id: Id,
    pub pos: [f64; 2],
    /// 钉住的不动。radial 把钉住的当中心。
    pub pinned: bool,
}

/// 一条边。weight 越大越强（拉得越近）；lane 是方向组（radial 按它分扇区，例如同一种关系一组）。
pub struct Edge {
    pub a: Id,
    pub b: Id,
    pub weight: f64,
    pub lane: u32,
}

pub struct Input {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    /// 两个相邻节点之间想要的距离（世界单位），来自主题。
    pub spacing: f64,
}

pub trait Layout: Sync {
    fn name(&self) -> &str;
    /// 只返回没钉住的节点的新位置。
    fn run(&self, input: &Input) -> Vec<(Id, [f64; 2])>;
}

/// 注册表：一种布局一行。
static LAYOUTS: &[&dyn Layout] = &[&force::Force, &radial::Radial];

pub fn get(name: &str) -> Option<&'static dyn Layout> {
    LAYOUTS.iter().copied().find(|l| l.name() == name)
}
