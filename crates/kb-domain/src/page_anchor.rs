//! 编辑页上的笔迹挂在哪（design/editor.md「在页上画」）：挂在一块的某个字上、挂在一块的左右页边，或挂在页顶（标题那一带、空纸）。
//! 笔迹的点是相对挂点的页面单位（逻辑像素），所以字挪到哪、笔迹平移到哪，不用改点。
//! 块怎么认：块的纯文字 + 同样文字的第几个。正文改了（patch）由 `rehome` 把挂点搬到新正文里同一块；
//! 对不上的（别的编辑器改了）按文字相似度找最像的块（`find`），再找不到就留在 `home`、画淡。规则只在这里，命令线程和界面用同一份。

use std::ops::Range;

use serde::{Deserialize, Serialize};

use crate::{markdown::{self, Block, Kind}, Change, Id, Stroke};

/// 相似度低于这个就算这块不在了（字符二元组的 Dice 系数，0–1）。
const SIMILAR: f64 = 0.5;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct PageAnchor {
    /// 画在哪篇笔记上。
    pub note: Id,
    pub at: At,
    /// 画下时挂点在页上的位置（页面单位，相对版心左边、内容顶）。块找不到时笔迹留在这儿（变淡）；挂页顶的就挂在这儿。
    pub home: [f32; 2],
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum At {
    /// 页顶：挂点就是 home，不跟块走。
    Top,
    /// 块里第 char 个字（按 char 数，块的纯文字里）的左上角。
    Text { key: BlockKey, char: u32 },
    /// 块顶、版心的左边或右边。
    Margin { key: BlockKey, right: bool },
    /// 阅读页 PDF 批注：挂在书笔记的第 `page` 页（0-based），点直接存 PDF 页面坐标（pt）。
    Pdf { page: u32 },
}

/// 认块：块的纯文字 + 同样文字的块里第几个（从 0 数）。
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct BlockKey {
    pub text: String,
    pub nth: u32,
}

impl At {
    pub fn key(&self) -> Option<&BlockKey> {
        match self {
            At::Top | At::Pdf { .. } => None,
            At::Text { key, .. } | At::Margin { key, .. } => Some(key),
        }
    }
}

/// 每块的纯文字（find、key 用；调用方按正文版本缓存一份）。空行块没有字，记成一个正文里打不出来的记号：
/// 不和图片、分隔线这些也没有字的块抢序号（nth），也不会被当成"最像"的块认走别的挂点。
pub fn texts(blocks: &[Block]) -> Vec<String> {
    blocks.iter().map(|b| if matches!(b.kind, Kind::Gap { .. }) { GAP.to_string() } else { b.plain() }).collect()
}

/// 空行块在 `texts` 里的记号。空行块不按相似度认（两个空行块字都是空的，会互相认成"最像"），按它是第几个空行块认。
pub const GAP: &str = "\u{0}";

/// 第 i 块的认法。
pub fn key(texts: &[String], i: usize) -> BlockKey {
    BlockKey { text: texts[i].clone(), nth: texts[..i].iter().filter(|t| **t == texts[i]).count() as u32 }
}

/// 这把钥匙现在是第几块：文字和序号都对上的那块；没有就找最像的（相似度够、一样像取离原序号近的）；都不行是 None（变淡）。
pub fn find(texts: &[String], key: &BlockKey) -> Option<usize> {
    let exact = texts.iter().enumerate().filter(|(_, t)| **t == key.text).map(|(i, _)| i).nth(key.nth as usize);
    exact.or_else(|| best(texts, &key.text))
}

/// 正文从 old 改成 new（patch）后，挂点搬到新正文里同一块：块没被改到就按位置认，被改到了按相似度认；
/// 挂在字上的，字号按块里前后没变的部分推（前面加了字往后挪，改到这个字就落在改动开头）。没变或这块已经不在了是 None（不写）。
pub fn rehome(old: &str, new: &str, a: &PageAnchor) -> Option<PageAnchor> {
    let key = a.at.key()?;
    let (ob, nb) = (markdown::parse(old), markdown::parse(new));
    let (ot, nt) = (texts(&ob), texts(&nb));
    let i = find(&ot, key)?;
    let (pre, post) = common(old.as_bytes(), new.as_bytes());
    let src = ob[i].src.clone();
    let grow = new.len() as isize - old.len() as isize;
    let same = |r: Range<usize>| nb.iter().position(|b| b.src == r);
    let unchanged = if src.end <= pre {
        same(src)
    } else if src.start >= old.len() - post {
        same((src.start as isize + grow) as usize..(src.end as isize + grow) as usize)
    } else {
        None
    };
    // 空行块：位置没动就认位置；n 行变了、前面加删了块，按"第几个空行块"认；不比相似度。
    let j = unchanged.or_else(|| if ot[i] == GAP { nt.iter().enumerate().filter(|(_, t)| *t == GAP).map(|(j, _)| j).nth(key.nth as usize) } else { best(&nt, &ot[i]) })?;
    let key = self::key(&nt, j);
    let at = match &a.at {
        At::Text { char, .. } => {
            let (o, n): (Vec<char>, Vec<char>) = (ot[i].chars().collect(), nt[j].chars().collect());
            let (cp, cs) = common(&o, &n);
            let c = *char as usize;
            let c = if c < cp { c } else if c >= o.len() - cs { c + n.len() - o.len() } else { cp };
            At::Text { key, char: c as u32 }
        }
        At::Margin { right, .. } => At::Margin { key, right: *right },
        At::Top | At::Pdf { .. } => unreachable!("无块钥匙的挂点上面已返回"),
    };
    let out = PageAnchor { at, ..a.clone() };
    (out != *a).then_some(out)
}

/// 笔记 note 的正文从 old 改成 new：它页上的笔迹各自搬挂点，要写的 Change（patch 同一次操作里写，一次撤销）。
pub fn follow<'a>(strokes: impl Iterator<Item = &'a Stroke>, note: Id, old: &str, new: &str) -> Vec<Change> {
    strokes
        .filter_map(|s| {
            let a = s.page.as_ref().filter(|a| a.note == note)?;
            let moved = rehome(old, new, a)?;
            Some(Change::Stroke { before: Some(s.clone()), after: Some(Stroke { page: Some(moved), ..s.clone() }) })
        })
        .collect()
}

