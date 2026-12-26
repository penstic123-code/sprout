//! 往返：在临时文件夹里造一个小 Obsidian 库 → 导入 → 笔记、双链、附件、主题卡都在；再导一次不翻倍；
//! 中途取消留下整批、库一致；关掉重开、删掉数据库从 Markdown 重建，导入的卡都还在。

use std::{fs, path::{Path, PathBuf}, sync::Arc};

use kb_command::{Ctx, Engine, Settings as CmdSettings};
use kb_domain::{Actor, Node, Snapshot, Status, Store};
use kb_import::{Cancel, Event, Job, Report};
use kb_store::Vault;
use serde_json::json;

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-import-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

/// 一个小 Obsidian 库：两层文件夹、双链（带别名、小节、路径）、图片和 PDF 嵌入、坏链、没人引用的图片，
/// 加上该跳过的 `.obsidian/` 和 `.canvas`。
fn source(root: &Path) {
    put(root, ".obsidian/app.json", b"{}");
    put(root, "board.canvas", b"{}");
    put(root, "甲.md", "---\nstatus: 进行中\ntags:\n  - 读书\naliases:\n  - A\n---\n见 [[乙]] 和 [[子/丙|别名]]。\n\n![[cup.png]]\n\n![[书.pdf]]\n\n[[不存在]]\n".as_bytes());
    put(root, "子/乙.md", "乙的正文，回到 [[甲#小节]]。\n".as_bytes());
    put(root, "子/丙.md", "丙的正文\n".as_bytes());
    put(root, "附件/cup.png", b"\x89PNG fake");
    put(root, "附件/书.pdf", b"%PDF-1.4 fake");
    put(root, "附件/孤.png", b"\x89PNG lonely");
}

struct Lib {
    store: Arc<Vault>,
    engine: Engine,
}

fn open(dir: &Path) -> Lib {
    let store = Arc::new(Vault::open(dir).unwrap());
    Lib { engine: Engine::new(store.clone(), CmdSettings::load(None).unwrap()), store }
}

fn import(lib: &Lib, _dir: &Path, src: &Path, chunk: usize, cancel_after: Option<usize>) -> Report {
    let mut settings = kb_import::Settings::load(None).unwrap();
    settings.chunk = chunk;
    let job = Job { store: lib.store.clone(), sources: vec![src.to_path_buf()], status: Status::Confirmed, settings };
    let cancel = Cancel::default();
    let mut submit = |args, op| lib.engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::Cli) }).map_err(|e| e.to_string());
    let flag = cancel.clone();
    kb_import::run(&job, &mut submit, &cancel, &mut |e| {
        if let (Event::Progress { done, .. }, Some(n)) = (e, cancel_after) {
            if done >= n {
                flag.cancel();
            }
        }
    })
    .unwrap()
}

fn titled<'a>(snap: &'a Snapshot, title: &str, kind: &str) -> &'a Node {
    let mut hits = snap.nodes.values().filter(|n| n.title == title && n.kind == kind);
    let n = hits.next().unwrap_or_else(|| panic!("没有 {kind} 卡「{title}」"));
    assert!(hits.next().is_none(), "{kind} 卡「{title}」不止一张");
    n
}

#[test]
fn obsidian_round_trip() {
    let (src, dir) = (temp("src"), temp("vault"));
    source(&src);
    let lib = open(&dir);
    // 库里先有一张「丙」：导入的那篇落在「丙 2.md」，指向它的双链要写成 [[丙 2]]。
    lib.engine.exec("create", json!({ "title": "丙", "body": "原来就有" }), &Ctx::new(Actor::Cli)).unwrap();

    let r = import(&lib, &dir, &src, 2, None);
    assert_eq!((r.created, r.cancelled, r.failed.as_deref()), (6, false, None), "甲乙丙、孤、两个主题");
    assert_eq!(r.ops.len(), 2, "四个单元（主题卡跟着成员）、每批两个");

    let check = |snap: &Snapshot| {
        let a = titled(snap, "甲", "note");
        assert_eq!(a.status, Status::Confirmed);
        assert_eq!(a.aliases, ["A"]);
        for want in ["[[乙]]", "[[丙 2|别名]]", "![](<../files/cup.png>)", "[书](<../files/书.pdf>)", "[[不存在]]"] {
            assert!(a.body.contains(want), "甲的正文缺 {want}：{}", a.body);
        }
        let props = &snap.props[&a.id];
        assert!(props.iter().any(|(k, v)| k == "ob_status" && v.trim() == "进行中"), "{props:?}");
        assert!(props.iter().any(|(k, v)| k == "tags" && v.contains("读书")), "{props:?}");
        assert!(titled(snap, "乙", "note").body.contains("[[甲#小节]]"));
        let c = snap.nodes.values().find(|n| n.title == "丙" && n.body.starts_with("丙的正文")).expect("导入的丙");
        let lonely = titled(snap, "孤", "photo");
        assert!(!snap.nodes.values().any(|n| n.title == "cup" || n.title == "书"), "被引用的附件不单独成卡");
        let sub = titled(snap, "子", "topic");
        let mut members: Vec<_> = snap.members(sub.id).collect();
        members.sort();
        let mut want = vec![titled(snap, "乙", "note").id, c.id];
        want.sort();
        assert_eq!(members, want);
        assert_eq!(snap.members(titled(snap, "附件", "topic").id).collect::<Vec<_>>(), [lonely.id]);
    };
    check(&lib.store.snapshot());
    for f in ["cup.png", "书.pdf", "孤.png"] {
        assert!(dir.join("files").join(f).is_file(), "files/{f}");
    }
    assert!(dir.join("notes").join("丙 2.md").is_file());

    // 同一个库再导一次：全是已有的，不翻倍。
    let again = import(&lib, &dir, &src, 200, None);
    assert_eq!((again.created, again.skipped), (0, 4), "主题卡不再新建，也不重复连");

    // 关掉重开；再删掉数据库，从 Markdown 重建。
    drop(lib);
    check(&open(&dir).store.snapshot());
    fs::remove_file(dir.join(".kb").join("kb.sqlite")).unwrap();
    check(&open(&dir).store.snapshot());
}

