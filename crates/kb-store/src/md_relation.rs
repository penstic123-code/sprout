//! frontmatter `relations` 里的一行（design/data.md 3.2）和 `Relation` 互转。
//! 已确认、没有来源的关系保持最短写法 `{ type: x, to: id }`，旧文件一个字不变；
//! 有状态或来源的按固定顺序接在后面，字符串用 JSON 引号（证据里可能有逗号、花括号）。

use kb_domain::{Actor, Id, Relation, RelationKind, RelationStatus, Source};

pub fn render(r: &Relation, t: &str) -> String {
    let mut s = format!("  - {{ type: {t}, to: {}", r.to);
    if r.status != RelationStatus::Confirmed || r.source.is_some() {
        s += &format!(", status: {}", r.status.word());
    }
    // 说明单独存在时不带 status：已确认的关系仍是最短写法加一项。
    if let Some(n) = &r.note {
        s += &format!(", note: {}", quote(n));
    }
    if let Some(src) = &r.source {
        let by = serde_json::to_value(src.by).expect("Actor 能转 JSON");
        s += &format!(", by: {}", by.as_str().expect("Actor 是字符串"));
        if let Some(m) = &src.model {
            s += &format!(", model: {}", quote(m));
        }
        s += &format!(", confidence: {}", src.confidence);
        // 空值不写：`version:  }` 读不回来；读时缺省就是空串。
        if !src.version.is_empty() {
            s += &format!(", version: {}", src.version);
        }
        if !src.evidence.is_empty() {
            s += &format!(", evidence: {}", quote(&src.evidence));
        }
    }
    s + " }\n"
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).expect("字符串必能转 JSON")
}

/// `inner` 是 `- { ` 之后、到行尾的部分。
pub fn parse(from: Id, inner: &str) -> Result<Relation, String> {
    let fields = fields(inner.trim_end().strip_suffix('}').ok_or("坏关系行")?.trim_end())?;
    let get = |k: &str| fields.iter().find(|(n, _)| *n == k).map(|(_, v)| v.as_str());
    let ty = get("type").ok_or("关系行缺 type")?.to_string();
    let to = get("to").ok_or("关系行缺 to")?.trim().parse::<Id>().map_err(|_| "关系行坏 id")?;
    let status = match get("status") {
        Some(w) => RelationStatus::from_word(w).unwrap_or_else(|| {
            eprintln!("跳过未知关系状态（降级为 confirmed）：{w}");
            RelationStatus::Confirmed
        }),
        None => RelationStatus::Confirmed,
    };
    let source = match get("by") {
        None => None,
        Some(by) => Some(Source {
            by: serde_json::from_value::<Actor>(serde_json::Value::String(by.into())).unwrap_or_else(|_| {
                eprintln!("未知关系来源 actor（降级为 ai）：{by}");
                Actor::Ai
            }),
            model: get("model").map(String::from),
            confidence: get("confidence").and_then(|c| c.parse().ok()).unwrap_or(0.0),
            evidence: get("evidence").unwrap_or_default().to_string(),
            version: get("version").unwrap_or_default().to_string(),
        }),
    };
    let note = get("note").map(String::from);
    Ok(Relation { from, to, kind: RelationKind::Semantic(ty), status, source, note })
}

/// `k: v, k: "v", ...` 拆成键值；带引号的值按 JSON 字符串读（里面的逗号不算分隔）。
fn fields(mut s: &str) -> Result<Vec<(&str, String)>, String> {
    let mut out = Vec::new();
    while !s.is_empty() {
        let (key, rest) = s.split_once(": ").ok_or("坏关系行")?;
        let (value, rest) = if rest.starts_with('"') {
            let mut it = serde_json::Deserializer::from_str(rest).into_iter::<String>();
            let v = it.next().ok_or("坏关系行")?.map_err(|_| "关系行引号没配对")?;
            (v, &rest[it.byte_offset()..])
        } else {
            let end = rest.find(", ").unwrap_or(rest.len());
            (rest[..end].to_string(), &rest[end..])
        };
        out.push((key.trim(), value));
        s = rest.strip_prefix(", ").unwrap_or(rest);
        if !rest.is_empty() && !rest.starts_with(", ") {
            return Err("坏关系行".into());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_往返() {
        let from = Id(1);
        let mut r = Relation::new(from, Id(2), RelationKind::Semantic("related".into()));
        r.note = Some("因为, {它} \"们\"".into());
        let line = render(&r, "related");
        assert!(!line.contains("status"));
        assert_eq!(parse(from, line.trim_end().strip_prefix("  - { ").unwrap()).unwrap(), r);
        let old = parse(from, &format!("type: x, to: {} }}", Id(3))).unwrap();
        assert_eq!(old.note, None);
    }

    #[test]
    fn 空_version_能读回() {
        let from = Id(1);
        let src = Source { by: Actor::Ai, model: None, confidence: 0.5, evidence: String::new(), version: String::new() };
        let r = Relation { from, to: Id(2), kind: RelationKind::Semantic("related".into()), status: RelationStatus::Suggested, source: Some(src), note: None };
        let line = render(&r, "related");
        let back = parse(from, line.trim_end().strip_prefix("  - { ").unwrap()).unwrap();
        assert_eq!(back, r);
    }

    #[test]
    fn unknown_status_and_actor_degrade_forward_compatibly() {
        let from = Id(1);
        let to = Id(2);
        let line = format!("type: supports, to: {to}, status: future_state, by: future_bot }}");
        let parsed = parse(from, &line).expect("未来状态和来源枚举不应阻塞笔记加载");
        assert_eq!(parsed.status, RelationStatus::Confirmed);
        assert_eq!(parsed.source.as_ref().map(|s| s.by), Some(Actor::Ai));
    }
}
