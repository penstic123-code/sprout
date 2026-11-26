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

/// `review` 的回答里这次复习的操作 id（改评时先撤它）。
pub fn review_op(v: &Value) -> Option<String> {
    v["op"].as_str().map(str::to_string)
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
    let mut h = seed.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    for i in (1..v.len()).rev() {
        h = h.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        v.swap(i, (h >> 33) as usize % (i + 1));
    }
    v
}
