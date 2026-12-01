//! SQLite 表（design/data.md）。新表只是一句 CREATE。
//! `node_index` / `edge_index` / `fts` 是从 Markdown 解析出来的派生表，随时可以清空重建；其余是权威表，不能。
//! 派生表的结构一变就把 `DERIVED_VERSION` 加一：打开旧库时版本不符，派生表整个丢掉重建（`prepare`），权威表不动。
//! 派生的表结构变了就丢那张表（`VERSIONS`）；权威表不能丢，只加列（`COLUMNS`）。
//! 外键推迟到提交时检查：一次操作里先建实例再建区域、或倒序撤销，中间状态不用排好顺序。
//! instance.node 指向的笔记在 Markdown 里，不在表里，所以它没有外键。

use rusqlite::Connection;

use crate::err::{fail, Res};

/// 每组表一个版本键，各丢各的：版本不符就丢掉那组表，之后的重建（Core::rebuild）或重算填回来。
/// 向量算一次要调模型，所以单独一把键，不跟着可以便宜重建的索引表丢。
/// (meta 键, 版本, 丢表语句)。
const VERSIONS: [(&str, i64, &str); 6] = [
    // 2：node_index 加 stamp 列（按戳增量索引）。4：fts 改成单字加相邻双字一起索引。6：英文数字和汉字相连时先隔开再分词。7：加 excerpt_index（摘录位置）。8：加 updated_index（卡的 updated 键）。9：加 attach_index、fts_file（附件文字进检索）。
    // 10：attach_index 只记名字（文件不在也记），名字到哈希改由权威表 extract_file 记；派生表 file_hash 退场（这里顺手丢掉旧库里的）。
    // updated_index 跟着丢时也清掉"已从 op_log 重算过"的标记（updated_index.rs）。
    ("derived", 10, "DROP TABLE IF EXISTS attach_index; DROP TABLE IF EXISTS fts_file; DROP TABLE IF EXISTS file_hash; DROP TABLE IF EXISTS node_index; DROP TABLE IF EXISTS edge_index; DROP TABLE IF EXISTS fts; DROP TABLE IF EXISTS excerpt_index; DROP TABLE IF EXISTS updated_index; DELETE FROM meta WHERE k='updated_filled';"),
    // embedding 表的结构。换模型不丢表（embedding::put 只删别的模型的行）。
    ("embedding", EMBEDDING_VERSION, "DROP TABLE IF EXISTS embedding;"),
    // 2：哈希从 DefaultHasher 换成 fnv64，旧行对不上了（更早加过 id 列，也是丢表）。旧行不回填（演示库）。
    ("declined", 2, "DROP TABLE IF EXISTS declined;"),
    // 模型用量（design/tokens.md 第 7 节）。1：新表。
    ("ai_usage", 1, "DROP TABLE IF EXISTS ai_usage;"),
    // 隐藏联系的概念（design/organize.md）：重写要花钱，不跟 derived 丢。1：新表。
    ("concept", 1, "DROP TABLE IF EXISTS concept;"),
    // 卡的要点（design/tokens.md 第 6 节）：同样重写要花钱。1：新表。
    ("gist", 1, "DROP TABLE IF EXISTS gist;"),
];
const EMBEDDING_VERSION: i64 = 1;

/// 权威表加列：(meta 键, 加到第几版, 语句)，同一个键按版本从小到大排，没有键算第 1 版。
/// 建表语句（SQL）永远是第 1 版的样子，新库、老库都经这里一步步加列：只有一条路，不用判断列在不在。
/// 每步和它的版本号在同一个事务里写，中途崩了重开时整步重来。
const COLUMNS: [(&str, i64, &str); 3] = [
    // 2：实例的留白档（design/canvas-objects.md「框的样式和背景」），老库为空 = 标准。
    ("instance", 2, "ALTER TABLE instance ADD COLUMN pad INTEGER;"),
    // 层次 z（design/map.md 第 11 节），空 = 0。单开一个键、不接在 instance 键后面：paperdesk 把 instance 键用到了第 5 版，接在后面两边会互相跳过对方的步骤。
    ("instance_z", 2, "ALTER TABLE instance ADD COLUMN z REAL;"),
    // 2：自建页面的标记（design/views.md「页面是不进地图的区域」）：照哪个模板建的，空串 = 空白页；老库为空 = 白板。
    ("region", 2, "ALTER TABLE region ADD COLUMN page TEXT;"),
];

