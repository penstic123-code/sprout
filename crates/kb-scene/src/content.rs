//! 一个节点能拿出来的内容槽（design/visual.md 5.2a）：标题、副标题、正文、清单、图片、来源、公式、数量、角标。
//! 功能提供内容，皮肤决定排哪些。笔记只有标题和正文两段文字，其余的槽从正文的 Markdown 里认出来：
//!   `- [ ] 项` / `- [x] 项` → 清单；`$$ 式子 $$` → 公式；`![](图)` → 图片；`— 出处` → 来源；
//!   `*斜体一行*` → 副标题；标题以问号结尾 → 问号章；包含的子节点数 → 数量。

pub struct Content {
    pub title: String,
    pub sub: String,
    pub body: String,
    pub items: Vec<(String, bool)>,
    pub image: bool,
    pub source: String,
    pub formula: String,
    pub count: String,
    /// 角标字（问号章），空就是没有。
    pub mark: String,
}

impl Content {
    /// children：这个节点包含的子节点数，0 表示不显示数量。
    pub fn parse(title: &str, body: &str, children: usize) -> Self {
        let mut c = Content {
            title: title.to_string(),
            sub: String::new(),
            body: String::new(),
            items: Vec::new(),
            image: false,
            source: String::new(),
            formula: String::new(),
            count: if children > 0 { format!("{children} 张卡") } else { String::new() },
            mark: if title.ends_with('?') || title.ends_with('？') { "?".into() } else { String::new() },
        };
        let mut rest = Vec::new();
        for line in body.lines() {
            let t = line.trim();
            if let Some(item) = t.strip_prefix("- [ ] ") {
                c.items.push((item.to_string(), false));
            } else if let Some(item) = t.strip_prefix("- [x] ").or_else(|| t.strip_prefix("- [X] ")) {
                c.items.push((item.to_string(), true));
            } else if t.len() > 4 && t.starts_with("$$") && t.ends_with("$$") {
                c.formula = t[2..t.len() - 2].trim().to_string();
            } else if t.starts_with("![") {
                c.image = true;
            } else if let Some(src) = t.strip_prefix("— ").or_else(|| t.strip_prefix("-- ")) {
                c.source = src.to_string();
            } else if c.sub.is_empty() && rest.is_empty() && t.len() > 2 && t.starts_with('*') && t.ends_with('*') && !t.starts_with("**") {
                c.sub = t[1..t.len() - 1].to_string();
            } else {
                rest.push(line);
            }
        }
        c.body = rest.join("\n").trim().to_string();
        c
    }
}
