//! 从 SQLite 读复习记录（design/recall.md；写在 persist.rs）。一次复习一行，整条存成 JSON；和会话一样只在库里，没有 Markdown。

use kb_domain::recall::Review;
use rusqlite::Connection;

use crate::err::{fail, Res};

/// 每张复习过的卡最新的一条（= 它现在的记忆状态）。id 是 ULID、按时间递增，所以最大的 id 就是最新的。
/// 卡 = (笔记, 卡片 id)；卡片 id 在 JSON 里（没写的是整篇一张卡），表不用加列，老记录照读。
pub fn latest(c: &Connection) -> Res<Vec<Review>> {
    let mut st = c
        .prepare("SELECT json FROM review WHERE id IN (SELECT MAX(id) FROM review GROUP BY node, COALESCE(json_extract(json, '$.card'), ''))")
        .map_err(fail)?;
    let texts: Vec<String> = st.query_map([], |r| r.get(0)).map_err(fail)?.collect::<rusqlite::Result<_>>().map_err(fail)?;
    let mut out = Vec::with_capacity(texts.len());
    for t in &texts {
        match serde_json::from_str(t) {
            Ok(v) => out.push(v),
            Err(e) => eprintln!("跳过无法反序列化的复习记录：{e}"),
        }
    }
    Ok(out)
}
