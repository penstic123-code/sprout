//! 聊天里新建卡当场建议（space.md 枢纽怎么来、organize.md 自动连接）：
//! 一轮说完后，给这一轮新建的每张卡取本地向量近邻，用 `suggest`（actor ai，走命令层和操作日志）写成建议关系。
//! 不调模型；向量没准备好时近邻为空，什么也不写，留给每日整理。
//! 每张卡的建议上限、被拒绝的边不再提，都由 `suggest` 自己把关；这里只挑候选：排除自己、已合并的、已有任何关系的。

use kb_command::{Ctx, Engine};
use kb_domain::{Id, Status};
use serde_json::json;

use crate::settings::AiSettings;

/// 关系类型：只知道"相近"，具体怎么相关留给每日整理的 AI 判断。
const KIND: &str = "related";
/// 写进关系的证据，标明来源是聊天里的当场建议。
const EVIDENCE: &str = "from: chat（新建时本地向量相近）";

/// 返回写入的操作 id，调用方并进这一轮的撤销组。
pub fn run(engine: &Engine, ctx: &Ctx, created: &[Id], s: &AiSettings) -> Vec<String> {
    let mut ops = Vec::new();
    if s.instant_suggest == 0 {
        return ops;
    }
    for &id in created {
        // 多取几张，留出被排除掉的余量。
        let near = engine.store().similar(id, s.instant_suggest * 3).unwrap_or_default();
        let mut made = 0;
        for (other, score) in near {
            if made == s.instant_suggest {
                break;
            }
            if score < s.instant_suggest_min || !candidate(&engine.store().snapshot(), id, other) {
                continue;
            }
            let args = json!({ "from": id, "to": other, "type": KIND, "confidence": score, "evidence": EVIDENCE });
            // 被拒绝、已达建议上限等都只是这条不写。
            if let Ok(v) = engine.exec("suggest", args, ctx) {
                ops.extend(v["op"].as_str().map(String::from));
                made += 1;
            }
        }
    }
    ops
}

fn candidate(snap: &kb_domain::Snapshot, id: Id, other: Id) -> bool {
    let live = snap.nodes.get(&other).is_some_and(|n| !matches!(n.status, Status::Merged { .. }));
    live && other != id && !snap.relations.iter().any(|r| (r.from == id && r.to == other) || (r.from == other && r.to == id))
}
