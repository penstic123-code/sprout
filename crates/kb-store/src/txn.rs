//! 事务包装（Core 和定期维护共用）：在一个事务里做 `f`；出错回滚。IMMEDIATE：一开始就拿写锁，
//! 免得 WAL 下"先读后写"升级失败（那种失败不走 busy_timeout 的等待）。
//! `conn` 从状态里取连接：Core 的连接在它自己里面，`f` 要拿到整个 Core，所以不能只传连接。

use rusqlite::Connection;

use crate::err::{fail, Res};

pub fn txn<S, T>(state: &mut S, conn: fn(&S) -> &Connection, f: impl FnOnce(&mut S) -> Res<T>) -> Res<T> {
    conn(state).execute_batch("BEGIN IMMEDIATE").map_err(fail)?;
    match f(state) {
        Ok(v) => conn(state).execute_batch("COMMIT").map(|_| v).map_err(fail),
        Err(e) => {
            let _ = conn(state).execute_batch("ROLLBACK");
            Err(e)
        }
    }
}
