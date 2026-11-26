//! 文档线程的优先队列（design/reading.md 第 7 节）：打开书最先（要页尺寸才能排版），其余按 `Tier` 取最急的一件。
//! 每个客户端交的是"我现在还缺的全部活"，新的一份整个换掉旧的：滚出视野的页就这样被丢掉，不用逐个撤。
//! 同一档里先按客户端先来后到、再按它列表里的顺序（阅读页可以把视野中间的页排在前面）。

use std::collections::VecDeque;

use crate::{Book, Want};

pub(crate) enum Task {
    Open(usize, Book),
    Do(usize, Want),
}

#[derive(Default)]
pub(crate) struct Queue {
    opens: VecDeque<(usize, Book)>,
    /// 每个客户端还没做的活。
    wants: Vec<(usize, Vec<Want>)>,
}

impl Queue {
    pub fn open(&mut self, client: usize, book: Book) {
        self.opens.push_back((client, book));
    }

    pub fn want(&mut self, client: usize, list: Vec<Want>) {
        match self.wants.iter_mut().find(|(c, _)| *c == client) {
            Some((_, l)) => *l = list,
            None => self.wants.push((client, list)),
        }
    }

    pub fn leave(&mut self, client: usize) {
        self.opens.retain(|(c, _)| *c != client);
        self.wants.retain(|(c, _)| *c != client);
    }

    pub fn is_empty(&self) -> bool {
        self.opens.is_empty() && self.wants.iter().all(|(_, l)| l.is_empty())
    }

    pub fn pop(&mut self) -> Option<Task> {
        if let Some((c, b)) = self.opens.pop_front() {
            return Some(Task::Open(c, b));
        }
        let (_, ci, wi) = self
            .wants
            .iter()
            .enumerate()
            .flat_map(|(ci, (_, l))| l.iter().enumerate().map(move |(wi, w)| (w.tier, ci, wi)))
            .min()?;
        let (c, l) = &mut self.wants[ci];
        Some(Task::Do(*c, l.remove(wi)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Job, Tier};
    use std::{path::Path, sync::Arc};

    #[test]
    fn import_yields_and_new_view_replaces_old() {
        let book: Book = Arc::from(Path::new("a.pdf"));
        let w = |page, tier| Want { book: book.clone(), page, job: Job::Text, tier };
        let mut q = Queue::default();
        q.want(1, vec![w(0, Tier::Import), w(1, Tier::Import)]);
        q.want(0, vec![w(5, Tier::Prefetch), w(4, Tier::Visible)]);
        q.open(0, book.clone());
        let next = |q: &mut Queue| match q.pop() {
            Some(Task::Open(..)) => "open".to_string(),
            Some(Task::Do(c, w)) => format!("{c}:{}", w.page),
            None => "none".to_string(),
        };
        assert_eq!([next(&mut q), next(&mut q)], ["open", "0:4"]);
        // 阅读页滚走了：新的一份换掉还没做的第 5 页
        q.want(0, vec![w(9, Tier::Visible)]);
        assert_eq!([next(&mut q), next(&mut q), next(&mut q), next(&mut q)], ["0:9", "1:0", "1:1", "none"]);
    }
}
