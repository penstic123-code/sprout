//! 收集盒页的数据：只从命令的回答里读（`inbox`、`last_organize`，kb-command commands/inbox.rs、last_organize.rs），页面不碰存储。
//! 这里管两件事：把回答读成页面用的样子（字段名只在这个文件里出现），和把卡分进抽屉（`drawers`：按天或按主题，规矩见
//! ui-redesign.md「收集盒规矩」的时间 / 主题两行）。

use std::collections::{BTreeMap, HashMap};

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use kb_domain::Id;
use serde_json::Value;

/// 建议的去处：区域、名字、照办时放到哪（区域根空间的坐标）。
#[derive(Clone, Debug, PartialEq)]
pub struct Dest {
    pub region: Id,
    pub name: String,
    pub at: [f64; 2],
}

/// 收集盒里的一张卡。
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: Id,
    pub title: String,
    /// 功能名（note、photo、audio、video……）：角注的图标和卡的版面按它挑。
    pub kind: String,
    /// 记录时间（Unix 秒）。
    pub ts: i64,
    /// 正文头几行（已去掉附件那一行）。
    pub text: String,
    pub file: Option<String>,
    pub dest: Option<Dest>,
    /// 去处区域的色板名（`Theme::region_tint`）：数据到了按快照和主题算一次（`InboxPage::refresh`），画的时候直接用。
    pub tint: Option<String>,
}

/// 还在收集盒里的一块白板（区域上全是草稿）。
#[derive(Clone, Debug, PartialEq)]
pub struct Board {
    pub region: Id,
    pub name: String,
    pub count: usize,
    /// 点开时白板跳到的那张卡。
    pub first: Id,
    pub ts: i64,
    /// 读书白板的书卡：点开回这本书的阅读页，不跳白板。
    pub book: Option<Id>,
    /// AI 演示板的框实例：点开经相机路径进这块板（它不在主白板上，跳卡到不了）。
    pub frame: Option<Id>,
}

/// `inbox` 的回答。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inbox {
    pub waiting: usize,
    pub items: Vec<Item>,
    /// 命令分好的组：组的值（created 是 "YYYY-MM-DD"，topics 是主题名，None = 未归类）和组里的卡。
    pub groups: Vec<(Option<String>, Vec<Id>)>,
    pub boards: Vec<Board>,
}

/// 最近一轮整理摆上白板的一张。
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub op: String,
    pub title: String,
    pub region: Id,
    pub name: String,
    /// 区域色板名，同 `Item::tint`。
    pub tint: Option<String>,
}

/// `last_organize` 的回答。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    pub at: Option<i64>,
    pub placed: Vec<Placed>,
}

fn id(v: &Value) -> Option<Id> {
    v.as_str()?.parse().ok()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

impl Inbox {
    pub fn read(v: &Value) -> Self {
        let list = |k: &str| v[k].as_array().into_iter().flatten();
        let items = list("items")
            .filter_map(|i| {
                let dest = (|| Some(Dest { region: id(&i["dest"]["region"])?, name: text(&i["dest"]["name"]), at: [i["dest"]["at"][0].as_f64()?, i["dest"]["at"][1].as_f64()?] }))();
                Some(Item { id: id(&i["id"])?, title: text(&i["title"]), kind: text(&i["kind"]), ts: i["ts"].as_i64().unwrap_or(0), text: text(&i["text"]), file: i["file"].as_str().map(str::to_string), dest, tint: None })
            })
            .collect();
        let groups = list("groups").map(|g| (g["value"].as_str().map(str::to_string), g["items"].as_array().into_iter().flatten().filter_map(id).collect())).collect();
        let boards = list("boards")
            .filter_map(|b| Some(Board { region: id(&b["region"])?, name: text(&b["name"]), count: b["count"].as_u64().unwrap_or(0) as usize, first: id(&b["first"])?, ts: b["ts"].as_i64().unwrap_or(0), book: id(&b["book"]), frame: id(&b["frame"]) }))
            .collect();
        Inbox { waiting: v["waiting"].as_u64().unwrap_or(0) as usize, items, groups, boards }
    }
}

impl Last {
    pub fn read(v: &Value) -> Self {
        let placed = v["placed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| Some(Placed { op: p["op"].as_str()?.to_string(), title: text(&p["title"]), region: id(&p["region"])?, name: text(&p["name"]), tint: None }))
            .collect();
        Last { at: v["at"].as_i64(), placed }
    }
}

/// 抽屉里的一样东西：items 的第几张卡，或 boards 的第几块白板。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    Card(usize),
    Board(usize),
}

/// 一格抽屉：面上的名字、下一行的日期、里面的东西（新的在前）、有没有今天记下的。
#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    pub name: String,
    pub date: String,
    pub entries: Vec<Entry>,
    pub fresh: bool,
}

