//! Markdown 文件和 `Note` 互转（design/data.md 3.2）。格式固定，写出再读入、再写出，字节不变。

use kb_domain::{Id, Node, Note, Relation, RelationKind, Status};

use crate::md_relation;

pub use crate::md_relation::legacy;

/// merged / superseded 的指向单独一行，紧跟 status（design/data.md 3.2）。
fn status_lines(s: Status) -> String {
    match s {
        Status::Merged { into } => format!("status: merged\nmerged_into: {into}\n"),
        Status::Superseded { by } => format!("status: superseded\nsuperseded_by: {by}\n"),
        _ => format!("status: {}\n", s.word()),
    }
}

pub fn render(note: &Note) -> String {
    let n = &note.node;
    let mut s = format!(
        "---\nid: {}\nkind: {}\n{}title: {}\n",
        n.id,
        n.kind,
        status_lines(n.status),
        serde_json::to_string(&n.title).expect("字符串必能转 JSON")
    );
    if !n.aliases.is_empty() {
        s += &format!("aliases: {}
", serde_json::to_string(&n.aliases).expect("字符串列表必能转 JSON"));
    }
    let mut head = String::new();
    for r in &note.relations {
        if let RelationKind::Semantic(t) = &r.kind {
            head += &md_relation::render(r, t);
        }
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

const NO_HEAD: &str = "缺少 frontmatter";
const NO_ID: &str = "缺少 id";

/// 切成 frontmatter（不含两条 `---`）和正文。
fn split(text: &str) -> Result<(&str, &str), String> {
    let rest = text.strip_prefix("---\n").ok_or(NO_HEAD)?;
    rest.split_once("\n---\n").or_else(|| rest.strip_suffix("\n---").map(|h| (h, ""))).ok_or_else(|| "frontmatter 没有结束".into())
}

/// `stem` 是文件名（无扩展名）：frontmatter 里没写 title 时，文件名就是标题（data.md）。
pub fn parse(text: &str, stem: &str) -> Result<Note, String> {
    let (head, body) = split(text)?;
    let (mut id, mut kind, mut status, mut title) = (None, "note".to_string(), Status::Draft, stem.to_string());
    let (mut semantic, mut children, mut target, mut aliases) = (Vec::new(), Vec::new(), None, Vec::<String>::new());
    let id_of = |s: &str| s.trim().parse::<Id>().map_err(|_| format!("坏 id：{s}"));
    // `aliases:` 后面没有内联值时，下面缩进的 `- 甲` 行是它的条目（Obsidian 的多行写法）；碰到别的行就结束。
    let mut listing = false;
    for line in head.lines() {
        if let Some(a) = line.trim().strip_prefix("- ").filter(|_| listing) {
            aliases.push(a.trim().trim_matches(|c| c == '"' || c == '\'').to_string());
            continue;
        }
        listing = false;
        if let Some(v) = line.strip_prefix("id: ") {
            id = Some(id_of(v)?);
        } else if let Some(v) = line.strip_prefix("kind: ") {
            kind = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("status: ") {
            status = match v.trim() {
                "confirmed" => Status::Confirmed,
                "merged" => Status::Merged { into: Id(0) },
                "superseded" => Status::Superseded { by: Id(0) },
                _ => Status::Draft,
            };
        } else if let Some(v) = line.strip_prefix("merged_into: ").or_else(|| line.strip_prefix("superseded_by: ")) {
            target = Some(id_of(v)?);
        } else if let Some(v) = line.strip_prefix("title: ") {
            title = serde_json::from_str(v).unwrap_or_else(|_| v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("aliases:") {
            // 写出的是 JSON 数组；手写的 `[甲, 乙]` 也认（Obsidian 的写法）。
            listing = v.trim().is_empty();
            aliases = serde_json::from_str(v.trim()).unwrap_or_else(|_| v.trim().trim_matches(|c| c == '[' || c == ']').split(',').map(|a| a.trim().trim_matches('"').to_string()).filter(|a| !a.is_empty()).collect());
        } else if let Some(v) = line.trim().strip_prefix("- { ").filter(|v| v.starts_with("type: ")) {
            semantic.push(v.to_string());
        } else if let Some(v) = line.strip_prefix("children: [") {
            for c in v.trim_end_matches(']').split(',').filter(|c| !c.trim().is_empty()) {
                children.push(id_of(c)?);
            }
        }
    }
    let id = id.ok_or(NO_ID)?;
    // 指向缺了的 merged / superseded 读不出目标，当作已确认，免得指向一个不存在的 id。
    status = match (status, target) {
        (Status::Merged { .. }, Some(into)) => Status::Merged { into },
        (Status::Superseded { .. }, Some(by)) => Status::Superseded { by },
        (Status::Merged { .. } | Status::Superseded { .. }, None) => Status::Confirmed,
        (s, _) => s,
    };
    let mut relations = semantic.iter().map(|v| md_relation::parse(id, v)).collect::<Result<Vec<_>, _>>()?;
    relations.extend(children.into_iter().map(|to| Relation::new(id, to, RelationKind::Contains)));
    Ok(Note { node: Node { id, kind, status, title, body: body.to_string(), aliases }, relations })
}

/// 外部新建的文件（没有 frontmatter，或有但没有 id）补上 id，别的一个字不动：
/// 没有 frontmatter 就在开头加一段最小的；有就在它末尾补一行 id。读不懂的（写到一半）返回 None。
pub fn adopt(text: &str, id: Id) -> Option<String> {
    match parse(text, "").err()?.as_str() {
        NO_HEAD => Some(format!("---\nid: {id}\nkind: note\nstatus: draft\n---\n{text}")),
        NO_ID => {
            let at = 4 + split(text).ok()?.0.len();
            Some(format!("{}\nid: {id}{}", &text[..at], &text[at..]))
        }
        _ => None,
    }
}

/// `adopt` 的逆：文件还是补过 id 的样子就还原成补之前的原文。
/// 软件自己写的文件总有 title 行，所以不会认错。
pub fn unadopt(text: &str, id: Id) -> Option<String> {
    let (head, _) = split(text).ok()?;
    if head.lines().any(|l| l.starts_with("title: ")) {
        return None;
    }
    if let Some(orig) = text.strip_prefix(&format!("---\nid: {id}\nkind: note\nstatus: draft\n---\n")) {
        return Some(orig.to_string());
    }
    let h = head.strip_suffix(&format!("\nid: {id}"))?;
    Some(format!("---\n{h}{}", &text[4 + head.len()..]))
}
