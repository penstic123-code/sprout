//! 聊天里的 Markdown：把块模型（kb_domain::markdown，经 kb_scene 转出）映射成聊天能排的段落。
//! 列表项一段带记号、标题当粗体段落、代码块每行一段等宽，行内只分普通、粗体、代码三种（斜体、链接按普通字排）。
//! 只是规则，不画东西；画在 widgets/chat_list.rs。

use kb_scene::markdown::{self as md, Kind};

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

pub fn parse(src: &str) -> Vec<Para> {
    let mut out = Vec::new();
    for b in md::parse(src) {
        match b.kind {
            Kind::Rule | Kind::Gap { .. } => {}
            Kind::Code { .. } => {
                for line in b.plain().lines().filter(|l| !l.trim().is_empty()) {
                    out.push(Para { bullet: None, runs: vec![(Mark::Code, line.to_string())] });
                }
            }
            kind => {
                let base = if matches!(kind, Kind::Heading(_)) { Mark::Bold } else { Mark::Plain };
                let mut runs = Vec::new();
                for r in &b.runs {
                    let mark = match r.mark {
                        md::Mark::Strong | md::Mark::StrongEmph => Mark::Bold,
                        md::Mark::Code | md::Mark::Math { .. } => Mark::Code,
                        _ => base,
                    };
                    push(&mut runs, mark, &r.text);
                }
                join_lines(&mut runs);
                let bullet = match kind {
                    Kind::Item { number, .. } => Some(number.map_or("•".to_string(), |n| format!("{n}."))),
                    _ => None,
                };
                if bullet.is_some() || !runs.is_empty() {
                    out.push(Para { bullet, runs });
                }
            }
        }
    }
    out
}

/// 段里的换行接成一行：两边都是汉字时直接接上，否则隔一个空格。
fn join_lines(runs: &mut [(Mark, String)]) {
    let cjk = kb_scene::measure::cjk;
    for i in 0..runs.len() {
        if !runs[i].1.contains('\n') {
            continue;
        }
        let before = i.checked_sub(1).and_then(|j| runs[j].1.chars().last());
        let after = runs.get(i + 1).and_then(|r| r.1.chars().next());
        let cs: Vec<char> = runs[i].1.chars().collect();
        let mut text = String::with_capacity(runs[i].1.len());
        for (k, &c) in cs.iter().enumerate() {
            if c != '\n' {
                text.push(c);
                continue;
            }
            let prev = if k > 0 { Some(cs[k - 1]) } else { before };
            let next = cs.get(k + 1).copied().or(after);
            if prev.is_some_and(|c| !cjk(c)) || next.is_some_and(|c| !cjk(c)) {
                text.push(' ');
            }
        }
        runs[i].1 = text;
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

