//! 数据往返（plan.md 第 10 节）：写入 → 清空索引 → 重建 → 逐项相等；Markdown 写出再读入，字节不变。

mod common;

use std::fs;

use common::*;
use kb_domain::{Change, Id, Instance, Region, RelationKind, Store};
use kb_store::{md, Core, Vault};

#[test]
fn roundtrip() {
    let dir = temp("roundtrip");
    let mut core = Core::open(&dir).unwrap();
    let mut rng = Rng(0x9E3779B97F4A7C15);

    let regions: Vec<u128> = (1..=3).map(|i| 9000 + i).collect();
    let r = |id: u128| Region { id: Id(id), name: format!("白板{id}"), bounds: [0.0, 0.0, 800.0, 600.5], style: None, page: (id == 9003).then(|| "home".into()) };
    core.apply(&op("regions", regions.iter().map(|&id| Change::Region { before: None, after: Some(r(id)) }).collect())).unwrap();

    // 被双链指向的笔记标题唯一；重名的只用来检查文件名后缀，不被链接。
    let mut linkable: Vec<(u128, String)> = Vec::new();
    for i in 1..=40u128 {
        let dup = i % 7 == 3;
        let title = if dup { "重名: 标题?".to_string() } else { format!("L{i} 中文/标题: 第{i}篇") };
        let mut body = format!("第 {i} 篇\n\n```\n[[不是链接]]\n```\n行内 `[[也不是]]` 文字。\n");
        let mut relations = Vec::new();
        for _ in 0..rng.below(3) {
            if let Some((to, t)) = (!linkable.is_empty()).then(|| linkable[rng.below(linkable.len())].clone()) {
                body += &format!("见 [[{t}]]\n");
                let kind = if rng.below(2) == 0 { RelationKind::Semantic("supports".into()) } else { RelationKind::Contains };
                if !relations.iter().any(|(k, x)| *x == to && *k == kind) {
                    relations.push((kind, to));
                }
            }
        }
        // 规范顺序：语义在前，包含在后。
        relations.sort_by_key(|(k, _)| *k == RelationKind::Contains);
        let mut changes = vec![create(note(i, &title, &body, relations))];
        if rng.below(3) > 0 {
            let region = Id(regions[rng.below(3)]);
            let size = (i % 2 == 0).then_some([120.0, 80.25]);
            changes.push(Change::Instance {
                before: None,
                after: Some(Instance { id: Id(5000 + i), node: Id(i), region, parent: None, pos: [i as f64 * 1.5, -(i as f64)], size, style: None, pad: (i % 3 == 0).then_some(1), z: (i % 4 == 0).then_some(i as f64) }),
            });
        }
        core.apply(&op(&format!("op{i}"), changes)).unwrap();
        if !dup {
            linkable.push((i, title));
        }
    }

    let snap = core.published().load_full();
    let want = canon(&snap);
    assert_eq!(snap.nodes.len(), 40);

    // Markdown：读入再写出，字节不变。
    for (name, bytes) in files(&dir) {
        let text = String::from_utf8(bytes).unwrap();
        assert_eq!(md::render(&md::parse(&text, "").unwrap()), text, "{name}");
    }

    // 清空索引表，重新打开，从 Markdown 重建，结果相等。
    drop(core);
    let db = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    db.execute_batch("DELETE FROM node_index; DELETE FROM edge_index; DELETE FROM fts;").unwrap();
    drop(db);
    let core = Core::open(&dir).unwrap();
    assert_eq!(canon(&core.published().load_full()), want);
    drop(core);

    // 重建后的全文搜索可用。
    let vault = Vault::open(&dir).unwrap();
    // 标题含"中文"的 34 篇，加上正文里链接到它们的。
    assert!(vault.search("中文", 100).unwrap().len() >= 34);
    assert_eq!(vault.search("篇", 100).unwrap().len(), 40);
    drop(vault);
    let _ = fs::remove_dir_all(&dir); // Windows 上写入线程晚一点才放开文件，清不掉也不算失败
}

