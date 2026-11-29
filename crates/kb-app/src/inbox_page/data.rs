//! 收集盒页的数据：只从命令的回答里读（`inbox`、`last_organize`，kb-command commands/inbox.rs、last_organize.rs），页面不碰存储。
//! 这里管两件事：把回答读成页面用的样子（字段名只在这个文件里出现），和把卡分进抽屉、抽屉里分段（`drawers`：按时间或
//! 按主题，规矩见 ui-redesign.md「收集盒规矩」的时间 / 时间线 / 主题几行）。时间怎么归格归段只看 `cell`，改分法改它。

use std::{
    collections::{BTreeMap, HashMap},
    ops::Range,
};

use chrono::{Datelike, Days, Local, Months, NaiveDate, TimeZone};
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

/// 一格抽屉：面上的名字、下一行的日期、里面的东西（新的在前）、分段、有没有今天记下的、有没有带建议的卡。
#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    pub name: String,
    pub date: String,
    pub entries: Vec<Entry>,
    /// 按顺序盖满 entries（新的段在前）：卡在抽屉里的下标就是它在 entries 里的下标。
    pub sections: Vec<Section>,
    pub fresh: bool,
    pub suggest: bool,
}

/// 抽屉里能单独折起的一段。
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub key: Fold,
    /// 时间线上的段名；主题抽屉整格是一段、没有段名（点抽屉的头一行折）。
    pub title: Option<String>,
    pub range: Range<usize>,
}

/// 折起状态按它记：不按下标，数据换了、时间 / 主题来回切也认得。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    Topic(String),
    /// 时间线的一段：多长一段、从哪天起。
    Time(Span, NaiveDate),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Span {
    Week,
    Month,
}

/// 时间视图的一格。
#[derive(Clone, Copy, Debug, PartialEq)]
enum Cell {
    /// 今年的一个月（记它的 1 日）。
    Month(NaiveDate),
    /// 往年的一整年。
    Year(i32),
}

/// 时间视图唯一的分法：d 这天归哪一格、格里哪一段（段长、从哪天起）。今年按月成格、格里按周（周一起，按本月裁头）；
/// 往年一年一格、格里按月。
fn cell(d: NaiveDate, today: NaiveDate) -> (Cell, Span, NaiveDate) {
    let month = month_start(d);
    if d.year() < today.year() { (Cell::Year(d.year()), Span::Month, month) } else { (Cell::Month(month), Span::Week, week_start(d).max(month)) }
}

fn week_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.weekday().num_days_from_monday()))
}

fn month_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.day0()))
}

