//! 复习页的数据：只从命令的回答里读（`review_queue`、`card`、`review`，design/recall.md「命令」），回答的字段名只在这个文件里出现。
//! 卡里的图（Obsidian 嵌入、Markdown 图片）在这里从字里摘出来、解析成知识库里的路径，画的那边只管摆。

use kb_domain::Id;
use serde_json::{Value, json};

/// 题型（`card` 命令的 type）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 问答：想一想，揭开对照。
    Qa,
    /// 作答：写下答案再对照，自评。
    Write,
    /// 选择：可以多个对；判完自动评分。
    Choice,
    /// 填空：一段里的空一起挖；判完自动评分。
    Cloze,
}

/// 队列里的一张卡：先只有问题，揭开要的东西（`Face`）随后取。
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub node: Id,
    /// 卡键（`review` 认它；整篇一张卡是空串）。
    pub card: String,
    pub kind: Kind,
    pub question: String,
}

/// 一段卡上的字：去掉图之后的字、图（知识库里的相对路径）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rich {
    pub text: String,
    pub images: Vec<String>,
}

/// 一张卡的全部（`card` 的回答）。
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    pub kind: Kind,
    pub question: Rich,
    pub answer: Rich,
    /// 选项：字、对不对（顺序按卡固定打乱过，见 `shuffle`）。
    pub options: Vec<(String, bool)>,
    /// 填空的空（按出现顺序）。
    pub blanks: Vec<String>,
}

impl Face {
    pub fn explanation(&self) -> bool {
        self.kind == Kind::Choice && (!self.answer.text.is_empty() || !self.answer.images.is_empty())
    }
}

/// 一键制卡的默认题目只有书名和页码。原文能唯一定位时，用前后文提问。
/// 只生成显示用的题面，不改用户笔记、题型、卡键和评分。手写题目和已编辑过的正文直接沿用。
pub fn excerpt_face(snap: &kb_domain::Snapshot, node: Id, face: &Face) -> Option<Face> {
    use kb_domain::{RelationKind, excerpt};
    if face.kind != Kind::Qa || !face.question.images.is_empty() || !face.answer.images.is_empty() { return None; }
    let at = excerpt::Excerpt::of(snap.props.get(&node)?)?;
    if at.turn.is_some() || at.quote.is_empty() || (at.page.is_none() && at.cfi.is_none()) { return None; }
    let note = snap.nodes.get(&node)?;
    if note.status.retired() || face.question.text != note.title || face.answer.text != note.body.trim() { return None; }
    let rel = RelationKind::Semantic(excerpt::RELATION.into());
    let source = snap.relations.iter().find(|r| r.live() && r.from == node && r.kind == rel)?;
    let book = snap.nodes.get(&source.to)?;
    let generated = at.page.map_or_else(|| book.title.clone(), |p| format!("{} p.{p}", book.title));
    if book.status.retired() || note.title != generated { return None; }
    let selected = face.answer.text.lines().map(|l| l.strip_prefix("> ")).collect::<Option<Vec<_>>>()?.join("\n");
    let prompt = excerpt_prompt(&at.quote, &selected)?;
    let plain = |text| Rich { text, images: vec![] };
    Some(Face { kind: Kind::Qa, question: plain(prompt), answer: plain(selected), options: vec![], blanks: vec![] })
}

