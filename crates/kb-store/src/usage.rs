//! 模型用量表 ai_usage（design/tokens.md 第 7 节）：写在写入线程上（`Core::add_usage`），读走只读连接（`Vault::usage`）。
//! 一次请求一行，不进操作日志；不可重建，丢了就丢了。时间用 SQLite 的 UTC 文本，写入时盖，查询按它筛天数。

use kb_domain::{Id, Tokens, Usage, UsageDay};
use rusqlite::{params, Connection, OptionalExtension, Result};

pub fn put(c: &Connection, u: &Usage) -> Result<()> {
    let t = &u.tokens;
    c.prepare_cached("INSERT INTO ai_usage VALUES(datetime('now'),?1,?2,?3,?4,?5,?6,?7)")?
        .execute(params![u.session.to_string(), u.task, u.model, t.input as i64, t.cache_write as i64, t.cache_read as i64, t.output as i64])?;
    Ok(())
}

/// 一个会话里一种活最近一次请求的用量。按 rowid 倒着找：最近的行在表尾，不用另建索引。
pub fn last(c: &Connection, session: Id, task: &str) -> Result<Option<Tokens>> {
    let n = |r: &rusqlite::Row, i| r.get::<_, i64>(i).map(|v| v as u64);
    c.prepare_cached("SELECT input, cache_write, cache_read, output FROM ai_usage WHERE session = ?1 AND task = ?2 ORDER BY rowid DESC LIMIT 1")?
        .query_row(params![session.to_string(), task], |r| Ok(Tokens { input: n(r, 0)?, cache_write: n(r, 1)?, cache_read: n(r, 2)?, output: n(r, 3)? }))
        .optional()
}

/// 按任务、模型汇总的一组。
#[derive(Clone, Debug, PartialEq)]
pub struct UsageSum {
    pub task: String,
    pub model: String,
    pub requests: u64,
    pub tokens: Tokens,
}

/// 最近 `days` 天的用量，按任务、模型汇总。
pub fn sums(c: &Connection, days: u32) -> Result<Vec<UsageSum>> {
    let mut st = c.prepare(
        "SELECT task, model, COUNT(*), SUM(input), SUM(cache_write), SUM(cache_read), SUM(output) FROM ai_usage
         WHERE at >= datetime('now', ?1) GROUP BY task, model ORDER BY task, model",
    )?;
    let n = |r: &rusqlite::Row, i| r.get::<_, i64>(i).map(|v| v as u64);
    let rows = st.query_map([format!("-{days} days")], |r| {
        Ok(UsageSum { task: r.get(0)?, model: r.get(1)?, requests: n(r, 2)?, tokens: Tokens { input: n(r, 3)?, cache_write: n(r, 4)?, cache_read: n(r, 5)?, output: n(r, 6)? } })
    })?;
    rows.collect()
}

/// 最近 `days` 天（含今天，本机日期）按天、任务、模型合计，天从旧到新。`at` 是 UTC 文本，用 SQLite 的 'localtime' 折成本机日期。
pub fn days(c: &Connection, days: u32) -> Result<Vec<UsageDay>> {
    let mut st = c.prepare(
        "SELECT date(at, 'localtime') AS d, task, model, COUNT(*), SUM(input), SUM(cache_write), SUM(cache_read), SUM(output) FROM ai_usage
         WHERE d >= date('now', 'localtime', ?1) GROUP BY d, task, model ORDER BY d, task, model",
    )?;
    let n = |r: &rusqlite::Row, i| r.get::<_, i64>(i).map(|v| v as u64);
    let rows = st.query_map([format!("-{} days", days.saturating_sub(1))], |r| {
        Ok(UsageDay { day: r.get(0)?, task: r.get(1)?, model: r.get(2)?, requests: n(r, 3)?, tokens: Tokens { input: n(r, 4)?, cache_write: n(r, 5)?, cache_read: n(r, 6)?, output: n(r, 7)? } })
    })?;
    rows.collect()
}
