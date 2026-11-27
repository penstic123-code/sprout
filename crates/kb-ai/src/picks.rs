//! 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」「目标白板」）：选中的卡 / 框的内容，和星芒钮选的目标白板。
//! 变成同一条消息里的 `Block::Picks`：`ids` 给界面画小片，`text` 只给模型看。内容读发话那一刻的快照，写进消息后不再变（请求前缀才稳定）。

use kb_command::{canvas_summary, shorten, Settings};
use kb_domain::{board, Block, Id, Snapshot, Store};
use serde::Deserialize;

/// 目标白板那一句的几种写法（数据，不写在代码里）。
const TARGET: &str = include_str!("../../../assets/prompts/target.toml");

#[derive(Deserialize)]
struct Lines {
    session: String,
    new: String,
    main: String,
    board: String,
}

/// 这一条让 AI 在哪块白板干活（星芒钮）。跨消息一直有效，由界面每条都带上。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    /// 没选：这次会话自己的演示板（第一次要用时开，以后每轮接着用）。
    #[default]
    Session,
    /// 另开一块演示板（这一条里第一次 `demo_step` 开，之后这一条都用它）。
    NewDemo,
    /// 主白板：命令设置 `[space] default_board` 那块区域的根空间。
    Main,
    /// 一块已有的白板：区域、框实例、演示板枢纽卡都行（kb-domain `board::space` 认）。
    Board(Id),
}

#[derive(Clone, Debug, Default)]
pub struct Picks {
    /// 发话时选中的实例（卡）/ 区域（框）。
    pub ids: Vec<Id>,
    pub target: Target,
}

impl Picks {
    /// 选中的内容（卡 = 标题 + 正文；框 = 名字 + 里面的卡的概要，同白板概要 `canvas_summary`；已经不在快照里的 id 略过），末尾一句目标白板。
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
        let lines: Lines = toml::from_str(TARGET).expect("assets/prompts/target.toml 写坏了");
        let fill = |t: &str, name: &str, id: String| t.replace("{name}", name).replace("{id}", &id);
        out.push(match self.target {
            Target::Session => lines.session,
            Target::NewDemo => lines.new,
            Target::Main => fill(&lines.main, &settings.space.default_board, String::new()),
            // 目标白板已经没了（删了、保留后换了身份）：退回会话演示板那一句，demo_step 也照这样退（demo_step.rs）。
            Target::Board(id) => board::space(snap, id).map_or(lines.session, |(_, name)| fill(&lines.board, &name, id.to_string())),
        });
        out.join("\n")
    }

    /// 这条消息的 Picks 块；长 id 换成短编号（同白板概要）。
    pub(crate) fn block(&self, store: &dyn Store, settings: &Settings) -> Result<Block, String> {
        let text = shorten(&self.text(&store.snapshot(), settings), store)?;
        Ok(Block::Picks { ids: self.ids.clone(), text })
    }
}
