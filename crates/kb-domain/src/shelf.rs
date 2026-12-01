//! 架子（design/map.md 第 9 节、design/inbox.md 第 4 节）：放所有不在主地图上的整块（独立地图 `kind: map`、收集盒单张与读书白板 `kind: group`）以及收回收集盒的单张卡，原样留着。
//! 为什么要一个架子：子白板收回再摆回、或区域移出成单独地图必须什么都不丢（成员、嵌套的子白板、排版、组件、笔迹）。
//! 删掉实例再从关系重建，排版就没了；所以移上架子 = 把框实例连同整棵子树搬到这块区域的根空间（局部坐标不变），摆回 = 把同一个框 `move_::relocate` 回白板。
//! 为什么是一块固定 id 的区域：所有区域共用一个根空间，区域本身不藏东西；固定 id 不会和用户起的白板名撞，
//! 也不用给实例、笔记加字段（paperdesk 打开同一个库，读到的只是一块普通区域）。"在不在架子上"只在这里判断。

use crate::{Id, Instance, Region};

/// 架子区域的 id（ASCII "SHELF"），每个库都是这一个。
pub const ID: Id = Id(0x5348_454C_46);

/// 架子区域本身：第一次收回子白板时建。边界为空：任何点都不落进它（`Snapshot::region_at`）。
pub fn region() -> Region {
    Region { id: ID, name: "收集盒".into(), bounds: [0.0; 4], style: None, page: None }
}

/// 这个实例在架子上（不在任何白板上）：子树搬过来时区域跟着换，所以看实例自己的区域就够。
pub fn holds(i: &Instance) -> bool {
    i.region == ID
}
