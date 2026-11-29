//! 收集盒页的数据：只从命令的回答里读（`inbox`、`last_organize`，kb-command commands/inbox.rs、last_organize.rs），页面不碰存储。
//! 这里管三件事：把回答读成页面用的样子（字段名只在这个文件里出现）；把卡分组（`drawers`：时间视图一个节点一组、节点里分小格，
//! 主题视图一个主题一格抽屉，规矩见 ui-redesign.md「收集盒规矩」的时间线 / 小格 / 主题几行）；哪个节点、哪个小格开着（`Folds`）。
//! 时间怎么归节点归小格只看 `cell`，改分法改它。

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

/// 一组：主题视图的一格抽屉，或时间线上的一个节点。里面的东西新的在前；有没有今天记下的、有没有带建议的卡。
#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    pub key: Fold,
    pub name: String,
    /// 主题抽屉面第二行写的日期（时间线的节点是空串）。
    pub date: String,
    pub entries: Vec<Entry>,
    /// 按顺序盖满 entries（新的在前）：卡在组里的下标就是它在 entries 里的下标。主题格整格一段。
    pub sections: Vec<Section>,
    pub fresh: bool,
    pub suggest: bool,
}

/// 节点里的一个小格（今年是一周，往年是一个月）；主题抽屉的整格。
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub key: Fold,
    /// 小格面上的名字（主题格是空串）。
    pub title: String,
    pub range: Range<usize>,
    pub fresh: bool,
    /// 周格里的卡再按天分，每天一个小标题；别的格是空的。
    pub days: Vec<Day>,
}

/// 周格里的一天。
#[derive(Clone, Debug, PartialEq)]
pub struct Day {
    pub title: String,
    pub range: Range<usize>,
}

/// 开合按它记：不按下标，数据换了、时间 / 主题来回切也认得。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    Topic(String),
    /// 时间线的一个节点。
    Node(Cell),
    /// 节点里的一个小格：多长一段、从哪天起。
    Time(Span, NaiveDate),
}

/// 点过的开合。没点过的按默认：时间线只开最新那个节点、它里面开最新那个小格；主题格开着。
#[derive(Default)]
pub struct Folds {
    open: HashMap<Fold, bool>,
    /// 节点里开着哪个小格（同时最多一个；None = 都关着）。
    picked: HashMap<Fold, Option<Fold>>,
}

impl Folds {
    /// 第 i 组开着没有。
    pub fn is_open(&self, dr: &Drawer, i: usize) -> bool {
        self.open.get(&dr.key).copied().unwrap_or(i == 0 || matches!(dr.key, Fold::Topic(_)))
    }

    pub fn toggle(&mut self, dr: &Drawer, i: usize) {
        let open = self.is_open(dr, i);
        self.open.insert(dr.key.clone(), !open);
    }

    /// 第 i 个节点里开着第几个小格。点开过的那格没了（卡都放走了）就是都关着。
    pub fn picked(&self, dr: &Drawer, i: usize) -> Option<usize> {
        match self.picked.get(&dr.key) {
            Some(k) => dr.sections.iter().position(|s| Some(&s.key) == k.as_ref()),
            None => (i == 0 && !dr.sections.is_empty()).then_some(0),
        }
    }

    /// 点小格：开它（别的跟着关）；点开着的那格就关上。
    pub fn pick(&mut self, dr: &Drawer, i: usize, s: usize) {
        let key = if self.picked(dr, i) == Some(s) { None } else { dr.sections.get(s).map(|sec| sec.key.clone()) };
        self.picked.insert(dr.key.clone(), key);
    }

