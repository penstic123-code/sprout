//! 收集盒页的数据：只从命令的回答里读（`inbox`、`last_organize`，kb-command commands/inbox.rs、last_organize.rs），页面不碰存储。
//! 这里管三件事：把回答读成页面用的样子（字段名只在这个文件里出现）；把卡分组（`drawers`：时间视图按今天 / 本周 / 本月 / 更早四个平铺时段，
//! 主题视图一个主题一格抽屉）；哪个时段 / 主题格开着（`Folds`）。

use std::collections::HashMap;

use chrono::{Datelike, Days, Local, NaiveDate, TimeZone};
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

/// 一组：主题视图的一格抽屉，或时间线上的一个时段（今天 / 本周 / 本月 / 更早）。里面的东西新的在前；有没有今天记下的、有没有带建议的卡。
#[derive(Clone, Debug, PartialEq)]
pub struct Drawer {
    pub key: Fold,
    pub name: String,
    /// 主题抽屉面第二行写的日期（时间线的时段是空串）。
    pub date: String,
    pub entries: Vec<Entry>,
    pub fresh: bool,
    pub suggest: bool,
    /// 没点过时开着没有：时间线四个时段和主题格都默认开着。
    pub newest: bool,
}

/// 开合按它记：不按下标，数据换了、时间 / 主题来回切也认得。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fold {
    Topic(String),
    /// 时间线上的四个平铺时段：0 今天、1 本周、2 本月、3 更早。
    Bucket(u8),
}

/// 点过的开合。没点过的按默认（`Drawer::newest`）：时间线四个时段和主题格都默认开着。
#[derive(Default)]
pub struct Folds {
    open: HashMap<Fold, bool>,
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

    /// 离开收集盒页：时间线的开合忘掉，主题格的按名字记到退出（设置里没有页面状态可借）。
    pub fn leave(&mut self) {
        self.open.retain(|k, _| matches!(k, Fold::Topic(_)));
    }
}

fn week_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.weekday().num_days_from_monday()))
}

fn month_start(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.day0()))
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