/// 英文数字紧挨汉字也能按英文数字部分搜到（强杀演练发现的分词问题）。
#[test]
fn search_mixed_script() {
    let dir = temp("mixed-search");
    let v = Vault::open(&dir).unwrap();
    v.apply(op("m1", vec![create(note(1, "GPT4很好", "x", vec![]))])).unwrap();
    assert_eq!(v.search("GPT4", 5).unwrap(), vec![Id(1)]);
    assert_eq!(v.search("GPT4很好", 5).unwrap(), vec![Id(1)]);
    drop(v);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn yaml_list_aliases() {
    let text = "---\nid: 00000000000000000000000001\ntitle: 甲\naliases:\n  - 乙\n  - \"丙\"\nkind: note\n---\n";
    assert_eq!(md::parse(text, "甲").unwrap().node.aliases, ["乙", "丙"]);
}

/// Windows 编辑器存的 CRLF、带 BOM 的笔记：认得出 frontmatter，不收编出第二个 id，文件一个字不动；补 id 再撤销还原成原文。
#[test]
fn crlf_and_bom() {
    let dir = temp("crlf-bom");
    let notes = dir.join("notes");
    fs::create_dir_all(&notes).unwrap();
    let crlf = format!("---\r\nid: {}\r\nkind: note\r\ntitle: \"甲\"\r\n---\r\n第一行\r\n第二行\r\n", Id(1));
    let bom = format!("\u{feff}---\nid: {}\nkind: note\ntitle: \"乙\"\n---\n正文\n", Id(2));
    fs::write(notes.join("甲.md"), &crlf).unwrap();
    fs::write(notes.join("乙.md"), &bom).unwrap();
    for _ in 0..2 {
        let core = Core::open(&dir).unwrap();
        let snap = core.published().load_full();
        assert_eq!(snap.nodes.len(), 2);
        assert_eq!(snap.nodes[&Id(1)].body, "第一行\r\n第二行\r\n");
        assert_eq!(snap.nodes[&Id(2)].title, "乙");
        assert_eq!(fs::read_to_string(notes.join("甲.md")).unwrap(), crlf);
        assert_eq!(fs::read_to_string(notes.join("乙.md")).unwrap(), bom);
    }
    let no_id = "\u{feff}---\r\ntags: x\r\n---\r\n正文\r\n";
    let adopted = md::adopt(no_id, Id(3)).unwrap();
    assert_eq!(md::parse(&adopted, "丙").unwrap().node.id, Id(3));
    assert_eq!(md::unadopt(&adopted, Id(3)).unwrap(), no_id);
    let _ = fs::remove_dir_all(&dir);
}

/// 复制一份同 id 的笔记（副本文件名排在原文前面）：不论软件开着还是关着时复制，原文都是正本、一个字不动，副本换新 id、标题跟文件名。
#[test]
fn copied_note() {
    let dir = temp("copied");
    let notes = dir.join("notes");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("c1", vec![create(note(1, "原文", "正文", vec![]))])).unwrap();
    let original = fs::read_to_string(notes.join("原文.md")).unwrap();
    let check = |core: &Core, copies: usize| {
        let snap = core.published().load_full();
        assert_eq!(snap.nodes.len(), 1 + copies);
        assert_eq!(snap.nodes[&Id(1)].title, "原文");
        assert_eq!(fs::read_to_string(notes.join("原文.md")).unwrap(), original);
        let copy = snap.nodes.values().find(|n| n.title == "原文 1").unwrap();
        assert_eq!(md::parse(&fs::read_to_string(notes.join("原文 1.md")).unwrap(), "").unwrap().node.id, copy.id);
    };
    // 开着时复制。
    fs::write(notes.join("原文 1.md"), &original).unwrap();
    core.scan().unwrap();
    check(&core, 1);
    drop(core);
    check(&Core::open(&dir).unwrap(), 1);
    // 关着时复制：重启后按索引里记的路径认正本。
    fs::remove_file(notes.join("原文 1.md")).unwrap();
    Core::open(&dir).unwrap();
    fs::write(notes.join("原文 1.md"), &original).unwrap();
    check(&Core::open(&dir).unwrap(), 1);
    let _ = fs::remove_dir_all(&dir);
}

/// 别的分支给 instance 表多加了列（如 paperdesk 的 form）：主分支更新位置照常写入，且不冲掉多出来的那一列。
#[test]
fn persist_preserves_extra_column() {
    let dir = temp("extra-col");
    let mut core = Core::open(&dir).unwrap();
    let reg = Region { id: Id(10), name: "主白板".into(), bounds: [0.0, 0.0, 800.0, 600.0], style: None, page: None };
    let inst = Instance { id: Id(20), node: Id(1), region: Id(10), parent: None, pos: [10.0, 20.0], size: None, style: None, pad: None, z: None };
    core.apply(&op("init", vec![
        Change::Region { before: None, after: Some(reg) },
        create(note(1, "卡", "正文", vec![])),
        Change::Instance { before: None, after: Some(inst.clone()) },
    ])).unwrap();
    drop(core);

    let db = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    db.execute_batch("ALTER TABLE instance ADD COLUMN form TEXT; UPDATE instance SET form='section'; INSERT OR REPLACE INTO meta VALUES('instance', 3);").unwrap();
    drop(db);

    let mut core = Core::open(&dir).unwrap();
    let moved = Instance { pos: [300.0, 400.0], ..inst.clone() };
    core.apply(&op("move", vec![Change::Instance { before: Some(inst), after: Some(moved.clone()) }])).unwrap();
    assert_eq!(core.published().load_full().instance(Id(20)).unwrap().pos, [300.0, 400.0]);
    drop(core);

    let db = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    let form: Option<String> = db.query_row("SELECT form FROM instance WHERE id=?1", [Id(20).to_string()], |r| r.get(0)).unwrap();
    assert_eq!(form.as_deref(), Some("section"));
    // 别的分支写入只改线型/线色、不带 at 的 bend 行：主分支打开时跳过不崩。
    db.execute(
        "INSERT INTO bend(id,json) VALUES('b1', '{\"from\":\"00000000000000000000000001\",\"to\":\"00000000000000000000000002\",\"kind\":{\"Semantic\":\"related\"},\"style\":\"dashed\",\"tint\":\"sun\"}')",
        [],
    )
    .unwrap();
    drop(db);
    assert!(Core::open(&dir).unwrap().published().load_full().bends.is_empty());
    let _ = fs::remove_dir_all(&dir);
}

/// 废纸篓的两行和不认识的 status 值（paperdesk 写的）：读出再写出字节不变；不认识的值不被读成 draft 后写坏。
#[test]
fn trashed_and_unknown_status_roundtrip() {
    let day = kb_domain::node::date_to_day("2026-11-27").unwrap();
    assert_eq!(kb_domain::node::day_to_date(day), "2026-11-27");
    for (status, want) in [("trashed\ntrashed_at: 2026-11-27", Some(kb_domain::Status::Trashed { at: day })), ("archived", None)] {
        let id = Id(7);
        let text = format!("---\nid: {id}\nkind: note\nstatus: {status}\ntitle: \"甲\"\n---\n正文\n");
        let note = md::parse(&text, "甲").unwrap();
        assert_eq!(want.map_or(kb_domain::Status::Draft, |w| w), note.node.status);
        assert_eq!(md::render(&note), text);
    }
}
