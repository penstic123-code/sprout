//! 会话、消息、内容块在 SQLite 里的读写（chat-ai.md）。和笔记不同，它们只存在库里，没有 Markdown。

use kb_domain::{Block, Change, Id, Message, Role, Session};
use rusqlite::{params, Connection};

use crate::err::{fail, Res};

pub fn put(c: &Connection, ch: &Change) -> Res<()> {
    let run = || -> Res<()> {
        match ch {
            Change::Session { after: Some(s), .. } => {
                c.prepare_cached("INSERT OR REPLACE INTO session VALUES(?1,?2)").and_then(|mut q| q.execute(params![s.id.to_string(), s.title])).map_err(fail)?;
            }
            Change::Session { before: Some(s), after: None } => {
                c.prepare_cached("DELETE FROM session WHERE id=?1").and_then(|mut q| q.execute([s.id.to_string()])).map_err(fail)?;
            }
            Change::Message { after: Some(m), .. } => {
                let id = m.id.to_string();
                c.prepare_cached("INSERT OR REPLACE INTO message VALUES(?1,?2,?3,?4)")
                    .and_then(|mut q| q.execute(params![id, m.session.to_string(), m.seq as i64, role_word(m.role)]))
                    .map_err(fail)?;
                c.prepare_cached("DELETE FROM block WHERE message=?1").and_then(|mut q| q.execute([&id])).map_err(fail)?;
                for (i, b) in m.blocks.iter().enumerate() {
                    let json = serde_json::to_string(b).map_err(fail)?;
                    c.prepare_cached("INSERT INTO block VALUES(?1,?2,?3)").and_then(|mut q| q.execute(params![id, i as i64, json])).map_err(fail)?;
                }
            }
            Change::Message { before: Some(m), after: None } => {
                let id = m.id.to_string();
                c.prepare_cached("DELETE FROM block WHERE message=?1").and_then(|mut q| q.execute([&id])).map_err(fail)?;
                c.prepare_cached("DELETE FROM message WHERE id=?1").and_then(|mut q| q.execute([&id])).map_err(fail)?;
            }
            _ => {}
        }
        Ok(())
    };
    run()
}

fn role_word(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

fn id(s: String) -> rusqlite::Result<Id> {
    s.parse().map_err(|_| rusqlite::Error::InvalidQuery)
}

pub fn sessions(c: &Connection) -> Res<Vec<Session>> {
    // ULID 按时间递增，按 id 排就是从旧到新。
    let mut st = c.prepare("SELECT id,title FROM session ORDER BY id").map_err(fail)?;
    let rows = st.query_map([], |r| Ok(Session { id: id(r.get(0)?)?, title: r.get(1)? })).map_err(fail)?;
    rows.map(|r| r.map_err(fail)).collect()
}

pub fn messages(c: &Connection, session: Id) -> Res<Vec<Message>> {
    let mut st = c.prepare("SELECT id,seq,role FROM message WHERE session=?1 ORDER BY seq").map_err(fail)?;
    let heads: Vec<(String, i64, String)> = st
        .query_map([session.to_string()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
        .map_err(fail)?
        .collect::<Result<_, _>>()
        .map_err(fail)?;
    let mut blocks = c.prepare("SELECT json FROM block WHERE message=?1 ORDER BY idx").map_err(fail)?;
    heads
        .into_iter()
        .map(|(mid, seq, role)| {
            let json: Vec<String> = blocks.query_map([&mid], |r| r.get(0)).map_err(fail)?.collect::<Result<_, _>>().map_err(fail)?;
            Ok(Message {
                id: mid.parse().map_err(|_| fail("坏的消息 id"))?,
                session,
                seq: seq as u64,
                role: if role == "user" { Role::User } else { Role::Assistant },
                blocks: json.iter().map(|j| serde_json::from_str::<Block>(j).map_err(fail)).collect::<Res<_>>()?,
            })
        })
        .collect()
}
