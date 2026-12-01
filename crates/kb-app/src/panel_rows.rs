//! “闪卡待复习”“最近在读”两种面板的原料：卡包到期数（`decks` 命令的回答）和读到哪（`Request::Reading` 的回答）都不在快照里，
//! 页面收下存在这里，出视图时和待确认提议一起变成 `Given` 递给出数函数。这里只有读回答和排成行。

use std::sync::Arc;

use kb_domain::{
    prop::Value,
    view::{Chip, Given, Pending, Row},
    Id, Snapshot,
};

use crate::recall_page::DeckList;

/// 手里的原料；换了内容 `serial` 加一（出数按它判断要不要重算，不逐帧比内容）。
#[derive(Clone, Default)]
pub struct Material {
    pub serial: u64,
    pub decks: Arc<DeckList>,
    /// (书卡, 读到第几页)，最近读的在前。
    pub reading: Arc<[(Id, u32)]>,
}

impl Material {
    pub fn set_decks(&mut self, decks: DeckList) {
        if *self.decks != decks {
            (self.decks, self.serial) = (Arc::new(decks), self.serial + 1);
        }
    }

    pub fn set_reading(&mut self, reading: Vec<(Id, u32)>) {
        if *self.reading != *reading {
            (self.reading, self.serial) = (reading.into(), self.serial + 1);
        }
    }

    pub fn given(&self, snap: &Snapshot, waiting: Arc<[Pending]>) -> Given {
        // 只列顶层的包（含子包的数）和未分类：它们的到期数加起来就是今天到期总数。
        let due = self.decks.top().filter(|d| d.due > 0).map(|d| Row {
            id: d.key.unwrap_or(Id(0)),
            title: d.title.clone(),
            props: vec![text("state", format!("{} 张", d.due)), text("count", d.due.to_string())],
            chip: Some(Chip { title: String::new(), region: None, tint: Some(d.color.clone()) }),
            ..Row::default()
        });
        let reading = self.reading.iter().filter_map(|&(id, page)| {
            let book = snap.nodes.get(&id).filter(|n| !n.status.retired())?;
            Some(Row { id, title: book.title.clone(), props: vec![text("state", format!("第 {page} 页"))], ..Row::default() })
        });
        Given { waiting, due: due.collect(), reading: reading.collect() }
    }
}

fn text(key: &str, v: String) -> (String, Value) {
    (key.into(), Value::Text(v))
}

/// `readings` 的回答。位置不是页码的（CFI）跳过：现在只有 PDF 阅读页在记。
pub fn read_marks(v: &serde_json::Value) -> Vec<(Id, u32)> {
    let one = |m: &serde_json::Value| Some((m["book"].as_str()?.parse().ok()?, m["position"].as_str()?.parse().ok()?));
    v.as_array().into_iter().flatten().filter_map(one).collect()
}
