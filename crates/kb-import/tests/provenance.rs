//! 来源记录和"一点都不能丢"：记录跟着 Markdown 走（删库重建不丢）、重复导入给旧卡补记录且一次撤销撤干净、
//! 拖到白板那条路属性不丢、只有来源里的东西库里全有才算重复。

use std::{fs, path::{Path, PathBuf}, sync::Arc};

use kb_command::{Ctx, Engine, Settings as CmdSettings};
use kb_domain::{Actor, Id, Snapshot, Status, Store, origin::{From, Origin}};
use kb_import::{Cancel, Job, Report};
use kb_store::Vault;
use serde_json::{json, Value};

fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kb-origin-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn put(root: &Path, rel: &str, data: &[u8]) {
    let p = root.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, data).unwrap();
}

fn open(dir: &Path) -> (Arc<Vault>, Engine) {
    let store = Arc::new(Vault::open(dir).unwrap());
    (store.clone(), Engine::new(store, CmdSettings::load(None).unwrap()))
}

fn import(store: &Arc<Vault>, engine: &Engine, src: &Path) -> Report {
    let job = Job { store: store.clone(), sources: vec![src.to_path_buf()], status: Status::Confirmed, settings: kb_import::Settings::load(None).unwrap() };
    let mut submit = |args, op| engine.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::User) }).map_err(|e| e.to_string());
    kb_import::run(&job, &mut submit, &Cancel::default(), &mut |_| {}).unwrap()
}

fn origin(snap: &Snapshot, id: Id) -> Option<Origin> {
    Origin::of(snap.props.get(&id)?)
}

fn only(snap: &Snapshot, title: &str) -> Id {
    let hits: Vec<Id> = snap.nodes.values().filter(|n| n.title == title && n.kind != "topic").map(|n| n.id).collect();
    assert_eq!(hits.len(), 1, "「{title}」应该恰好一张");
    hits[0]
}

