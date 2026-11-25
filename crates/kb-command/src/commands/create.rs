//! 命令 create：新建一张卡片（默认草稿），返回新卡的 id。

use kb_domain::{Change, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct Create;

#[derive(Deserialize)]
struct Args {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default = "note")]
    kind: String,
    #[serde(default)]
    status: Status,
}

fn note() -> String {
    "note".into()
}

/// 类型名写进 frontmatter 的一行里，只许这些字符。
pub fn is_word(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

impl Command for Create {
    fn name(&self) -> &'static str {
        "create"
    }

    fn schema(&self) -> Value {
        obj("新建一张卡片（默认草稿）。返回新卡的 id。", &[("title", string("标题")), ("body", string("正文，可省略")), ("kind", string("类型，默认 note；只许字母数字下划线")), ("status", one_of("状态，默认 draft", &["draft", "confirmed"]))], &["title"])
    }

    fn plan(&self, _cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if a.title.trim().is_empty() || !is_word(&a.kind) {
            return Err("标题不能为空，类型只能是字母数字下划线".into());
        }
        let id = new_id();
        let node = Node { id, kind: a.kind, status: a.status, title: a.title, body: a.body, aliases: vec![] };
        Ok(Plan::write(vec![Change::Note { before: None, after: Some(Note { node, relations: vec![], props: vec![] }) }], json!({ "id": id })))
    }
}
