//! 命令 keep：把聊天里选中的几轮问答各留成一张草稿卡（聊天选取模式的"做成白板""放进收集盒"，design/chat-ai.md）。
//! 每轮一张卡：标题取用户那句话的第一行，正文是问和答。放进收集盒 = 只建卡（没摆在任何白板上就在收集盒里，
//! design/inbox.md 第 1 节）；做成白板 = 在收集盒架子根新建一块 `kind: group` 框实例，把卡按网格作为子项放进去（design/map.md 第 9 节）。
//! 文字由调用方（界面）带来：界面的条目和库里的消息块不是一一对应，命令只管把文字变成卡。

use kb_domain::{board, shelf, Change, Id, Instance, Node, Note, Status};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct Keep;

#[derive(Deserialize)]
struct Turn {
    ask: String,
    #[serde(default)]
    answer: String,
}

#[derive(Deserialize)]
struct Args {
    turns: Vec<Turn>,
    to: Dest,
    name: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Dest {
    Board,
    Inbox,
}

/// 标题：第一行非空的字，最多 `max` 个字符。
fn title(ask: &str, max: usize) -> String {
    ask.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(max).collect()
}

/// 白板名重名就加序号（place 按名字认区域，重名会并进旧的）。
pub(super) fn free_name(cx: &Cx, base: &str) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|s| cx.snap.region_named(s).is_none()).expect("无穷序列")
}

impl Command for Keep {
    fn name(&self) -> &'static str {
        "keep"
    }

    fn schema(&self) -> Value {
        let turn = obj("一轮问答", &[("ask", string("用户的话")), ("answer", string("回答，可省略"))], &["ask"]);
        obj(
            "把几轮问答各留成一张草稿卡：to=inbox 只建卡（进收集盒）；to=board 再新建一块白板把卡摆进去。返回 cards，做成白板时还有 region。",
            &[("turns", array("要留下的几轮，从前到后", turn)), ("to", one_of("inbox：放进收集盒；board：做成白板", &["inbox", "board"])), ("name", string("白板名，只对 board 有用，默认取第一张卡的标题"))],
            &["turns", "to"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let k = &cx.settings.keep;
        let turns: Vec<&Turn> = a.turns.iter().filter(|t| !t.ask.trim().is_empty()).collect();
        if turns.is_empty() {
            return Err("没有可留的内容".into());
        }
        let notes: Vec<Node> = turns
            .iter()
            .map(|t| {
                let body = if t.answer.trim().is_empty() { t.ask.trim().to_string() } else { format!("{}\n\n{}", t.ask.trim(), t.answer.trim()) };
                Node { id: new_id(), kind: kb_domain::node::NOTE.into(), status: Status::Draft, title: title(&t.ask, k.title_chars), body, aliases: vec![] }
            })
            .collect();
        let ids: Vec<Id> = notes.iter().map(|n| n.id).collect();
        let mut out = json!({ "cards": ids });
        let mut changes = Vec::new();
        if let Dest::Board = a.to {
            let base = a.name.as_deref().map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| notes[0].title.clone(), str::to_string);
            if !cx.snap.regions.contains_key(&shelf::ID) {
                changes.push(Change::Region { before: None, after: Some(shelf::region()) });
            }
            let hub_id = new_id();
            let frame_id = new_id();
            let hub = Node { id: hub_id, kind: board::KIND.into(), status: Status::Draft, title: base, body: String::new(), aliases: vec![] };
            changes.push(Change::Note { before: None, after: Some(Note { node: hub, relations: vec![], props: Default::default() }) });
            changes.push(Change::Instance {
                before: None,
                after: Some(Instance { id: frame_id, node: hub_id, region: shelf::ID, parent: None, pos: [0.0, 0.0], size: None, style: None, pad: None, z: None }),
            });
            for (i, n) in notes.iter().enumerate() {
                let pos = [k.origin[0] + (i % k.columns) as f64 * k.step[0], k.origin[1] + (i / k.columns) as f64 * k.step[1]];
                changes.push(Change::Instance { before: None, after: Some(Instance { id: new_id(), node: n.id, region: shelf::ID, parent: Some(frame_id), pos, size: None, style: None, pad: None, z: None }) });
            }
            out["frame"] = json!(frame_id);
            out["region"] = json!(shelf::ID);
        }
        changes.splice(0..0, notes.into_iter().map(|node| Change::Note { before: None, after: Some(Note { node, relations: vec![], props: Default::default() }) }));
        Ok(Plan::write(changes, out))
    }
}

#[cfg(test)]
mod tests {
    use super::title;

    #[test]
    fn title_is_first_nonblank_line_capped() {
        assert_eq!(title("\n  你好\n再见", 40), "你好");
        assert_eq!(title("一二三四五", 3), "一二三");
    }
}
