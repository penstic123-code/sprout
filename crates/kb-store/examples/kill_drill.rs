//! 强杀演练（P8 包 ②）：反复让子进程对同一个库连续写（建、改、移、连、删、撤销），
//! 在随机时刻强杀，再打开库核对 Markdown 和 SQLite 一致、能继续写。
//! 用法：cargo run --release -p kb-store --example kill_drill -- [轮数，默认 50] [文件夹]
//! 子进程是自己：kill_drill child <文件夹> <种子>。

use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Duration,
};

use kb_domain::{invert_all, Actor, Change, Id, Instance, Node, Note, OpStatus, Operation, Region, Relation, RelationKind, Status, Store};
use kb_store::{md, Vault};

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("child") {
        return child(Path::new(&args[1]), args[2].parse().unwrap());
    }
    let rounds: usize = args.first().map_or(50, |a| a.parse().unwrap());
    let dir: PathBuf = args.get(1).map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join(format!("kb-kill-drill-{}", std::process::id())));
    let _ = fs::remove_dir_all(&dir);
    let exe = std::env::current_exe().unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ std::process::id() as u64);
    let (mut with_tmp, mut total_ops) = (0, 0);
    for round in 1..=rounds {
        let seed = round as u64 * 7919 + rng.0 % 1000;
        let mut c = Command::new(&exe).args(["child", &dir.to_string_lossy(), &seed.to_string()]).stdout(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(100 + rng.below(900) as u64));
        c.kill().unwrap();
        c.wait().unwrap();
        // 强杀时正好在写文件：留着 .md.tmp。重启后重做会把它改名掉，所以要在 verify 之前数。
        with_tmp += usize::from(fs::read_dir(dir.join("notes")).is_ok_and(|d| d.flatten().any(|e| e.path().extension().is_some_and(|x| x == "tmp"))));
        match verify(&dir) {
            Ok(ops) => {
                total_ops = ops;
                println!("第 {round} 轮：通过（累计 {ops} 条操作）");
            }
            Err(e) => {
                eprintln!("第 {round} 轮：失败：{e}（现场留在 {}）", dir.display());
                std::process::exit(1);
            }
        }
    }
    println!("{rounds} 轮全部通过，累计 {total_ops} 条操作，{with_tmp} 次强杀时留有临时文件");
    let _ = fs::remove_dir_all(&dir);
}

/// 强杀之后核对。返回 op_log 里的操作数。
fn verify(dir: &Path) -> Result<usize, String> {
    let v = Vault::open(dir).map_err(|e| format!("打不开：{e}"))?;
    if v.recovery().is_some() {
        return Err("数据库被判定损坏".into());
    }
    let snap = v.snapshot();
    // op_log 没有卡在 pending 的（打开时已重做）。
    let ops = v.ops_after(0).map_err(|e| e.to_string())?;
    if let Some(p) = ops.iter().find(|o| o.status == OpStatus::Pending) {
        return Err(format!("操作 {} 卡在 pending", p.op.id));
    }
    // 每个节点的文件都在、解析得了、内容和快照一致；没有多出来的文件。
    let mut seen = HashSet::new();
    for e in fs::read_dir(dir.join("notes")).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "md") {
            return Err(format!("多余的文件 {}", p.display()));
        }
        let text = fs::read_to_string(&p).map_err(|e| format!("{}：{e}", p.display()))?;
        let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
        let note = md::parse(&text, &stem).map_err(|e| format!("{} 解析失败：{e}", p.display()))?;
        if snap.nodes.get(&note.node.id) != Some(&note.node) {
            return Err(format!("{} 和快照不一致", p.display()));
        }
        seen.insert(note.node.id);
    }
    if let Some(n) = snap.nodes.keys().find(|k| !seen.contains(k)) {
        return Err(format!("节点 {n} 没有文件"));
    }
    // 关系两边都在；实例指向的笔记和区域都在。
    if let Some(r) = snap.relations.iter().find(|r| !snap.nodes.contains_key(&r.from) || !snap.nodes.contains_key(&r.to)) {
        return Err(format!("关系悬空 {} -> {}", r.from, r.to));
    }
    if let Some(i) = snap.instances.iter().find(|i| !snap.nodes.contains_key(&i.node) || !snap.regions.contains_key(&i.region)) {
        return Err(format!("实例 {} 悬空", i.id));
    }
    // 全文索引和文件对得上。
    for n in snap.nodes.values().take(40) {
        if !v.search(&n.title, 1000).map_err(|e| e.to_string())?.contains(&n.id) {
            return Err(format!("索引里找不到 {}", n.title));
        }
    }
    // 能继续写。
    let probe = note(Id(1 << 100 | ops.len() as u128), "验证".into(), "验证".into(), vec![]);
    let op = Operation { id: format!("verify-{}", ops.len()), actor: Actor::Cli, session: None, expected_rev: None, undoes: Vec::new(), changes: vec![Change::Note { before: None, after: Some(probe) }] };
    v.apply(op).map_err(|e| format!("不能继续写：{e}"))?;
    Ok(ops.len() + 1)
}

