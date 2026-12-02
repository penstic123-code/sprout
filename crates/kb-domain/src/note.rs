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

/// 文件名主干最多多少个 UTF-16 单位：NTFS 单个名字上限 255 单位，留足 ` 99999`、`.md`、`.md.tmp` 和 `.import-…tmp` 的余地。
const STEM_UNITS: usize = 100;

/// 标题 → 文件名（不带扩展名、不带重名后缀）：换掉 Windows 文件名里不能用的字符（plan.md 3.2）。
/// 存储写笔记、往 files/ 放附件、导入预先算双链的落点，都按这一条规则。
pub fn file_stem(title: &str) -> String {
    // 控制字符（制表符、换行……）在 Windows 文件名里非法，换成空格；首尾的空格由下面去掉。
    let s: String = title.chars().map(|c| if c.is_control() { ' ' } else { BAD_CHARS.iter().find(|b| b.0 == c).map_or(c, |b| b.1) }).collect();
    let mut s = s.trim().trim_end_matches(|c: char| c.is_whitespace() || c == '.').to_string();
    // 按 UTF-16 单位截（NTFS 的上限按这个数）：不能在字符中间断。
    let mut units = 0;
    let cut = s.char_indices().find(|(_, c)| { units += c.len_utf16(); units > STEM_UNITS }).map(|(i, _)| i);
    if let Some(i) = cut {
        s.truncate(i);
        s.truncate(s.trim_end_matches(|c: char| c.is_whitespace() || c == '.').len());
    }
    if s.is_empty() {
        return "未命名".into();
    }
    // Windows 保留设备名（含 `CON.txt` 这种带扩展名的）不能当文件名，补一个下划线。
    let head = s.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    let reserved = matches!(head.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (head.len() == 4 && (head.starts_with("COM") || head.starts_with("LPT")) && head.as_bytes()[3].is_ascii_digit() && head.as_bytes()[3] != b'0');
    if reserved {
        s.push('_');
    }
    s
}
