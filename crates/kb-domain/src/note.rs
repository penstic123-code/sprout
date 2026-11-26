//! 笔记：一个 Markdown 文件的完整内容（plan.md 3.2）。
//! `Node` 是画面用的部分；frontmatter 里的语义关系和包含也属于这个文件，所以一起放这里。
//! 文件写入和 `Change` 都以整篇笔记为单位。

use serde::{Deserialize, Serialize};

use crate::{Node, Relation};

/// 知识库里放笔记文件的文件夹（相对知识库根）。存储层在这里读写，图片的相对写法也按它解析（`image.rs`）。
pub const NOTES_DIR: &str = "notes";

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Note {
    pub node: Node,
    /// 从这篇笔记出发的 Semantic 和 Contains 关系（`from` 都是本节点）。
    /// 规范顺序：Semantic 在前，Contains 在后；写文件和读文件都按这个顺序。
    pub relations: Vec<Relation>,
    /// 属性：frontmatter 里不在 `node::RESERVED_KEYS` 的普通字段（design/properties.md）。
    /// 不画，所以不在 `Node` 里；快照里放在 `Snapshot::props`，和关系一样按笔记 id 存。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub props: Props,
}

/// (名, 原文)，按文件里的先后。原文是冒号后面的文字连同缩进的续行，写回一字不改；
/// 类型读的时候认（kb-command `props.rs`）。
pub type Props = Vec<(String, String)>;

const BAD_CHARS: [(char, char); 9] = [('\\', '＼'), ('/', '／'), (':', '：'), ('*', '＊'), ('?', '？'), ('"', '＂'), ('<', '＜'), ('>', '＞'), ('|', '｜')];

/// 标题 → 文件名（不带扩展名、不带重名后缀）：换掉 Windows 文件名里不能用的字符（plan.md 3.2）。
/// 存储写笔记、往 files/ 放附件、导入预先算双链的落点，都按这一条规则。
pub fn file_stem(title: &str) -> String {
    let s: String = title.chars().map(|c| BAD_CHARS.iter().find(|b| b.0 == c).map_or(c, |b| b.1)).collect();
    let s = s.trim().trim_end_matches('.');
    if s.is_empty() { "未命名".into() } else { s.into() }
}