fn note(id: Id, title: String, body: String, relations: Vec<Relation>) -> Note {
    Note { node: Node { id, kind: "note".into(), status: Status::Draft, title, body, aliases: vec![] }, relations, props: vec![] }
}

/// 子进程：一直写，直到被杀。
fn child(dir: &Path, seed: u64) {
    let v = Vault::open(dir).unwrap();
    let mut rng = Rng(seed | 1);
    let mut last: Option<String> = None;
    for n in 0u64.. {
        let snap = v.snapshot();
        let ids: Vec<Id> = snap.nodes.keys().copied().collect();
        // 显式关系（双链是从正文解析出来的，不属于笔记自己的关系）。
        let whole = |id: Id| {
            let rels = snap.relations.iter().filter(|r| r.from == id && r.kind != RelationKind::Reference).cloned().collect();
            note(id, snap.nodes[&id].title.clone(), snap.nodes[&id].body.clone(), rels)
        };
        let tag = format!("{seed}x{n}");
        let fresh = Id(((seed as u128) << 64) | (n as u128 + 1));
        let a = (!ids.is_empty()).then(|| ids[rng.below(ids.len())]);
        let kind = if a.is_none() { 0 } else { rng.below(10) };
        let mut undoes = Vec::new();
        let mut changes = Vec::new();
        match (kind, a) {
            (4, Some(a)) => {
                // 移：没有实例就放一个（需要时先建区域）。
                match snap.instances.iter().find(|i| i.node == a) {
                    Some(i) => {
                        let moved = Instance { pos: [rng.below(2000) as f64, rng.below(2000) as f64], ..i.clone() };
                        changes.push(Change::Instance { before: Some(i.clone()), after: Some(moved) });
                    }
                    None => {
                        let region = snap.regions.keys().next().copied().unwrap_or(Id(1 << 90));
                        if snap.regions.is_empty() {
                            changes.push(Change::Region { before: None, after: Some(Region { id: region, name: "板".into(), bounds: [0.0, 0.0, 4000.0, 3000.0], style: None, page: None }) });
                        }
                        changes.push(Change::Instance { before: None, after: Some(Instance { id: fresh, node: a, region, parent: None, pos: [10.0, 10.0], size: None, style: None, pad: None, z: None }) });
                    }
                }
            }
            (3, Some(a)) => {
                // 改正文，有时改名（文件跟着换名）。
                let before = whole(a);
                let mut after = before.clone();
                after.node.body = format!("改过{tag} {}", before.node.body.lines().next().unwrap_or(""));
                if rng.below(3) == 0 {
                    after.node.title = format!("卡{tag}改名");
                }
                changes.push(Change::Note { before: Some(before), after: Some(after) });
            }
            (5, Some(a)) => {
                // 连：给 a 加一条到 b 的语义关系。
                let b = ids[rng.below(ids.len())];
                let before = whole(a);
                let rel = Relation::new(a, b, RelationKind::Semantic("supports".into()));
                if a == b || before.relations.iter().any(|r| r.same_edge(a, b, &rel.kind)) {
                    continue;
                }
                let mut after = before.clone();
                after.relations.push(rel);
                changes.push(Change::Note { before: Some(before), after: Some(after) });
            }
            (6 | 7, Some(a)) => {
                // 删：连同它的实例、别的笔记里指向它的显式关系一起。
                changes.push(Change::Note { before: Some(whole(a)), after: None });
                changes.extend(snap.instances.iter().filter(|i| i.node == a).map(|i| Change::Instance { before: Some(i.clone()), after: None }));
                for o in ids.iter().filter(|o| **o != a) {
                    let before = whole(*o);
                    if before.relations.iter().any(|r| r.to == a) {
                        let mut after = before.clone();
                        after.relations.retain(|r| r.to != a);
                        changes.push(Change::Note { before: Some(before), after: Some(after) });
                    }
                }
            }
            (8 | 9, Some(_)) => {
                // 撤销上一条（只撤最近一条，所以不会和后来的改动冲突）。
                let Some(target) = last.take() else { continue };
                let rec = v.op(&target).unwrap().expect("上一条操作在日志里");
                if rec.status != OpStatus::Done {
                    continue;
                }
                changes = invert_all(&rec.op.changes);
                undoes = vec![target];
            }
            _ => {
                // 建：有时带一条指向别的笔记的双链。
                let link = a.map(|o| format!(" 见 [[{}]]", snap.nodes[&o].title)).unwrap_or_default();
                changes.push(Change::Note { before: None, after: Some(note(fresh, format!("卡{tag}"), format!("正文{tag}{link}"), vec![])) });
            }
        }
        let is_undo = !undoes.is_empty();
        let id = format!("d-{tag}");
        let op = Operation { id: id.clone(), actor: Actor::Cli, session: None, expected_rev: None, undoes, changes };
        if v.apply(op).is_ok() && !is_undo {
            last = Some(id);
        }
    }
}
