//! 取出的文字 extract（design/inbox.md 5.5）：一份文件（内容哈希）一页一行，lines 是每行框的 JSON；
//! `extract_file` 记 files/ 里的名字现在是哪份内容（连同取字时的大小和修改时间），由取字结果写。
//! 能从文件重算但贵（OCR 一页要几百毫秒），所以是权威表、不进 VERSIONS：派生表升级不丢它；库坏了重建后缺的行由 kb-reader 补取。
//! 写在写入线程上，读走只读连接；不进操作日志、不可撤销。

use std::collections::HashMap;

use kb_domain::extract::{FileStamp, Page};
use rusqlite::{params, Connection, Result};

pub fn has(c: &Connection, hash: u64) -> Result<bool> {
    c.prepare_cached("SELECT EXISTS(SELECT 1 FROM extract WHERE hash=?1)")?.query_row([hash as i64], |r| r.get(0))
}

pub fn get(c: &Connection, hash: u64) -> Result<Vec<Page>> {
    let mut q = c.prepare_cached("SELECT text, lines, engine FROM extract WHERE hash=?1 ORDER BY page")?;
    let rows = q.query_map([hash as i64], |r| {
        let lines: String = r.get(1)?;
        // 这一列只由下面的 put 写，读不懂就是库坏了：当成没取过，下次补取会整份重写
        Ok(Page { text: r.get(0)?, lines: serde_json::from_str(&lines).unwrap_or_default(), engine: r.get(2)? })
    })?;
    rows.collect()
}

/// 整份替换：先删这份文件的旧行（页数可能变了），再一页一行写进去。调用方包事务（Core::put_extract）。
pub fn put(c: &Connection, hash: u64, pages: &[Page]) -> Result<()> {
    c.execute("DELETE FROM extract WHERE hash=?1", [hash as i64])?;
    let mut ins = c.prepare_cached("INSERT INTO extract VALUES(?1,?2,?3,?4,?5)")?;
    for (i, p) in pages.iter().enumerate() {
        let lines = serde_json::to_string(&p.lines).expect("数字数组总能序列化");
        ins.execute(params![hash as i64, i as i64, p.text, lines, p.engine])?;
    }
    Ok(())
}

/// 记下 `name` 现在是内容 `hash`（取字时的戳 `stamp`）：文件被原地替换后这一行跟着换。
pub fn put_file(c: &Connection, name: &str, stamp: FileStamp, hash: u64) -> Result<()> {
    c.prepare_cached("INSERT OR REPLACE INTO extract_file VALUES(?1,?2,?3,?4)")?.execute(params![name, stamp.size as i64, stamp.mtime, hash as i64])?;
    Ok(())
}

/// 全部已取过字的名字和它们取字时的戳（打开时补取前比对）。
pub fn stamps(c: &Connection) -> Result<HashMap<String, FileStamp>> {
    let mut q = c.prepare_cached("SELECT name, size, mtime FROM extract_file")?;
    let rows = q.query_map([], |r| Ok((r.get(0)?, FileStamp { size: r.get::<_, i64>(1)? as u64, mtime: r.get(2)? })))?;
    rows.collect()
}
