//! 导出后每张卡的文件名，和按它改写双链（design/export.md 第 3 节）。
//! 文件名按存储同一条规则：`file_stem(标题)`，重名按 id 先后依次加 ` 2`、` 3`（不分大小写）。对全库算一次，和这次导哪些卡无关，
//! 所以只导一部分时双链也指得对。

use std::collections::{HashMap, HashSet};

use kb_domain::{link, note::file_stem, Id, Snapshot};

pub struct Names {
    file: HashMap<Id, String>,
    /// 小写的文件名 → 卡（本库的双链先按文件名解析）。
    by_file: HashMap<String, Id>,
    /// 标题 → 这个标题的卡（文件名没对上时按唯一标题解析）。
    by_title: HashMap<String, Vec<Id>>,
}

impl Names {
    pub fn new(snap: &Snapshot) -> Names {
        let mut live: Vec<_> = snap.nodes.values().filter(|n| !n.status.retired()).collect();
        live.sort_by_key(|n| n.id);
        let mut taken = HashSet::new();
        let mut names = Names { file: HashMap::new(), by_file: HashMap::new(), by_title: HashMap::new() };
        for n in live {
            let f = claim(&mut taken, &file_stem(&n.title));
            names.by_file.insert(f.to_lowercase(), n.id);
            names.file.insert(n.id, f);
            names.by_title.entry(n.title.clone()).or_default().push(n.id);
        }
        names
    }

    /// 导出后的文件名（不带 `.md`）；已合并、已取代的卡没有。
    pub fn file(&self, id: Id) -> Option<&str> {
        self.file.get(&id).map(String::as_str)
    }

    /// 本库的解析规则：文件名 → 唯一标题 → 不解析。
    fn resolve(&self, target: &str) -> Option<Id> {
        self.by_file.get(&target.to_lowercase()).copied().or_else(|| match self.by_title.get(target)?.as_slice() {
            [one] => Some(*one),
            _ => None,
        })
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
