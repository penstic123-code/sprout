//! 定期维护：操作日志归档、WAL checkpoint、关库前的 VACUUM。都由写入线程在空闲时调用，
//! 所以不会和写入抢连接；每次只做一小步，排队的写入最多等一小步。

use std::{fs, path::Path};

use rusqlite::Connection;

use crate::{
    err::{fail, Res},
    op_log,
    settings::Settings,
};

/// 每个事务最多归档多少条：事务短，写入排队等得短。
const ARCHIVE_BATCH: u64 = 1000;

/// 空闲时做的一小步。返回 true 表示还有活，调用方不必等下一次空闲再来。
pub fn idle_step(c: &Connection, db: &Path, s: &Settings) -> Res<bool> {
    checkpoint(c, db, s)?;
    c.execute_batch("BEGIN IMMEDIATE").map_err(fail)?;
    match op_log::archive(c, s.keep_ops, ARCHIVE_BATCH) {
        Ok(more) => c.execute_batch("COMMIT").map(|_| more).map_err(fail),
        Err(e) => {
            let _ = c.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// WAL 文件超过上限才 checkpoint（TRUNCATE：做完把文件截回去）。别的连接正在读时它会等或做不完，下次再来。
fn checkpoint(c: &Connection, db: &Path, s: &Settings) -> Res<()> {
    let wal = db.with_extension("sqlite-wal");
    if fs::metadata(wal).is_ok_and(|m| m.len() > s.wal_limit) {
        c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).map_err(fail)?;
    }
    Ok(())
}

/// 关库前：空闲页占比超过设置才 VACUUM（它要重写整个库文件，平时不值得做）。
pub fn before_close(c: &Connection, s: &Settings) -> Res<()> {
    let pages: i64 = c.query_row("PRAGMA page_count", [], |r| r.get(0)).map_err(fail)?;
    let free: i64 = c.query_row("PRAGMA freelist_count", [], |r| r.get(0)).map_err(fail)?;
    if pages > 0 && free * 100 > pages * s.vacuum_free_percent as i64 {
        c.execute_batch("VACUUM").map_err(fail)?;
    }
    Ok(())
}
