//! 聊天列表里从快照派生的几张表（AI 建的卡的小条、整理结果展开的行、待收卡的当前样子）：只在快照版本、条目、主题、展开状态变了才重算，
//! 别的帧直接沿用——之前每帧整库扫一遍（`deck::cards` 全卡扫描加排序、按标题线性找卡、解析区域色的 TOML）。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_theme::Theme;

use super::{links::Links, model::{self, Entry, Suggestion}};

/// 一张卡的小条：（卡名，区域名，区域色）。
pub type Row = (String, String, Option<[f32; 4]>);

/// 什么变了就要重算：快照版本、条目的 epoch（同一 epoch 只追加）、条目数、待收卡问题总数（追加会改已有的那条）、主题版本、展开的整理结果。
#[derive(PartialEq)]
struct Key {
    rev: u64,
    epoch: u64,
    entries: usize,
    asks: usize,
    theme: u64,
    open: (usize, u128),
}

pub struct Derived {
    key: Key,
    /// 每条条目的小条（不是建卡 / 演示条的是空）。
    pub cards: Vec<Row>,
    /// 整理结果展开后的行：（在 result 卡列表里的序号，卡名，区域名，区域色）。
    pub result_rows: Vec<Vec<(usize, String, String, Option<[f32; 4]>)>>,
    /// 待收卡每条的（笔记 id，收下了没有）和对应的卡名。
    pub suggested: Vec<Vec<(Id, bool)>>,
    pub suggest_titles: Vec<Vec<String>>,
}

impl Derived {
    /// 取当前的表：key 没变就是上次算的。
    pub fn get<'a>(slot: &'a mut Option<Self>, entries: &[Entry], epoch: u64, open: &HashSet<Id>, snap: &Snapshot, theme: &Theme, links: &mut Links) -> &'a Self {
        let asks = entries.iter().map(|e| if let Entry::Suggest(t) = e { t.iter().filter(|s| matches!(s, Suggestion::Short(_) | Suggestion::Card(_))).count() } else { 0 }).sum();
        let key = Key { rev: snap.rev, epoch, entries: entries.len(), asks, theme: theme.version, open: (open.len(), open.iter().fold(0, |a, i| a ^ i.0)) };
        if slot.as_ref().is_none_or(|d| d.key != key) {
            *slot = Some(Self::build(key, entries, open, snap, theme, links));
        }
        slot.as_ref().expect("刚算过")
    }

    fn build(key: Key, entries: &[Entry], open: &HashSet<Id>, snap: &Snapshot, theme: &Theme, links: &mut Links) -> Self {
        let cards = entries
            .iter()
            .map(|e| match e {
                // 板名：认得出的白板按 kb-domain board.rs 取；演示板保留后不再是演示板，退回枢纽卡的标题。
                Entry::Demo { board, .. } => {
                    let name = kb_domain::board::space(snap, *board).map(|(_, n)| crate::board_picker::shown(snap, &n).to_string()).or_else(|| snap.nodes.get(board).map(|n| n.title.clone())).unwrap_or_default();
                    (name, String::new(), None)
                }
                Entry::Tool { name, brief } if model::is_card_tool(name, brief.as_deref()) => card_row(brief.as_deref(), snap, theme),
                _ => Default::default(),
            })
            .collect();
        // 动过的卡里还在的（已删的卡不列，数字仍是那一轮的记录），行带着它在 `cards` 里的序号。
        let result_rows = entries
            .iter()
            .map(|e| match e {
                Entry::Result { cards, message, .. } if open.contains(message) => cards.iter().enumerate().filter(|(_, c)| snap.nodes.contains_key(c)).map(|(k, c)| { let (t, r, col) = card_row(Some(&c.to_string()), snap, theme); (k, t, r, col) }).collect(),
                _ => Vec::new(),
            })
            .collect();
        // 直接读创建的笔记，不扫描全库。
        let suggested: Vec<Vec<(Id, bool)>> = entries.iter().map(|e| if let Entry::Suggest(t) = e { model::suggest_rows(t, links, snap) } else { Vec::new() }).collect();
        let suggest_titles = entries.iter().zip(&suggested).map(|(e, v)| if let Entry::Suggest(_) = e { v.iter().map(|(n, _)| snap.nodes.get(n).map(|n| n.title.clone()).unwrap_or_default()).collect() } else { Vec::new() }).collect();
        Self { key, cards, result_rows, suggested, suggest_titles }
    }
}

/// 一张卡在聊天里的小条要显示的：（卡名，所在区域名，区域色）。brief 是卡片 id 或标题（`model::card_ref`）。
fn card_row(brief: Option<&str>, snap: &Snapshot, theme: &Theme) -> Row {
    let (title, region) = model::card_ref(brief, snap);
    let name = region.and_then(|r| snap.regions.get(&r)).map(|r| crate::board_picker::shown(snap, &r.name).to_string()).unwrap_or_default();
    (title, name, region.and_then(|r| crate::region_color::solid(theme, snap, r)).map(|c| c.0))
}
