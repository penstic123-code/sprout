//! 找落点（design/map.md 第 8 节）：kb-layout `room` 加上"哪些算占着"。收集盒照建议放过去的落点、AI 往白板上摆东西（`place` 不给坐标）、
//! 卡搬进框（`nest.rs`）、"让开"钮（`make_room` 命令）共用这一处，不各自拼一份。
//! 占着的 = 这个空间里直接摆着的全部实例（框按 kb-layout 现算的真大小）；根空间按 R1 只算在地图上的（`board::on_map`），
//! 所以别的白板、架子上的、没保留的演示板都不算。

use std::collections::HashSet;

use kb_domain::{Change, Id, Instance, Snapshot};
use kb_layout::{
    place::Rect,
    room::{self, room, Level, Room},
    space::Spaces,
};

use crate::measure::Geo;

/// 空间 `parent`（框的实例，None = 根空间）里直接摆着的实例；`region` 只在根空间里用（架子是它自己的一块区域）。
pub fn kids_in(snap: &Snapshot, spaces: &Spaces, region: Id, parent: Option<Id>) -> Vec<(Id, Rect)> {
    let at = |i: &&kb_domain::Instance| i.parent == parent && (parent.is_some() || if region == kb_domain::shelf::ID { i.region == region } else { kb_domain::board::on_map(snap, i) });
    snap.instances.iter().filter(at).map(|i| (i.id, Rect { c: i.pos, s: spaces.size(i.id) })).collect()
}

/// 从空间 `parent` 起往外一层层的空间（`room` 的输入）。
pub fn levels(snap: &Snapshot, spaces: &Spaces, region: Id, parent: Option<Id>) -> Vec<Level> {
    spaces.levels(parent, |p| kids_in(snap, spaces, region, p))
}

/// ids 里哪些是区域（有框）、而且压着同一空间的兄弟（"让开"钮出不出，只读）。spaces 是这份快照量好的几何：界面传白板重建好的那份，不在界面线程上量卡。
pub fn crowded(snap: &Snapshot, spaces: &Spaces, ids: &[Id]) -> Vec<Id> {
    let crowds = |f: &Instance| spaces.frame(f.id).is_some() && room::crowds(&Level { sibs: kids_in(snap, spaces, f.region, f.parent), frame: None }, f.id);
    ids.iter().copied().filter(|&id| snap.instance(id).is_some_and(crowds)).collect()
}

/// `room` 说要挪的兄弟 → 普通的 `move` 改动（同一个 batch，一次撤销）。
pub fn moved(snap: &Snapshot, moves: &[(Id, [f64; 2])]) -> Vec<Change> {
    moves.iter().filter_map(|&(id, pos)| snap.instance(id).map(|i| Change::Instance { before: Some(i.clone()), after: Some(Instance { pos, ..i.clone() }) })).collect()
}

/// 区域 region 里、框 parent（None = 根空间）这一层上，离 near 最近的一块 size 大的位置（中心，这一层的坐标），和因此要挪开的兄弟。
/// near 为 None 就取这块白板自己的中心：框里是这一层已有东西的中心；根空间是这块区域自己那些东西的中心（主地图上别的白板不算，
/// 免得落到整张地图的正中、离这块板老远），区域还空着取它的范围中心，库里还没有它就取根空间全部东西的中心；什么都没有是原点。`busy` 里的不挪。
pub fn room_in(snap: &Snapshot, s: Geo, region: Id, parent: Option<Id>, near: Option<[f64; 2]>, size: [f64; 2], busy: &HashSet<Id>) -> Room {
    let spaces = s.spaces(snap);
    let lv = levels(snap, &spaces, region, parent);
    let sibs = &lv[0].sibs;
    let mean = |pts: &[[f64; 2]]| (!pts.is_empty()).then(|| [0, 1].map(|a| pts.iter().map(|p| p[a]).sum::<f64>() / pts.len() as f64));
    let mine: Vec<[f64; 2]> = sibs.iter().filter(|(id, _)| parent.is_some() || snap.instance(*id).is_some_and(|i| i.region == region)).map(|r| r.1.c).collect();
    let bounds = || parent.is_none().then(|| snap.regions.get(&region)).flatten().map(|r| [(r.bounds[0] + r.bounds[2]) / 2.0, (r.bounds[1] + r.bounds[3]) / 2.0]);
    let all: Vec<[f64; 2]> = sibs.iter().map(|r| r.1.c).collect();
    let centre = || mean(&mine).or_else(bounds).or_else(|| mean(&all)).unwrap_or([0.0; 2]);
    room(&lv, size, near.unwrap_or_else(centre), s.pad, busy)
}

/// 新东西想落在 near（空间 parent 的坐标）：这一层上离它最近、不压邻居的位置；认不出在哪块白板就原样用 near（要挪开的兄弟不在这里挪）。
pub fn free_near(snap: &Snapshot, s: Geo, parent: Option<Id>, near: [f64; 2], size: [f64; 2], busy: &HashSet<Id>) -> [f64; 2] {
    snap.region_at(parent, near).map_or(near, |r| room_in(snap, s, r, parent, Some(near), size, busy).pos)
}

/// 摆到哪的参数（place、move、nest_board 的落点）：框里（`here`，pos 是局部坐标）或根空间里落点所在的那块白板；
/// 一块区域都没有就放 `[space] default_board`（默认板只从设置读）。`extra` 是调用方再带的键（node、instance……）。
pub fn at_args(snap: &Snapshot, s: &crate::settings::SpaceSettings, pos: [f64; 2], here: Option<Id>, extra: &[(&str, serde_json::Value)]) -> serde_json::Value {
    let mut args = match here {
        Some(f) => serde_json::json!({ "pos": pos, "parent": f }),
        None => serde_json::json!({ "pos": pos, "region": snap.region_at(None, pos).map_or_else(|| serde_json::json!(s.default_board), |r| serde_json::json!(r)) }),
    };
    for (k, v) in extra {
        args[*k] = v.clone();
    }
    args
}