/// 建表；派生表版本不符时先丢掉派生表。之后的重建（Core::rebuild）会把内容填回来。
pub fn prepare(c: &Connection) -> Res<()> {
    c.execute_batch("CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v INTEGER NOT NULL);").map_err(fail)?;
    // embedding 键是后加的，旧库里的向量表结构没变：没有键就当是现在的版本，不丢向量。
    c.execute("INSERT OR IGNORE INTO meta VALUES('embedding', ?1)", [EMBEDDING_VERSION]).map_err(fail)?;
    for (key, version, drop) in VERSIONS {
        let have: Option<i64> = c.query_row("SELECT v FROM meta WHERE k=?1", [key], |r| r.get(0)).ok();
        if have != Some(version) {
            c.execute_batch(drop).map_err(fail)?;
        }
    }
    c.execute_batch(SQL).map_err(fail)?;
    for (key, version, sql) in COLUMNS {
        let have: i64 = c.query_row("SELECT v FROM meta WHERE k=?1", [key], |r| r.get(0)).unwrap_or(1);
        if have < version {
            c.execute_batch(&format!("BEGIN; {sql} INSERT OR REPLACE INTO meta VALUES('{key}', {version}); COMMIT;")).map_err(fail)?;
        }
    }
    for (key, version, _) in VERSIONS {
        c.execute("INSERT OR REPLACE INTO meta VALUES(?1, ?2)", rusqlite::params![key, version]).map_err(fail)?;
    }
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
-- 标题出现、消失、改名时反查谁链到它（Core::relink）：按目标 id、按待选的标题。
CREATE INDEX IF NOT EXISTS edge_index_dst ON edge_index(dst);
CREATE INDEX IF NOT EXISTS edge_index_ty ON edge_index(ty);
-- fts 的 rowid 和 node_index 的 rowid 相同：按 rowid 删，不用扫全表（id 列不建索引）。
-- 摘录在哪本书的哪一页或 CFI（excerpt_index.rs）：派生表，随上面几张一起重建。
CREATE TABLE IF NOT EXISTS excerpt_index(node TEXT PRIMARY KEY, book TEXT NOT NULL, page INTEGER, cfi TEXT, rects TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS excerpt_index_book ON excerpt_index(book);
-- 卡最后一次被哪个操作改（updated_index.rs）：派生表，丢了从 op_log 重算。
CREATE TABLE IF NOT EXISTS updated_index(node TEXT PRIMARY KEY, rev INTEGER NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(id UNINDEXED, title, body);
-- 附件文字进检索（attach_index.rs）：卡引用了哪些 files/ 文件（只记名字）；一页一行的全文（id 列建索引，按卡删才不扫全表）。
CREATE TABLE IF NOT EXISTS attach_index(node TEXT NOT NULL, file TEXT NOT NULL, PRIMARY KEY(node, file));
CREATE INDEX IF NOT EXISTS attach_index_file ON attach_index(file);
CREATE VIRTUAL TABLE IF NOT EXISTS fts_file USING fts5(id, file UNINDEXED, page UNINDEXED, text);
-- 向量：一个块一行（design/retrieval.md）。
-- 模型用量：一次请求一行（usage.rs），不进操作日志，不可重建。at 是 UTC 文本（datetime('now')）。
CREATE TABLE IF NOT EXISTS ai_usage(at TEXT NOT NULL, session TEXT NOT NULL, task TEXT NOT NULL, model TEXT NOT NULL,
    input INTEGER NOT NULL, cache_write INTEGER NOT NULL, cache_read INTEGER NOT NULL, output INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS ai_usage_at ON ai_usage(at);
-- 短编号（short_id.rs）：给模型看的 #n。权威表，不进 VERSIONS（丢了号码会重排，已存的工具结果就对不上）。
CREATE TABLE IF NOT EXISTS short_id(n INTEGER PRIMARY KEY AUTOINCREMENT, id TEXT UNIQUE NOT NULL);
-- 读到哪（reading.rs）：一本书一行，权威表，不进 VERSIONS。
CREATE TABLE IF NOT EXISTS reading(book TEXT PRIMARY KEY, position TEXT NOT NULL, at TEXT NOT NULL);
-- 附件取出的文字（extract.rs）：hash 是文件内容的 fnv64，page 从 0 数，lines 是每行框的 JSON。权威表，不进 VERSIONS（重算要 OCR，贵）。
CREATE TABLE IF NOT EXISTS extract(hash INTEGER NOT NULL, page INTEGER NOT NULL, text TEXT NOT NULL, lines TEXT NOT NULL, engine TEXT NOT NULL, PRIMARY KEY(hash, page));
-- 取过字的 files/ 文件（extract.rs）：名字 → 内容哈希，连同取字时的大小和修改时间（打开时按它判断要不要补取）。
-- 由取字结果写，和 extract 一起是权威表、不进 VERSIONS：派生表重建后附件照样搜得到，不用重读文件。
CREATE TABLE IF NOT EXISTS extract_file(name TEXT PRIMARY KEY, size INTEGER NOT NULL, mtime INTEGER NOT NULL, hash INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS extract_file_hash ON extract_file(hash);
-- 隐藏联系的概念（concept.rs）：一条一行；hash 是写它时那张卡「标题 + 正文」的 fnv64，model 是写它的模型，vec 是本地向量（embed_model 算的，换模型只清这两列）。
-- 卡的要点（gist.rs）：一张卡一行；hash 是写它时「标题 + 正文」的 fnv64，读时对不上就当没有。
CREATE TABLE IF NOT EXISTS gist(id TEXT PRIMARY KEY, hash INTEGER NOT NULL, model TEXT NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS concept(node TEXT NOT NULL, slot INTEGER NOT NULL, text TEXT NOT NULL, hash INTEGER NOT NULL, model TEXT NOT NULL, embed_model TEXT, vec BLOB, PRIMARY KEY(node, slot));
CREATE TABLE IF NOT EXISTS embedding(node_id TEXT NOT NULL, block INTEGER NOT NULL, hash TEXT NOT NULL, model TEXT NOT NULL, dim INTEGER NOT NULL, vec BLOB NOT NULL, PRIMARY KEY(node_id, block));
-- 每张地图的镜头、最后到访、排序（map_state.rs，design/map.md 第 9、11 节）：权威表，不进操作日志与撤销。
CREATE TABLE IF NOT EXISTS map_state(map TEXT PRIMARY KEY, x REAL, y REAL, zoom REAL, at INTEGER, ord INTEGER);
";
