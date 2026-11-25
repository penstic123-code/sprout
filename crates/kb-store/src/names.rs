//! 笔记的名字簿：id、文件路径、标题互相查，以及双链 `[[x]]` 指向谁。
//! 解析规则（data.md）：先按路径（文件名去掉 .md，重名笔记靠它区分），再按唯一标题，
//! 都不行就不解析，记成待选，不自动猜。

use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

use kb_domain::Id;

/// 一篇笔记的文件：路径，和最近一次看到（读到或写下）的内容哈希。
/// 哈希相同就是没人改过：自己写的文件触发的监听事件靠它忽略。
pub struct File {
    pub path: PathBuf,
    pub hash: u64,
}

#[derive(Default)]
pub struct Names {
    files: HashMap<Id, File>,
    /// 标题 -> 用了这个标题的笔记。
    titles: HashMap<String, Vec<Id>>,
    /// 文件名（无扩展名）-> 笔记。
    stems: HashMap<String, Id>,
}

pub fn hash(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

impl Names {
    pub fn clear(&mut self) {
        *self = Names::default();
    }

    pub fn file(&self, id: Id) -> Option<&File> {
        self.files.get(&id)
    }

    pub fn files(&self) -> impl Iterator<Item = (Id, &File)> {
        self.files.iter().map(|(id, f)| (*id, f))
    }

    pub fn set_file(&mut self, id: Id, path: PathBuf, hash: u64) {
        self.drop_file(id);
        self.stems.insert(stem(&path), id);
        self.files.insert(id, File { path, hash });
    }

    /// 这个路径上记的笔记，且内容哈希和记的一样（没人改过）。
    pub fn unchanged(&self, path: &Path, hash: u64) -> Option<Id> {
        let id = *self.stems.get(&stem(path))?;
        self.files.get(&id).filter(|f| f.path == path && f.hash == hash).map(|_| id)
    }

    pub fn drop_file(&mut self, id: Id) -> Option<File> {
        let old = self.files.remove(&id)?;
        self.stems.remove(&stem(&old.path));
        Some(old)
    }

    pub fn register(&mut self, id: Id, title: &str) {
        let same = self.titles.entry(title.to_string()).or_default();
        if !same.contains(&id) {
            same.push(id);
        }
    }

    pub fn unregister(&mut self, id: Id, title: &str) {
        if let Some(v) = self.titles.get_mut(title) {
            v.retain(|x| *x != id);
        }
    }

    pub fn resolve(&self, target: &str) -> Option<Id> {
        if let Some(id) = self.stems.get(target) {
            return Some(*id);
        }
        match self.titles.get(target).map(Vec::as_slice) {
            Some([only]) => Some(*only),
            _ => None,
        }
    }
}