/// 从 from 起的那一段叫什么。周：只写本月里的那几天；月：只写几月（年份在格名上）。
fn section_title(span: Span, from: NaiveDate) -> String {
    match span {
        Span::Week => {
            let to = (week_start(from) + Days::new(6)).min(month_start(from) + Months::new(1) - Days::new(1));
            if to == from { md(from) } else { format!("{} 月 {} – {} 日", from.month(), from.day(), to.day()) }
        }
        Span::Month => format!("{} 月", from.month()),
    }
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

pub fn day(ts: i64) -> NaiveDate {
    Local.timestamp_opt(ts, 0).single().map_or_else(NaiveDate::default, |t| t.date_naive())
}

fn md(d: NaiveDate) -> String {
    format!("{} 月 {} 日", d.month(), d.day())
}

/// 把卡和白板分进抽屉。now：现在（Unix 秒），算不算今年、新卡的黄点按它算。
pub fn drawers(inbox: &Inbox, group: Group, now: i64) -> Vec<Drawer> {
    let today = day(now);
    let at = |e: &Entry| match *e {
        Entry::Card(i) => inbox.items[i].ts,
        Entry::Board(i) => inbox.boards[i].ts,
    };
    let newest_first = |entries: &mut Vec<Entry>| entries.sort_by_key(|e| std::cmp::Reverse(at(e)));
    // 命令给的组只带 id：先建一份 id → 下标，免得每张卡线性找（一千张就是一百万次比较）。
    let index: HashMap<Id, usize> = inbox.items.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
    let card = |cid: &Id| index.get(cid).copied().map(Entry::Card);
    let make = |name: String, date: String, entries: Vec<Entry>, sections: Vec<Section>| {
        let fresh = entries.iter().any(|e| day(at(e)) == today);
        let suggest = entries.iter().any(|e| matches!(*e, Entry::Card(i) if inbox.items[i].dest.is_some()));
        Drawer { name, date, entries, sections, fresh, suggest }
    };
    match group {
        Group::Created => {
            // 按天：命令给的日期组 + 白板按它的时间落进那一天。
            let mut days: BTreeMap<NaiveDate, Vec<Entry>> = BTreeMap::new();
            for (v, ids) in &inbox.groups {
                let Some(d) = v.as_deref().and_then(|v| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok()) else { continue };
                days.entry(d).or_default().extend(ids.iter().filter_map(card));
            }
            for (i, b) in inbox.boards.iter().enumerate() {
                days.entry(day(b.ts)).or_default().push(Entry::Board(i));
            }
            days.retain(|_, entries| !entries.is_empty());
            // 日期新的在前走一遍：格和段都是日期上连续的一截，换了就另起一个，没东西的自然不出现。
            struct Open {
                cell: Cell,
                oldest: NaiveDate,
                newest: NaiveDate,
                entries: Vec<Entry>,
                sections: Vec<Section>,
            }
            let mut out: Vec<Open> = Vec::new();
            for (d, mut entries) in days.into_iter().rev() {
                newest_first(&mut entries);
                let (at_cell, span, from) = cell(d, today);
                if out.last().is_none_or(|o| o.cell != at_cell) {
                    out.push(Open { cell: at_cell, oldest: d, newest: d, entries: Vec::new(), sections: Vec::new() });
                }
                let Some(o) = out.last_mut() else { continue };
                o.oldest = d;
                let start = o.entries.len();
                o.entries.extend(entries);
                let (key, end) = (Fold::Time(span, from), o.entries.len());
                match o.sections.last_mut() {
                    Some(s) if s.key == key => s.range.end = end,
                    _ => o.sections.push(Section { key, title: Some(section_title(span, from)), range: start..end }),
                }
            }
            out.into_iter()
                .map(|o| {
                    // 面上第二行：格里有东西的头尾（月格写几日，年格写几月）。
                    let (a, b, unit, name) = match o.cell {
                        Cell::Month(m) => (o.oldest.day(), o.newest.day(), "日", format!("{} 月", m.month())),
                        Cell::Year(y) => (o.oldest.month(), o.newest.month(), "月", format!("{y} 年")),
                    };
                    let date = if a == b { format!("{a} {unit}") } else { format!("{a} {unit} – {b} {unit}") };
                    make(name, date, o.entries, o.sections)
                })
                .collect()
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
                .map(|(v, mut entries)| {
                    newest_first(&mut entries);
                    let newest = entries.first().map(|e| md(day(at(e)))).unwrap_or_default();
                    let name = v.unwrap_or_else(|| "未归类".into());
                    let whole = Section { key: Fold::Topic(name.clone()), title: None, range: 0..entries.len() };
                    make(name, newest, entries, vec![whole])
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(y: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    /// 给每个日期放一张卡，按时间分抽屉，写成 "格名: 段名×张数 / ..."。
    fn split(today: NaiveDate, days: &[NaiveDate]) -> Vec<String> {
        let ts = |d: NaiveDate| Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).single().unwrap().timestamp();
        let items: Vec<Item> = days.iter().enumerate().map(|(n, d)| Item { id: Id(n as u128 + 1), title: String::new(), kind: "note".into(), ts: ts(*d), text: String::new(), file: None, dest: None, tint: None }).collect();
        let groups = items.iter().zip(days).map(|(i, d)| (Some(d.to_string()), vec![i.id])).collect();
        let inbox = Inbox { waiting: items.len(), items, groups, boards: Vec::new() };
        drawers(&inbox, Group::Created, ts(today))
            .iter()
            .map(|dr| {
                // 段按顺序盖满整格：卡的下标不错位。
                assert_eq!(dr.sections.iter().fold(0, |at, s| { assert_eq!(s.range.start, at); s.range.end }), dr.entries.len());
                let sections: Vec<String> = dr.sections.iter().map(|s| format!("{}×{}", s.title.as_deref().unwrap_or(""), s.range.len())).collect();
                format!("{}: {}", dr.name, sections.join(" / "))
            })
            .collect()
    }

    #[test]
    fn 今年一月一格_格里按周裁到本月() {
        // 11 月 1 日是周日，那一周在本月里只剩一天；23–29 是周一到周日；没东西的月和周不出现。
        let got = split(date(2026, 11, 29), &[date(2026, 11, 29), date(2026, 11, 23), date(2026, 11, 22), date(2026, 11, 1), date(2026, 9, 30), date(2026, 1, 1)]);
        assert_eq!(got, ["11 月: 11 月 23 – 29 日×2 / 11 月 16 – 22 日×1 / 11 月 1 日×1", "9 月: 9 月 28 – 30 日×1", "1 月: 1 月 1 – 4 日×1"]);
    }

    #[test]
    fn 往年一年一格_跨月跨年的一周各归各的() {
        // 11 月 30 日到 12 月 6 日是同一周，分进两个月格。
        let got = split(date(2026, 12, 1), &[date(2026, 12, 1), date(2026, 11, 30)]);
        assert_eq!(got, ["12 月: 12 月 1 – 6 日×1", "11 月: 11 月 30 日×1"]);
        // 元旦：昨天已经是往年。
        let got = split(date(2027, 1, 1), &[date(2027, 1, 1), date(2026, 12, 31), date(2026, 12, 1), date(2026, 2, 3), date(2025, 12, 31)]);
        assert_eq!(got, ["1 月: 1 月 1 – 3 日×1", "2026 年: 12 月×2 / 2 月×1", "2025 年: 12 月×1"]);
    }
}
