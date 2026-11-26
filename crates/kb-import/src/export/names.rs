//! 导出后每张卡的文件名，和按它改写双链（design/export.md 第 3 节）。
//! 文件名就是库里真实的文件名（`Store::file_stems`）：谁先写下谁占 `名.md`，不是按 id 重排，所以按旧 id 导入的同名卡导出后双链也指得对；
//! 解析规则同存储（`link::resolve`）。对全库算一次，和这次导哪些卡无关，所以只导一部分时双链也指得对。

use std::collections::{HashMap, HashSet};

use kb_domain::{link, Id, Snapshot};

pub struct Names {
    file: HashMap<Id, String>,
    /// 文件名 → 卡（本库的双链先按文件名解析，大小写照存储：区分）。
    by_file: HashMap<String, Id>,
    /// 标题 → 这个标题的卡（文件名没对上时按唯一标题解析）。
    by_title: HashMap<String, Vec<Id>>,
}

impl Names {
    /// `stems`：库里每篇笔记真实的文件名；已合并、已取代的卡不导。
    pub fn new(snap: &Snapshot, stems: HashMap<Id, String>) -> Names {
        let mut names = Names { file: HashMap::new(), by_file: HashMap::new(), by_title: HashMap::new() };
        for n in snap.nodes.values() {
            names.by_title.entry(n.title.clone()).or_default().push(n.id);
        }
        for (id, f) in stems {
            names.by_file.insert(f.clone(), id);
            if snap.nodes.get(&id).is_some_and(|n| !n.status.retired()) {
                names.file.insert(id, f);
            }
        }
        names
    }

    /// 导出后的文件名（不带 `.md`）；已合并、已取代的卡没有。
    pub fn file(&self, id: Id) -> Option<&str> {
        self.file.get(&id).map(String::as_str)
    }

    /// 本库的解析规则：文件名 → 唯一标题 → 不解析。
    fn resolve(&self, target: &str) -> Option<Id> {
        link::resolve(self.by_file.get(target).copied(), self.by_title.get(target).map_or(&[], Vec::as_slice))
    }

    /// 正文里解析得到、且导出后的文件名和写的不一样的双链，只改目标那一段（`#小节`、`|别名` 不动）；其余原样。
    pub fn relink(&self, body: &str) -> String {
        let mut out = String::with_capacity(body.len());
        let mut at = 0;
        for r in link::targets(body) {
            let t = &body[r.clone()];
            if let Some(new) = self.resolve(t).and_then(|id| self.file(id)).filter(|f| *f != t) {
                out.push_str(&body[at..r.start]);
                out.push_str(new);
                at = r.end;
            }
        }
        out.push_str(&body[at..]);
        out
    }
}

/// 占一个名字：`base`、`base 2`、`base 3`……里第一个没被占的（比较不分大小写：Windows 的文件名不分）。白板文件名也用它。
pub fn claim(taken: &mut HashSet<String>, base: &str) -> String {
    (1..)
        .map(|n| if n == 1 { base.to_string() } else { format!("{base} {n}") })
        .find(|c| taken.insert(c.to_lowercase()))
        .expect("无限序列")
}
