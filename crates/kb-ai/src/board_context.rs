//! 白板概要随用户发话走（design/tokens.md 第 1 节）：用户每说一句，在这条消息最前面附一个隐藏块 `Block::Context`。
//! 为什么不放 system：system 每次请求重建，AI 调工具改了白板，下一次请求的前缀就变了——缓存全失效，
//! 这一轮已有的思考块也跟着失效（保留思考的规则，开了强制检查的账号会 400）。存进消息后原样重发，字节不变。
//! 第一次、换了白板、上次的完整概要已不在请求里时发完整的；其余只发变化，没变化就不附。
//! "模型已知的那份"从请求里最近一次完整概要起，把之后的变化依次叠上去得到，不另存。行的写法归 kb-command `summary.rs`。

use kb_command::summary_delta;

/// 完整概要的第一行。
const FULL: &str = "白板（完整）";
/// 只写变化时的第一行；之后每行 `+ ` 新增、`- ` 去掉。
const DELTA: &str = "白板变化";

/// 这次用户发话要附的概要文字；None = 和模型已知的一样，不附。
/// `sent`：这一轮请求里已经有的概要块文字，从旧到新；`now`：现在的概要行（第一行是哪块白板）。
pub fn context(sent: &[&str], now: &[String]) -> Option<String> {
    let full = || Some([FULL.to_string()].iter().chain(now).cloned().collect::<Vec<_>>().join("\n"));
    let Some(known) = known(sent) else { return full() };
    // 第一行写着是哪块白板：换了白板就重发完整的。
    if known.first() != now.first() {
        return full();
    }
    let delta = summary_delta(&known, now);
    if delta.is_empty() {
        return None;
    }
    // 变化比完整的一半还多，不如直接发完整的。
    if delta.len() * 2 > now.len() {
        return full();
    }
    Some([DELTA.to_string()].into_iter().chain(delta).collect::<Vec<_>>().join("\n"))
}

/// 模型已知的概要行：最近一次完整概要，叠上它之后的变化。请求里没有完整概要就是 None。
fn known(sent: &[&str]) -> Option<Vec<String>> {
    let at = sent.iter().rposition(|t| t.lines().next() == Some(FULL))?;
    let mut lines: Vec<String> = sent[at].lines().skip(1).map(String::from).collect();
    for t in &sent[at + 1..] {
        for l in t.lines().skip(1) {
            if let Some(line) = l.strip_prefix("+ ") {
                lines.push(line.into());
            } else if let Some(line) = l.strip_prefix("- ") {
                lines.retain(|k| k != line);
            }
        }
    }
    Some(lines)
}
