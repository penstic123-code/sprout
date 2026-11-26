//! 向量表 embedding：每个块一行，向量存成小端 f32 的 blob。派生表：丢了从笔记重算。

use std::collections::HashMap;

use kb_domain::{BlockVec, Id};
use rusqlite::{params, Connection, Result};

pub fn hashes(c: &Connection, model: &str) -> Result<HashMap<(Id, u32), String>> {
    let mut st = c.prepare_cached("SELECT node_id, block, hash FROM embedding WHERE model=?1")?;
    let rows = st.query_map([model], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?, r.get::<_, String>(2)?)))?;
    // 表里的 id 都是自己写的，解析不出的行当它不存在，下一轮会重算。
    Ok(rows.filter_map(|r| r.ok()).filter_map(|(id, b, h)| Some(((id.parse().ok()?, b), h))).collect())
}

pub fn all(c: &Connection, model: &str) -> Result<Vec<BlockVec>> {
    let mut st = c.prepare_cached("SELECT node_id, block, hash, vec FROM embedding WHERE model=?1")?;
    let rows = st.query_map([model], |r| Ok((r.get::<_, String>(0)?, r.get::<_, u32>(1)?, r.get::<_, String>(2)?, r.get::<_, Vec<u8>>(3)?)))?;
    Ok(rows
        .filter_map(|r| r.ok())
        .filter_map(|(id, block, hash, bytes)| Some(BlockVec { id: id.parse().ok()?, block, hash, vec: from_bytes(&bytes) }))
        .collect())
}

/// 别的模型算的向量不能和这个模型的混用：换了模型才调一次（Core::put_vectors）。
pub fn drop_other_models(c: &Connection, model: &str) -> Result<()> {
    c.prepare_cached("DELETE FROM embedding WHERE model<>?1")?.execute([model])?;
    Ok(())
}

pub fn put(c: &Connection, model: &str, put: &[BlockVec], remove: &[(Id, u32)]) -> Result<()> {
    let mut del = c.prepare_cached("DELETE FROM embedding WHERE node_id=?1 AND block=?2")?;
    for (id, block) in remove {
        del.execute(params![id.to_string(), block])?;
    }
    let mut ins = c.prepare_cached("INSERT OR REPLACE INTO embedding VALUES(?1,?2,?3,?4,?5,?6)")?;
    for v in put {
        ins.execute(params![v.id.to_string(), v.block, v.hash, model, v.vec.len() as i64, to_bytes(&v.vec)])?;
    }
    Ok(())
}

pub(crate) fn to_bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

pub(crate) fn from_bytes(b: &[u8]) -> Vec<f32> {
    b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}
