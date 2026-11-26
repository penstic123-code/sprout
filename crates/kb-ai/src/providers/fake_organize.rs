//! 整理用的假模型：没有密钥、测试时跑整理会话。不靠固定脚本，而是看这一步的开场白和走到哪：
//! 第一步（连接）：没有工具结果 -> list 草稿；拿到列表 -> 全部转正，前两张之间提议一条 related；做完 -> 一句摘要。
//! 第二步（材料以 organize_agenda::HEAD 开头）：标成"很像"的卡片对 -> merge（留旧卡）；每个主题 -> propose_topic；
//! 做完 -> 一句摘要。

use std::{collections::HashMap, sync::atomic::AtomicBool};

use kb_domain::{Block, Role};
use serde_json::json;

use crate::{
    organize_agenda::HEAD,
    organize_concepts, organize_hidden,
    provider::{ModelError, ModelEvent, ModelProvider, Stop, TurnRequest},
    providers::{call, fake::estimate, text},
};

pub struct FakeOrganize;

/// 材料和工具结果是 kb-command `model_text` 排出的文字：对象数组写成表（` | ` 分隔），id 是短编号 `#n`。
/// 读 `key:` 下面缩进的那张表，每行是 列名 -> 值。
fn rows(text: &str, key: &str) -> Vec<HashMap<String, String>> {
    let mut lines = text.lines().skip_while(|l| *l != format!("{key}:")).skip(1).take_while(|l| l.starts_with("  "));
    let cols: Vec<String> = lines.next().map(|h| h.trim().split(" | ").map(String::from).collect()).unwrap_or_default();
    lines.map(|l| cols.iter().cloned().zip(l.trim().split(" | ").map(String::from)).collect()).collect()
}

/// 一个主题提议的材料（`topics:` 下的一项）。
struct Topic {
    topic: Option<String>,
    hub: Option<String>,
    split_of: Option<String>,
    members: Vec<String>,
}

fn topics(agenda: &str) -> Vec<Topic> {
    let body: Vec<&str> = agenda.lines().skip_while(|l| *l != "topics:").skip(1).collect();
    let mut items: Vec<Vec<&str>> = Vec::new();
    for l in body {
        if l.starts_with("  - ") {
            items.push(vec![&l[4..]]);
        } else if let Some(item) = items.last_mut() {
            item.push(l.trim());
        }
    }
    let field = |item: &[&str], key: &str| item.iter().find_map(|l| l.trim().strip_prefix(&format!("{key}: ")).map(String::from));
    items
        .iter()
        .map(|it| {
            let hub = it.iter().position(|l| l.trim() == "hub:").and_then(|i| field(&it[i + 1..], "id"));
            // 成员表：`members:` 之后第一行是列名，接着每行第一格是 `#n`；表后面是别的键（`split_of:` 等），不以 `#` 开头。
            let members = it.iter().position(|l| l.trim() == "members:").map(|i| it[i + 2..].iter().take_while(|l| l.starts_with('#')).filter_map(|l| l.split(" | ").next().map(String::from)).collect()).unwrap_or_default();
            Topic { topic: field(it, "topic"), hub, split_of: field(it, "split_of"), members }
        })
        .collect()
}

/// 第二步：照材料做判断。
fn judge(agenda: &str) -> Vec<ModelEvent> {
    let pairs = rows(agenda, "pairs").into_iter().filter(|p| p["likely_duplicate"] == "true");
    let merges = pairs.enumerate().map(|(i, p)| call(&format!("m{i}"), "merge", json!({ "keep": p["old"], "drop": p["new"] })));
    let topics = topics(agenda).into_iter().enumerate().map(|(i, t)| {
        let mut args = match (&t.topic, &t.hub) {
            (Some(id), _) => json!({ "topic": id, "summary": "成员有变化。", "members": t.members }),
            (None, Some(hub)) => json!({ "topic": hub, "members": t.members }),
            (None, None) => json!({ "title": format!("主题 {}", i + 1), "summary": "这几张卡互相引用。", "members": t.members }),
        };
        // 拆分出来的新块带上原主题（没有就不写，空值过不了参数检查）。
        if let (Some(from), None) = (&t.split_of, &t.topic) {
            args["split_of"] = json!(from);
        }
        call(&format!("t{i}"), "propose_topic", args)
    });
    merges.chain(topics).collect()
}

