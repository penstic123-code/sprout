//! 命令 create：新建一张卡片（默认草稿），返回新卡的 id。
//! 导入（kb-import）也只经它建笔记卡：带上源文件的 id（或按文件时间生成的 ULID）、别名和原样的属性行。

use kb_domain::{frontmatter, prop, Change, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_or_given};

pub struct Create;

#[derive(Deserialize)]
struct Args {
    /// 可以空（新建的卡先不写标题，各处显示成灰的"无标题"，kb-theme untitled.rs）。
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default = "note_kind")]
    kind: String,
    #[serde(default)]
    status: Status,
    id: Option<String>,
    #[serde(default)]
    aliases: Vec<String>,
    /// frontmatter 的属性行原文（`名: 值`，续行缩进），按 frontmatter 的切法收成属性，一字不改。
    #[serde(default)]
    props: String,
}

fn note_kind() -> String {
    kb_domain::node::NOTE.into()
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
        obj(
            "新建一张卡片（默认草稿）。返回新卡的 id。",
            &[
                ("title", string("标题，可留空")),
                ("body", string("正文，可省略")),
                ("kind", string("类型，默认 note；只许字母数字下划线")),
                ("status", one_of("状态，默认 draft", &["draft", "confirmed"])),
                ("id", string("指定新卡的 id（26 位 ULID，库里还没有的），可省略")),
                ("aliases", array("别名，可省略", string("一个别名"))),
                ("props", string("属性，frontmatter 的写法（每行 名: 值），原样保存，可省略")),
            ],
            &[],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        if !is_word(&a.kind) {
            return Err("类型只能是字母数字下划线".into());
        }
        let props: kb_domain::Props = frontmatter::fields(&a.props).into_iter().map(|(k, raw)| (k.to_string(), raw)).collect();
        if let Some((k, _)) = props.iter().find(|(k, _)| !prop::key_ok(k)) {
            return Err(format!("不能用这个属性名：{k}"));
        }
        let id = new_or_given(cx.snap, a.id.as_deref())?;
        let node = Node { id, kind: a.kind, status: a.status, title: a.title, body: a.body, aliases: a.aliases };
        Ok(Plan::write(vec![Change::Note { before: None, after: Some(Note { node, relations: vec![], props }) }], json!({ "id": id })))
    }
}
