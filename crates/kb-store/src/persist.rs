//! 一条 Change 写进 SQLite（core.rs 第 3 步）：所有权威表的写入只在这一处。
//! 穷举每种对象的"有改后 = 写入、只有改前 = 删除、两边都空 = 拒收"，不留 `_`：
//! 新加一种 Change 时编译器会指到这里，不会悄悄漏写。读在各自的 *_state.rs。
//! 笔记不在这里：它们的唯一存放处是 Markdown 文件（第 4 步）。

use kb_domain::{Change, Id, Role};
use rusqlite::{params, Connection, Params};

use crate::err::{fail, Res};

pub fn persist(c: &Connection, ch: &Change) -> Res<()> {
    match ch {
        // 两边都空的改动没有身份（Change::key 会崩），也说不清要做什么：整个操作拒收。
        Change::Note { before: None, after: None }
        | Change::Instance { before: None, after: None }
        | Change::Region { before: None, after: None }
        | Change::Session { before: None, after: None }
        | Change::Message { before: None, after: None }
        | Change::Component { before: None, after: None }
        | Change::Stroke { before: None, after: None }
        | Change::Review { before: None, after: None }
        | Change::Bend { before: None, after: None } => Err(fail("改动的改前改后都是空的")),
        Change::Note { .. } => Ok(()),
        Change::Instance { after: Some(i), .. } => {
            let (w, h) = i.size.map_or((None, None), |s| (Some(s[0]), Some(s[1])));
            // 显式列名 + ON CONFLICT UPDATE：库被别的分支（如 paperdesk）多加了列时照常写得进，且不冲掉那些未知列的值。
            exec(
                c,
                "INSERT INTO instance(id,node,region,parent,x,y,w,h,style,pad,z) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                 ON CONFLICT(id) DO UPDATE SET node=excluded.node,region=excluded.region,parent=excluded.parent,x=excluded.x,y=excluded.y,w=excluded.w,h=excluded.h,style=excluded.style,pad=excluded.pad,z=excluded.z",
                params![i.id.to_string(), i.node.to_string(), i.region.to_string(), i.parent.map(|p| p.to_string()), i.pos[0], i.pos[1], w, h, i.style, i.pad, i.z],
            )
        }
        Change::Instance { before: Some(i), after: None } => del(c, "instance", i.id),
        Change::Region { after: Some(r), .. } => exec(
            c,
            "INSERT INTO region(id,name,x0,y0,x1,y1,style,page) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name,x0=excluded.x0,y0=excluded.y0,x1=excluded.x1,y1=excluded.y1,style=excluded.style,page=excluded.page",
            params![r.id.to_string(), r.name, r.bounds[0], r.bounds[1], r.bounds[2], r.bounds[3], r.style, r.page],
        ),
        Change::Region { before: Some(r), after: None } => del(c, "region", r.id),
        Change::Component { after: Some(x), .. } => exec(
            c,
            "INSERT INTO component(id,kind,region,json) VALUES(?1,?2,?3,?4)
             ON CONFLICT(id) DO UPDATE SET kind=excluded.kind,region=excluded.region,json=excluded.json",
            params![x.id.to_string(), x.kind, x.region.to_string(), json(x)],
        ),
        Change::Component { before: Some(x), after: None } => del(c, "component", x.id),
        Change::Stroke { after: Some(x), .. } => exec(
            c,
            "INSERT INTO stroke(id,region,json) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET region=excluded.region,json=excluded.json",
            params![x.id.to_string(), x.region.to_string(), json(x)],
        ),
        Change::Stroke { before: Some(x), after: None } => del(c, "stroke", x.id),
        Change::Session { after: Some(s), .. } => exec(
            c,
            "INSERT INTO session(id,title) VALUES(?1,?2)
             ON CONFLICT(id) DO UPDATE SET title=excluded.title",
            params![s.id.to_string(), s.title],
        ),
        Change::Session { before: Some(s), after: None } => del(c, "session", s.id),
        Change::Message { after: Some(m), .. } => {
            let id = m.id.to_string();
            exec(
                c,
                "INSERT INTO message(id,session,seq,role) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(id) DO UPDATE SET session=excluded.session,seq=excluded.seq,role=excluded.role",
                params![id, m.session.to_string(), m.seq as i64, role_word(m.role)],
            )?;
            exec(c, "DELETE FROM block WHERE message=?1", [&id])?;
            m.blocks.iter().enumerate().try_for_each(|(i, b)| exec(c, "INSERT INTO block(message,idx,json) VALUES(?1,?2,?3)", params![id, i as i64, json(b)]))
        }
        Change::Message { before: Some(m), after: None } => {
            exec(c, "DELETE FROM block WHERE message=?1", [m.id.to_string()])?;
            del(c, "message", m.id)
        }
        Change::Review { after: Some(r), .. } => exec(
            c,
            "INSERT INTO review(id,node,json) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET node=excluded.node,json=excluded.json",
            params![r.id.to_string(), r.node.to_string(), json(r)],
        ),
        Change::Review { before: Some(r), after: None } => del(c, "review", r.id),
        Change::Bend { after: Some(b), .. } => exec(
            c,
            "INSERT INTO bend(id,json) VALUES(?1,?2)
             ON CONFLICT(id) DO UPDATE SET json=excluded.json",
            params![b.id().to_string(), json(b)],
        ),
        Change::Bend { before: Some(b), after: None } => del(c, "bend", b.id()),
    }
}

fn exec(c: &Connection, sql: &str, p: impl Params) -> Res<()> {
    c.prepare_cached(sql).and_then(|mut s| s.execute(p)).map(|_| ()).map_err(fail)
}

/// 按 id 删一行；表名只来自上面的字面量。
fn del(c: &Connection, table: &str, id: Id) -> Res<()> {
    exec(c, &format!("DELETE FROM {table} WHERE id=?1"), [id.to_string()])
}

fn role_word(r: Role) -> &'static str {
    match r {
        Role::User => "user",
        Role::Assistant => "assistant",
    }
}

/// 自己的类型，序列化不会失败。
fn json<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_string(v).expect("自己的类型能序列化")
}
