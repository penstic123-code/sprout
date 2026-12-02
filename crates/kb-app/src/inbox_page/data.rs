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

impl Item {
    /// 一张笔记的卡面要的几样（收集盒命令给的是同一份取法）；去处、色板由调用方另填。chars：正文取几个字。
    pub fn from_node(node: &kb_domain::Node, chars: usize) -> Self {
        let (text, file) = kb_command::card_face(&node.body, chars);
        Self { id: node.id, title: node.title.clone(), kind: node.kind.clone(), ts: (node.id.millis() / 1000) as i64, text, file, dest: None, tint: None }
    }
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
    /// AI 演示板的框实例：点开单独打开这块板（它不在主白板上，跳卡到不了）。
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Card(usize),
    Board(usize),
}

/// 一组：主题视图的一格抽屉，或时间线上的一个节点（年，或年下面的月）。里面的东西新的在前；有没有今天记下的、有没有带建议的卡。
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
    /// 时间线上年下面的月节点：往里缩一档，年折着就整个不摆。年节点和主题格是 false。
    pub nested: bool,
    /// 没点过时开着没有：时间线只有最新的年和它最新的月（主题格都开着）。
    pub newest: bool,
}

/// 月节点里的一个小格（一周）；主题抽屉的整格。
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
    /// 时间线上的一年。
    Year(i32),
    /// 年下面的一个月（记它的 1 日）。
    Month(NaiveDate),
    /// 月里的一个周小格：从哪天起。
    Week(NaiveDate),
}

/// 点过的开合。没点过的按默认（`Drawer::newest`）：时间线只开最新的年、它最新的月、月里最新的小格；主题格开着。
#[derive(Default)]
pub struct Folds {
    open: HashMap<Fold, bool>,
    /// 节点里开着哪个小格（同时最多一个；None = 都关着）。
    picked: HashMap<Fold, Option<Fold>>,
}

impl Folds {
    /// 这一组开着没有。
    pub fn is_open(&self, dr: &Drawer) -> bool {
        self.open.get(&dr.key).copied().unwrap_or(dr.newest)
    }

    pub fn toggle(&mut self, dr: &Drawer) {
        let open = self.is_open(dr);
        self.open.insert(dr.key.clone(), !open);
    }

    /// 节点里开着第几个小格。点开过的那格没了（卡都放走了）就是都关着。
    pub fn picked(&self, dr: &Drawer) -> Option<usize> {
        match self.picked.get(&dr.key) {
            Some(k) => dr.sections.iter().position(|s| Some(&s.key) == k.as_ref()),
            None => (dr.newest && !dr.sections.is_empty()).then_some(0),
        }
    }

    /// 点小格：开它（别的跟着关）；点开着的那格就关上。
    pub fn pick(&mut self, dr: &Drawer, s: usize) {
        let key = if self.picked(dr) == Some(s) { None } else { dr.sections.get(s).map(|sec| sec.key.clone()) };
        self.picked.insert(dr.key.clone(), key);
    }

    /// 离开收集盒页：时间线的开合忘掉，主题格的按名字记到退出（设置里没有页面状态可借）。
    pub fn leave(&mut self) {
        self.open.retain(|k, _| matches!(k, Fold::Topic(_)));
        self.picked.clear();
    }
}

fn week_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.weekday().num_days_from_monday()))
}

fn month_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.day0()))
}

/// 从 from 起的那个周格叫什么：只写本月里的那几天（几月在节点名上）。
fn week_title(from: NaiveDate) -> String {
    let to = (week_start(from) + Days::new(6)).min(month_start(from) + Months::new(1) - Days::new(1));
    if to == from { format!("{} 日", from.day()) } else { format!("{}–{} 日", from.day(), to.day()) }
}

