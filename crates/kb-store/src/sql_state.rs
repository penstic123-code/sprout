//! 从 SQLite 读实例和区域（plan.md 3.3；写在 persist.rs）。笔记不在这里：它们的唯一存放处是 Markdown 文件。

use kb_domain::{Id, Instance, Region};
use rusqlite::Connection;

use crate::err::{fail, Res};

fn id(s: String) -> rusqlite::Result<Id> {
    s.parse().map_err(|_| rusqlite::Error::InvalidQuery)
}

pub fn instances(c: &Connection) -> Res<Vec<Instance>> {
    let mut st = c.prepare("SELECT id,node,region,parent,x,y,w,h,style,pad,z FROM instance ORDER BY id").map_err(fail)?;
    let rows = st
        .query_map([], |r| {
            let (w, h): (Option<f64>, Option<f64>) = (r.get(6)?, r.get(7)?);
            Ok(Instance {
                id: id(r.get(0)?)?,
                node: id(r.get(1)?)?,
                region: id(r.get(2)?)?,
                parent: r.get::<_, Option<String>>(3)?.map(id).transpose()?,
                pos: [r.get(4)?, r.get(5)?],
                size: w.zip(h).map(|(w, h)| [w, h]),
                style: r.get(8)?,
                pad: r.get(9)?,
                z: r.get(10)?,
            })
        })
        .map_err(fail)?;
    rows.map(|r| r.map_err(fail)).collect()
}

pub fn regions(c: &Connection) -> Res<Vec<Region>> {
    let mut st = c.prepare("SELECT id,name,x0,y0,x1,y1,style,page FROM region").map_err(fail)?;
    let rows = st
        .query_map([], |r| Ok(Region { id: id(r.get(0)?)?, name: r.get(1)?, bounds: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?], style: r.get(6)?, page: r.get(7)? }))
        .map_err(fail)?;
    rows.map(|r| r.map_err(fail)).collect()
}
