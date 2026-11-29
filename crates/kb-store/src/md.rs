//! Markdown 文件和 `Note` 互转（design/data.md 3.2）。格式固定，写出再读入、再写出，字节不变。

use kb_domain::{Id, Node, Note, Relation, RelationKind, Status};

use crate::{md_props, md_relation};

/// merged / superseded 的指向单独一行，紧跟 status（design/data.md 3.2）；trashed 紧跟日期。
/// `unknown` 是读到的不认识的状态原文（见 `parse`），状态还是 draft 就原样写回：别的版本（paperdesk）写的状态不被改掉。
fn status_lines(s: Status, unknown: Option<&str>) -> String {
    match (s, unknown) {
        (Status::Draft, Some(raw)) => format!("status:{raw}
"),
        (Status::Trashed { at }, _) => format!("status: trashed
trashed_at: {}
", kb_domain::node::day_to_date(at)),
        (Status::Merged { into }, _) => format!("status: merged
merged_into: {into}
"),
        (Status::Superseded { by }, _) => format!("status: superseded
superseded_by: {by}
"),
        _ => format!("status: {}
", s.word()),
    }
}

pub fn render(note: &Note) -> String {
    render_with_extra_relations(note, &[])
}

/// 与 `render` 相同，但把 `extra` 中无法解析的原始关系行原样保留在 `relations:` 区块末尾，
/// 避免文件里存在坏格式或新版本关系行时在下次保存被悄悄删除。
pub fn render_with_extra_relations(note: &Note, extra: &[String]) -> String {
    let n = &note.node;
    let mut s = format!(
        "---\nid: {}\nkind: {}\n{}title: {}\n",
        n.id,
        n.kind,
        status_lines(n.status, kb_domain::prop::get(&note.props, "status")),
        serde_json::to_string(&n.title).expect("字符串必能转 JSON")
    );
    if !n.aliases.is_empty() {
        s += &format!("aliases: {}
", serde_json::to_string(&n.aliases).expect("字符串列表必能转 JSON"));
    }
    // 读不懂的状态原文放在属性里（保留键 status），上面已经写进 status 行，这里不再当属性写。
    s += &md_props::render(&note.props.iter().filter(|(k, _)| k != "status").cloned().collect());
    let mut head = String::new();
    for r in &note.relations {
        if let RelationKind::Semantic(t) = &r.kind {
            head += &md_relation::render(r, t);
        }
    }
    for raw in extra {
        head += raw;
        head.push('\n');
    }
    if !head.is_empty() {
        s += "relations:\n";
        s += &head;
    }
    let children: Vec<String> = note.relations.iter().filter(|r| r.kind == RelationKind::Contains).map(|r| r.to.to_string()).collect();
    if !children.is_empty() {
        s += &format!("children: [{}]\n", children.join(", "));
    }
    s + "---\n" + &n.body
}

/// 从已有 Markdown 文件的 `relations:` 区块提取无法被当前版本解析的原始行（坏格式或未来语法）。
pub fn unparsed_relations(text: &str) -> Vec<String> {
    let Ok((_, head, _)) = split(text) else { return Vec::new() };
    let mut out = Vec::new();
    for (k, raw) in kb_domain::frontmatter::fields(head) {
        if k != "relations" {
            continue;
        }
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let parsed = trimmed
                .strip_prefix("- { ")
                .filter(|v| v.starts_with("type: "))
                .and_then(|v| md_relation::parse(Id(0), v).ok());
            if parsed.is_none() {
                out.push(line.trim_end_matches('\r').to_string());
            }
        }
    }
    out
}

use kb_domain::frontmatter::{split, NO_HEAD};
const NO_ID: &str = "缺少 id";

/// 开头那行用的换行：补进去的 id 行跟着它，撤销时按同一个样子认回来。
fn newline(pre: &str) -> &'static str {
    if pre.ends_with("\r\n") { "\r\n" } else { "\n" }
}

/// `stem` 是文件名（无扩展名）：frontmatter 里没写 title 时，文件名就是标题（data.md）。
pub fn parse(text: &str, stem: &str) -> Result<Note, String> {
    let (_, head, body) = split(text)?;
    let (mut id, mut kind, mut status, mut title) = (None, "note".to_string(), Status::Draft, stem.to_string());
    let (mut unknown, mut trashed_at) = (None::<String>, None::<i32>);
    let (mut semantic, mut children, mut target, mut aliases) = (Vec::<&str>::new(), Vec::new(), None, Vec::<String>::new());
    let id_of = |s: &str| s.trim().parse::<Id>().map_err(|_| format!("坏 id：{s}"));
    // 字段由 kb_domain::frontmatter::fields 统一切好，这里只按名字分派；认的名字就是 RESERVED_KEYS 这一张表。
    let fields = kb_domain::frontmatter::fields(head);
    for (k, raw) in &fields {
        let v = raw.trim();
        match *k {
            "id" => id = Some(id_of(v)?),
            "kind" => kind = v.to_string(),
            "status" => {
                status = match v {
                    "confirmed" => Status::Confirmed,
                    "merged" => Status::Merged { into: Id(0) },
                    "superseded" => Status::Superseded { by: Id(0) },
                    "trashed" => Status::Trashed { at: 0 },
                    "draft" => Status::Draft,
                    // 不认识的状态按 draft 用，原文留着原样写回（render 的 status_lines）。
                    _ => {
                        unknown = Some(raw.to_string());
                        Status::Draft
                    }
                }
            }
            "merged_into" | "superseded_by" => target = Some(id_of(v)?),
            "trashed_at" => trashed_at = kb_domain::node::date_to_day(v),
            "title" if !v.is_empty() => title = serde_json::from_str(v).unwrap_or_else(|_| v.to_string()),
            "aliases" => aliases = kb_domain::frontmatter::aliases(raw),
            // 关系只在 relations: 下面认，属性续行里长得像的行不算。
            "relations" => semantic.extend(raw.lines().filter_map(|l| l.trim().strip_prefix("- { ").filter(|v| v.starts_with("type: ")))),
            "children" => {
                for c in v.trim_start_matches('[').trim_end_matches(']').split(',').filter(|c| !c.trim().is_empty()) {
                    children.push(id_of(c)?);
                }
            }
            _ => {}
        }
    }
    let id = id.ok_or(NO_ID)?;
    // 指向缺了的 merged / superseded 读不出目标，当作已确认，免得指向一个不存在的 id。
    status = match (status, target) {
        (Status::Merged { .. }, Some(into)) => Status::Merged { into },
        (Status::Superseded { .. }, Some(by)) => Status::Superseded { by },
        (Status::Merged { .. } | Status::Superseded { .. }, None) => Status::Confirmed,
        (Status::Trashed { .. }, _) => Status::Trashed { at: trashed_at.unwrap_or_default() },
        (s, _) => s,
    };
    let mut relations: Vec<Relation> = semantic
        .iter()
        .filter_map(|v| match md_relation::parse(id, v) {
            Ok(r) => Some(r),
            Err(e) => {
                eprintln!("跳过坏关系行（笔记 {id}）：{e}");
                None
            }
        })
        .collect();
    relations.extend(children.into_iter().map(|to| Relation::new(id, to, RelationKind::Contains)));
    let mut props = md_props::parse(head);
    props.extend(unknown.map(|raw| ("status".to_string(), raw)));
    Ok(Note { node: Node { id, kind, status, title, body: body.to_string(), aliases }, relations, props })
}

/// 外部新建的文件（没有 frontmatter，或有但没有 id）补上 id，别的一个字不动：
/// 没有 frontmatter 就在开头加一段最小的；有就在它末尾补一行 id。读不懂的（写到一半）返回 None。
pub fn adopt(text: &str, id: Id) -> Option<String> {
    match parse(text, "").err()?.as_str() {
        NO_HEAD => Some(format!("---\nid: {id}\nkind: note\nstatus: draft\n---\n{text}")),
        NO_ID => {
            let (pre, head, _) = split(text).ok()?;
            let at = pre.len() + head.len();
            Some(format!("{}{}id: {id}{}", &text[..at], newline(pre), &text[at..]))
        }
        _ => None,
    }
}

/// `adopt` 的逆：文件还是补过 id 的样子就还原成补之前的原文。
/// 软件自己写的文件总有 title 行，所以不会认错。
pub fn unadopt(text: &str, id: Id) -> Option<String> {
    let (pre, head, _) = split(text).ok()?;
    if head.lines().any(|l| l.starts_with("title: ")) {
        return None;
    }
    if let Some(orig) = text.strip_prefix(&format!("---\nid: {id}\nkind: note\nstatus: draft\n---\n")) {
        return Some(orig.to_string());
    }
    let h = head.strip_suffix(&format!("{}id: {id}", newline(pre)))?;
    Some(format!("{pre}{h}{}", &text[pre.len() + head.len()..]))
}

/// 把 frontmatter 里的 id 行换成 `id`，别的一个字不动：用户复制出来的同 id 笔记换成新 id（external.rs scan）。
pub fn reid(text: &str, id: Id) -> Option<String> {
    let (pre, head, _) = split(text).ok()?;
    let mut at = pre.len();
    for line in head.split_inclusive('\n') {
        if line.starts_with("id:") {
            let end = at + line.trim_end().len();
            return Some(format!("{}id: {id}{}", &text[..at], &text[end..]));
        }
        at += line.len();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unparsed_relations_survive_render_roundtrip() {
        let raw = format!(
            "---\nid: {}\nkind: note\nstatus: draft\ntitle: \"测试\"\nrelations:\n  - {{ type: supports, to: {} }}\n  - {{ type: broken, to: not_an_id }}\n  - {{ future_syntax: true }}\n---\n原文\n",
            Id(1),
            Id(2)
        );
        let mut note = parse(&raw, "测试").expect("主笔记应正常解析");
        assert_eq!(note.relations.len(), 1);
        let extra = unparsed_relations(&raw);
        assert_eq!(extra.len(), 2);
        note.node.body = "修改后\n".into();
        let saved = render_with_extra_relations(&note, &extra);
        assert!(saved.contains("  - { type: broken, to: not_an_id }\n"), "坏 id 关系行应原样保留");
        assert!(saved.contains("  - { future_syntax: true }\n"), "未知语法关系行应原样保留");
        let reparsed = parse(&saved, "测试").expect("写回后仍能正常解析");
        assert_eq!(reparsed.relations.len(), 1);
        assert_eq!(reparsed.node.body, "修改后\n");
    }
}
