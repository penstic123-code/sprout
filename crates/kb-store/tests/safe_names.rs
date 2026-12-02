//! 文件名安全与写入保护：非法标题不会把库锁死；读不了的文件不会被盖掉或删掉；补不完的 pending 被隔离而不是挡住打开。

mod common;

use std::fs;

use common::*;
use kb_domain::{Change, Import, OpStatus, Store};
use kb_store::{Core, Step, Vault};

#[test]
fn awkward_titles_write_and_reopen() {
    let dir = temp("safe-names");
    let titles = ["a\tb", "x\ny", &"长".repeat(300), &"a".repeat(300), "CON", "nul.txt", "末尾点...  ", "😀".repeat(80).as_str()].map(String::from);
    {
        let mut core = Core::open(&dir).unwrap();
        for (i, t) in titles.iter().enumerate() {
            core.apply(&op(&format!("o{i}"), vec![create(note(i as u128 + 1, t, "正文", vec![]))])).unwrap();
        }
    }
    let core = Core::open(&dir).unwrap();
    assert_eq!(files(&dir).len(), titles.len());
    assert_eq!(core.published().load_full().nodes.len(), titles.len());
    for name in files(&dir).keys() {
        assert!(name.encode_utf16().count() <= 110, "{name}");
    }
}

#[cfg(unix)]
fn set_notes_mode(dir: &std::path::Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    let notes = dir.join("notes");
    fs::create_dir_all(&notes).unwrap();
    fs::set_permissions(&notes, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn transient_failure_stays_pending_and_does_not_block() {
    let dir = temp("safe-transient");
    {
        let mut core = Core::open(&dir).unwrap();
        // 造一个"暂时写不进去"：Windows 上临时文件名被文件夹占着，报"拒绝访问"（os error 5）；
        // 类 Unix 上被占着报"是目录"（21，永久错误），所以改成笔记文件夹只读，报"权限不够"（13）。两个都算暂时占用。
        #[cfg(windows)]
        fs::create_dir_all(dir.join(format!("notes/卡.md.{}.tmp", std::process::id()))).unwrap();
        #[cfg(unix)]
        set_notes_mode(&dir, 0o555);
        assert!(core.apply_until(&op("bad", vec![create(note(1, "卡", "x", vec![]))]), Step::Done).is_err());
    }
    let v = Vault::open(&dir).unwrap(); // 打开时试一次，失败也不挡
    let status = |v: &Vault| v.ops_after(0).unwrap().iter().find(|r| r.op.id == "bad").unwrap().status;
    assert_eq!(status(&v), OpStatus::Pending, "留着，不丢");
    // 类 Unix 上"暂时写不进去"是笔记文件夹只读，要放开别的卡才写得进（Windows 上占着临时名不影响别的卡）。
    #[cfg(unix)]
    set_notes_mode(&dir, 0o755);
    v.apply(op("good", vec![create(note(2, "别的", "y", vec![]))])).unwrap();
    assert!(v.snapshot().nodes.values().any(|n| n.title == "别的"));
}

#[test]
fn permanent_failure_is_quarantined() {
    let dir = temp("safe-permanent");
    let mut core = Core::open(&dir).unwrap();
    core.apply_until(&op("bad", vec![create(note(1, "卡", "x", vec![]))]), Step::Logged).unwrap();
    fs::remove_dir_all(dir.join("notes")).unwrap(); // 路径不存在（os error 3）：重试没有用
    assert!(core.apply(&op("g1", vec![create(note(2, "别的", "y", vec![]))])).is_err());
    fs::create_dir_all(dir.join("notes")).unwrap();
    core.apply(&op("g2", vec![create(note(3, "又一篇", "z", vec![]))])).unwrap();
    drop(core);
    let v = Vault::open(&dir).unwrap();
    let status = |id: &str| v.ops_after(0).unwrap().into_iter().find(|r| r.op.id == id).unwrap().status;
    assert_eq!(status("bad"), OpStatus::Failed);
    assert!(v.snapshot().nodes.values().any(|n| n.title == "又一篇"));
}

#[test]
fn non_utf8_file_is_never_overwritten_or_deleted() {
    let dir = temp("safe-gbk");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "甲", "x", vec![]))])).unwrap();
    // 外面把它存成了读不了的内容。
    let gbk: &[u8] = &[0xc4, 0xe3, 0xba, 0xc3, 0xff, 0xfe];
    fs::write(dir.join("notes/甲.md"), gbk).unwrap();
    // 改：被拒绝，文件原样。
    assert!(core.apply(&op("b", vec![Change::Note { before: Some(note(1, "甲", "x", vec![])), after: Some(note(1, "甲", "改", vec![])) }])).is_err());
    assert_eq!(fs::read(dir.join("notes/甲.md")).unwrap(), gbk);
    // 删：同样被拒绝。
    assert!(core.apply(&op("c", vec![Change::Note { before: Some(note(1, "甲", "x", vec![])), after: None }])).is_err());
    assert_eq!(fs::read(dir.join("notes/甲.md")).unwrap(), gbk);
    // 同名新卡：不占读不了的文件，落到「乙 2」之类的别的名字。
    fs::write(dir.join("notes/丙.md"), gbk).unwrap();
    core.apply(&op("d", vec![create(note(3, "丙", "新", vec![]))])).unwrap();
    assert_eq!(fs::read(dir.join("notes/丙.md")).unwrap(), gbk);
    assert!(dir.join("notes/丙 2.md").exists());
}

