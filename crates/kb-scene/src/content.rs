//! 一个节点能拿出来的内容槽（design/visual.md 5.2a）：标题、副标题、正文、清单、图片、来源、公式、数量。
//! 功能提供内容，皮肤决定排哪些。笔记只有标题和正文两段文字，其余的槽从正文的 Markdown 里认出来：
//!   `- [ ] 项` / `- [x] 项` → 清单；`$$ 式子 $$` → 公式；`![](图)` → 图片；`— 出处` → 来源；
//!   `*斜体一行*` → 副标题；包含的子节点数 → 数量。
//! 也从普通文字里认（不加新语法）：标题或正文写着日期 → 底部元信息行的小日期。

use std::sync::Arc;

pub struct Content {
    pub title: String,
    pub sub: String,
    pub body: String,
    pub items: Vec<(String, bool)>,
    /// 有图片行（有就排图片槽）。
    pub image: bool,
    /// 图片在知识库里的相对路径（kb_domain::image::path）；网址这类不在库里的是 None，只留图位。
    pub image_src: Option<Arc<str>>,
    pub source: String,
    pub formula: String,
    pub count: String,
    /// 写着的第一个日期，排成"月.日"（底部元信息行的小日期）；空就是没有。
    pub date: String,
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
            image_src: None,
            source: String::new(),
            formula: String::new(),
            count: if children > 0 { format!("{children} 张卡") } else { String::new() },
            date: date(title).or_else(|| date(body)).unwrap_or_default(),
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
            } else if let Some(target) = kb_domain::image::target(t) {
                c.image = true;
                c.image_src = kb_domain::image::path(target).map(Arc::from);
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

/// 文字里第一个日期 → "月.日"。认 2026-11-24、2026/11/24、2026.11.24、11月24日 四种写法；月日不合理的不算。
fn date(text: &str) -> Option<String> {
    let cs: Vec<char> = text.chars().collect();
    let num = |i: usize| -> (u32, usize) {
        let mut j = i;
        while j < cs.len() && cs[j].is_ascii_digit() && j - i < 4 {
            j += 1;
        }
        (cs[i..j].iter().collect::<String>().parse().unwrap_or(0), j - i)
    };
    let ok = |m: u32, d: u32| (1..=12).contains(&m) && (1..=31).contains(&d);
    let mut i = 0;
    while i < cs.len() {
        // 数字串只从开头认，不从中间截。
        if !cs[i].is_ascii_digit() || (i > 0 && cs[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let (a, la) = num(i);
        let sep = cs.get(i + la).copied();
        if la == 4 && matches!(sep, Some('-' | '/' | '.')) && cs.get(i + la + 1).is_some_and(|c| c.is_ascii_digit()) {
            let (m, lm) = num(i + la + 1);
            if lm <= 2 && cs.get(i + la + 1 + lm) == sep.as_ref() && cs.get(i + la + 2 + lm).is_some_and(|c| c.is_ascii_digit()) {
                let (d, ld) = num(i + la + 2 + lm);
                if ld <= 2 && ok(m, d) {
                    return Some(format!("{m}.{d}"));
                }
            }
        }
        if la <= 2 && sep == Some('月') && cs.get(i + la + 1).is_some_and(|c| c.is_ascii_digit()) {
            let (d, ld) = num(i + la + 1);
            if ld <= 2 && matches!(cs.get(i + la + 1 + ld), Some('日' | '号')) && ok(a, d) {
                return Some(format!("{a}.{d}"));
            }
        }
        i += la;
    }
    None
}
