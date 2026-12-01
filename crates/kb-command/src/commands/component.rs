//! 组件命令（update_sheet / update_view / update_progress / update_relation_board）共用的"取或建"：
//! 按 id 取已有的组件，没写 id 就新建（要 region 和 title、默认放在区域左上角、可放进框）。四个命令只管自己那份数据。

use kb_domain::{Change, Component, Id};
use serde::{de::DeserializeOwned, Serialize};

use crate::{command::Cx, ids::new_id};

/// 新建时放哪：白板（名字或 id）、位置、放进哪个框。
pub struct At<'a> {
    pub region: Option<&'a str>,
    pub pos: Option<[f64; 2]>,
    pub parent: Option<&'a str>,
}

/// 取或建。`noun` 是组件的叫法（报错用）；新建时数据由 `make` 造（缺必填参数在那里报错）。
/// 返回：改前（新建是 None）、组件、数据。
pub fn open_or_new<T: DeserializeOwned>(cx: &Cx, kind: &str, noun: &str, id: Option<Id>, at: At, make: impl FnOnce() -> Result<T, String>) -> Result<(Option<Component>, Component, T), String> {
    if let Some(id) = id {
        let before = cx.snap.components.get(&id).filter(|c| c.kind == kind).ok_or_else(|| format!("找不到这个{noun}"))?.clone();
        let data = serde_json::from_str(&before.data).map_err(|e| format!("{noun}数据坏了：{e}"))?;
        return Ok((Some(before.clone()), before, data));
    }
    // 放进框要写清放在框里哪里；框的白板就是组件的白板，给了 parent 时可省略 region。
    let frame = at.parent.map(|p| super::frame(cx.snap, p, None)).transpose()?.flatten();
    if at.parent.is_some() && at.pos.is_none() {
        return Err("放进框要同时给 pos".into());
    }
    let region_id = match frame {
        Some(f) => f.region,
        None => {
            let want = at.region.ok_or_else(|| format!("新建{noun}要给 region"))?;
            cx.snap.region_named(want).ok_or_else(|| format!("找不到白板：{want}"))?.id
        }
    };
    let data = make()?;
    // 没给位置就放在区域的左上角：用户之后自己拖。
    let pos = at.pos.unwrap_or_else(|| cx.snap.regions.get(&region_id).map_or([0.0, 0.0], |r| [r.bounds[0], r.bounds[1]]));
    let comp = Component { id: new_id(), kind: kind.into(), region: region_id, parent: frame.map(|f| f.id), pos, size: None, z: 0.0, data: String::new() };
    Ok((None, comp, data))
}

/// 数据写回组件，出一条改动（组件命令的最后一步）。
pub fn save<T: Serialize>(before: Option<Component>, mut comp: Component, data: &T) -> Result<Change, String> {
    comp.data = serde_json::to_string(data).map_err(|e| e.to_string())?;
    Ok(Change::Component { before, after: Some(comp) })
}
