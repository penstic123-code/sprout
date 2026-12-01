//! 别的 AI 的对话导出 → 一段段对话（design/inbox.md 5.3）：按内容认格式，不看文件名。
//! - ChatGPT 数据导出的 conversations.json：每段对话是一棵 `mapping` 树（改写、重答都是分叉），从 `current_node` 往上走到根，就是用户最后看到的那一支；
//! - Claude.ai 数据导出的 conversations.json：每段对话的 `chat_messages` 本来就是一条线。
//! 只收用户和助手说的字（系统提示、工具调用、隐藏的消息不收）；同一个人接连几条并成一轮，所以轮次一问一答交替。
//! 认不出（不是这两种之一）是 None，调用方决定跳过还是报错。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kb_domain::excerpt::turn_head;
use serde_json::Value;

/// 说话人怎么写：用户一律是"我"，助手写它的名字（这几个字会写进笔记正文，是内容不是界面）。
const ME: &str = "我";

pub struct Conversation {
    pub title: String,
    /// 对话开始的时间：卡的 id 按它生成，"时间"视图里排在当初聊的那天。
    pub at: Option<SystemTime>,
    /// （说话人，这一轮的字）。
    pub turns: Vec<(String, String)>,
}

impl Conversation {
    /// 卡的正文：一轮一个 `## 序号 · 说话人` 标题（kb_domain::excerpt::turn_head），下面是原话。
    pub fn body(&self) -> String {
        let mut out = String::new();
        for (i, (who, text)) in self.turns.iter().enumerate() {
            out += &format!("## {}\n\n{}\n\n", turn_head(i as u32 + 1, who), text.trim());
        }
        out
    }
}

/// 整份文件认成几段对话；不是认得的导出是 None。没有一句话的对话不收。
pub fn read(text: &str) -> Option<Vec<Conversation>> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let items = v.as_array().filter(|a| !a.is_empty())?;
    let one: fn(&Value) -> Option<Conversation> = if items.iter().all(|c| c.get("mapping").is_some_and(Value::is_object)) {
        chatgpt
    } else if items.iter().all(|c| c.get("chat_messages").is_some_and(Value::is_array)) {
        claude
    } else {
        return None;
    };
    Some(items.iter().filter_map(one).filter(|c| !c.turns.is_empty()).collect())
}

/// 接上一句：同一个人接连说就并进上一轮。
fn push(turns: &mut Vec<(String, String)>, who: &str, text: String) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    match turns.last_mut() {
        Some((w, t)) if w == who => *t = format!("{t}\n\n{text}"),
        _ => turns.push((who.to_string(), text)),
    }
}

/// 没有标题就用第一句话的开头。
fn title(given: Option<&str>, turns: &[(String, String)]) -> String {
    let given = given.map(str::trim).filter(|t| !t.is_empty());
    let first = || turns.first().and_then(|(_, t)| t.lines().next()).map(|l| l.chars().take(30).collect::<String>());
    given.map(String::from).or_else(first).unwrap_or_default()
}

fn chatgpt(c: &Value) -> Option<Conversation> {
    let map = c["mapping"].as_object()?;
    // 当前这一支：从 current_node 顺着 parent 走到根，再倒过来。
    let mut chain = Vec::new();
    let mut at = c["current_node"].as_str();
    while let Some(id) = at {
        let Some(node) = map.get(id) else { break };
        chain.push(node);
        at = node["parent"].as_str();
    }
    let mut turns = Vec::new();
    for node in chain.into_iter().rev() {
        let m = &node["message"];
        let who = match m["author"]["role"].as_str() {
            Some("user") => ME,
            Some("assistant") => "ChatGPT",
            _ => continue,
        };
        if m["metadata"]["is_visually_hidden_from_conversation"].as_bool() == Some(true) {
            continue;
        }
        // 只收字：text 和带图的 multimodal_text 的 parts 里的字符串；代码执行、思考过程等别的 content_type 不收。
        if !matches!(m["content"]["content_type"].as_str(), Some("text" | "multimodal_text")) {
            continue;
        }
        let parts: Vec<&str> = m["content"]["parts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        push(&mut turns, who, parts.join("\n"));
    }
    let at = c["create_time"].as_f64().and_then(|s| Duration::try_from_secs_f64(s).ok()).and_then(|d| UNIX_EPOCH.checked_add(d));
    Some(Conversation { title: title(c["title"].as_str(), &turns), at, turns })
}

fn claude(c: &Value) -> Option<Conversation> {
    let mut turns = Vec::new();
    for m in c["chat_messages"].as_array()? {
        let who = match m["sender"].as_str() {
            Some("human") => ME,
            Some("assistant") => "Claude",
            _ => continue,
        };
        // 新导出的字在 content 的 text 块里（工具调用等别的块不收），旧导出只有 text。
        let blocks: Vec<&str> = m["content"].as_array().into_iter().flatten().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
        let text = if blocks.is_empty() { m["text"].as_str().unwrap_or_default().to_string() } else { blocks.join("\n\n") };
        push(&mut turns, who, text);
    }
    let at = c["created_at"].as_str().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(SystemTime::from);
    Some(Conversation { title: title(c["name"].as_str(), &turns), at, turns })
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn chatgpt_follows_current_branch() {
        // 第一问答了两次（a1 被重答成 a2），当前那一支是 a2。
        let doc = r#"[{"title":"","create_time":1700000000.5,"current_node":"a2","mapping":{
            "root":{"id":"root","message":null,"parent":null,"children":["u1"]},
            "u1":{"message":{"author":{"role":"user"},"content":{"content_type":"text","parts":["种什么花好？"]}},"parent":"root"},
            "a1":{"message":{"author":{"role":"assistant"},"content":{"content_type":"text","parts":["旧答案"]}},"parent":"u1"},
            "a2":{"message":{"author":{"role":"assistant"},"content":{"content_type":"text","parts":["向日葵。"]}},"parent":"u1"}}}]"#;
        let c = &read(doc).unwrap()[0];
        assert_eq!(c.title, "种什么花好？");
        assert_eq!(c.body(), "## 1 · 我\n\n种什么花好？\n\n## 2 · ChatGPT\n\n向日葵。\n\n");
        assert!(read(r#"[{"foo":1}]"#).is_none() && read("不是 JSON").is_none());
    }
}
