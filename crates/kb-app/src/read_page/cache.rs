//! 从快照里读出的书和摘录标记的缓存：快照没换版（`rev`）就不重扫（data.rs 的函数每次要走完全部节点和关系）。
//! 最近读过的顺序变了（`readings` 回信）调 `forget`。交出去的是 `Arc`，调用方拿着它再借 `&mut ReadPage` 也不冲突。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};

use super::data::{self, Book, Mark};

#[derive(Default)]
pub(super) struct Cache {
    rev: Option<u64>,
    books: Option<Arc<Vec<Book>>>,
    marks: Option<(Id, Arc<Vec<Mark>>)>,
}

impl Cache {
    /// 快照换了版就全丢。
    fn sync(&mut self, snap: &Snapshot) {
        if self.rev != Some(snap.rev) {
            *self = Self { rev: Some(snap.rev), ..Self::default() };
        }
    }

    pub fn books(&mut self, snap: &Snapshot, recent: &[Id]) -> Arc<Vec<Book>> {
        self.sync(snap);
        self.books.get_or_insert_with(|| Arc::new(data::books(snap, recent))).clone()
    }

    pub fn marks(&mut self, snap: &Snapshot, book: Id) -> Arc<Vec<Mark>> {
        self.sync(snap);
        match &self.marks {
            Some((b, m)) if *b == book => m.clone(),
            _ => {
                let m = Arc::new(data::marks(snap, book));
                self.marks = Some((book, m.clone()));
                m
            }
        }
    }

    /// 最近读过的顺序变了：书的排序要重算（标记不受影响）。
    pub fn forget(&mut self) {
        self.books = None;
    }
}
