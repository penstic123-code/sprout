//! SQLite 表（plan.md 3.3）。component / stroke / session 等表等用到它们的阶段再加：新表只是一句 CREATE。
//! `node_index` / `edge_index` / `fts` 是从 Markdown 解析出来的，随时可以清空重建；其余不能。

pub const SQL: &str = "
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS instance(
    id TEXT PRIMARY KEY, node TEXT NOT NULL, region TEXT NOT NULL, parent TEXT,
    x REAL NOT NULL, y REAL NOT NULL, w REAL, h REAL, style TEXT);
CREATE TABLE IF NOT EXISTS region(
    id TEXT PRIMARY KEY, name TEXT NOT NULL,
    x0 REAL NOT NULL, y0 REAL NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL, style TEXT);
CREATE TABLE IF NOT EXISTS op_log(
    rev INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, actor TEXT NOT NULL, session TEXT, undoes TEXT,
    status TEXT NOT NULL, forward TEXT NOT NULL, inverse TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS node_index(id TEXT PRIMARY KEY, title TEXT NOT NULL, kind TEXT NOT NULL, status TEXT NOT NULL, path TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS edge_index(src TEXT NOT NULL, kind TEXT NOT NULL, ty TEXT NOT NULL, dst TEXT NOT NULL);
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(id UNINDEXED, title, body);
";
