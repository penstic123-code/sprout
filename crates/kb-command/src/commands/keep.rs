//! 命令 keep：把聊天里选中的几轮问答（或单条 AI 回复）留成草稿卡，带可选来源会话 `chat_session`。
//! 放进收集盒（inbox）= 只建卡；做成白板（board）= 在收集盒架子根新建一块 `kind: group` 框实例，把卡按网格放进去；
//! 放到当前白板（here）= 按真实卡片尺寸直接摆到当前白板（1 张直接落空位，多张自动建子白板框并用网格排好）。

use kb_domain::{board, fold_all, shelf, Change, Id, Instance, Node, Note, Status};
use kb_layout::formation::{self, Item, Kind};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{command::*, ids::new_id};

pub struct Keep;

#[derive(Deserialize)]
struct Turn {
    #[serde(default)]
    ask: String,
    #[serde(default)]
    answer: String,
    title: Option<String>,
}

#[derive(Deserialize)]
struct Args {
    turns: Vec<Turn>,
    to: Dest,
    name: Option<String>,
    session: Option<String>,
    region: Option<String>,
    parent: Option<String>,
    pos: Option<[f64; 2]>,
    #[serde(default)]
    flashcard: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Dest {
    Board,
    Inbox,
    Here,
}

/// 标题：第一行非空的字，最多 `max` 个字符。
fn title(ask: &str, max: usize) -> String {
    ask.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(max).collect()
}

fn strip_md_title(l: &str) -> &str {
    let trimmed = l.trim();
    let after = trimmed.trim_start_matches(|c: char| matches!(c, '#' | '*' | '-') || c.is_whitespace());
    let had_star = trimmed[..trimmed.len() - after.len()].contains('*');
    let clean = if had_star && !after.trim_end_matches('*').contains('*') {
        after.trim_end_matches('*')
    } else {
        after
    };
    clean.trim()
}

/// 只有回答时的标题：剥掉第一行非空字开头的 Markdown `#` / `*` / `-` 符号，最多 `max` 个字符。
fn answer_title(answer: &str, max: usize) -> String {
    answer.lines().map(strip_md_title).find(|l| !l.is_empty()).unwrap_or("").chars().take(max).collect()
}

/// 白板名重名就加序号（place 按名字认区域，重名会并进旧的）。
pub(super) fn free_name(cx: &Cx, base: &str) -> String {
    (1..).map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") }).find(|s| matches!(kb_domain::board::find(cx.snap, s), Ok(None))).expect("无穷序列")
}

impl Command for Keep {
    fn name(&self) -> &'static str {
        "keep"
    }

    fn schema(&self) -> Value {
        let turn = obj("一轮问答或一条回答", &[("ask", string("用户的话，可省略")), ("answer", string("回答，可省略")), ("title", string("卡片标题，可省略"))], &[]);
        obj(
            "把几轮问答或回复各留成一张草稿卡：to=inbox 只建卡（进收集盒）；to=board 在收集盒新建白板框；to=here 直接量真实大小并摆到当前白板（单张直接落空位，多张自动建子白板框网格排好）。",
            &[
                ("turns", array("要留下的几轮，从前到后（每项 ask 或 answer 至少填一个）", turn)),
                ("to", one_of("inbox：放进收集盒；board：做成白板（收集盒）；here：摆到当前白板", &["inbox", "board", "here"])),
                ("name", string("白板或子白板框的名字，对 board 和多张卡的 here 有用，默认取第一张卡的标题")),
                ("session", id("来源对话会话 id（写入 frontmatter chat_session），可省略")),
                ("region", id("to=here 时目标白板（区域、子白板或地图的 id 或名字），不写放用户眼前那块")),
                ("parent", id("to=here 时放进哪个框（框的实例 id），不写放在根空间")),
                ("pos", pair("单条回答放到白板的指定位置，未指定则自动找空位")),
                ("flashcard", boolean("同时将保存的笔记标为闪卡")),
            ],
            &["turns", "to"],
        )
    }

