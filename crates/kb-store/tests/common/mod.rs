//! 两个存储测试共用的小工具。

#![allow(dead_code)] // 各测试用到的部分不同

use std::{collections::BTreeMap, fs, path::{Path, PathBuf}};

use kb_domain::{Actor, Change, Id, Node, Note, Operation, Relation, RelationKind, Snapshot, Status};

pub fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-store-test-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    d
}

/// 快照的规范文字：顺序无关的部分排好序，用来比较"一样不一样"。
pub fn canon(s: &Snapshot) -> String {
    let mut nodes: Vec<_> = s.nodes.values().map(|n| format!("{n:?}")).collect();
    let mut rels: Vec<_> = s.relations.iter().map(|r| format!("{r:?}")).collect();
    let mut regions: Vec<_> = s.regions.values().map(|r| format!("{r:?}")).collect();
    nodes.sort();
    rels.sort();
    regions.sort();
    format!("rev {}\n{}\n{}\n{:?}\n{}", s.rev, nodes.join("\n"), rels.join("\n"), s.instances, regions.join("\n"))
}

/// notes 文件夹里每个文件的内容。
pub fn files(vault: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(vault.join("notes"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), fs::read(&p).unwrap()))
        .collect()
}

pub fn note(id: u128, title: &str, body: &str, relations: Vec<(RelationKind, u128)>) -> Note {
    let relations = relations.into_iter().map(|(kind, to)| Relation::new(Id(id), Id(to), kind)).collect();
    Note { node: Node { id: Id(id), kind: "note".into(), status: Status::Draft, title: title.into(), body: body.into(), aliases: vec![] }, relations, props: vec![] }
}

pub fn op(id: &str, changes: Vec<Change>) -> Operation {
    Operation { id: id.into(), actor: Actor::Cli, session: None, expected_rev: None, undoes: Vec::new(), changes }
}

pub fn create(n: Note) -> Change {
    Change::Note { before: None, after: Some(n) }
}

/// 够用的伪随机数，不引依赖。
pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}
