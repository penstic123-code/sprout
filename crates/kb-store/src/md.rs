//! Markdown 文件和 `Note` 互转（design/data.md 3.2）。格式固定，写出再读入、再写出，字节不变。

use kb_domain::{Id, Node, Note, Relation, RelationKind, Status};

use crate::{md_props, md_relation};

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
    s += &md_props::render(&note.props);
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

/// 切成开头（BOM、`---` 和它的换行）、frontmatter（不含两条 `---`）和正文。
/// 认 BOM 和 CRLF：Windows 上的编辑器常这样存，认不出就当成没有 frontmatter，同一个文件会被收编出第二个 id。
fn split(text: &str) -> Result<(&str, &str, &str), String> {
    let t = text.strip_prefix('\u{feff}').unwrap_or(text);
    let rest = t.strip_prefix("---\n").or_else(|| t.strip_prefix("---\r\n")).ok_or(NO_HEAD)?;
    let pre = &text[..text.len() - rest.len()];
    // 结束行是单独一行 `---`，后面是换行或文件结尾。
    let mut from = 0;
    while let Some(i) = rest[from..].find("\n---") {
        let at = from + i;
        let after = &rest[at + 4..];
        if let Some(body) = after.strip_prefix('\n').or_else(|| after.strip_prefix("\r\n")).or(after.is_empty().then_some("")) {
            let head = &rest[..at];
            return Ok((pre, head.strip_suffix('\r').unwrap_or(head), body));
        }
        from = at + 1;
    }
    Err("frontmatter 没有结束".into())
}

/// 开头那行用的换行：补进去的 id 行跟着它，撤销时按同一个样子认回来。
fn newline(pre: &str) -> &'static str {
    if pre.ends_with("\r\n") { "\r\n" } else { "\n" }
}

/// `stem` 是文件名（无扩展名）：frontmatter 里没写 title 时，文件名就是标题（data.md）。
pub fn parse(text: &str, stem: &str) -> Result<Note, String> {
    let (_, head, body) = split(text)?;
    let (mut id, mut kind, mut status, mut title) = (None, "note".to_string(), Status::Draft, stem.to_string());
    let (mut semantic, mut children, mut target, mut aliases) = (Vec::<&str>::new(), Vec::new(), None, Vec::<String>::new());
    let id_of = |s: &str| s.trim().parse::<Id>().map_err(|_| format!("坏 id：{s}"));
    // 字段由 md_props::fields 统一切好，这里只按名字分派；认的名字就是 RESERVED_KEYS 这一张表。
    let fields = md_props::fields(head);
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
                    _ => Status::Draft,
                }
            }
            "merged_into" | "superseded_by" => target = Some(id_of(v)?),
            "title" if !v.is_empty() => title = serde_json::from_str(v).unwrap_or_else(|_| v.to_string()),
            // `aliases:` 后面没有内联值时，续行里的 `- 甲` 是它的条目（Obsidian 的多行写法），别的续行不算。
            "aliases" if raw.lines().next().unwrap_or("").trim().is_empty() =>aliases = raw.lines().filter_map(|l| l.trim().strip_prefix("- ")).map(|a| a.trim().trim_matches(|c| c == '"' || c == '\'').to_string()).collect(),
            // 写出的是 JSON 数组；手写的 `[甲, 乙]` 也认（Obsidian 的写法）。
            "aliases" => aliases = serde_json::from_str(v).unwrap_or_else(|_| v.trim_matches(|c| c == '[' || c == ']').split(',').map(|a| a.trim().trim_matches('"').to_string()).filter(|a| !a.is_empty()).collect()),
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
        (s, _) => s,
    };
    let mut relations = semantic.iter().map(|v| md_relation::parse(id, v)).collect::<Result<Vec<_>, _>>()?;
    relations.extend(children.into_iter().map(|to| Relation::new(id, to, RelationKind::Contains)));
    Ok(Note { node: Node { id, kind, status, title, body: body.to_string(), aliases }, relations, props: md_props::parse(head) })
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