#[test]
fn cancel_keeps_whole_batches() {
    let (src, dir) = (temp("src-cancel"), temp("vault-cancel"));
    source(&src);
    let lib = open(&dir);
    let r = import(&lib, &dir, &src, 2, Some(2));
    assert!(r.cancelled);
    assert_eq!((r.created, r.ops.len()), (3, 1), "停在第一批之后：丙、乙，和「子」主题卡");
    let notes = |snap: &Snapshot| snap.nodes.values().filter(|n| n.status == Status::Confirmed).count();
    let snap = lib.store.snapshot();
    assert_eq!(notes(&snap), 2);
    let mut members: Vec<_> = snap.members(titled(&snap, "子", "topic").id).collect();
    members.sort();
    let mut want = vec![titled(&snap, "乙", "note").id, snap.nodes.values().find(|n| n.title == "丙" && n.body.starts_with("丙的正文")).unwrap().id];
    want.sort();
    assert_eq!(members, want, "中途取消，已建的卡也连着文件夹的主题卡");
    // 取消后的库照常能接着导：剩下的补上，已有的跳过。
    let rest = import(&lib, &dir, &src, 200, None);
    assert_eq!((rest.created, rest.skipped), (3, 2), "甲、孤和「附件」主题卡；丙乙已有，已连在「子」里");
    drop(lib);
    assert_eq!(notes(&open(&dir).store.snapshot()), 4, "主题卡是草稿，确认的是甲乙丙孤");
}

/// 导入预定了「丙.md」之后、第一批写入之前，别处新建一张同标题的卡：它让到「丙 2.md」，导入的丙照预定落在「丙.md」，甲里的 [[丙]] 没指错。
#[test]
fn reserved_name_survives_concurrent_create() {
    let (src, dir) = (temp("race-src"), temp("race-vault"));
    put(&src, "甲.md", "见 [[丙]]\n".as_bytes());
    put(&src, "丙.md", "导入的丙\n".as_bytes());
    let lib = open(&dir);
    let job = Job { store: lib.store.clone(), sources: vec![src.clone()], status: Status::Confirmed, settings: kb_import::Settings::load(None).unwrap() };
    let mut first = true;
    let mut submit = |args, op| {
        if std::mem::take(&mut first) {
            lib.engine.exec("create", json!({ "title": "丙", "body": "半路新建" }), &Ctx::new(Actor::Cli)).unwrap();
        }
        lib.engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::Cli) }).map_err(|e| e.to_string())
    };
    let r = kb_import::run(&job, &mut submit, &Cancel::default(), &mut |_| {}).unwrap();
    assert_eq!(r.failed, None);
    let on_disk = |f: &str| fs::read_to_string(dir.join("notes").join(f)).unwrap();
    assert!(on_disk("丙.md").contains("导入的丙"));
    assert!(on_disk("丙 2.md").contains("半路新建"));
}

#[test]
fn epub_import_creates_book_card_and_copies_file() {
    let (src, dir) = (temp("epub-src"), temp("epub-vault"));
    let epub_bytes = b"PK\x03\x04fake-epub-archive";
    let epub_file = src.join("三体.epub");
    fs::create_dir_all(&src).unwrap();
    fs::write(&epub_file, epub_bytes).unwrap();

    let counts = kb_import::scan(std::slice::from_ref(&epub_file), &|| false);
    assert_eq!(counts.attachments, 1);
    assert_eq!(counts.unknown, 0);

    let lib = open(&dir);
    let r = import(&lib, &dir, &epub_file, 20, None);
    assert_eq!((r.created, r.failed.as_deref()), (1, None));

    let snap = lib.store.snapshot();
    let card = titled(&snap, "三体", "source");
    assert_eq!(card.body, "[三体](<../files/三体.epub>)\n");
    assert_eq!(kb_domain::media::attached(&card.body), ["files/三体.epub"]);
    assert_eq!(kb_domain::extract::format("三体.EPUB"), Some(kb_domain::extract::Format::Epub));

    let copied = dir.join("files").join("三体.epub");
    assert!(copied.is_file());
    assert_eq!(fs::read(&copied).unwrap(), epub_bytes);
    assert!(dir.join("notes").join("三体.md").is_file());

    // 同一本 EPUB 再导一次：判重跳过，不重复建卡。
    let again = import(&lib, &dir, &epub_file, 20, None);
    assert_eq!((again.created, again.skipped), (0, 1));
}