#[test]
fn origin_is_recorded_survives_rebuild_and_backfill_undoes() {
    let (base, dir) = (temp("src"), temp("vault"));
    let src = base.join("我的 笔记");
    put(&src, "读书/旧 书/甲.md", "---\ntags: [a, b]\n作者: 某人\n---\n甲的正文\n".as_bytes());
    put(&src, "读书/chats.json", br#"[{"name":"talk","created_at":"2025-03-04T12:00:00Z","chat_messages":[{"sender":"human","text":"hi"}]}]"#);
    put(&src, "坏的.md", &[0xff, 0xfe, 0x00]);
    put(&src, "别的.docx", b"x");
    let (store, engine) = open(&dir);
    // 库里原来就有一张和来源一模一样的卡（没有记录）：跳过时给它补上。
    let old = engine.exec("create", json!({ "title": "旧", "body": "旧的正文" }), &Ctx::new(Actor::User)).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
    put(&src, "旧.md", "旧的正文".as_bytes());

    let counts = kb_import::scan(std::slice::from_ref(&src), &|| false);
    assert_eq!((counts.notes, counts.chats, counts.attachments, counts.unknown), (3, 1, 0, 1));
    let r = import(&store, &engine, &src);
    assert_eq!((r.added, r.skipped, r.failures.len(), r.cards.len()), (2, 1, 1, 3), "读不了的那篇只算它自己失败");

    let check = |snap: &Snapshot| {
        let a = origin(snap, only(snap, "甲")).expect("甲有记录");
        assert_eq!((a.from, a.root.as_str(), a.path.as_str()), (From::Folder, "我的 笔记", "读书/旧 书/甲.md"));
        assert_eq!(a.place.len(), 16);
        let chat = origin(snap, only(snap, "talk")).expect("对话有记录");
        assert_eq!((chat.from, chat.path.as_str(), chat.batch.as_str()), (From::Chat, "读书/chats.json", a.batch.as_str()));
        assert!(chat.date.is_some_and(|d| d.starts_with("2025-03-0")));
        assert_eq!(origin(snap, old).expect("旧卡补了记录").path, "旧.md");
        let props = &snap.props[&only(snap, "甲")];
        assert!(props.iter().any(|(k, v)| k == "tags" && v.contains('b')) && props.iter().any(|(k, _)| k == "作者"), "{props:?}");
    };
    check(&store.snapshot());
    // 电脑上的绝对路径不进笔记。
    let where_it_was = base.file_name().unwrap().to_string_lossy().into_owned();
    for f in fs::read_dir(dir.join("notes")).unwrap() {
        let text = fs::read_to_string(f.unwrap().path()).unwrap();
        assert!(!text.contains(&where_it_was), "{text}");
    }
    drop((engine, store));
    fs::remove_file(dir.join(".kb").join("kb.sqlite")).unwrap();
    let (store, engine) = open(&dir);
    check(&store.snapshot());

    // 再导一次：全跳过，记录不改。
    let again = import(&store, &engine, &src);
    assert_eq!((again.added, again.skipped, again.ops.len()), (0, 3, 0));

    // 撤销补记录那一次导入：旧卡回到没有记录，卡本身还在。
    let (src2, dir2) = (temp("src2"), temp("vault2"));
    put(&src2, "旧.md", "旧的正文".as_bytes());
    drop((engine, store));
    let (store, engine) = open(&dir2);
    let old = engine.exec("create", json!({ "title": "旧", "body": "旧的正文" }), &Ctx::new(Actor::User)).unwrap()["id"].as_str().unwrap().parse::<Id>().unwrap();
    let r = import(&store, &engine, &src2);
    assert!(origin(&store.snapshot(), old).is_some());
    for op in r.ops.iter().rev() {
        engine.exec("undo", json!({ "ops": [op] }), &Ctx::new(Actor::User)).unwrap();
    }
    let snap = store.snapshot();
    assert!(snap.nodes.contains_key(&old) && origin(&snap, old).is_none());
}

#[test]
fn same_title_with_different_attachment_or_properties_is_not_a_duplicate() {
    let (a, b, dir) = (temp("dup-a"), temp("dup-b"), temp("dup-vault"));
    for (root, pic, tag) in [(&a, b"\x89PNG one", "甲"), (&b, b"\x89PNG two", "乙")] {
        put(root, "图.png", pic);
        put(root, "日记.md", "![[内页.png]]\n".as_bytes());
        put(root, "内页.png", pic);
        put(root, "标签.md", format!("---\ntags: [{tag}]\n---\n同样的话\n").as_bytes());
        put(root, "目录.md", format!("[[{tag}]]\n").as_bytes());
    }
    let (store, engine) = open(&dir);
    assert_eq!(import(&store, &engine, &a).added, 4);
    let second = import(&store, &engine, &b);
    assert_eq!((second.added, second.skipped), (4, 0), "内容不同的同名文件一个都不能跳过");
    let again = import(&store, &engine, &b);
    assert_eq!((again.added, again.skipped), (0, 4), "同一份再导还是认得出");
    assert_eq!(fs::read_dir(dir.join("files")).unwrap().count(), 4, "同内容的附件不重复放");
}

/// 拖到白板：和批量导入同一套内容处理；库里已有同一篇就还是那一张。
#[test]
fn brought_to_board_keeps_everything() {
    let (src, dir) = (temp("bring"), temp("bring-vault"));
    put(&src, "笔记 一.md", "---\ntitle: 别的名\ntags:\n  - 读书\naliases: [小名]\nrating: 5\n---\n见 [[别处]]\r\n".as_bytes());
    let (store, engine) = open(&dir);
    let files = [src.join("笔记 一.md")];
    let first = kb_import::bring(&*store, &files).pop().unwrap().expect("读得了");
    let steps: Vec<Value> = first.steps;
    engine.exec("batch", json!({ "commands": steps }), &Ctx::new(Actor::User)).unwrap();
    let snap = store.snapshot();
    let node = &snap.nodes[&first.id];
    assert_eq!((node.title.as_str(), node.status, node.aliases.as_slice()), ("笔记 一", Status::Confirmed, ["小名".to_string()].as_slice()));
    let props = &snap.props[&first.id];
    for key in ["ob_title", "tags", "rating"] {
        assert!(props.iter().any(|(k, _)| k == key), "缺 {key}：{props:?}");
    }
    assert_eq!(origin(&snap, first.id).unwrap().from, From::File);
    let again = kb_import::bring(&*store, &files).pop().unwrap().expect("读得了");
    assert_eq!((again.id, again.steps.len()), (first.id, 0), "同一篇：还是那张，没有要写的");
}

/// 投递口删原件之前，东西一定已经在库里。
#[test]
fn drop_box_keeps_what_it_cannot_take() {
    let dir = temp("box-vault");
    let (store, engine) = open(&dir);
    let engine = Arc::new(engine);
    put(&dir, "inbox/乱码.md", &[0xff, 0xfe, 0x00]);
    put(&dir, "inbox/认不出.json", b"{\"a\":1}");
    put(&dir, "inbox/收到.md", "投进来的".as_bytes());
    let e = engine.clone();
    let settings = kb_import::Settings::load(None).unwrap();
    let watching = kb_import::watch(store.clone(), &dir, &settings, move |args, op| e.exec("batch", args, &Ctx { op, ..Ctx::new(Actor::User) }).map_err(|e| e.to_string())).unwrap();
    let start = std::time::Instant::now();
    while dir.join("inbox/收到.md").exists() && start.elapsed().as_secs() < 20 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    drop(watching);
    let snap = store.snapshot();
    assert_eq!(origin(&snap, only(&snap, "收到")).unwrap().from, From::Drop);
    assert!(dir.join("inbox/乱码.md").exists() && dir.join("inbox/认不出.json").exists());
}
