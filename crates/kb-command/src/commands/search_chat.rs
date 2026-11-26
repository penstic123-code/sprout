//! 命令 search_chat：搜对话（会话标题和消息里的文字）。
//! 会话和消息不进全文索引（量小、只在 SQLite 里），所以这里直接逐个会话扫：不分大小写、空白分词、每个词都要出现。
//! 个人库里的对话几百个、几万条消息，扫一遍是毫秒级；哪天慢了再给消息建 fts 表。

use kb_domain::Block;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::command::*;

pub struct SearchChat;

#[derive(Deserialize)]
struct Args {
    query: String,
    #[serde(default = "ten")]
    limit: usize,
}

fn ten() -> usize {
    10
}

/// 摘要：命中处前后各留这么多字。
const AROUND: usize = 30;

/// 每个词都在 text 里（text 已转小写）。
fn has_all(low: &str, words: &[String]) -> bool {
    words.iter().all(|w| low.contains(w.as_str()))
}

/// 以第一个词的命中处为中心截一段，折成一行。
fn snippet(text: &str, word: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let low: Vec<char> = text.to_lowercase().chars().collect();
    let w: Vec<char> = word.chars().collect();
    // 转小写改了字数（个别外文字母）就从头截。
    let at = if low.len() == chars.len() { low.windows(w.len().max(1)).position(|s| s == w.as_slice()).unwrap_or(0) } else { 0 };
    let (from, to) = (at.saturating_sub(AROUND), (at + w.len() + AROUND).min(chars.len()));
    chars[from..to].iter().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Command for SearchChat {
    fn name(&self) -> &'static str {
        "search_chat"
    }

    fn traits(&self) -> Traits {
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj("搜对话：会话标题和消息文字里含全部搜索词的会话，新的在前，每个会话一条（带命中处的摘要）。", &[("query", string("搜索词，空白分开")), ("limit", integer("最多返回几个会话，默认 10"))], &["query"])
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let words: Vec<String> = a.query.to_lowercase().split_whitespace().map(String::from).collect();
        if words.is_empty() {
            return Ok(Plan::read(json!({ "hits": [] })));
        }
        let mut sessions = cx.store.sessions().map_err(|e| e.to_string())?;
        sessions.reverse();
        let mut hits = Vec::new();
        for s in sessions {
            if hits.len() >= a.limit {
                break;
            }
            let texts: Vec<String> = cx
                .store
                .messages(s.id)
                .map_err(|e| e.to_string())?
                .iter()
                .flat_map(|m| &m.blocks)
                .filter_map(|b| if let Block::Text { text } = b { Some(text.clone()) } else { None })
                .collect();
            // 标题和全部文字合起来判"每个词都出现"，摘要优先取正文里的命中。
            let all = format!("{}\n{}", s.title, texts.join("\n")).to_lowercase();
            if !has_all(&all, &words) {
                continue;
            }
            let snip = texts.iter().find(|t| t.to_lowercase().contains(&words[0])).map_or_else(String::new, |t| snippet(t, &words[0]));
            hits.push(json!({ "session": s.id, "title": s.title, "snippet": snip }));
        }
        Ok(Plan::read(json!({ "hits": hits })))
    }
}

#[cfg(test)]
mod tests {
    use super::{has_all, snippet};

    #[test]
    fn all_words_needed_and_snippet_centres() {
        assert!(has_all("rust 与 go", &["rust".into(), "go".into()]));
        assert!(!has_all("rust", &["rust".into(), "go".into()]));
        assert_eq!(snippet("a b\nRust c", "rust"), "a b Rust c");
    }
}
