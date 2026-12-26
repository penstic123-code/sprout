//! 闪卡页的数据：只从命令的回答里读（`decks`、`deck_cards`，design/recall.md「卡包命令」），页面不碰存储。
//! 这里只管把回答读成页面用的样子；回答的字段名只在这个文件里出现。

use kb_domain::{Id, recall::State};
use serde_json::Value;

/// 哪一包：卡包 id；None 是未分类（没有 `deck` 的闪卡，不是笔记）。
pub type DeckKey = Option<Id>;

/// 一份卡的出处：哪一包、`SORTS` 的第几档、新建时间限（回答缓存的键）。
pub type At = (DeckKey, usize, Within);

/// 只要这段时间里新建的卡（`deck_cards` 的 `created`，算在命令里；页面只给档位）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Within {
    #[default]
    All,
    Today,
    Week,
    Month,
}

/// 右栏「未分类」顶上的时间筛选档位和字。
pub const WITHINS: [(Within, &str); 4] = [(Within::All, "全部"), (Within::Today, "今天"), (Within::Week, "近7天"), (Within::Month, "近30天")];

impl Within {
    /// `deck_cards` 的 `created` 参数；全部 = 不写。
    pub fn arg(self) -> Option<&'static str> {
        match self {
            Within::All => None,
            Within::Today => Some("today"),
            Within::Week => Some("week"),
            Within::Month => Some("month"),
        }
    }
}

/// 一个卡包（或未分类）和它的数（都含子卡包）。
#[derive(Clone, Debug, PartialEq)]
pub struct Deck {
    pub key: DeckKey,
    pub title: String,
    /// 生效的区域色名（子卡包继承上层；未分类是 `[recall] inbox_color`）。
    pub color: String,
    /// 自定义封面图片路径（库内相对路径，如 `files/xxx.png`）；None 时使用卡包色渐变 + 线图。
    pub cover: Option<String>,
    pub parent: Option<Id>,
    pub total: usize,
    pub due: usize,
    pub new: usize,
    pub remembered: usize,
    pub suggested: usize,
}

/// 未分类闪卡按来源自动归出的一叠（来自 `deck_cards` 的 `sources`）。
#[derive(Clone, Debug, PartialEq)]
pub struct SourceGroup {
    pub key: String,
    pub kind: String,
    pub title: String,
    pub nodes: Vec<Id>,
}

impl Deck {
    /// 现在可学的张数（已到期 + 未复习过的新卡）。
    pub fn ready(&self) -> usize {
        self.due + self.new
    }
}

/// 一张卡（一篇笔记可以有几张）。
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub node: Id,
    /// 卡键（整篇一张卡时是空串）。
    pub card: String,
    pub question: String,
    pub deck: DeckKey,
    pub state: State,
    /// 下次复习（Unix 秒）；没复习过是 None。
    pub due: Option<i64>,
}

impl Card {
    /// 到期：复习过、下次不晚于 now。新卡不算到期（同 recall.md「状态和评分」）。
    pub fn is_due(&self, now: i64) -> bool {
        self.due.is_some_and(|d| d <= now)
    }
}

/// `decks` 的回答：首页画的全部卡包（未分类在最后，命令一直给）和今天到期、没复习过的总数。顺序照命令给的（建包先后），页面不另排。
/// 这是页面读回答的样子；kb-domain 的 `deck::Decks` 是嵌套规则（能不能放进去），两个不是一回事，别混。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeckList {
    pub list: Vec<Deck>,
    pub due_total: usize,
    pub new_total: usize,
}

impl DeckList {
    pub fn read(v: &Value) -> Self {
        let mut list: Vec<Deck> = v["decks"].as_array().into_iter().flatten().filter_map(|d| deck(d, d["id"].as_str()?.parse().ok())).collect();
        list.extend(deck(&v["inbox"], None));
        DeckList { list, due_total: count(&v["due_total"]), new_total: count(&v["new_total"]) }
    }

