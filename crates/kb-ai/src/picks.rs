//! 用户发话时随这句附上的东西（design/ai-demo.md「AI 读选中」「目标白板」）：选中的卡 / 框的内容，和星芒钮选的目标白板。
//! 变成同一条消息里的 `Block::Picks`：`ids` 给界面画小片，`text` 只给模型看。内容读发话那一刻的快照，写进消息后不再变（请求前缀才稳定）。

use kb_command::{selected_lines, shorten, Settings};
use kb_domain::{board, Block, Id, Snapshot, Store};
use serde::Deserialize;

/// 目标白板那一句的几种写法（数据，不写在代码里）。
const TARGET: &str = include_str!("../../../assets/prompts/target.toml");

#[derive(Deserialize)]
struct Lines {
    new: String,
    main: String,
    board: String,
}

/// 这一条让 AI 在哪块白板干活（星芒片）：界面每条都带上。用户没钉住时就是眼前那块（kb-app chat/target.rs），
/// 所以白板概要的"当前白板"和这一句永远是同一块，AI 不会拿到两块打架的白板。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// 另开一块演示板（这一条里第一次 `demo_step` 开，之后这一条都用它）。
    NewDemo,
    /// 主白板 = 主地图本身（根空间；kb-command `main_board`），不是哪一块区域。
    Main,
    /// 一块已有的白板：区域、子白板、独立地图、演示板枢纽卡都行（kb-domain `board::space` 认）。
    Board(Id),
}

impl Target {
    /// 白板概要写哪块（kb-command `canvas_summary` 认的白板地址）：主白板是主地图那块区域；新演示板还没有，不写。
    pub fn board(self, snap: &Snapshot, settings: &Settings) -> Option<Id> {
        match self {
            Target::NewDemo => None,
            Target::Main => kb_command::main_board(snap, settings).map(|s| s.region()),
            Target::Board(id) => Some(id),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Picks {
    /// 发话时附上的节点（跨页卡片）、实例（白板上的卡）或区域（框）。
    pub ids: Vec<Id>,
    /// None = 不在软件里说的（整理、命令行）：没有目标白板那一句，概要也不写哪块。
    pub target: Option<Target>,
}

impl Picks {
    /// 选中的内容（写法归 kb-command `selected_lines`，和外部工具看到的一样），末尾一句目标白板。
    fn text(&self, snap: &Snapshot, settings: &Settings) -> String {
        let mut out = selected_lines(snap, settings, &self.ids);
        let lines: Lines = toml::from_str(TARGET).expect("assets/prompts/target.toml 写坏了");
        let fill = |t: &str, name: &str, id: String| t.replace("{name}", name).replace("{id}", &id);
        let main = || fill(&lines.main, board::main_name(snap), String::new());
        out.extend(self.target.map(|t| match t {
            Target::NewDemo => lines.new.clone(),
            Target::Main => main(),
            // 目标白板已经没了（删了、保留后换了身份）：退回主地图那一句（界面也会把片退回跟随）。
            Target::Board(id) => board::space(snap, id).map_or_else(main, |(_, name)| fill(&lines.board, &name, id.to_string())),
        }));
        out.join("
")
    }

    /// 这条消息的 Picks 块；长 id 换成短编号（同白板概要）。
    pub(crate) fn block(&self, store: &dyn Store, settings: &Settings) -> Result<Block, String> {
        let text = shorten(&self.text(&store.snapshot(), settings), store)?;
        Ok(Block::Picks { ids: self.ids.clone(), text })
    }
}
