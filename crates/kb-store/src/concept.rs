//! 概念表 concept（隐藏联系，design/organize.md「数据和主人」）：一条概念一行，slot 从 0 数。
//! 派生但重写要花钱，所以像 gist 一样不跟 `derived` 重建，自己一把版本键（schema.rs）。
//! 换向量模型只清 vec 和 embed_model，文字留着。写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use std::collections::HashMap;

use kb_domain::{Concept, Id};
use rusqlite::{params, Connection, Result};

use crate::embedding::{from_bytes, to_bytes};

/// 每张写过概念的卡的哈希（同一张卡各行哈希相同）。
pub fn hashes(c: &Connection) -> Result<HashMap<Id, u64>> {
    let mut st = c.prepare_cached("SELECT DISTINCT node, hash FROM concept")?;
    let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? as u64)))?;
    // 表里的 id 都是自己写的，解析不出的行当它不存在。
    Ok(rows.filter_map(|r| r.ok()).filter_map(|(id, h)| Some((id.parse().ok()?, h))).collect())
}

/// 全部概念；向量只在 `embed_model` 是 `model` 时给。
pub fn all(c: &Connection, model: &str) -> Result<Vec<Concept>> {
    read(c, model, "SELECT node, slot, text, hash, embed_model, vec FROM concept ORDER BY node, slot", &[])
}

/// 没有 `model` 向量的概念：只读这些行（向量那一列不取出来）。
pub fn unembedded(c: &Connection, model: &str) -> Result<Vec<Concept>> {
    read(c, model, "SELECT node, slot, text, hash, embed_model, NULL FROM concept WHERE vec IS NULL OR embed_model IS NOT ?1 ORDER BY node, slot", &[model])
}

fn read(c: &Connection, model: &str, sql: &str, args: &[&str]) -> Result<Vec<Concept>> {
    let mut st = c.prepare_cached(sql)?;
    let rows = st.query_map(rusqlite::params_from_iter(args), |r| Ok((r.get::<_, String>(0)?, r.get::<_, u8>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?, r.get::<_, Option<String>>(4)?, r.get::<_, Option<Vec<u8>>>(5)?)))?;
    Ok(rows
        .filter_map(|r| r.ok())
        .filter_map(|(id, slot, text, hash, em, vec)| {
            let vec = vec.filter(|_| em.as_deref() == Some(model)).map(|b| from_bytes(&b));
            Some(Concept { node: id.parse().ok()?, slot, text, hash: hash as u64, vec })
        })
        .collect())
}

/// 每张卡的旧概念整批换成新的（向量留空，等本地算），再删 `remove`。
pub fn put(c: &Connection, put: &[(Id, u64, String, Vec<String>)], remove: &[Id]) -> Result<()> {
    let mut del = c.prepare_cached("DELETE FROM concept WHERE node=?1")?;
    for id in remove.iter().chain(put.iter().map(|p| &p.0)) {
        del.execute([id.to_string()])?;
    }
    let mut ins = c.prepare_cached("INSERT INTO concept(node, slot, text, hash, model) VALUES(?1,?2,?3,?4,?5)")?;
    for (id, hash, model, texts) in put {
        for (slot, text) in texts.iter().enumerate() {
            ins.execute(params![id.to_string(), slot as u8, text, *hash as i64, model])?;
        }
    }
    Ok(())
}

/// 写向量：别的模型算的向量先清掉（换模型 = 向量重算，文字不动）。
pub fn put_vecs(c: &Connection, model: &str, put: &[(Id, u8, Vec<f32>)]) -> Result<()> {
    c.prepare_cached("UPDATE concept SET vec=NULL, embed_model=NULL WHERE embed_model<>?1")?.execute([model])?;
    let mut up = c.prepare_cached("UPDATE concept SET vec=?3, embed_model=?4 WHERE node=?1 AND slot=?2")?;
    for (id, slot, v) in put {
        up.execute(params![id.to_string(), slot, to_bytes(v), model])?;
    }
    Ok(())
}