    /// 今日复习：全部到期 + 没复习过的新卡（同 `review_queue` 不写包时给的）。
    pub fn ready_total(&self) -> usize {
        self.due_total + self.new_total
    }

    /// 各包尚未加入复习的 AI 草稿总数（首页右栏的入口）。
    pub fn suggested_total(&self) -> usize {
        self.list.iter().map(|d| d.suggested).sum()
    }

    /// 顶层的包（首页的文件夹）：没有上一层的卡包，加上未分类。
    pub fn top(&self) -> impl Iterator<Item = &Deck> {
        self.list.iter().filter(|d| d.parent.is_none())
    }

    /// 一个卡包直接的下一层。
    pub fn subs(&self, parent: Id) -> impl Iterator<Item = &Deck> {
        self.list.iter().filter(move |d| d.parent == Some(parent))
    }

    pub fn get(&self, key: DeckKey) -> Option<&Deck> {
        self.list.iter().find(|d| d.key == key)
    }
}

/// `deck_cards` 的回答里的卡（待收卡不在这里）。
pub fn cards(v: &Value) -> Vec<Card> {
    v["cards"].as_array().into_iter().flatten().filter_map(card).collect()
}

/// `deck_cards` 回答里的自动来源叠（只在未分类时非空）。
pub fn sources(v: &Value) -> Vec<SourceGroup> {
    v["sources"].as_array().into_iter().flatten().filter_map(source_group).collect()
}

fn source_group(v: &Value) -> Option<SourceGroup> {
    let key = v["key"].as_str()?.to_string();
    let kind = v["kind"].as_str().unwrap_or("note").to_string();
    let title = v["title"].as_str()?.to_string();
    let nodes = v["nodes"].as_array()?.iter().filter_map(|n| n.as_str()?.parse::<Id>().ok()).collect();
    Some(SourceGroup { key, kind, title, nodes })
}

fn deck(v: &Value, key: DeckKey) -> Option<Deck> {
    let title = v["title"].as_str().unwrap_or_default().to_string();
    let cover = v["cover"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    Some(Deck {
        key,
        title,
        color: v["color"].as_str()?.to_string(),
        cover,
        parent: v["parent"].as_str().and_then(|p| p.parse().ok()),
        total: count(&v["total"]),
        due: count(&v["due"]),
        new: count(&v["new"]),
        remembered: count(&v["remembered"]),
        suggested: count(&v["suggested"]),
    })
}

fn card(v: &Value) -> Option<Card> {
    let state = match v["state"].as_str()? {
        "new" => State::New,
        "learning" => State::Learning,
        _ => State::Remembered,
    };
    Some(Card {
        node: v["node"].as_str()?.parse().ok()?,
        card: v["card"].as_str().unwrap_or_default().to_string(),
        question: v["question"].as_str().unwrap_or_default().to_string(),
        deck: v["deck"].as_str().and_then(|d| d.parse().ok()),
        state,
        due: v["due"].as_i64(),
    })
}

fn count(v: &Value) -> usize {
    v.as_u64().unwrap_or(0) as usize
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_inbox_sources_from_deck_cards_reply() {
        let n1 = Id(101);
        let n2 = Id(102);
        let v = json!({
            "cards": [],
            "sources": [
                { "key": "book:1", "kind": "book", "title": "认知科学", "nodes": [n1.to_string(), n2.to_string()] },
                { "key": "chat", "kind": "chat", "title": "AI 对话", "nodes": [n2.to_string()] }
            ]
        });
        let got = sources(&v);
        assert_eq!(got, vec![
            SourceGroup { key: "book:1".into(), kind: "book".into(), title: "认知科学".into(), nodes: vec![n1, n2] },
            SourceGroup { key: "chat".into(), kind: "chat".into(), title: "AI 对话".into(), nodes: vec![n2] },
        ]);
    }
}
