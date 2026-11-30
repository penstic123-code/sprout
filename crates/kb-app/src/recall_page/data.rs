//! 闪卡页的数据：只从命令的回答里读（`decks`、`deck_cards`，design/recall.md「卡包命令」），页面不碰存储。
//! 这里只管把回答读成页面用的样子；回答的字段名只在这个文件里出现。

use kb_domain::{Id, recall::State};
use serde_json::Value;

/// 哪一包：卡包 id；None 是收集盒（没有 `deck` 的闪卡，不是笔记）。
pub type DeckKey = Option<Id>;

/// 一个卡包（或收集盒）和它的数（都含子卡包）。
#[derive(Clone, Debug, PartialEq)]
pub struct Deck {
    pub key: DeckKey,
    pub title: String,
    /// 生效的区域色名（子卡包继承上层；收集盒是 `[recall] inbox_color`）。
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

    /// 卡片创建时间（Unix 秒，从 ULID 节点 id 提取）。
    pub fn created_ts(&self) -> i64 {
        (self.node.millis() / 1000) as i64
    }
}

/// `decks` 的回答：首页画的全部卡包（收集盒在最后）和今天到期总数。顺序照命令给的（建包先后），页面不另排。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Decks {
    pub list: Vec<Deck>,
    pub due_total: usize,
}

impl Decks {
    pub fn read(v: &Value) -> Self {
        let mut list: Vec<Deck> = v["decks"].as_array().into_iter().flatten().filter_map(|d| deck(d, d["id"].as_str()?.parse().ok())).collect();
        // 未归属任何卡包的闪卡统一归到"未分类"，避免和顶部导航栏的"收集盒"混淆。
        list.extend(deck(&v["inbox"], None).filter(|_| v["inbox"].is_object()).map(|d| Deck { title: "未分类".into(), ..d }));
        Decks { list, due_total: count(&v["due_total"]) }
    }

    /// 顶层的包（首页的文件夹）：没有上一层的卡包，加上收集盒。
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