/// 把卡和白板分组。now：现在（Unix 秒），算四个时段、新卡的黄点按它算。
pub fn drawers(inbox: &Inbox, group: Group, now: i64) -> Vec<Drawer> {
    let today = day(now);
    let at = |e: &Entry| match *e {
        Entry::Card(i) => inbox.items[i].ts,
        Entry::Board(i) => inbox.boards[i].ts,
    };
    let newest_first = |entries: &mut Vec<Entry>| entries.sort_by_key(|e| std::cmp::Reverse(at(e)));
    let make = |key: Fold, name: String, date: String, entries: Vec<Entry>, newest: bool| {
        let fresh = entries.iter().any(|e| day(at(e)) == today);
        let suggest = entries.iter().any(|e| matches!(*e, Entry::Card(i) if inbox.items[i].dest.is_some()));
        Drawer { key, name, date, entries, fresh, suggest, newest }
    };
    match group {
        Group::Created => {
            // 平铺四个时段（今天 / 本周 / 本月 / 更早），空时段不出，各时段内按新到旧直接排卡列。
            // 超过 16 条时，保留近期（今天 / 本周，或最新一段）默认展开，本月与更早自动折起防爆仓。
            const BUCKETS: [&str; 4] = ["今天", "本周", "本月", "更早"];
            let auto_fold = inbox.items.len() + inbox.boards.len() > 16;
            let (week, month) = (week_start(today), month_start(today));
            let mut buckets: [Vec<Entry>; 4] = Default::default();
            for e in (0..inbox.items.len()).map(Entry::Card).chain((0..inbox.boards.len()).map(Entry::Board)) {
                let d = day(at(&e));
                let k = if d >= today { 0 } else if d >= week { 1 } else if d >= month { 2 } else { 3 };
                buckets[k].push(e);
            }
            buckets
                .into_iter()
                .enumerate()
                .filter(|(_, entries)| !entries.is_empty())
                .enumerate()
                .map(|(idx, (k, mut entries))| {
                    newest_first(&mut entries);
                    make(Fold::Bucket(k as u8), BUCKETS[k].into(), String::new(), entries, !auto_fold || k <= 1 || idx == 0)
                })
                .collect()
        }
        Group::Topics => {
            // 命令给的组只带 id：先建一份 id → 下标，免得每张卡线性找（一千张就是一百万次比较）。
            let index: HashMap<Id, usize> = inbox.items.iter().enumerate().map(|(n, i)| (i.id, n)).collect();
            let card = |cid: &Id| index.get(cid).copied().map(Entry::Card);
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
                    make(Fold::Topic(name.clone()), name, newest, entries, true)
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

    fn at_noon(d: NaiveDate) -> i64 {
        Local.from_local_datetime(&d.and_hms_opt(12, 0, 0).unwrap()).single().unwrap().timestamp()
    }

    /// 给每个日期放一张卡，按时间分组。
    fn grouped(today: NaiveDate, days: &[NaiveDate]) -> Vec<Drawer> {
        let items: Vec<Item> = days.iter().enumerate().map(|(n, d)| Item { id: Id(n as u128 + 1), title: String::new(), kind: "note".into(), ts: at_noon(*d), text: String::new(), file: None, dest: None, tint: None }).collect();
        let groups = items.iter().zip(days).map(|(i, d)| (Some(d.to_string()), vec![i.id])).collect();
        let inbox = Inbox { waiting: items.len(), items, groups, boards: Vec::new() };
        drawers(&inbox, Group::Created, at_noon(today))
    }

    #[test]
    fn 四个时段平铺_默认全开_只有今天带黄点() {
        // 2026-11-25 周三：周一 11-23、月初 11-01。故意打乱输入顺序，检查各时段内按新到旧排。
        let days = [date(2025, 3, 1), date(2026, 11, 1), date(2026, 11, 23), date(2026, 11, 25), date(2026, 11, 24), date(2026, 11, 22), date(2026, 10, 31)];
        let items: Vec<Item> = days
            .iter()
            .enumerate()
            .map(|(n, d)| Item {
                id: Id(n as u128 + 1),
                title: String::new(),
                kind: "note".into(),
                ts: at_noon(*d),
                text: String::new(),
                file: None,
                dest: (*d == date(2026, 11, 24)).then(|| Dest { region: Id(9), name: "读书".into(), at: [0.0, 0.0] }),
                tint: None,
            })
            .collect();
        let inbox = Inbox { waiting: items.len(), items: items.clone(), groups: Vec::new(), boards: Vec::new() };
        let drs = drawers(&inbox, Group::Created, at_noon(date(2026, 11, 25)));
        let summary: Vec<(&str, usize, bool, bool)> = drs.iter().map(|d| (d.name.as_str(), d.entries.len(), d.fresh, d.suggest)).collect();
        assert_eq!(summary, [("今天", 1, true, false), ("本周", 2, false, true), ("本月", 2, false, false), ("更早", 2, false, false)]);
        // 每一段内部按新到旧。
        assert_eq!(drs[1].entries, [Entry::Card(4), Entry::Card(2)]); // 11-24 在 11-23 前
        assert_eq!(drs[2].entries, [Entry::Card(5), Entry::Card(1)]); // 11-22 在 11-01 前
        assert_eq!(drs[3].entries, [Entry::Card(6), Entry::Card(0)]); // 10-31 在 2025-03-01 前

        // 默认全开；点一下能折起，离开收集盒页忘掉时间线折起、保留主题折起。
        let mut f = Folds::default();
        assert_eq!(drs.iter().map(|d| f.is_open(d)).collect::<Vec<_>>(), [true, true, true, true]);
        f.toggle(&drs[1]);
        assert!(!f.is_open(&drs[1]));
        let topic = Drawer { key: Fold::Topic("读书".into()), name: "读书".into(), date: String::new(), entries: Vec::new(), fresh: false, suggest: false, newest: true };
        f.toggle(&topic);
        assert!(!f.is_open(&topic));
        f.leave();
        assert!(f.is_open(&drs[1]));
        assert!(!f.is_open(&topic));
    }

    #[test]
    fn 空时段不出现_边界按周一和月初切() {
        // 周一当天没有「本周」早先几天：跳过「本周」；只有今天、本月、更早。
        let drs = grouped(date(2026, 11, 23), &[date(2026, 11, 23), date(2026, 11, 22), date(2026, 10, 31)]);
        assert_eq!(drs.iter().map(|d| (d.name.as_str(), d.entries.len())).collect::<Vec<_>>(), [("今天", 1), ("本月", 1), ("更早", 1)]);

        // 12 月 1 日（周二）时，11 月 30 日（周一）属于「本周」；「今天」和「本月」为空不出现。
        let drs = grouped(date(2026, 12, 1), &[date(2026, 11, 30), date(2026, 11, 29)]);
        assert_eq!(drs.iter().map(|d| (d.name.as_str(), d.entries.len())).collect::<Vec<_>>(), [("本周", 1), ("更早", 1)]);

        // 全空时没有时段。
        assert!(grouped(date(2026, 11, 25), &[]).is_empty());

        // 白板也按时间落进对应时段并排新到旧。
        let inbox = Inbox {
            waiting: 1,
            items: vec![Item { id: Id(1), title: String::new(), kind: "note".into(), ts: at_noon(date(2026, 11, 25)) - 60, text: String::new(), file: None, dest: None, tint: None }],
            groups: Vec::new(),
            boards: vec![Board { region: Id(2), name: "白板".into(), count: 2, first: Id(3), ts: at_noon(date(2026, 11, 25)), book: None, frame: None }],
        };
        let drs = drawers(&inbox, Group::Created, at_noon(date(2026, 11, 25)));
        assert_eq!(drs[0].entries, [Entry::Board(0), Entry::Card(0)]);
    }

    #[test]
    fn 超过十六条时保留近期时段展开_本月与更早默认折起且可点击展开() {
        let today = date(2026, 11, 25);
        // 造 17 条跨四个时段的卡（> 16 触发智能折叠：今天 + 本周展开，本月 + 更早折起）。
        let mut days = vec![today; 5];
        days.extend([date(2026, 11, 24); 4]);
        days.extend([date(2026, 11, 10); 4]);
        days.extend([date(2026, 10, 15); 4]);
        assert_eq!(days.len(), 17);

        let drs = grouped(today, &days);
        assert_eq!(drs.len(), 4);
        let mut f = Folds::default();
        assert_eq!(drs.iter().map(|d| f.is_open(d)).collect::<Vec<_>>(), [true, true, false, false]);

        f.toggle(&drs[2]);
        assert!(f.is_open(&drs[2]));
    }
}
