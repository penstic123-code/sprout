//! 聊天里够用的 Markdown：段落、列表（- * • 和 1.）、标题（当粗体段落）、**粗体**、`行内代码`。
//! 只是规则，不画东西；画在 widgets/chat_list.rs。手写而不引解析库：用到的语法就这几样。

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mark {
    Plain,
    Bold,
    Code,
    /// 标题自动链接：文字是某张卡的标题；u32 是调用方给的卡片序号（点了原样发回去）。
    Link(u32),
}

/// 调用方的链接规则：`find(文字)` 返回（起、止字节，卡片序号）；rev 变了说明规则变了（排版缓存要作废）。
/// kb-ui 不认识卡片，只负责把这些范围标出来、画成链接、点了发事件。
#[derive(Clone, Copy)]
pub struct Links<'a> {
    pub rev: u64,
    pub find: &'a dyn Fn(&str) -> Vec<(usize, usize, u32)>,
}

/// 把普通和粗体的段里命中的范围切出来标成 Link；代码段不动。
pub fn linkify(runs: Vec<(Mark, String)>, links: &Links) -> Vec<(Mark, String)> {
    let mut out = Vec::with_capacity(runs.len());
    for (mark, text) in runs {
        if matches!(mark, Mark::Code | Mark::Link(_)) {
            out.push((mark, text));
            continue;
        }
        let mut at = 0;
        for (a, b, card) in (links.find)(&text) {
            if a > at {
                out.push((mark, text[at..a].to_string()));
            }
            out.push((Mark::Link(card), text[a..b].to_string()));
            at = b;
        }
        if at < text.len() {
            out.push((mark, text[at..].to_string()));
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    /// 列表项的记号（"•"、"1."）；普通段落是 None。
    pub bullet: Option<String>,
    pub runs: Vec<(Mark, String)>,
}

/// 空行分段；列表项每项一段；同一段里相邻两行接起来（两边都是汉字时不加空格）。
pub fn parse(src: &str) -> Vec<Para> {
    let mut out: Vec<Para> = Vec::new();
    let mut open = false;
    for raw in src.lines() {
        let line = raw.trim();
        if line.is_empty() {
            open = false;
            continue;
        }
        let (bullet, rest, bold) = head(line);
        if bullet.is_some() || bold || !open {
            out.push(Para { bullet, runs: Vec::new() });
        } else if let Some(p) = out.last_mut() {
            let joint = p.runs.last().and_then(|r| r.1.chars().last()).is_some_and(|c| !kb_scene::measure::cjk(c)) || rest.chars().next().is_some_and(|c| !kb_scene::measure::cjk(c));
            if joint {
                push(&mut p.runs, Mark::Plain, " ");
            }
        }
        let p = out.last_mut().expect("刚放进去一段");
        inline(rest, if bold { Mark::Bold } else { Mark::Plain }, &mut p.runs);
        // 标题自成一段，后面的行另起。
        open = !bold;
    }
    out
}

/// 行首：列表记号或标题。返回（记号，去掉记号后的文字，是不是标题）。
fn head(line: &str) -> (Option<String>, &str, bool) {
    for m in ["- ", "* ", "• "] {
        if let Some(rest) = line.strip_prefix(m) {
            return (Some("•".into()), rest.trim_start(), false);
        }
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(". ") {
        return (Some(line[..digits + 1].to_string()), line[digits + 2..].trim_start(), false);
    }
    let hashes = line.chars().take_while(|c| *c == '#').count();
    if hashes > 0 && line[hashes..].starts_with(' ') {
        return (None, line[hashes..].trim_start(), true);
    }
    (None, line, false)
}

/// 行内：`代码` 优先（里面的 ** 不算），然后 **粗体**。没配对的记号原样留着。
fn inline(text: &str, base: Mark, runs: &mut Vec<(Mark, String)>) {
    let mut rest = text;
    while !rest.is_empty() {
        let code = rest.find('`').and_then(|a| rest[a + 1..].find('`').map(|b| (a, a + 1 + b)));
        let bold = rest.find("**").and_then(|a| rest[a + 2..].find("**").map(|b| (a, a + 2 + b)));
        match (code, bold) {
            (Some((a, b)), bo) if bo.is_none_or(|(c, _)| a < c) => {
                push(runs, base, &rest[..a]);
                push(runs, Mark::Code, &rest[a + 1..b]);
                rest = &rest[b + 1..];
            }
            (_, Some((a, b))) => {
                push(runs, base, &rest[..a]);
                push(runs, Mark::Bold, &rest[a + 2..b]);
                rest = &rest[b + 2..];
            }
            _ => {
                push(runs, base, rest);
                rest = "";
            }
        }
    }
}

fn push(runs: &mut Vec<(Mark, String)>, mark: Mark, text: &str) {
    if text.is_empty() {
        return;
    }
    match runs.last_mut() {
        Some((m, t)) if *m == mark => t.push_str(text),
        _ => runs.push((mark, text.to_string())),
    }
}

