//! 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」「演示钮」）：选中的卡 / 框的内容，和开了"演示"钮时那句要开演示板的要求。
//! 变成同一条消息里的 `Block::Picks`：`ids` 给界面画小片，`text` 只给模型看。内容读发话那一刻的快照，写进消息后不再变（请求前缀才稳定）。

use kb_command::{canvas_summary, shorten, Settings};
use kb_domain::{Block, Id, Snapshot, Store};

/// 演示钮开着时追加给模型的那句要求（数据，不写在代码里）。
const DEMO_ASK: &str = include_str!("../../../assets/prompts/demo_ask.md");

#[derive(Clone, Debug, Default)]
pub struct Picks {
    /// 发话时选中的实例（卡）/ 区域（框）。
    pub ids: Vec<Id>,
    /// 演示钮开着：这一轮要用演示板回答。
    pub demo: bool,
}

impl Picks {
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty() && !self.demo
    }

    /// 选中的内容：卡 = 标题 + 正文；框 = 名字 + 里面的卡的概要（同白板概要，`canvas_summary`）。已经不在快照里的 id 直接略过。
    fn text(&self, snap: &Snapshot, settings: &Settings) -> String {
        let mut out: Vec<String> = Vec::new();
        for &id in &self.ids {
            if let Some(r) = snap.regions.get(&id) {
                out.push(format!("选中的框「{}」（id {id}）：", r.name));
                out.extend(canvas_summary(snap, settings, Some(id), settings.summary.max_items).into_iter().skip(1));
            } else if let Some(n) = snap.instance(id).and_then(|i| snap.nodes.get(&i.node)) {
                out.push(format!("选中的卡「{}」（id {}）：", n.title, n.id));
                out.extend(n.body.lines().map(String::from));
            }
        }
        if self.demo {
            out.push(DEMO_ASK.trim().to_string());
        }
        out.join("\n")
    }

    /// 这条消息的 Picks 块；长 id 换成短编号（同白板概要）。
    pub(crate) fn block(&self, store: &dyn Store, settings: &Settings) -> Result<Block, String> {
        let text = shorten(&self.text(&store.snapshot(), settings), store)?;
        Ok(Block::Picks { ids: self.ids.clone(), text })
    }
}
