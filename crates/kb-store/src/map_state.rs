//! 每张地图的镜头、最后到访、排序（design/map.md 第 9、11 节）。
//! 权威表但丢了无妨（只是回到首次打开的自动全览）；写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use kb_domain::MapView;
use rusqlite::{Connection, OptionalExtension, Result, params};

/// 全部地图的镜头状态，按 `ord` 升序（相同按 `map` 稳定排）。
pub fn all(c: &Connection) -> Result<Vec<MapView>> {
    let mut q = c.prepare_cached("SELECT map, x, y, zoom, at, ord FROM map_state ORDER BY COALESCE(ord, 0) ASC, map ASC")?;
    let rows = q.query_map([], |r| {
        Ok(MapView {
            map: r.get(0)?,
            x: r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
            y: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            zoom: r.get::<_, Option<f64>>(3)?.unwrap_or(1.0),
            at: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
            ord: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
        })
    })?;
    rows.collect()
}

/// 单张地图的镜头状态（没有记录时返回 `None`）。
pub fn get(c: &Connection, map: &str) -> Result<Option<MapView>> {
    let mut q = c.prepare_cached("SELECT map, x, y, zoom, at, ord FROM map_state WHERE map=?1")?;
    q.query_row([map], |r| {
        Ok(MapView {
            map: r.get(0)?,
            x: r.get::<_, Option<f64>>(1)?.unwrap_or(0.0),
            y: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            zoom: r.get::<_, Option<f64>>(3)?.unwrap_or(1.0),
            at: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
            ord: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
        })
    })
    .optional()
}

/// 写入或更新一张地图的镜头、最后到访与排序。
pub fn set(c: &Connection, v: &MapView) -> Result<()> {
    c.prepare_cached(
        "INSERT INTO map_state(map, x, y, zoom, at, ord) VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(map) DO UPDATE SET x=excluded.x, y=excluded.y, zoom=excluded.zoom, at=excluded.at, ord=excluded.ord",
    )?
    .execute(params![v.map, v.x, v.y, v.zoom, v.at, v.ord])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema;

    #[test]
    fn round_trip_and_order() {
        let c = Connection::open_in_memory().unwrap();
        schema::prepare(&c).unwrap();
        assert!(get(&c, "main").unwrap().is_none());
        let m1 = MapView { map: "main".into(), x: 12.5, y: -34.0, zoom: 1.25, at: 100, ord: 0 };
        let m2 = MapView { map: "01JMAPB".into(), x: 5.0, y: 6.0, zoom: 0.75, at: 200, ord: 2 };
        let m3 = MapView { map: "01JMAPA".into(), x: -8.0, y: 9.0, zoom: 1.5, at: 150, ord: 1 };
        set(&c, &m2).unwrap();
        set(&c, &m3).unwrap();
        set(&c, &m1).unwrap();
        assert_eq!(get(&c, "main").unwrap(), Some(m1.clone()));
        let list = all(&c).unwrap();
        assert_eq!(list, vec![m1.clone(), m3.clone(), m2.clone()]);
        let m1_updated = MapView { x: 99.0, y: 88.0, zoom: 2.0, at: 300, ..m1 };
        set(&c, &m1_updated).unwrap();
        assert_eq!(get(&c, "main").unwrap(), Some(m1_updated));
    }
}
