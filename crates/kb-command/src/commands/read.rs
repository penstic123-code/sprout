//! 命令 read：读一张或几张卡的完整内容和关系（只读）；卡引用的附件带上取出的文字，可以按页读（design/inbox.md 5.6）。
//! 关系、反向链接、实例写成扁平的行（模型看到的是紧凑的表），长了只列前几条、说还有几条。

use kb_domain::{Id, Relation, RelationKind, RelationStatus};
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::{command::*, notes::node_id};

pub struct Read;

#[derive(Deserialize)]
struct Args {
    node: Option<String>,
    /// 一次读几张；和 `node` 二选一。
    #[serde(default)]
    nodes: Vec<String>,
    #[serde(default)]
    all_links: bool,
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
            "读卡的完整内容、属性、关系和实例；PDF、图片附件默认只带取出文字的开头（files），要正文就写 pages（或 file）分段读。要读几张就一次用 nodes。",
            &[
                ("node", id("卡片 id 或标题")),
                ("nodes", ids("一次读多张（代替 node），结果在 cards 里")),
                ("file", string("只读名字含这段的附件")),
                ("pages", string("只读这几页，如 3 或 3-5（从 0 数）；不写从头读")),
                ("all_links", boolean("关系、反向链接、实例列全（默认各只列前几条）")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let want = a.pages.as_deref().map(range).transpose()?;
        let one = |key: &String| node_id(cx.snap, key).and_then(|id| card(cx, id, &a, want));
        let out = match (&a.node, a.nodes.as_slice()) {
            (Some(key), []) => one(key)?,
            (None, keys @ [_, ..]) => json!({ "cards": keys.iter().map(one).collect::<Result<Vec<_>, _>>()? }),
            _ => return Err("node（一张）和 nodes（几张）写且只写一个".into()),
        };
        Ok(Plan::read(out))
    }
}

/// 关系的一行：`other` 是另一头（`key` = to / from）。confirmed 是常态，不写。
fn link(key: &str, other: Id, r: &Relation) -> Value {
    let kind = match &r.kind {
        RelationKind::Semantic(s) => s.as_str(),
        k => k.theme_key(),
    };
    let status = (r.status != RelationStatus::Confirmed).then(|| r.status.word());
    json!({ key: other, "type": kind, "status": status, "note": r.note })
}

fn card(cx: &Cx, id: Id, a: &Args, want: Option<(usize, usize)>) -> Result<Value, String> {
    let s = cx.snap;
    let relations: Vec<Value> = s.relations.iter().filter(|r| r.from == id).map(|r| link("to", r.to, r)).collect();
    let backlinks: Vec<Value> = s.relations.iter().filter(|r| r.to == id).map(|r| link("from", r.from, r)).collect();
    let instances: Vec<Value> = s
        .instances
        .iter()
        .filter(|i| i.node == id)
        .map(|i| json!({ "id": i.id, "region": i.region, "parent": i.parent, "pos": i.pos, "size": i.size, "style": i.style, "pad": i.pad }))
        .collect();
    let asked = a.file.is_some() || a.pages.is_some();
    let limit = if asked { cx.settings.import.read_chars } else { cx.settings.read.file_preview_chars };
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
                    text.push_str("\n\n");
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
    let mut out = json!({ "node": s.nodes[&id], "props": crate::props::of(s, id) });
    let max = if a.all_links { usize::MAX } else { cx.settings.read.max_links };
    let mut more = Map::new();
    for (name, mut list) in [("relations", relations), ("backlinks", backlinks), ("instances", instances)] {
        if list.len() > max {
            more.insert(name.into(), format!("另有 {} 条，all_links=true 列全", list.len() - max).into());
            list.truncate(max);
        }
        out[name] = list.into();
    }
    if !more.is_empty() {
        out["more"] = more.into();
    }
    if !files.is_empty() {
        out["files"] = files.into();
    }
    Ok(out)
}
