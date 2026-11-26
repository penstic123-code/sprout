//! 别处的 Markdown 文件 → 一张卡的字段（design/inbox.md 5.3、5.4）：标题是文件名，frontmatter 照收。
//! 一条规则、不猜意思：`aliases` 收成别名；软件自己认的其它字段（`node::RESERVED_KEYS`）和用户的字段撞名时
//! 改名加前缀 `ob_` 当属性留着；源文件的 `id` 是 ULID 就交给调用方决定用不用，不是就也改成 `ob_id`。

use kb_domain::{frontmatter, node::RESERVED_KEYS, Id};

pub struct Source {
    pub body: String,
    pub aliases: Vec<String>,
    /// 属性行原文（`名:原文` 一行一个，续行照旧），交给 `create` 的 `props`。
    pub props: String,
    /// 源文件写的 ULID。
    pub id: Option<Id>,
}

/// 没有 frontmatter，或写坏了（没有结束行），整份就是正文。
pub fn read(text: &str) -> Source {
    let Ok((_, head, body)) = frontmatter::split(text) else {
        return Source { body: text.trim_start_matches('\u{feff}').to_string(), aliases: vec![], props: String::new(), id: None };
    };
    let (mut aliases, mut props, mut id) = (Vec::new(), String::new(), None);
    for (k, raw) in frontmatter::fields(head) {
        match k {
            "aliases" => aliases = frontmatter::aliases(&raw),
            "id" if raw.trim().parse::<Id>().is_ok() => id = raw.trim().parse().ok(),
            k if RESERVED_KEYS.contains(&k) => props += &format!("ob_{k}:{raw}\n"),
            k => props += &format!("{k}:{raw}\n"),
        }
    }
    Source { body: body.to_string(), aliases, props, id }
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn reserved_keys_get_prefix() {
        let s = read("---\nstatus: 进行中\ntags:\n  - 读书\naliases: [甲]\nid: 42\n---\n正文");
        assert_eq!(s.props, "ob_status: 进行中\ntags:\n  - 读书\nob_id: 42\n");
        assert_eq!(s.aliases, ["甲"]);
        assert_eq!((s.body.as_str(), s.id), ("正文", None));
        assert_eq!(read("没有头").body, "没有头");
    }
}
