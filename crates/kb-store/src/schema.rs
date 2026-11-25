//! SQLite 表（design/data.md）。新表只是一句 CREATE。
//! `node_index` / `edge_index` / `fts` 是从 Markdown 解析出来的派生表，随时可以清空重建；其余是权威表，不能。
//! 派生表的结构一变就把 `DERIVED_VERSION` 加一：打开旧库时版本不符，派生表整个丢掉重建（`prepare`），权威表不动。
//! 不做别的迁移（declined 加列那次是丢掉旧表，见 `prepare`）。
//! 外键推迟到提交时检查：一次操作里先建实例再建区域、或倒序撤销，中间状态不用排好顺序。
//! instance.node 指向的笔记在 Markdown 里，不在表里，所以它没有外键。

use rusqlite::Connection;

use crate::err::{fail, Res};

/// 派生表的结构版本。2：node_index 加 stamp 列（按戳增量索引）。3：加 embedding 表。4：fts 改成单字加相邻双字一起索引。6：英文数字和汉字相连时先隔开再分词。
const DERIVED_VERSION: i64 = 6;

const DROP_DERIVED: &str = "DROP TABLE IF EXISTS node_index; DROP TABLE IF EXISTS edge_index; DROP TABLE IF EXISTS fts; DROP TABLE IF EXISTS embedding;";

/// 建表；派生表版本不符时先丢掉派生表。之后的重建（Core::rebuild）会把内容填回来。
pub fn prepare(c: &Connection) -> Res<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v INTEGER NOT NULL);").map_err(fail)?;
    let have: Option<i64> = c.query_row("SELECT v FROM meta WHERE k='derived'", [], |r| r.get(0)).ok();
    if have != Some(DERIVED_VERSION) {
        c.execute_batch(DROP_DERIVED).map_err(fail)?;
    }
    // declined 后加了 id 列：旧表没有这一列就整张丢掉，旧行不回填（演示库）。
    if c.prepare("SELECT id FROM declined").is_err() {
        c.execute_batch("DROP TABLE IF EXISTS declined").map_err(fail)?;
    }
    c.execute_batch(SQL).map_err(fail)?;
    c.execute("INSERT OR REPLACE INTO meta VALUES('derived', ?1)", [DERIVED_VERSION]).map_err(fail)?;
    Ok(())
}

const SQL: &str = "
CREATE TABLE IF NOT EXISTS region(
    id TEXT PRIMARY KEY, name TEXT NOT NULL,
    x0 REAL NOT NULL, y0 REAL NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL, style TEXT);
CREATE TABLE IF NOT EXISTS instance(
    id TEXT PRIMARY KEY, node TEXT NOT NULL,
    region TEXT NOT NULL REFERENCES region(id) DEFERRABLE INITIALLY DEFERRED,
    parent TEXT REFERENCES instance(id) DEFERRABLE INITIALLY DEFERRED,
    x REAL NOT NULL, y REAL NOT NULL, w REAL, h REAL, style TEXT);
CREATE INDEX IF NOT EXISTS instance_region ON instance(region);
CREATE INDEX IF NOT EXISTS instance_parent ON instance(parent);
CREATE TABLE IF NOT EXISTS op_log(
    rev INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, actor TEXT NOT NULL, session TEXT, undoes TEXT,
    status TEXT NOT NULL, forward TEXT NOT NULL, inverse TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS op_log_status ON op_log(status);
-- 组件、笔迹：整条 JSON（board_state.rs）。
CREATE TABLE IF NOT EXISTS component(id TEXT PRIMARY KEY, kind TEXT NOT NULL, region TEXT NOT NULL, json TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS stroke(id TEXT PRIMARY KEY, region TEXT NOT NULL, json TEXT NOT NULL);
-- 线的手动弯法（design/line-bend.md）：id 是 Bend::id()（由关系两头和类型算出），json 是整条 kb_domain::Bend。
CREATE TABLE IF NOT EXISTS bend(id TEXT PRIMARY KEY, json TEXT NOT NULL);
-- 归档过的操作只留 id 和版本号：撤销、重做时认得出这条存在过但已归档，而不是找不到。
-- 完整记录删掉了；检查点的版本号在 meta 的 op_floor。
CREATE TABLE IF NOT EXISTS op_archive(id TEXT PRIMARY KEY, rev INTEGER NOT NULL);
-- 撤销收编后不再收编的文件内容哈希，和当时补上的 id：重启后也记得（external.rs scan）。
-- 只有同一个 id 的重做能认领那个文件名（filename::pick 的 claim），别的新卡不会盖掉原文。
CREATE TABLE IF NOT EXISTS declined(hash INTEGER NOT NULL, id TEXT NOT NULL, PRIMARY KEY(hash, id));
-- 闪卡复习：一次一行，json 是 kb_domain::recall::Review（含复习后的记忆状态）。权威表（recall_state.rs）。
CREATE TABLE IF NOT EXISTS review(id TEXT PRIMARY KEY, node TEXT NOT NULL, json TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS review_node ON review(node, id);
CREATE TABLE IF NOT EXISTS session(id TEXT PRIMARY KEY, title TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS message(
    id TEXT PRIMARY KEY, session TEXT NOT NULL REFERENCES session(id) DEFERRABLE INITIALLY DEFERRED,
    seq INTEGER NOT NULL, role TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS message_session ON message(session, seq);
-- 一个块一行：json 是 kb_domain::Block 的序列化。
CREATE TABLE IF NOT EXISTS block(
    message TEXT NOT NULL REFERENCES message(id) DEFERRABLE INITIALLY DEFERRED,
    idx INTEGER NOT NULL, json TEXT NOT NULL, PRIMARY KEY(message, idx));
CREATE TABLE IF NOT EXISTS node_index(id TEXT PRIMARY KEY, title TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL, path TEXT NOT NULL, stamp TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS edge_index(src TEXT NOT NULL, kind TEXT NOT NULL, ty TEXT NOT NULL, dst TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS edge_index_src ON edge_index(src);
-- fts 的 rowid 和 node_index 的 rowid 相同：按 rowid 删，不用扫全表（id 列不建索引）。
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(id UNINDEXED, title, body);
-- 向量：一个块一行（design/retrieval.md）。
CREATE TABLE IF NOT EXISTS embedding(node_id TEXT NOT NULL, block INTEGER NOT NULL, hash TEXT NOT NULL, model TEXT NOT NULL, dim INTEGER NOT NULL, vec BLOB NOT NULL, PRIMARY KEY(node_id, block));
";