/// 分组：按天（命令的 created）或按主题（topics）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Group {
    #[default]
    Created,
    Topics,
}

impl Group {
    /// 发给 `inbox` 的分组名。
    pub fn arg(self) -> &'static str {
        match self {
            Group::Created => "created",
            Group::Topics => "topics",
        }
    }
}

/// 单独成格的天数：更早的几天合成一格"更早"（ui-redesign.md「收集盒规矩」时间那一行）。
const OWN_DAYS: usize = 3;

pub fn day(ts: i64) -> NaiveDate {
    Local.timestamp_opt(ts, 0).single().map_or_else(NaiveDate::default, |t| t.date_naive())
}

fn md(d: NaiveDate) -> String {
    format!("{} 月 {} 日", d.month(), d.day())
}

const WEEK: [&str; 7] = ["周一", "周二", "周三", "周四", "周五", "周六", "周日"];

/// 把卡和白板分进抽屉。now：现在（Unix 秒），"今天""昨天"和新卡的黄点按它算。
pub fn drawers(inbox: &Inbox, group: Group, now: i64) -> Vec<Drawer> {
    let today = day(now);
    let at = |e: &Entry| match *e {
        Entry::Card(i) => inbox.items[i].ts,
        Entry::Board(i) => inbox.boards[i].ts,
    };
    // 命令给的组只带 id：先建一份 id → 下标，免得每张卡线性找（一千张就是一百万次比较）。
    let index: HashMap<Id, usize> = inbox.items.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
    let card = |cid: &Id| index.get(cid).copied().map(Entry::Card);
    let make = |name: String, date: String, mut entries: Vec<Entry>| {
        entries.sort_by_key(|e| std::cmp::Reverse(at(e)));
        let fresh = entries.iter().any(|e| day(at(e)) == today);
        Drawer { name, date, entries, fresh }
    };
    match group {
        Group::Created => {
            // 按天：命令给的日期组 + 白板按它的时间落进那一天，日期新的在前。
            let mut days: BTreeMap<NaiveDate, Vec<Entry>> = BTreeMap::new();
            for (v, ids) in &inbox.groups {
                let Some(d) = v.as_deref().and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()) else { continue };
                days.entry(d).or_default().extend(ids.iter().filter_map(card));
            }
            for (i, b) in inbox.boards.iter().enumerate() {
                days.entry(day(b.ts)).or_default().push(Entry::Board(i));
            }
            let mut out = Vec::new();
            let mut older: Vec<Entry> = Vec::new();
            let mut first_old = None;
            for (n, (d, entries)) in days.into_iter().rev().enumerate() {
                if n >= OWN_DAYS {
                    older.extend(entries);
                    first_old = Some(d);
                    continue;
                }
                let (name, date) = match (today - d).num_days() {
                    0 => ("今天".to_string(), md(d)),
                    1 => ("昨天".to_string(), md(d)),
                    _ => (md(d), WEEK[d.weekday().num_days_from_monday() as usize].to_string()),
                };
                out.push(make(name, date, entries));
            }
            if let Some(d) = first_old {
                out.push(make("更早".into(), format!("{} 起", md(d)), older));
            }
            out
        }
        Group::Topics => {
            // 按主题：未归类排最前，白板也进未归类（还没整理过）；日期写那一格最新的一天。
            let mut out: Vec<(Option<String>, Vec<Entry>)> = inbox.groups.iter().map(|(v, ids)| (v.clone(), ids.iter().filter_map(card).collect())).collect();
            out.sort_by_key(|(v, _)| v.is_some());
            if !inbox.boards.is_empty() {
                if out.first().is_none_or(|(v, _)| v.is_some()) {
                    out.insert(0, (None, Vec::new()));
                }
                out[0].1.extend((0..inbox.boards.len()).map(Entry::Board));
            }
            out.into_iter()
                .map(|(v, entries)| {
                    let newest = entries.iter().map(at).max().map(|t| md(day(t))).unwrap_or_default();
                    make(v.unwrap_or_else(|| "未归类".into()), newest, entries)
                })
                .collect()
        }
    }
}
