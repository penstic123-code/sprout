//! 别处笔记里的链接 → 本库的写法（design/inbox.md 5.4）。分两步：`find` 先把每个链接解析到来源里的某个文件
//! （导入前就要知道哪些附件被引用了），`rewrite` 再按最终的名字改写。链接怎么认归 `kb_domain::markdown::refs`。
//!
//! - `[[名|别名]]`、`[[路径/名#小节]]` → `[[本库里的文件名…]]`，`#小节`、`|别名` 原样留着；
//! - `![[某篇]]` → `[[某篇]]`（不做内嵌）；`![[图.png]]` → 指向 `../files/` 的标准图片；`![[书.pdf]]`、`[[书.pdf]]` → PDF 链接；
//! - `[文字](某篇.md)` → `[[某篇|文字]]`；`![说明](附件/图.png)` → 指向 `../files/` 的图片；
//! - 网址、解析不了的原样留着（本库记成 pending）。

use std::ops::Range;

use kb_domain::{markdown, media};

use crate::tree::{Kind, Tree};

/// 一个解析到了的链接。
pub struct Link {
    pub src: Range<usize>,
    /// 来源里的第几个文件。
    pub target: usize,
    pub embed: bool,
    pub form: Form,
}

pub enum Form {
    /// 双链：目标后面的 `#小节|别名` 原文。
    Wiki { rest: String },
    /// 标准 Markdown 链接或图片：方括号里的文字。
    Plain { text: String },
}

/// 正文里每个能解析到来源文件的链接。`here` 是这篇笔记所在的文件夹（相对来源根）。
pub fn find(tree: &Tree, here: &str, body: &str) -> Vec<Link> {
    let mut out = Vec::new();
    for r in markdown::refs(body) {
        let seg = &body[r.src.clone()];
        let (target, form) = if r.wiki {
            // `[[` 和 `]]` 之间：目标到第一个 `#` 或 `|` 为止，后面的原样留下。
            let Some(inner) = seg.find("[[").and_then(|a| seg.rfind("]]").map(|b| &seg[a + 2..b])) else { continue };
            let cut = inner.find(['#', '|']).unwrap_or(inner.len());
            (inner[..cut].to_string(), Form::Wiki { rest: inner[cut..].to_string() })
        } else {
            if r.dest.contains(':') || r.dest.starts_with('#') {
                continue;
            }
            let text = seg.find('[').and_then(|a| seg.rfind("](").map(|b| seg[a + 1..b].to_string())).unwrap_or_default();
            let dest = media::unescape(&r.dest);
            (dest.split('#').next().unwrap_or("").to_string(), Form::Plain { text })
        };
        if let Some(t) = tree.resolve(here, &target) {
            out.push(Link { src: r.src, target: t, embed: r.embed, form });
        }
    }
    out
}

/// 按最终名字改写。`note(i)`：第 i 个文件是笔记时它在本库里的双链目标；`file(i)`：附件放进 files/ 后的名字（None = 放不进，原样留着）。
pub fn rewrite(tree: &Tree, body: &str, links: &[Link], note: impl Fn(usize) -> Option<String>, mut file: impl FnMut(usize) -> Option<String>) -> String {
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for l in links {
        let entry = &tree.entries[l.target];
        let new = match (entry.kind, &l.form) {
            (Kind::Markdown | Kind::Text, Form::Wiki { rest }) => note(l.target).map(|n| format!("[[{n}{rest}]]")),
            (Kind::Markdown | Kind::Text, Form::Plain { text }) => note(l.target).map(|n| if text.is_empty() || *text == n { format!("[[{n}]]") } else { format!("[[{n}|{text}]]") }),
            (Kind::Media(_), form) if l.embed => file(l.target).map(|f| media::line(&f, plain_text(form))),
            (_, form) => file(l.target).map(|f| {
                let text = Some(plain_text(form)).filter(|t| !t.is_empty()).unwrap_or(entry.stem());
                format!("[{}](<../{}/{f}>)", text.replace(['[', ']', '\n'], " ").trim(), media::FILES_DIR)
            }),
        };
        if let Some(new) = new {
            out.push_str(&body[at..l.src.start]);
            out.push_str(&new);
            at = l.src.end;
        }
    }
    out.push_str(&body[at..]);
    out
}

/// 标准链接的文字；双链没有（`|300` 这类是 Obsidian 的图片宽度，不当说明）。
fn plain_text(form: &Form) -> &str {
    match form {
        Form::Plain { text } => text,
        Form::Wiki { .. } => "",
    }
}

/// 去掉所有链接后的正文：判断"同一篇已经导入过"用（链接改写前后、本库和别处写法不同，比的是其余的字）。
pub fn without_links(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut at = 0;
    for r in markdown::refs(body) {
        out.push_str(&body[at..r.src.start]);
        at = r.src.end;
    }
    out.push_str(&body[at..]);
    out.trim().to_string()
}
