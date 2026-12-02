//! 把一次操作里改后的笔记写成 Markdown 文件（core.rs 第 4 步的写文件部分）。
//! 批量导入时一次几百上千篇，逐篇写在 Windows 上每篇几毫秒（建文件、杀毒扫描），所以按文件名分组并行写：
//! 同一个文件名的在一组里按顺序写，`filename::pick` 才看得到组里前一篇刚占的位置；不同文件名互不相干。

use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}};

use kb_domain::{Id, Note};
use rayon::prelude::*;

use super::{stem, write_atomic};
use crate::{err::Res, filename::{self, Reserved}, md};

/// 写好的一篇：id、文件、文件内容（调用方拿去登记名字簿）。按 `notes` 的顺序返回。
/// `declined`：撤销收编时还原的原文（哈希，当时的 id）。只有同一个 id 重做时，那个文件名才算空位（filename::pick 的 claim）。
pub fn notes(dir: &Path, notes: &[&Note], declined: &HashSet<(i64, Id)>, reserved: &Reserved) -> Res<Vec<(Id, PathBuf, String)>> {
    let mut groups: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, n) in notes.iter().enumerate() {
        groups.entry(family(&n.node.title)).or_default().push(i);
    }
    let groups: Vec<Vec<usize>> = groups.into_values().collect();
    let done: Vec<(usize, (Id, PathBuf, String))> = groups
        .par_iter()
        .map(|g| g.iter().map(|&i| Ok((i, one(dir, notes[i], declined, reserved)?))).collect::<Res<Vec<_>>>())
        .collect::<Res<Vec<_>>>()?
        .into_iter()
        .flatten()
        .collect();
    let mut out: Vec<Option<(Id, PathBuf, String)>> = (0..notes.len()).map(|_| None).collect();
    for (i, w) in done {
        out[i] = Some(w);
    }
    Ok(out.into_iter().flatten().collect())
}

/// 分组键：可能落到同一个文件的标题必须在一组里顺序写，否则两组并行时都看见空位、抢同一个文件，后写的盖掉先写的。
/// 两种会撞：`pick` 给重名的「A」编号时占「A 2.md」，正好是标题「A 2」的文件名；Windows 的文件名不分大小写。
fn family(title: &str) -> String {
    let s = kb_domain::note::file_stem(title).to_lowercase();
    match s.rsplit_once(' ') {
        Some((head, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => head.to_string(),
        _ => s,
    }
}

fn one(dir: &Path, note: &Note, declined: &HashSet<(i64, Id)>, reserved: &Reserved) -> Res<(Id, PathBuf, String)> {
    let target = filename::pick(dir, note.node.id, &note.node.title, reserved, |t| declined.contains(&(kb_domain::fnv64(t) as i64, note.node.id)));
    // pick 只会选"不存在"或"读得出且是这篇"的位置；别的读不出的情况（刚被别处占用）报错，不当成没有。
    let existing = match fs::read_to_string(&target) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(crate::err::fail(format!("读不了 {}：{e}", target.display()))),
    };
    // 磁盘上已经是这篇（外部修改：文件本来就是用户写的）就不动，免得改掉用户的排版。
    if let Some(t) = existing.as_ref().filter(|t| md::parse(t, &stem(&target)).is_ok_and(|n| n == *note)) {
        return Ok((note.node.id, target, t.clone()));
    }
    let extra = existing.as_deref().map(md::unparsed_relations).unwrap_or_default();
    let t = md::render_with_extra_relations(note, &extra);
    write_atomic(&target, &t)?;
    Ok((note.node.id, target, t))
}
