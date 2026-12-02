//! 笔记文件名 = 标题（plan.md 3.2）：字符换法归 `kb_domain::note::file_stem`，这里管重名加后缀。

use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

use kb_domain::{note::file_stem, Id};

use crate::md;

/// 导入预定下的文件名（id → 名字，不带 `.md`）：全库给笔记起文件名的只有这个文件，预定也在这里。
/// 导入的双链在建卡前就要写成最终的 `[[名 2]]`，所以名字先占住；占住期间别的卡（用户或 AI 同时新建的同标题卡）`pick` 绕开它，
/// 占名的卡落盘时 `pick` 给它预定的那个。只在写入线程上用，所以"查磁盘 + 占名"和"写文件"不会交错。
#[derive(Default)]
pub struct Reserved {
    by_id: HashMap<Id, String>,
    /// 小写：Windows 的文件名不分大小写。
    stems: HashSet<String>,
}

impl Reserved {
    /// 给 `id` 占一个文件名：第一个磁盘上没有、也没人占的 `标题`、`标题 2`……；同一个 id 再占返回原来的。
    pub fn claim(&mut self, dir: &Path, id: Id, title: &str) -> String {
        if let Some(s) = self.by_id.get(&id) {
            return s.clone();
        }
        let base = file_stem(title);
        let stem = (1..)
            .map(|n| if n == 1 { base.clone() } else { format!("{base} {n}") })
            .find(|s| !self.stems.contains(&s.to_lowercase()) && !dir.join(format!("{s}.md")).exists())
            .expect("无限序列");
        self.stems.insert(stem.to_lowercase());
        self.by_id.insert(id, stem.clone());
        stem
    }

    /// 这些卡已经落盘了，名字不用再占（文件本身挡着别人）。
    pub fn release(&mut self, ids: impl IntoIterator<Item = Id>) {
        for id in ids {
            if let Some(s) = self.by_id.remove(&id) {
                self.stems.remove(&s.to_lowercase());
            }
        }
    }
}

/// 这篇笔记该写到哪：先看有没有预定的名字；没有就是第一个"空着、没被别人占、或者里面已经是同一个 id"的 `标题.md`、`标题 2.md`……
/// 同一个 id 总是落在同一个位置，所以重做写入是幂等的。
/// `claim`：内容被它认可的文件也算空位（撤销收编留下的原文，重做时要写回同一个文件名）。
pub fn pick(dir: &Path, id: Id, title: &str, reserved: &Reserved, claim: impl Fn(&str) -> bool) -> PathBuf {
    // 只有"不存在"才算空位：读不出来的（GBK 等非 UTF-8 的用户文件、被占用、没权限）里面可能有用户的内容，绝不能当空位写下去。
    let free = |p: &PathBuf| match std::fs::read_to_string(p) {
        Err(e) => e.kind() == std::io::ErrorKind::NotFound,
        Ok(t) => md::parse(&t, "").is_ok_and(|n| n.node.id == id) || claim(&t),
    };
    let own = reserved.by_id.get(&id).map(|s| dir.join(format!("{s}.md"))).filter(&free);
    own.unwrap_or_else(|| {
        let base = file_stem(title);
        (1..)
            .map(|n| dir.join(if n == 1 { format!("{base}.md") } else { format!("{base} {n}.md") }))
            .find(|p| free(p) && !reserved.stems.contains(&stem_of(p)))
            .expect("无限序列")
    })
}

fn stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
