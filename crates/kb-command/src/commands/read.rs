//! 命令 read：读一张卡的完整内容和它的关系（只读）；卡引用的附件带上取出的文字，可以按页读（design/inbox.md 5.6）。

use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, notes::node_id};

pub struct Read;

#[derive(Deserialize)]
struct Args {
    node: String,
    /// 只读名字里含这段的附件（如 `书.pdf`）；不写读全部。
    file: Option<String>,
    /// 只读这几页：`3` 或 `3-5`（从 0 数，两头都含）；不写读从头开始。
    pages: Option<String>,
}

/// `3` → (3, 3)，`3-5` → (3, 5)。
fn range(s: &str) -> Result<(usize, usize), String> {
    let bad = || format!("pages 要写成 3 或 3-5：{s}");
    let (a, b) = s.split_once('-').unwrap_or((s, s));
    let (a, b): (usize, usize) = (a.trim().parse().map_err(|_| bad())?, b.trim().parse().map_err(|_| bad())?);
    (a <= b).then_some((a, b)).ok_or_else(bad)
}

impl Command for Read {
    fn name(&self) -> &'static str {
        "read"
    }

    fn traits(&self) -> Traits {
        // 附件文字在存储里，不在快照里：放进 batch 时看不到前面步骤的改动
        Traits { reads_store: true, ..Traits::default() }
    }

    fn schema(&self) -> Value {
        obj(
            "读一张卡的完整内容、属性和它的关系；卡里的 PDF、图片附件会带上取出的文字（files）。长附件用 pages 一段段读。",
            &[("node", id("卡片 id 或标题")), ("file", string("只读名字含这段的附件")), ("pages", string("只读这几页，如 3 或 3-5（从 0 数）；不写从头读"))],
            &["node"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let id = node_id(cx.snap, &a.node)?;
        let s = cx.snap;
        let out: Vec<_> = s.relations.iter().filter(|r| r.from == id).collect();
        let into: Vec<_> = s.relations.iter().filter(|r| r.to == id).collect();
        let instances: Vec<_> = s.instances.iter().filter(|i| i.node == id).collect();
        let want = a.pages.as_deref().map(range).transpose()?;
        let limit = cx.settings.import.read_chars;
        let files: Vec<Value> = cx
            .store
            .attachments(Some(id))
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|f| a.file.as_deref().is_none_or(|name| f.file.contains(name)))
            .map(|f| {
                let (from, last) = want.unwrap_or((0, usize::MAX));
                let (mut text, mut to) = (String::new(), from);
                for (i, p) in f.pages.iter().enumerate().skip(from).take_while(|(i, _)| *i <= last) {
                    if !text.is_empty() {
                        text.push_str("

");
                    }
                    text.push_str(p);
                    to = i;
                    if text.chars().count() >= limit {
                        break;
                    }
                }
                // 超出的截掉；to 是最后读到的一页，下一段从那里接着读
                let text: String = text.chars().take(limit).collect();
                json!({ "path": f.file, "pages": f.pages.len(), "from": from, "to": to, "text": text })
            })
            .collect();
        let mut out = json!({ "node": s.nodes[&id], "props": crate::props::of(s, id), "relations": out, "backlinks": into, "instances": instances });
        if !files.is_empty() {
            out["files"] = files.into();
        }
        Ok(Plan::read(out))
    }
}
