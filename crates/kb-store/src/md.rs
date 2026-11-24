//! Markdown 文件和 `Note` 互转（plan.md 3.2）。格式固定，写出再读入、再写出，字节不变。

use kb_domain::{Id, Node, Note, Relation, RelationKind, Status};

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Draft => "draft",
        Status::Confirmed => "confirmed",
    }
}

pub fn render(note: &Note) -> String {
    let n = &note.node;
    let mut s = format!(
        "---\nid: {}\nkind: {}\nstatus: {}\ntitle: {}\n",
        n.id,
        n.kind,
        status_word(n.status),
        serde_json::to_string(&n.title).expect("字符串必能转 JSON")
    );
    let semantic = note.relations.iter().filter_map(|r| match &r.kind {
        RelationKind::Semantic(t) => Some((t, r.to)),
        _ => None,
    });
    let mut head = String::new();
    for (t, to) in semantic {
        head += &format!("  - {{ type: {t}, to: {to} }}\n");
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

pub fn parse(text: &str) -> Result<Note, String> {
    let rest = text.strip_prefix("---\n").ok_or("缺少 frontmatter")?;
    let (head, body) = rest.split_once("\n---\n").or_else(|| rest.strip_suffix("\n---").map(|h| (h, ""))).ok_or("frontmatter 没有结束")?;
    let (mut id, mut kind, mut status, mut title) = (None, "note".to_string(), Status::Draft, String::new());
    let (mut semantic, mut children) = (Vec::new(), Vec::new());
    let id_of = |s: &str| s.trim().parse::<Id>().map_err(|_| format!("坏 id：{s}"));
    for line in head.lines() {
        if let Some(v) = line.strip_prefix("id: ") {
            id = Some(id_of(v)?);
        } else if let Some(v) = line.strip_prefix("kind: ") {
            kind = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("status: ") {
            status = if v.trim() == "confirmed" { Status::Confirmed } else { Status::Draft };
        } else if let Some(v) = line.strip_prefix("title: ") {
            title = serde_json::from_str(v).unwrap_or_else(|_| v.trim().to_string());
        } else if let Some(v) = line.trim().strip_prefix("- { type: ") {
            let (t, to) = v.trim_end_matches('}').split_once(", to: ").ok_or("坏关系行")?;
            semantic.push((t.to_string(), id_of(to)?));
        } else if let Some(v) = line.strip_prefix("children: [") {
            for c in v.trim_end_matches(']').split(',').filter(|c| !c.trim().is_empty()) {
                children.push(id_of(c)?);
            }
        }
    }
    let id = id.ok_or("缺少 id")?;
    let relations = semantic
        .into_iter()
        .map(|(t, to)| Relation { from: id, to, kind: RelationKind::Semantic(t) })
        .chain(children.into_iter().map(|to| Relation { from: id, to, kind: RelationKind::Contains }))
        .collect();
    Ok(Note { node: Node { id, kind, status, title, body: body.to_string() }, relations })
}