fn excerpt_prompt(context: &str, selected: &str) -> Option<String> {
    if !selected.chars().any(char::is_alphanumeric) { return None; }
    let (left, right) = context.split_once(selected)?;
    // 重复短语、上下文不足或只有标点时，保留原题。
    if left.len() != context.rfind(selected)? || left.chars().chain(right.chars()).filter(|c| c.is_alphanumeric()).count() < 4 { return None; }
    let prompt = format!("{left}____{right}");
    Some(prompt.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod excerpt_tests {
    use super::*;
    use kb_domain::{Node, Relation, RelationKind, Snapshot, Status, excerpt};

    #[test]
    fn only_unique_context_hides_a_selection() {
        assert_eq!(excerpt_prompt("正因为有税收，才能维持公共服务。", "税收").as_deref(), Some("正因为有____，才能维持公共服务。"));
        assert_eq!(excerpt_prompt("A long road\nleads home.", "long road").as_deref(), Some("A ____ leads home."));
        assert_eq!(excerpt_prompt("一处重复，另一处重复。", "重复"), None);
        assert_eq!(excerpt_prompt("这行文字没有被选中", "别的"), None);
        assert_eq!(excerpt_prompt("「稳定度」", "稳定度"), None);
        assert_eq!(excerpt_prompt("这里有几个词", ""), None);
    }

    #[test]
    fn only_default_excerpt_questions_get_a_contextual_prompt() {
        let (book, note) = (Id(1), Id(2));
        for pdf in [true, false] {
            let mut snap = Snapshot::default();
            let title = if pdf { "读书 p.3" } else { "读书" };
            let mut face = Face { kind: Kind::Qa, question: rich(title), answer: rich("> 主动回忆"), options: vec![], blanks: vec![] };
            for (id, title, body) in [(book, "读书", ""), (note, title, "> 主动回忆\n")] {
                snap.nodes.insert(id, Node { id, title: title.into(), body: body.into(), aliases: vec![], status: Status::Confirmed, kind: "note".into() });
            }
            let location = excerpt::Excerpt { page: pdf.then_some(3), cfi: (!pdf).then(|| "epubcfi(/1)".into()), turn: None, rects: vec![], quote: "阅读时，主动回忆有助于理解。".into(), at: String::new(), color: None };
            snap.props.insert(note, vec![(excerpt::KEY.into(), location.raw())]);
            snap.relations.push(Relation::new(note, book, RelationKind::Semantic(excerpt::RELATION.into())));
            let shown = excerpt_face(&snap, note, &face).unwrap();
            assert_eq!(shown.question.text, "阅读时，____有助于理解。");
            assert_eq!(shown.answer.text, "主动回忆");
            assert_eq!(snap.nodes[&note].title, title);
            assert_eq!(face.answer.text, "> 主动回忆");
            face.kind = Kind::Cloze;
            assert!(excerpt_face(&snap, note, &face).is_none());
            face.kind = Kind::Qa;
            face.question = rich("我自己的问题");
            snap.nodes.get_mut(&note).unwrap().title = face.question.text.clone();
            assert!(excerpt_face(&snap, note, &face).is_none());
        }
    }
}

/// `review_queue` 的回答：到期的在前、新卡在后（命令已排好）。
pub fn queue(v: &Value) -> Vec<Ask> {
    ["due", "new"].iter().flat_map(|k| v[k].as_array().into_iter().flatten()).filter_map(|c| {
        Some(Ask { node: c["node"].as_str()?.parse().ok()?, card: c["card"].as_str().unwrap_or_default().to_string(), kind: kind(&c["type"]), question: c["question"].as_str().unwrap_or_default().to_string() })
    }).collect()
}

/// `card` 的回答。选项按卡键固定打乱（同一张卡每次一样，不同卡不同），免得对的老在第一个。
pub fn face(v: &Value) -> Option<Face> {
    let options: Vec<(String, bool)> = v["options"].as_array().into_iter().flatten().filter_map(|o| Some((o["text"].as_str()?.to_string(), o["correct"].as_bool().unwrap_or(false)))).collect();
    let seed = format!("{}{}", v["node"].as_str().unwrap_or_default(), v["card"].as_str().unwrap_or_default());
    Some(Face {
        kind: kind(&v["type"]),
        question: rich(v["question"].as_str()?),
        answer: rich(v["answer"].as_str().unwrap_or_default()),
        options: shuffle(options, &seed),
        blanks: v["blanks"].as_array().into_iter().flatten().filter_map(|b| b.as_str().map(str::to_string)).collect(),
    })
}

/// 发给命令线程的参数。
pub fn ask_card(a: &Ask) -> Value {
    json!({ "node": a.node, "card": a.card })
}

pub fn ask_review(a: &Ask, grade: &str) -> Value {
    if a.card.is_empty() { json!({ "node": a.node, "grade": grade }) } else { json!({ "node": a.node, "card": a.card, "grade": grade }) }
}

pub fn ask_regrade(a: &Ask, grade: &str, before_state: Option<&Value>) -> Value {
    let mut args = ask_review(a, grade);
    args["regrade"] = json!(true);
    if let Some(before) = before_state {
        args["before_state"] = before.clone();
    }
    args
}

/// `review` 的回答里这次复习的操作 id（改评 / Ctrl+Z 时用）。
pub fn review_op(v: &Value) -> Option<String> {
    v["op"].as_str().map(str::to_string)
}

/// `review` 的回答里写入后的永久卡片键（把初次评分前的 `#xxxx` 临时键替换成永久 `^id`）。
pub fn review_card(v: &Value) -> Option<String> {
    v["card"].as_str().map(str::to_string)
}

/// `review` 的回答里本轮首次评分前的历史复习状态快照。
pub fn review_before(v: &Value) -> Option<Value> {
    v.get("before_state").filter(|b| !b.is_null()).cloned()
}

fn kind(v: &Value) -> Kind {
    match v.as_str() {
        Some("write") => Kind::Write,
        Some("choice") => Kind::Choice,
        Some("cloze") => Kind::Cloze,
        _ => Kind::Qa,
    }
}

/// 把字里的图摘出来：图的写法照 kb-domain markdown 的 `refs`（代码里的不算），路径照 `media::path`（网址不算，留在字里）。
pub fn rich(s: &str) -> Rich {
    let mut text = String::new();
    let mut images = Vec::new();
    let mut from = 0;
    for r in kb_domain::markdown::refs(s).into_iter().filter(|r| r.embed) {
        let Some(path) = kb_domain::media::path(&r.dest) else { continue };
        text.push_str(&s[from..r.src.start]);
        images.push(path);
        from = r.src.end;
    }
    text.push_str(&s[from..]);
    Rich { text: text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n").trim().to_string(), images }
}

/// 按种子固定打乱（FNV 做种子的线性同余，够打乱几个选项；不用随机数，同一张卡每次顺序一样）。
fn shuffle<T>(mut v: Vec<T>, seed: &str) -> Vec<T> {
    let mut h = kb_domain::fnv64(seed);
    for i in (1..v.len()).rev() {
        h = h.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        v.swap(i, (h >> 33) as usize % (i + 1));
    }
    v
}