/// 最像 text 的块（相似度至少 SIMILAR）。
fn best(texts: &[String], text: &str) -> Option<usize> {
    if text == GAP {
        return None;
    }
    texts.iter().enumerate().map(|(i, t)| (i, dice(t, text))).filter(|(_, s)| *s >= SIMILAR).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

/// 两串的共同前缀长、共同后缀长（不重叠）。
fn common<T: PartialEq>(a: &[T], b: &[T]) -> (usize, usize) {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let room = a.len().min(b.len()) - pre;
    let post = a.iter().rev().zip(b.iter().rev()).take(room).take_while(|(x, y)| x == y).count();
    (pre, post)
}

/// 字符二元组的 Dice 系数（相似度 0–1）。shortcut: 两两比对是 O(n·m)，段落级够用；整篇对整篇再换成哈希计数。
fn dice(a: &str, b: &str) -> f64 {
    let pairs = |s: &str| s.chars().collect::<Vec<_>>().windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>();
    let (mut x, y) = (pairs(a), pairs(b));
    if x.is_empty() || y.is_empty() {
        return if a == b { 1.0 } else { 0.0 };
    }
    let total = x.len() + y.len();
    let hit = y.iter().filter(|p| x.iter().position(|q| q == *p).map(|i| x.swap_remove(i)).is_some()).count();
    2.0 * hit as f64 / total as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gap_anchor(nth: u32) -> PageAnchor {
        PageAnchor { note: Id(1), at: At::Margin { key: BlockKey { text: GAP.into(), nth }, right: false }, home: [0.0, 0.0] }
    }

    fn nth_of(doc: &str, a: &PageAnchor) -> Option<(usize, u32)> {
        let t = texts(&markdown::parse(doc));
        let i = find(&t, a.at.key()?)?;
        Some((i, key(&t, i).nth))
    }

    /// 两个空行块字都是记号：重新挂靠按"第几个空行块"，不会因为相似度互相认错；上面的块长高了，笔迹仍在同一个空行块里。
    #[test]
    fn gaps_rehome_by_position() {
        let old = "甲\n\n\n乙\n\n\n\n丙\n";
        let new = "甲\n\n加了两行\n\n\n\n乙\n\n\n\n丙\n";
        let (ob, nb) = (markdown::parse(old), markdown::parse(new));
        assert_eq!(texts(&ob).iter().filter(|t| *t == GAP).count(), 2);
        for nth in 0..2 {
            let a = gap_anchor(nth);
            assert_eq!(nth_of(old, &a).map(|x| x.1), Some(nth));
            // 改动没碰到这个空行块的范围，但块序号变了：按第 nth 个空行块认。
            let moved = rehome(old, new, &a);
            let a2 = moved.as_ref().unwrap_or(&a);
            let (j, n) = nth_of(new, a2).expect("空行块还在");
            assert_eq!(n, nth);
            assert!(matches!(nb[j].kind, Kind::Gap { .. }));
        }
        // 第二个空行块变成 n 行：仍是第二个，不会被认成第一个。
        let newer = old.replace("乙\n\n\n\n丙", "乙\n\n\n\n\n丙");
        let r = rehome(old, &newer, &gap_anchor(1));
        assert!(r.as_ref().is_none_or(|r| r.at.key().is_some_and(|k| k.nth == 1)));
    }
}
