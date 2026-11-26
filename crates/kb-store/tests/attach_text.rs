//! 附件文字进检索（design/inbox.md 5.6）：取完字后引用它的卡搜得到、带页；派生表重建后仍然搜得到（文字在权威表 extract 里）。

mod common;

use std::{thread::sleep, time::{Duration, Instant}};

use common::*;
use kb_domain::{extract::Page, fnv64_bytes, Id, Import, Store};
use kb_store::Vault;

fn page(text: &str) -> Page {
    Page { text: text.into(), lines: vec![], engine: "pdfium".into() }
}

/// 写入线程异步落盘：等到条件成立（最多几秒）。
fn eventually(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < end, "等不到：{what}");
        sleep(Duration::from_millis(20));
    }
}

#[test]
fn attachment_text_is_searchable_and_survives_rebuild() {
    let dir = temp("attach-text");
    let data = b"%PDF fake";
    let id = Id(7);
    {
        let vault = Vault::open(&dir).unwrap();
        let name = vault.import_file(Import::Bytes { name: "书.pdf", data }).unwrap();
        let body = format!("[书](<../files/{name}>)");
        vault.apply(op("c1", vec![create(note(7, "读书笔记", &body, vec![]))])).unwrap();
        // 还没取字：搜不到
        assert!(vault.search("明月", 10).unwrap().is_empty());
        vault.put_extract(fnv64_bytes(data), vec![page("序言"), page("床前明月光\n疑是地上霜")]).unwrap();
        eventually("取完字后搜得到", || vault.search("明月", 10).unwrap() == vec![id]);
        assert_eq!(vault.attachment_hit(id, "明月").unwrap().map(|h| h.0), Some(1));
        assert_eq!(vault.attachments(Some(id)).unwrap()[0].pages.len(), 2);
        assert_eq!(vault.take_attachment_dirty(), vec![id]);
    }
    // 派生表版本过期：fts_file 等整组重建，文字从 extract 回填
    let c = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    c.execute_batch("UPDATE meta SET v=0 WHERE k='derived';").unwrap();
    drop(c);
    let vault = Vault::open(&dir).unwrap();
    assert_eq!(vault.search("明月", 10).unwrap(), vec![id]);
    assert_eq!(vault.attachment_hit(id, "明月").unwrap().map(|h| h.0), Some(1));
    // 重建的卡也要通知检索线程重看
    assert_eq!(vault.take_attachment_dirty(), vec![id]);
}
