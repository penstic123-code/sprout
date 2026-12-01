//! 十万节点基准（不是测试）：生成十万张卡、二十万条关系，量批量写入、打开（含增量索引）、全文搜索、库文件大小。
//! 用法：cargo run --release -p kb-store --example bench [卡数，默认 100000]
//! 数据写在临时文件夹，量完删掉。

use std::{fs, time::Instant};

use kb_domain::{Actor, Change, Id, Node, Note, Operation, Relation, RelationKind, Status, Store};
use kb_store::Vault;

const BATCH: u128 = 1000;

/// 每张卡连向前面两张（卡数 × 2 条语义关系）。
fn card(i: u128) -> Note {
    let relations = [i / 2, i / 3]
        .into_iter()
        .filter(|&to| to >= 1)
        .map(|to| Relation { from: Id(i), to: Id(to), kind: RelationKind::Semantic("supports".into()), source: None, status: Default::default(), note: None })
        .collect();
    let body = format!("第 {i} 张卡。中文全文检索需要单字和双字一起索引，知识库里的笔记会不断变多。记录 {} 与整理 {}。", i % 97, i % 31);
    Note { node: Node { id: Id(i), kind: "note".into(), status: Status::Draft, title: format!("卡片{i}"), body, aliases: vec![] }, relations, props: vec![] }
}

fn mb(path: &std::path::Path) -> f64 {
    fs::metadata(path).map(|m| m.len() as f64 / 1048576.0).unwrap_or(0.0)
}

fn main() {
    let n: u128 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(100_000);
    let dir = std::env::temp_dir().join(format!("kb-bench-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    let vault = Vault::open(&dir).unwrap();
    let t = Instant::now();
    for b in 0..n / BATCH {
        let changes = (b * BATCH + 1..=(b + 1) * BATCH).map(|i| Change::Note { before: None, after: Some(card(i)) }).collect();
        vault.apply(Operation { id: format!("b{b}"), actor: Actor::Cli, session: None, expected_rev: None, undoes: Vec::new(), changes }).unwrap();
    }
    println!("批量写入 {n} 张卡、{} 条关系（{BATCH} 张一批）：{:.1} 秒", n * 2 - 3, t.elapsed().as_secs_f64());
    drop(vault);

    let t = Instant::now();
    let vault = Vault::open(&dir).unwrap();
    println!("再次打开（读全部笔记、增量索引没变的跳过）：{:.1} 秒，快照 {} 张卡", t.elapsed().as_secs_f64(), vault.snapshot().nodes.len());

    for q in ["卡", "检索", "全文检索", "知识库", "记录 5", "卡片77777"] {
        let mut ms: Vec<f64> = (0..20)
            .map(|_| {
                let t = Instant::now();
                vault.search(q, 20).unwrap();
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!("搜索「{q}」：命中 {}，中位 {:.1} ms，最慢 {:.1} ms", vault.search(q, 1_000_000).unwrap().len(), ms[10], ms[19]);
    }
    drop(vault);

    // main 上打开时跑 quick_check（recover.rs）：单独量它在十万卡库上要多久。
    let db = dir.join(".kb").join("kb.sqlite");
    let t = Instant::now();
    let conn = rusqlite::Connection::open(&db).unwrap();
    let ok: String = conn.query_row("PRAGMA quick_check", [], |r| r.get(0)).unwrap();
    println!("PRAGMA quick_check：{ok}，{:.1} 秒", t.elapsed().as_secs_f64());
    drop(conn);

    println!("库文件 {:.0} MB（WAL 另有 {:.0} MB）；笔记文件夹 {} 个文件", mb(&db), mb(&db.with_extension("sqlite-wal")), fs::read_dir(dir.join("notes")).unwrap().count());
    let _ = fs::remove_dir_all(&dir);
}