    /// 离开收集盒页：时间线的开合忘掉，主题格的按名字记到退出（设置里没有页面状态可借）。
    pub fn leave(&mut self) {
        self.open.retain(|k, _| matches!(k, Fold::Topic(_)));
        self.picked.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Span {
    Week,
    Month,
}

/// 时间线上的一个节点。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cell {
    /// 今年的一个月（记它的 1 日）。
    Month(NaiveDate),
    /// 往年的一整年。
    Year(i32),
}

/// 时间视图唯一的分法：d 这天归哪个节点、节点里哪个小格（格长、从哪天起）。今年按月成节点、里面按周（周一起，按本月裁头）；
/// 往年一年一个节点、里面按月。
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

/// 从 from 起的那个小格叫什么。周：只写本月里的那几天（几月在节点名上）；月：只写几月。
fn section_title(span: Span, from: NaiveDate) -> String {
    match span {
        Span::Week => {
            let to = (week_start(from) + Days::new(6)).min(month_start(from) + Months::new(1) - Days::new(1));
            if to == from { format!("{} 日", from.day()) } else { format!("{}–{} 日", from.day(), to.day()) }
        }
        Span::Month => format!("{} 月", from.month()),
    }
}

/// 周格里一天的小标题。
fn day_title(d: NaiveDate) -> String {
    const WEEK: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];
    format!("{} 周{}", md(d), WEEK[d.weekday().num_days_from_monday() as usize])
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

/// 把卡和白板分组。now：现在（Unix 秒），算不算今年、新卡的黄点按它算。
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
    let make = |key: Fold, name: String, date: String, entries: Vec<Entry>, mut sections: Vec<Section>| {
        for s in &mut sections {
            s.fresh = entries[s.range.clone()].iter().any(|e| day(at(e)) == today);
        }
        let fresh = sections.iter().any(|s| s.fresh);
        let suggest = entries.iter().any(|e| matches!(*e, Entry::Card(i) if inbox.items[i].dest.is_some()));
        Drawer { key, name, date, entries, sections, fresh, suggest }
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
            // 日期新的在前走一遍：节点和小格都是日期上连续的一截，换了就另起一个，没东西的自然不出现。
            let mut out: Vec<(Cell, Vec<Entry>, Vec<Section>)> = Vec::new();
            for (d, mut entries) in days.into_iter().rev() {
                newest_first(&mut entries);
                let (at_cell, span, from) = cell(d, today);
                if out.last().is_none_or(|o| o.0 != at_cell) {
                    out.push((at_cell, Vec::new(), Vec::new()));
                }
                let Some((_, all, sections)) = out.last_mut() else { continue };
                let start = all.len();
                all.extend(entries);
                let (key, end) = (Fold::Time(span, from), all.len());
                if sections.last().is_none_or(|s| s.key != key) {
                    sections.push(Section { key, title: section_title(span, from), range: start..start, fresh: false, days: Vec::new() });
                }
                let Some(s) = sections.last_mut() else { continue };
                s.range.end = end;
                if span == Span::Week {
                    s.days.push(Day { title: day_title(d), range: start..end });
                }
            }
            out.into_iter()
                .map(|(c, entries, sections)| {
                    let name = match c {
                        Cell::Month(m) => format!("{} 月", m.month()),
                        Cell::Year(y) => format!("{y} 年"),
                    };
                    make(Fold::Node(c), name, String::new(), entries, sections)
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
                    let key = Fold::Topic(name.clone());
                    let whole = Section { key: key.clone(), title: String::new(), range: 0..entries.len(), fresh: false, days: Vec::new() };
                    make(key, name, newest, entries, vec![whole])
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

    /// 给每个日期放一张卡，按时间分组。
    fn grouped(today: NaiveDate, days: &[NaiveDate]) -> Vec<Drawer> {
        let ts = |d: NaiveDate| Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).single().unwrap().timestamp();
        let items: Vec<Item> = days.iter().enumerate().map(|(n, d)| Item { id: Id(n as u128 + 1), title: String::new(), kind: "note".into(), ts: ts(*d), text: String::new(), file: None, dest: None, tint: None }).collect();
        let groups = items.iter().zip(days).map(|(i, d)| (Some(d.to_string()), vec![i.id])).collect();
        let inbox = Inbox { waiting: items.len(), items, groups, boards: Vec::new() };
        drawers(&inbox, Group::Created, ts(today))
    }

    /// 写成 "节点名: 小格名×张数 / ..."。
    fn split(today: NaiveDate, days: &[NaiveDate]) -> Vec<String> {
        grouped(today, days)
            .iter()
            .map(|dr| {
                // 小格按顺序盖满节点、周格里按天盖满小格：卡的下标不错位。
                let cover = |from: usize, ranges: Vec<&Range<usize>>| ranges.into_iter().fold(from, |at, r| { assert_eq!(r.start, at); r.end });
                assert_eq!(cover(0, dr.sections.iter().map(|s| &s.range).collect()), dr.entries.len());
                for s in dr.sections.iter().filter(|s| !s.days.is_empty()) {
                    assert_eq!(cover(s.range.start, s.days.iter().map(|d| &d.range).collect()), s.range.end);
                }
                let sections: Vec<String> = dr.sections.iter().map(|s| format!("{}×{}", s.title, s.range.len())).collect();
                format!("{}: {}", dr.name, sections.join(" / "))
            })
            .collect()
    }

    #[test]
    fn 默认只开最新节点和它最新的小格_每个节点最多开一格() {
        let drs = grouped(date(2026, 11, 29), &[date(2026, 11, 29), date(2026, 11, 20), date(2026, 10, 5)]);
        assert_eq!(drs[0].sections[0].days[0].title, "11 月 29 日 周日");
        let mut f = Folds::default();
        assert_eq!((f.is_open(&drs[0], 0), f.picked(&drs[0], 0)), (true, Some(0)));
        assert_eq!((f.is_open(&drs[1], 1), f.picked(&drs[1], 1)), (false, None));
        f.pick(&drs[0], 0, 1);
        assert_eq!(f.picked(&drs[0], 0), Some(1));
        f.pick(&drs[0], 0, 1);
        assert_eq!(f.picked(&drs[0], 0), None);
        f.toggle(&drs[1], 1);
        assert!(f.is_open(&drs[1], 1));
        f.leave();
        assert_eq!((f.is_open(&drs[1], 1), f.picked(&drs[0], 0)), (false, Some(0)));
    }

    #[test]
    fn 今年一月一个节点_里面按周裁到本月() {
        // 11 月 1 日是周日，那一周在本月里只剩一天；23–29 是周一到周日；没东西的月和周不出现。
        let got = split(date(2026, 11, 29), &[date(2026, 11, 29), date(2026, 11, 23), date(2026, 11, 22), date(2026, 11, 1), date(2026, 9, 30), date(2026, 1, 1)]);
        assert_eq!(got, ["11 月: 23–29 日×2 / 16–22 日×1 / 1 日×1", "9 月: 28–30 日×1", "1 月: 1–4 日×1"]);
    }

    #[test]
    fn 往年一年一个节点_跨月跨年的一周各归各的() {
        // 11 月 30 日到 12 月 6 日是同一周，分进两个月格。
        let got = split(date(2026, 12, 1), &[date(2026, 12, 1), date(2026, 11, 30)]);
        assert_eq!(got, ["12 月: 1–6 日×1", "11 月: 30 日×1"]);
        // 元旦：昨天已经是往年。
        let got = split(date(2027, 1, 1), &[date(2027, 1, 1), date(2026, 12, 31), date(2026, 12, 1), date(2026, 2, 3), date(2025, 12, 31)]);
        assert_eq!(got, ["1 月: 1–3 日×1", "2026 年: 12 月×2 / 2 月×1", "2025 年: 12 月×1"]);
    }
}