/// 周格里一天的小标题。
fn day_title(d: NaiveDate) -> String {
    format!("{} {}", crate::dates::md(d), crate::dates::weekday(d))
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

/// 托盘一行的平铺顺序（和页同一份分组）：时间 = 卡和白板混着按时间新到旧，签是日期（`day_label`，隔天会变，所以随日期重排）；
/// 主题 = 按主题分段（页里的顺序），签是主题名。
pub fn flat(inbox: &Inbox, group: Group, drawers: &[Drawer], now: i64) -> Vec<(Entry, String)> {
    if group == Group::Topics {
        return drawers.iter().flat_map(|d| d.entries.iter().map(|e| (*e, d.name.clone()))).collect();
    }
    let ts = |e: &Entry| super::what(inbox, *e).map_or(0, |w| w.ts());
    let mut all: Vec<Entry> = (0..inbox.items.len()).map(Entry::Card).chain((0..inbox.boards.len()).map(Entry::Board)).collect();
    all.sort_by_key(|e| std::cmp::Reverse(ts(e)));
    all.into_iter().map(|e| (e, match ts(&e) { t if t <= 0 => "更早".into(), t => crate::dates::day_label(t, now) })).collect()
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
        let fresh = entries.iter().any(|e| day(at(e)) == today);
        let suggest = entries.iter().any(|e| matches!(*e, Entry::Card(i) if inbox.items[i].dest.is_some()));
        Drawer { key, name, date, entries, sections, fresh, suggest, nested: false, newest: false }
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
            // 日期新的在前走一遍：月和周格都是日期上连续的一截，换了就另起一个，没东西的自然不出现。
            // 唯一的分法：年 → 月 → 周（周一起，裁到本月），今年和往年一样。
            let mut months: Vec<(NaiveDate, Vec<Entry>, Vec<Section>)> = Vec::new();
            for (d, mut entries) in days.into_iter().rev() {
                newest_first(&mut entries);
                let (month, from) = (month_start(d), week_start(d).max(month_start(d)));
                if months.last().is_none_or(|o| o.0 != month) {
                    months.push((month, Vec::new(), Vec::new()));
                }
                let Some((_, all, sections)) = months.last_mut() else { continue };
                let start = all.len();
                all.extend(entries);
                let (key, end) = (Fold::Week(from), all.len());
                if sections.last().is_none_or(|s| s.key != key) {
                    sections.push(Section { key, title: week_title(from), range: start..start, fresh: false, days: Vec::new() });
                }
                let Some(s) = sections.last_mut() else { continue };
                s.range.end = end;
                s.days.push(Day { title: day_title(d), range: start..end });
            }
            // 一年一个年节点（只用来数张数和黄点，不排卡、没有整批放过去），后面跟它的月。
            let mut out: Vec<Drawer> = Vec::new();
            for year in months.chunk_by(|a, b| a.0.year() == b.0.year()) {
                let y = year[0].0.year();
                let all = year.iter().flat_map(|m| m.1.iter().copied()).collect();
                let first = out.is_empty();
                out.push(Drawer { suggest: false, newest: first, ..make(Fold::Year(y), format!("{y} 年"), String::new(), all, Vec::new()) });
                for (k, (m, entries, sections)) in year.iter().enumerate() {
                    let node = make(Fold::Month(*m), format!("{} 月", m.month()), String::new(), entries.clone(), sections.clone());
                    out.push(Drawer { nested: true, newest: first && k == 0, ..node });
                }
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
                .map(|(v, mut entries)| {
                    newest_first(&mut entries);
                    let newest = entries.first().map(|e| crate::dates::md(day(at(e)))).unwrap_or_default();
                    let name = v.unwrap_or_else(|| "未归类".into());
                    let key = Fold::Topic(name.clone());
                    let whole = Section { key: key.clone(), title: String::new(), range: 0..entries.len(), fresh: false, days: Vec::new() };
                    Drawer { newest: true, ..make(key, name, newest, entries, vec![whole]) }
                })
                .collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 托盘的日期签「今天 / 昨天」按现在算：隔天同一张卡的签就变（托盘缓存的键里带日期，隔天会重排）。
    #[test]
    fn flat_day_labels_follow_the_day() {
        let ts = 1_700_000_000;
        let item = Item { id: Id(1), title: String::new(), kind: "note".into(), ts, text: String::new(), file: None, dest: None, tint: None };
        let inbox = Inbox { items: vec![item], ..Inbox::default() };
        let today = flat(&inbox, Group::Created, &[], ts);
        let next_day = flat(&inbox, Group::Created, &[], ts + 86_400);
        assert_eq!(today[0].1, "今天");
        assert_eq!(next_day[0].1, "昨天");
    }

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

    /// 月节点写成 "节点名: 小格名×张数 / ..."；年节点写成 "年名×张数"。
    fn split(today: NaiveDate, days: &[NaiveDate]) -> Vec<String> {
        grouped(today, days)
            .iter()
            .map(|dr| {
                if !dr.nested {
                    assert!(dr.sections.is_empty());
                    return format!("{}×{}", dr.name, dr.entries.len());
                }
                // 小格按顺序盖满节点、周格里按天盖满小格：卡的下标不错位。
                let cover = |from: usize, ranges: Vec<&Range<usize>>| ranges.into_iter().fold(from, |at, r| { assert_eq!(r.start, at); r.end });
                assert_eq!(cover(0, dr.sections.iter().map(|s| &s.range).collect()), dr.entries.len());
                for s in &dr.sections {
                    assert_eq!(cover(s.range.start, s.days.iter().map(|d| &d.range).collect()), s.range.end);
                }
                let sections: Vec<String> = dr.sections.iter().map(|s| format!("{}×{}", s.title, s.range.len())).collect();
                format!("{}: {}", dr.name, sections.join(" / "))
            })
            .collect()
    }

    #[test]
    fn 默认只开最新的年月和小格_每个月最多开一格() {
        // 2026 年、11 月、10 月、2025 年、3 月：只有头两个默认开着，今天的黄点挂到年、月、小格上。
        let drs = grouped(date(2026, 11, 29), &[date(2026, 11, 29), date(2026, 11, 20), date(2026, 10, 5), date(2025, 3, 1)]);
        assert_eq!(drs[1].sections[0].days[0].title, "11 月 29 日 周日");
        let mut f = Folds::default();
        assert_eq!(drs.iter().map(|d| f.is_open(d)).collect::<Vec<_>>(), [true, true, false, false, false]);
        assert_eq!((drs[0].fresh, drs[1].fresh, drs[1].sections[0].fresh, drs[3].fresh), (true, true, true, false));
        assert_eq!((f.picked(&drs[1]), f.picked(&drs[2]), f.picked(&drs[4])), (Some(0), None, None));
        f.pick(&drs[1], 1);
        assert_eq!(f.picked(&drs[1]), Some(1));
        f.pick(&drs[1], 1);
        assert_eq!(f.picked(&drs[1]), None);
        f.toggle(&drs[3]);
        assert!(f.is_open(&drs[3]));
        f.leave();
        assert_eq!((f.is_open(&drs[3]), f.picked(&drs[1])), (false, Some(0)));
    }

    #[test]
    fn 月里按周裁到本月_没东西的不出现() {
        // 11 月 1 日是周日，那一周在本月里只剩一天；23–29 是周一到周日。
        let got = split(date(2026, 11, 29), &[date(2026, 11, 29), date(2026, 11, 23), date(2026, 11, 22), date(2026, 11, 1), date(2026, 9, 30), date(2026, 1, 1)]);
        assert_eq!(got, ["2026 年×6", "11 月: 23–29 日×2 / 16–22 日×1 / 1 日×1", "9 月: 28–30 日×1", "1 月: 1–4 日×1"]);
    }

    #[test]
    fn 今年往年同一套结构_跨月跨年的一周各归各的() {
        // 11 月 30 日到 12 月 6 日是同一周，分进两个月。
        let got = split(date(2026, 12, 1), &[date(2026, 12, 1), date(2026, 11, 30)]);
        assert_eq!(got, ["2026 年×2", "12 月: 1–6 日×1", "11 月: 30 日×1"]);
        let got = split(date(2027, 1, 1), &[date(2027, 1, 1), date(2026, 12, 31), date(2026, 12, 1), date(2025, 12, 31)]);
        assert_eq!(got, ["2027 年×1", "1 月: 1–3 日×1", "2026 年×2", "12 月: 28–31 日×1 / 1–6 日×1", "2025 年×1", "12 月: 29–31 日×1"]);
    }
}