    fn plan(&self, cx: &Cx, args: Value) -> Result<Plan, String> {
        let a: Args = parse_args(args)?;
        let k = &cx.settings.keep;
        let turns: Vec<&Turn> = a.turns.iter().filter(|t| !t.ask.trim().is_empty() || !t.answer.trim().is_empty()).collect();
        if turns.is_empty() {
            return Err("没有可留的内容".into());
        }
        if let Some(pos) = a.pos
            && (!matches!(a.to, Dest::Here) || turns.len() != 1 || !pos.iter().all(|v| v.is_finite()))
        {
            return Err("指定位置只适用于单张卡放到白板".into());
        }
        let session_prop: Option<(String, String)> = a.session.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(|s| ("chat_session".into(), format!(" {s}")));
        let notes: Vec<Note> = turns
            .iter()
            .map(|t| {
                let ask_trimmed = t.ask.trim();
                let ans_trimmed = t.answer.trim();
                let (card_title, body) = if ask_trimmed.is_empty() {
                    let derived = t
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map_or_else(|| answer_title(&t.answer, k.title_chars), |s| title(s, k.title_chars));
                    (derived, ans_trimmed.to_string())
                } else {
                    let derived = t
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map_or_else(|| title(&t.ask, k.title_chars), |s| title(s, k.title_chars));
                    let body = if ans_trimmed.is_empty() { ask_trimmed.to_string() } else { format!("{ask_trimmed}\n\n{ans_trimmed}") };
                    (derived, body)
                };
                let node = Node { id: new_id(), kind: kb_domain::node::NOTE.into(), status: Status::Draft, title: card_title, body, aliases: vec![] };
                let mut props: Vec<_> = session_prop.iter().cloned().collect();
                if a.flashcard {
                    props.push((kb_domain::deck::MARK.into(), kb_domain::deck::Mark::Card.raw()));
                }
                Note { node, relations: vec![], props }
            })
            .collect();
        let ids: Vec<Id> = notes.iter().map(|n| n.node.id).collect();
        let mut out = json!({ "cards": ids });
        let mut changes: Vec<Change> = notes.iter().cloned().map(|n| Change::Note { before: None, after: Some(n) }).collect();

        match a.to {
            Dest::Inbox => {}
            Dest::Board => {
                let base = a.name.as_deref().map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| notes[0].node.title.clone(), str::to_string);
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
                    changes.push(Change::Instance { before: None, after: Some(Instance { id: new_id(), node: n.node.id, region: shelf::ID, parent: Some(frame_id), pos, size: None, style: None, pad: None, z: None }) });
                }
                out["frame"] = json!(frame_id);
                out["region"] = json!(shelf::ID);
            }
            Dest::Here => {
                let (space, made) = crate::target::space(cx, a.region.as_deref(), a.parent.as_deref())?;
                if cx.snap.regions.get(&space.region()).is_some_and(|r| r.page.is_some()) {
                    return Err("页面上不放卡（用视图把卡显示在页面上）".into());
                }
                let mut base_snap = cx.snap.clone();
                made.iter().for_each(|c| base_snap.apply(c));
                let mut work = base_snap.clone();
                changes.iter().for_each(|c| work.apply(c));
                changes.extend(made);

                if notes.len() == 1 {
                    let inst_id = new_id();
                    let dummy = Instance { id: inst_id, node: notes[0].node.id, region: space.region(), parent: space.parent(), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                    let pos = a.pos.unwrap_or_else(|| {
                        let card_size = cx.geo().ruler(&work).card(&dummy);
                        let got = crate::spot::room_in(&base_snap, cx.geo(), space.region(), space.parent(), crate::target::near(cx, space), card_size, &cx.busy());
                        changes.extend(crate::spot::moved(cx.snap, &got.moves));
                        got.pos
                    });
                    changes.push(Change::Instance { before: None, after: Some(Instance { pos, ..dummy }) });
                    out["instances"] = json!([inst_id]);
                    out["region"] = json!(space.region());
                } else {
                    let base_title = a.name.as_deref().map(str::trim).filter(|s| !s.is_empty()).map_or_else(|| notes[0].node.title.clone(), str::to_string);
                    let hub_id = new_id();
                    let frame_id = new_id();
                    let ruler = cx.geo().ruler(&work);
                    let inst_ids: Vec<Id> = (0..notes.len()).map(|_| new_id()).collect();
                    let items: Vec<Item> = notes
                        .iter()
                        .zip(&inst_ids)
                        .map(|(n, &inst_id)| {
                            let dummy = Instance { id: inst_id, node: n.node.id, region: space.region(), parent: Some(frame_id), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                            Item { id: inst_id, size: ruler.card(&dummy), parent: None }
                        })
                        .collect();
                    let pad = cx.geo().pad;
                    let laid = formation::run(Kind::Grid { cols: Some(k.columns.max(1)) }, &items, [pad, pad]);
                    let hub = Node { id: hub_id, kind: board::KIND.into(), status: Status::Draft, title: base_title, body: String::new(), aliases: vec![] };
                    let frame_inst = Instance { id: frame_id, node: hub_id, region: space.region(), parent: space.parent(), pos: [0.0, 0.0], size: None, style: None, pad: None, z: None };
                    work.apply(&Change::Note { before: None, after: Some(Note { node: hub.clone(), relations: vec![], props: Default::default() }) });
                    work.apply(&Change::Instance { before: None, after: Some(frame_inst.clone()) });
                    for (n, &(inst_id, pos)) in notes.iter().zip(&laid.positions) {
                        work.apply(&Change::Instance {
                            before: None,
                            after: Some(Instance { id: inst_id, node: n.node.id, region: space.region(), parent: Some(frame_id), pos, size: None, style: None, pad: None, z: None }),
                        });
                    }
                    let frame_size = cx.geo().spaces(&work).size(frame_id);
                    let got = crate::spot::room_in(&base_snap, cx.geo(), space.region(), space.parent(), crate::target::near(cx, space), frame_size, &cx.busy());
                    changes.extend(crate::spot::moved(cx.snap, &got.moves));
                    changes.push(Change::Note { before: None, after: Some(Note { node: hub, relations: vec![], props: Default::default() }) });
                    changes.push(Change::Instance { before: None, after: Some(Instance { pos: got.pos, ..frame_inst }) });
                    for (n, &(inst_id, pos)) in notes.iter().zip(&laid.positions) {
                        changes.push(Change::Instance {
                            before: None,
                            after: Some(Instance { id: inst_id, node: n.node.id, region: space.region(), parent: Some(frame_id), pos, size: None, style: None, pad: None, z: None }),
                        });
                    }
                    out["frame"] = json!(frame_id);
                    out["region"] = json!(space.region());
                }
            }
        }
        Ok(Plan::write(fold_all(changes), out))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{board, prop, Actor, Id, Store};
    use serde_json::json;

    use super::title;
    use crate::{commands::tests::MemStore, Ctx, Engine, Settings};

    #[test]
    fn title_is_first_nonblank_line_capped() {
        assert_eq!(title("\n  你好\n再见", 40), "你好");
        assert_eq!(title("一二三四五", 3), "一二三");
    }

    #[test]
    fn keep_to_here_single_reply_with_session_and_multi_turn_frame_and_undo() {
        let store = Arc::new(MemStore::default());
        let e = Engine::new(store.clone(), Settings::load(None).unwrap());
        let ctx = Ctx::new(Actor::User);

        // 1. 单条 AI 回复（ask 为空），从 Markdown 标题剥掉 # 提取标题，写入 chat_session，直接落到当前白板空位。
        let single = e
            .exec(
                "keep",
                json!({
                    "turns": [{ "answer": "\n### **关键结论**\n这里是详细解释内容。" }],
                    "to": "here",
                    "session": "sess_abc"
                }),
                &ctx,
            )
            .unwrap();
        let card_id: Id = single["cards"][0].as_str().unwrap().parse().unwrap();
        let inst_id: Id = single["instances"][0].as_str().unwrap().parse().unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.nodes[&card_id].title, "关键结论");
        assert_eq!(snap.nodes[&card_id].body, "### **关键结论**\n这里是详细解释内容。");
        assert_eq!(prop::get(snap.props.get(&card_id).unwrap(), "chat_session"), Some(" sess_abc"));
        assert!(snap.instance(inst_id).is_some());
        assert_eq!(snap.instance(inst_id).unwrap().parent, None);

        // 撤销后卡片与实例全部移除。
        let op1 = single["op"].as_str().unwrap();
        e.exec("undo", json!({ "ops": [op1] }), &ctx).unwrap();
        assert!(store.snapshot().nodes.is_empty());
        assert!(store.snapshot().instances.is_empty());

        // 2. 多轮问答 to=here：在当前白板新建子白板框，按网格排布子卡，并加 Contains 关系。
        let multi = e
            .exec(
                "keep",
                json!({
                    "turns": [
                        { "ask": "问题一", "answer": "回答一" },
                        { "ask": "问题二", "answer": "回答二" },
                        { "answer": "## 第三点\n内容", "title": "自定义标题" }
                    ],
                    "to": "here",
                    "name": "聊天摘记",
                    "session": "sess_xyz"
                }),
                &ctx,
            )
            .unwrap();
        let frame_id: Id = multi["frame"].as_str().unwrap().parse().unwrap();
        let s2 = store.snapshot();
        let frame = s2.instance(frame_id).unwrap();
        assert_eq!(s2.nodes[&frame.node].kind, board::KIND);
        assert_eq!(s2.nodes[&frame.node].title, "聊天摘记");
        let kids: Vec<_> = s2.instances.iter().filter(|i| i.parent == Some(frame_id)).collect();
        assert_eq!(kids.len(), 3);
        let card3: Id = multi["cards"][2].as_str().unwrap().parse().unwrap();
        assert_eq!(s2.nodes[&card3].title, "自定义标题");
        assert_eq!(prop::get(s2.props.get(&card3).unwrap(), "chat_session"), Some(" sess_xyz"));
    }
}
