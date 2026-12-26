//! 写板的命令落到哪块白板（design/ai-demo.md「目标白板」）：一处认，place、attach、excerpt、nest_board、gather、draw、map、move、组件都经这里，
//! 不再各自按区域名找。认法归 kb-domain `board::find`（区域、子白板、独立地图的 id 或名字都认）；这里只多管两件和设置有关的事：
//! 主地图那块区域（设置 `[space] default_board`）用设置名或主地图此刻的名字都叫得到，库里还没有它就随这次写入建出来（主地图总在）；
//! 没给白板时落在用户眼前那块（`Cx::here`），没开软件就是主地图。别的认不出的名字一律报错给调用方，从不顺手建一块新区域。

use kb_domain::{board, board::Space, Change, Region, Snapshot};

use crate::{command::Cx, Settings};

/// 这个名字叫的是不是主地图（设置里的区域名，或主地图此刻的名字）。
fn is_main(snap: &Snapshot, settings: &Settings, key: &str) -> bool {
    key == settings.space.default_board || key == board::main_name(snap)
}

/// 只读地认一块白板（白板概要、move 这类不建东西的地方）：`Ok(None)` = 没有。
pub fn find(snap: &Snapshot, settings: &Settings, key: &str) -> Result<Option<Space>, String> {
    if is_main(snap, settings, key) {
        return Ok(main(snap, settings));
    }
    Ok(board::find(snap, key)?.map(|(s, _)| s))
}

/// 主地图那块区域的根空间（还没建就是 None）。
pub fn main(snap: &Snapshot, settings: &Settings) -> Option<Space> {
    snap.region_named(&settings.space.default_board).filter(|r| r.page.is_none() && r.id != kb_domain::shelf::ID).map(|r| Space::Root(r.id))
}

/// 认不出的白板给调用方（多半是 AI）的那句话：让它看名单或明说新建，不猜。
pub fn unknown(key: &str) -> String {
    format!("找不到白板「{key}」：用白板概要「全部白板」里的 id 或名字；要新白板先建（new_frame 建子白板，create kind=map 建地图）")
}

/// 命令要写到哪块白板，和为此要先建的东西（只有主地图那块区域会随写入建出来）。
/// `parent` 是框的实例 id（给了就是那个框，`board` 不看）；`board` 是白板地址；都没给落在用户眼前那块，再没有就是主地图。
pub fn space(cx: &Cx, board: Option<&str>, parent: Option<&str>) -> Result<(Space, Vec<Change>), String> {
    if let Some(f) = parent.map(|p| crate::commands::frame(cx.snap, p, None)).transpose()?.flatten() {
        return Ok((Space::Frame { region: f.region, frame: f.id }, Vec::new()));
    }
    let found = match board {
        Some(key) => find(cx.snap, cx.settings, key)?,
        None => cx.here.and_then(|id| board::space(cx.snap, id)).map(|(s, _)| s).or_else(|| main(cx.snap, cx.settings)),
    };
    match (found, board) {
        (Some(s), _) => Ok((s, Vec::new())),
        (None, Some(key)) if !is_main(cx.snap, cx.settings, key) => Err(unknown(key)),
        // 主地图总在：库里还没有那块区域（新库），随这次写入建出来。
        _ => {
            let r = new_region(cx, &cx.settings.space.default_board);
            Ok((Space::Root(r.id), vec![Change::Region { before: None, after: Some(r) }]))
        }
    }
}

/// 一块新区域（主地图那块随写入建出来、place 明说 `new` 时）：范围 `[space] board_size`，摆在根空间的空处（spot.rs `room_in`，
/// 和摆卡同一条规矩），不叠在原点、不压别的白板。
pub fn new_region(cx: &Cx, name: &str) -> Region {
    let s = cx.geo();
    let id = crate::ids::new_id();
    let [w, h] = s.board_size;
    let c = crate::spot::room_in(cx.snap, s, id, None, None, s.board_size, &cx.busy()).pos;
    Region { id, name: name.into(), bounds: [c[0] - w / 2.0, c[1] - h / 2.0, c[0] + w / 2.0, c[1] + h / 2.0], style: None, page: None }
}

/// 没给坐标时往哪一带放（主人定的一条规矩，design/map.md 第 8 节）：这块是一整张地图（主地图的根空间、架子根上的地图 / 单张）时，
/// 用户正看着这张地图就取视野中心（界面经 `Engine::set_here` 交来的 `Cx::centre`），否则取那张地图记着的镜头中心（`map_state`，切走时存），
/// 都没有就交给 spot.rs `room_in` 取这块白板自己内容的中心；子白板一律取内容中心。落点本身仍由 `room_in` 找空处，不压别的东西。
pub fn near(cx: &Cx, space: Space) -> Option<[f64; 2]> {
    let map = match space {
        Space::Root(_) => None,
        Space::Frame { frame, .. } if cx.snap.instance(frame).is_some_and(board::whole) => Some(frame),
        Space::Frame { .. } => return None,
    };
    if let Some((m, c)) = cx.centre && m == map {
        return Some(c);
    }
    cx.store.map_view(&board::map_key(map)).ok().flatten().map(|v| [v.x, v.y])
}