impl ModelProvider for FakeOrganize {
    fn name(&self) -> &str {
        "fake-organize"
    }

    fn stream(&self, req: &TurnRequest, _cancel: &AtomicBool, emit: &mut dyn FnMut(ModelEvent)) -> Result<Stop, ModelError> {
        // 只看这一步（最后一句开场白之后）的工具结果："整理"会话天天续写，历史里还有前几天的和上一步的。
        let at = req.history.iter().rposition(|(role, bs)| *role == Role::User && !bs.iter().any(|b| matches!(b, Block::ToolResult { .. })));
        let opener: String = at.map(|i| &req.history[i].1).into_iter().flatten().filter_map(|b| if let Block::Text { text } = b { Some(text.as_str()) } else { None }).collect();
        // 写概念：每张卡回两条由标题定的概念（序号后的第一行是标题），测试里能认出写进了表。
        if let Some(cards) = opener.strip_prefix(organize_concepts::HEAD) {
            let reply: String = cards.split("

#").skip(1).filter_map(|c| c.split_once(' ')).map(|(n, rest)| format!("#{n} | 要点：{0} | 道理一：{0} | 道理二：{0}
", rest.lines().next().unwrap_or(""))).collect();
            emit(text(&reply));
            emit(ModelEvent::Usage(estimate(req, reply.len())));
            return Ok(Stop::EndTurn);
        }
        // 判断联系：每一对（`#序号` 行）都留，理由固定。
        if let Some(pairs) = opener.strip_prefix(organize_hidden::HEAD) {
            let reply: String = pairs.lines().filter(|l| l.starts_with('#')).map(|l| format!("{l} | 留 | 0.8 | 都是越积越多的道理
")).collect();
            emit(text(&reply));
            emit(ModelEvent::Usage(estimate(req, reply.len())));
            return Ok(Stop::EndTurn);
        }
        let kickoff = at.map_or(0, |i| i + 1);
        let results: Vec<&str> = req.history[kickoff..].iter().flat_map(|(_, bs)| bs).filter_map(|b| if let Block::ToolResult { output, .. } = b { Some(output.as_str()) } else { None }).collect();
        let events = match (opener.strip_prefix(HEAD), results.first()) {
            (Some(agenda), None) => judge(agenda),
            (None, None) => vec![call("o0", "list", json!({ "status": "draft" }))],
            (None, Some(first)) if results.len() == 1 => {
                // `list` 按新建顺序给，提议哪两张每次都一样。
                let ids: Vec<String> = rows(first, "nodes").into_iter().map(|n| n["id"].clone()).collect();
                let mut ev: Vec<ModelEvent> = ids.iter().enumerate().map(|(i, id)| call(&format!("o{}", i + 1), "patch", json!({ "node": id, "status": "confirmed" }))).collect();
                if let [a, b, ..] = ids.as_slice() {
                    ev.push(call("os", "suggest", json!({ "from": a, "to": b, "type": "related", "confidence": 0.6, "evidence": "两张卡写的是同一件事" })));
                }
                ev
            }
            _ => vec![],
        };
        // 和 Fake 一样发一个粗估的用量，离线时整理两步的用量表也有数可看。
        let (events, stop) = if events.is_empty() {
            (vec![text(if opener.starts_with(HEAD) { "去重和主题看完了，大改动等你确认。" } else { "草稿已转正，相近的卡提议了关系。" })], Stop::EndTurn)
        } else {
            (events, Stop::ToolUse)
        };
        let output = events.iter().map(|e| format!("{e:?}").len()).sum::<usize>();
        events.into_iter().for_each(&mut *emit);
        emit(ModelEvent::Usage(estimate(req, output)));
        Ok(stop)
    }
}
