//! `op_log` 表的读写：操作日志（plan.md 3.3、4.2）。

use kb_domain::{Change, Key, OpRecord, OpStatus, Operation};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::err::{fail, Res};

/// 撤销、重做、历史回放碰到检查点之前的版本时的错误（命令层原样转给调用方）。
const ARCHIVED: &str = "太久以前的操作，已归档";

/// 检查点：版本号不大于它的完整记录已归档。
fn floor(c: &Connection) -> Res<u64> {
    c.query_row("SELECT v FROM meta WHERE k='op_floor'", [], |r| r.get::<_, i64>(0)).map(|v| v as u64).map_err(fail)
}

fn word<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v).expect("枚举必能转 JSON").as_str().expect("枚举序列化成字符串").to_string()
}

fn from_word<T: serde::de::DeserializeOwned>(s: String) -> Res<T> {
    serde_json::from_value(serde_json::Value::String(s)).map_err(fail)
}

/// undoes 列：空 = NULL（不是撤销），否则操作 id 用换行连起来（id 里没有换行；旧库里单个 id 的行照样读得懂）。
fn join_ids(ids: &[String]) -> Option<String> {
    (!ids.is_empty()).then(|| ids.join("\n"))
}

pub fn insert(c: &Connection, rev: u64, op: &Operation) -> Res<()> {
    let forward = serde_json::to_string(&op.changes).map_err(fail)?;
    // inverse 列写空串：撤销时从 forward 现算逆操作（kb_domain::invert_all），没人读这一列；列留着免得迁移表结构。
    c.prepare_cached("INSERT INTO op_log VALUES(?1,?2,?3,?4,?5,'pending',?6,'')")
        .and_then(|mut s| s.execute(params![rev as i64, op.id, word(&op.actor), op.session, join_ids(&op.undoes), forward]))
        .map_err(fail)?;
    Ok(())
}

pub fn mark_rev(c: &Connection, rev: u64, status: OpStatus) -> Res<()> {
    c.prepare_cached("UPDATE op_log SET status=?2 WHERE rev=?1").and_then(|mut s| s.execute(params![rev as i64, word(&status)])).map_err(fail)?;
    Ok(())
}

pub fn mark_id(c: &Connection, id: &str, status: OpStatus) -> Res<()> {
    c.prepare_cached("UPDATE op_log SET status=?2 WHERE id=?1").and_then(|mut s| s.execute(params![id, word(&status)])).map_err(fail)?;
    Ok(())
}

const COLS: &str = "rev,id,actor,session,undoes,status,forward";

fn record(r: &Row) -> rusqlite::Result<Res<OpRecord>> {
    let (rev, id, actor, session, undoes, status, forward): (i64, String, String, Option<String>, Option<String>, String, String) =
        (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?);
    Ok((|| {
        Ok(OpRecord {
            rev: rev as u64,
            status: from_word(status)?,
            op: Operation {
                id,
                actor: from_word(actor)?,
                session,
                expected_rev: None,
                undoes: undoes.map(|u| u.split('\n').map(String::from).collect()).unwrap_or_default(),
                changes: serde_json::from_str::<Vec<Change>>(&forward).map_err(fail)?,
            },
        })
    })())
}

/// 逐行读：外层错是库本身读不了，里层错是这一行读不懂（别的版本写的状态、改动种类，或坏数据），带版本号。
fn rows(c: &Connection, filter: &str, arg: &dyn rusqlite::ToSql) -> Res<Vec<Res<OpRecord>>> {
    let mut st = c.prepare_cached(&format!("SELECT {COLS} FROM op_log WHERE {filter} ORDER BY rev")).map_err(fail)?;
    let rows = st.query_map([arg], |r| {
        let rev: i64 = r.get(0)?;
        Ok(record(r)?.map_err(|e| fail(format!("操作记录读不懂（版本 {rev}）：{e}"))))
    });
    rows.map_err(fail)?.map(|r| r.map_err(fail)).collect()
}

/// 要么全读得懂，要么报错：撤销、重做的冲突检查和历史回放少看一条就可能盖掉它改的东西、倒放出错的画面。
fn query(c: &Connection, filter: &str, arg: &dyn rusqlite::ToSql) -> Res<Vec<OpRecord>> {
    rows(c, filter, arg)?.into_iter().collect()
}

/// 读不懂的行跳过：库里那一行原样不动，也绝不按读出的一部分去执行。
fn readable(c: &Connection, filter: &str, arg: &dyn rusqlite::ToSql) -> Res<Vec<OpRecord>> {
    Ok(rows(c, filter, arg)?.into_iter().filter_map(|r| r.map_err(|e| eprintln!("跳过：{e}")).ok()).collect())
}

/// 这个操作 id 做过没有、落在哪个版本：日志里有或已归档都算（`apply` 靠它让重复提交当成做过，投递口依赖这一点）。
pub fn done_rev(c: &Connection, id: &str) -> Res<Option<u64>> {
    // 只要版本号，不解析整行：读不懂的行照样算做过。
    c.prepare_cached("SELECT rev FROM op_log WHERE id=?1 UNION ALL SELECT rev FROM op_archive WHERE id=?1").and_then(|mut s| s.query_row([id], |r| r.get::<_, i64>(0)).optional()).map(|v| v.map(|v| v as u64)).map_err(fail)
}

/// 取一条操作的完整记录（撤销、重做用）；已归档的报错。
pub fn get(c: &Connection, id: &str) -> Res<Option<OpRecord>> {
    if let Some(r) = query(c, "id=?1", &id)?.into_iter().next() {
        return Ok(Some(r));
    }
    let archived = c.prepare_cached("SELECT 1 FROM op_archive WHERE id=?1").and_then(|mut s| s.exists([id])).map_err(fail)?;
    if archived {
        return Err(fail(ARCHIVED));
    }
    Ok(None)
}