#[test]
fn delete_does_not_drop_a_fresh_external_edit() {
    let dir = temp("safe-delete");
    let mut core = Core::open(&dir).unwrap();
    core.apply(&op("a", vec![create(note(1, "甲", "x", vec![]))])).unwrap();
    let text = fs::read_to_string(dir.join("notes/甲.md")).unwrap();
    fs::write(dir.join("notes/甲.md"), text.replace("x", "外面改的")).unwrap();
    let mut del = op("b", vec![Change::Note { before: Some(note(1, "甲", "x", vec![])), after: None }]);
    del.expected_rev = Some(core.published().load_full().rev);
    assert!(core.apply(&del).is_err(), "外部改动先收进来，rev 前进，这次按冲突让调用方重来");
    assert!(core.published().load_full().nodes.values().any(|n| n.body.contains("外面改的")));
}

#[test]
fn attachments_with_awkward_names_import() {
    let dir = temp("safe-attach");
    let v = Vault::open(&dir).unwrap();
    let long = format!("{}.png", "图".repeat(200));
    for name in ["a\tb.png", "CON.txt", long.as_str()] {
        let got = v.import_file(Import::Bytes { name, data: b"x" }).unwrap();
        assert!(dir.join("files").join(&got).exists(), "{got}");
        assert!(got.rsplit('.').next().is_some_and(|e| e == "png" || e == "txt"), "扩展名保留：{got}");
    }
}

#[test]
fn late_settle_never_overwrites_a_newer_edit() {
    let dir = temp("safe-newer");
    let (old, new) = (note(1, "卡", "旧", vec![]), note(1, "卡", "新", vec![]));
    {
        let mut core = Core::open(&dir).unwrap();
        fs::create_dir_all(dir.join(format!("notes/卡.md.{}.tmp", std::process::id()))).unwrap(); // 暂时占用（os error 5）
        assert!(core.apply(&op("a1", vec![create(old.clone())])).is_err());
        // 别的写入先触发一次补做：仍占着，进入退避，a1 留着 pending。
        core.apply(&op("x", vec![create(note(2, "别的", "y", vec![]))])).unwrap();
        fs::remove_dir_all(dir.join(format!("notes/卡.md.{}.tmp", std::process::id()))).unwrap();
        // 退避期内再改同一篇：这次写成功，但 a1 还没补。
        core.apply(&op("a2", vec![Change::Note { before: Some(old), after: Some(new) }])).unwrap();
    }
    let core = Core::open(&dir).unwrap(); // 重启补做 a1：不能把旧内容写回去
    assert!(fs::read_to_string(dir.join("notes/卡.md")).unwrap().contains("新"));
    assert_eq!(core.published().load_full().nodes[&kb_domain::Id(1)].body, "新");
}
