//! 一个节点能拿出来的内容槽（design/visual.md 5.2a）：标题、副标题、正文、清单、图片、来源、公式、数量、角标。
//! 功能提供内容，皮肤决定排哪些。笔记只有标题和正文两段文字，其余的槽从正文的 Markdown 里认出来：
//!   `- [ ] 项` / `- [x] 项` → 清单；`$$ 式子 $$` → 公式；`![](图)` → 图片；`— 出处` → 来源；
//!   `*斜体一行*` → 副标题；标题以问号结尾 → 问号章；包含的子节点数 → 数量。
//! 手账件也从普通文字里认（不加新语法）：正文里有网址或 `[字](链接)` → 别一枚回形针；标题或正文写着日期 → 盖一枚日期章。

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
    /// 带着链接（别回形针）。
    pub link: bool,
    /// 写着的第一个日期，排成"月·日"（日期章上的字）；空就是没有。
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
            source: String::new(),
            formula: String::new(),
            count: if children > 0 { format!("{children} 张卡") } else { String::new() },
            mark: if title.ends_with('?') || title.ends_with('？') { "?".into() } else { String::new() },
            link: has_link(body),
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

/// 正文里有没有链接：网址或 `[字](链接)`。图片 `![…](…)` 不算（行中间的也不算），先抠掉再找。
fn has_link(body: &str) -> bool {
    let mut rest = String::with_capacity(body.len());
    let mut s = body;
    while let Some(i) = s.find("![") {
        rest.push_str(&s[..i]);
        // 跳过这张图到它的 ")" 之后；不成对就当普通字留着。
        match s[i..].find("](").and_then(|j| s[i + j..].find(')').map(|e| i + j + e + 1)) {
            Some(end) => s = &s[end..],
            None => {
                rest.push_str(&s[i..]);
                s = "";
            }
        }
    }
    rest.push_str(s);
    rest.contains("http://") || rest.contains("https://") || rest.contains("](")
}

/// 文字里第一个日期 → "月·日"。认 2026-11-24、2026/11/24、2026.11.24、11月24日 四种写法；月日不合理的不算。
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
                    return Some(format!("{m}·{d}"));
                }
            }
        }
        if la <= 2 && sep == Some('月') && cs.get(i + la + 1).is_some_and(|c| c.is_ascii_digit()) {
            let (d, ld) = num(i + la + 1);
            if ld <= 2 && matches!(cs.get(i + la + 1 + ld), Some('日' | '号')) && ok(a, d) {
                return Some(format!("{a}·{d}"));
            }
        }
        i += la;
    }
    None
}
