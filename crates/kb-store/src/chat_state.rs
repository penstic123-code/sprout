//! 从 SQLite 读会话、消息、内容块（chat-ai.md；写在 persist.rs）。和笔记不同，它们只存在库里，没有 Markdown。

use kb_domain::{Block, Id, Message, Role, Session};
use rusqlite::Connection;

use crate::err::{fail, Res};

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
    let mut out = Vec::with_capacity(heads.len());
    for (mid, seq, role) in heads {
        let Ok(id) = mid.parse() else {
            eprintln!("跳过坏的消息 id：{mid}");
            continue;
        };
        let json: Vec<String> = blocks.query_map([&mid], |r| r.get(0)).map_err(fail)?.collect::<Result<_, _>>().map_err(fail)?;
        let parsed: Vec<Block> = json
            .iter()
            .filter_map(|j| match serde_json::from_str::<Block>(j) {
                Ok(b) => Some(b),
                Err(e) => {
                    eprintln!("跳过无法反序列化的聊天内容块：{e}");
                    None
                }
            })
            .collect();
        out.push(Message {
            id,
            session,
            seq: seq as u64,
            role: if role == "user" { Role::User } else { Role::Assistant },
            blocks: parsed,
        });
    }
    Ok(out)
}