/// 版本号大于 `rev` 的操作。`rev` 在检查点之前时，中间的记录已经没了，给出的结果会缺东西，所以报错。
pub fn after(c: &Connection, rev: u64) -> Res<Vec<OpRecord>> {
    if rev < floor(c)? {
        return Err(fail(ARCHIVED));
    }
    query(c, "rev>?1", &(rev as i64))
}

/// 同 `after`，读不懂的行跳过：只用来列出做过什么，不能拿来判冲突或倒放。
pub fn readable_after(c: &Connection, rev: u64) -> Res<Vec<OpRecord>> {
    if rev < floor(c)? {
        return Err(fail(ARCHIVED));
    }
    readable(c, "rev>?1", &(rev as i64))
}

/// 撤销、重做的冲突检查：版本号大于 `rev`、仍然算数（没被撤销、本身不是撤销）、又碰了 `keys` 里任一对象的操作 id。
/// 为什么不用 `after`：那要求后面每一行都读得懂，一行读不懂（别的版本写的）就永远挡住它之前的所有撤销。
/// 这里只要求"能判断它碰没碰同一对象"：状态、撤销标记是原样的列，改动列单独解析，读得出改了哪些对象就够了；
/// 状态认不出但碰了同一对象，当成冲突（不知道它算不算数，宁可不撤）。
/// 改动列本身读不懂（别的版本才有的改动种类）就不知道它改过什么，报错拒撤：安全优先，这种行依旧挡住它之前的撤销。
pub fn conflicts_after(c: &Connection, rev: u64, keys: &[Key]) -> Res<Vec<String>> {
    if rev < floor(c)? {
        return Err(fail(ARCHIVED));
    }
    let mut st = c.prepare_cached("SELECT rev,id,forward FROM op_log WHERE rev>?1 AND status<>'undone' AND undoes IS NULL ORDER BY rev").map_err(fail)?;
    let rows = st.query_map([rev as i64], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))).map_err(fail)?;
    let mut hit = Vec::new();
    for row in rows {
        let (rev, id, forward) = row.map_err(fail)?;
        let changes: Vec<Change> = serde_json::from_str(&forward).map_err(|e| fail(format!("操作记录读不懂（版本 {rev}），不知道它改过什么：{e}")))?;
        if changes.iter().any(|ch| keys.contains(&ch.key())) {
            hit.push(id);
        }
    }
    Ok(hit)
}

/// 版本号大于 `rev`、已经（或正要）生效的操作碰过的对象：补做更早的 pending 时，这些对象不能再按旧内容写（core.rs `settle`）。
/// failed 的没写进文件，不算；读不懂改动列的行跳过（不知道它碰过什么）。不看检查点：pending 的行本来就不归档，而更晚的行归档了就只剩 id，查不到。
pub fn keys_after(c: &Connection, rev: u64) -> Res<Vec<Key>> {
    let mut st = c.prepare_cached("SELECT forward FROM op_log WHERE rev>?1 AND status<>'failed' ORDER BY rev").map_err(fail)?;
    let rows = st.query_map([rev as i64], |r| r.get::<_, String>(0)).map_err(fail)?;
    let mut keys = Vec::new();
    for forward in rows {
        if let Ok(changes) = serde_json::from_str::<Vec<Change>>(&forward.map_err(fail)?) {
            keys.extend(changes.iter().map(Change::key));
        }
    }
    Ok(keys)
}

/// 归档一批（最多 `batch` 条）：只留最近 `keep` 条，只归档 done / undone 的行。
/// pending 的（重启时还要重做）和认不出状态的（可能是别的版本还要用的）原样留在表里，但不挡归档：
/// 它们可能永远留着（读不懂的 pending 行重启时跳过、一直是 pending），要是停在它们前面，日志就再也不归档了。
/// 检查点只管"它之前 done / undone 的完整记录已归档"，留下的那几行照样能按 id 取到。
/// 完整记录删掉、id 和版本号进 `op_archive`，检查点前移。返回是否做了事（调用方可以接着再来一批）。
/// 分批是为了每次事务很短，不挡住写入线程上排队的写入。
pub fn archive(c: &Connection, keep: u64, batch: u64) -> Res<bool> {
    const SETTLED: &str = "status IN ('done','undone')";
    let newest: i64 = c.query_row("SELECT COALESCE(MAX(rev),0) FROM op_log", [], |r| r.get(0)).map_err(fail)?;
    let cut = newest - keep as i64;
    let Some(top): Option<i64> = c
        .query_row(&format!("SELECT MAX(rev) FROM (SELECT rev FROM op_log WHERE rev<=?1 AND {SETTLED} ORDER BY rev LIMIT ?2)"), params![cut, batch as i64], |r| r.get(0))
        .map_err(fail)?
    else {
        return Ok(false);
    };
    c.execute(&format!("INSERT INTO op_archive SELECT id, rev FROM op_log WHERE rev<=?1 AND {SETTLED}"), [top]).map_err(fail)?;
    c.execute(&format!("DELETE FROM op_log WHERE rev<=?1 AND {SETTLED}"), [top]).map_err(fail)?;
    c.execute("UPDATE meta SET v=?1 WHERE k='op_floor'", [top]).map_err(fail)?;
    Ok(true)
}

pub fn pending(c: &Connection) -> Res<Vec<OpRecord>> {
    readable(c, "status=?1", &"pending")
}
