//! 实例和区域在 SQLite 里的读写（plan.md 3.3）。笔记不在这里：它们的唯一存放处是 Markdown 文件。

use kb_domain::{Change, Id, Instance, Region};
use rusqlite::{params, Connection};

use crate::err::{fail, Res};

pub fn put(c: &Connection, ch: &Change) -> Res<()> {
    let run = || -> rusqlite::Result<usize> {
        Ok(match ch {
            Change::Instance { after: Some(i), .. } => {
                let (w, h) = i.size.map_or((None, None), |s| (Some(s[0]), Some(s[1])));
                c.prepare_cached("INSERT OR REPLACE INTO instance VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?.execute(params![i.id.to_string(), i.node.to_string(), i.region.to_string(), i.parent.map(|p| p.to_string()), i.pos[0], i.pos[1], w, h, i.style])?
            }
            Change::Instance { before: Some(i), after: None } => c.prepare_cached("DELETE FROM instance WHERE id=?1")?.execute([i.id.to_string()])?,
            Change::Region { after: Some(r), .. } => c.prepare_cached("INSERT OR REPLACE INTO region VALUES(?1,?2,?3,?4,?5,?6,?7)")?.execute(params![r.id.to_string(), r.name, r.bounds[0], r.bounds[1], r.bounds[2], r.bounds[3], r.style])?,
            Change::Region { before: Some(r), after: None } => c.prepare_cached("DELETE FROM region WHERE id=?1")?.execute([r.id.to_string()])?,
            _ => 0,
        })
    };
    run().map_err(fail)?;
    Ok(())
}

fn id(s: String) -> rusqlite::Result<Id> {
    s.parse().map_err(|_| rusqlite::Error::InvalidQuery)
}

pub fn instances(c: &Connection) -> Res<Vec<Instance>> {
    let mut st = c.prepare("SELECT id,node,region,parent,x,y,w,h,style FROM instance ORDER BY id").map_err(fail)?;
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
            })
        })
        .map_err(fail)?;
    rows.map(|r| r.map_err(fail)).collect()
}

pub fn regions(c: &Connection) -> Res<Vec<Region>> {
    let mut st = c.prepare("SELECT id,name,x0,y0,x1,y1,style FROM region").map_err(fail)?;
    let rows = st
        .query_map([], |r| Ok(Region { id: id(r.get(0)?)?, name: r.get(1)?, bounds: [r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?], style: r.get(6)? }))
        .map_err(fail)?;
    rows.map(|r| r.map_err(fail)).collect()
}
