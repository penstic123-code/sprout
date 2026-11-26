//! 附件文字进检索（design/inbox.md 5.6）：取完字后引用它的卡搜得到、带文件和页；附件比卡后到、被原地替换也接得上；
//! 派生表重建后仍然搜得到（名字到哈希、文字都在权威表里）。

mod common;

use std::{thread::sleep, time::{Duration, Instant}};

use common::*;
use kb_domain::{
    extract::{FilePage, FileStamp, Page},
    Id, SearchMode, Store,
};
use kb_store::Vault;

fn page(text: &str) -> Page {
    Page { text: text.into(), lines: vec![], engine: "pdfium".into() }
}

const STAMP: FileStamp = FileStamp { size: 1, mtime: 1 };

/// 写入线程异步落盘：等到条件成立（最多几秒）。
fn eventually(what: &str, mut ok: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !ok() {
        assert!(Instant::now() < end, "等不到：{what}");
        sleep(Duration::from_millis(20));
    }
}

fn at(file: &str, page: u32) -> Option<FilePage> {
    Some(FilePage { file: file.into(), page })
}

/// 卡先写下两个附件的链接（文件都还没放进来），附件后到；两个附件的页码撞了，命中要分得清是哪个文件。
#[test]
fn late_attachments_are_searchable_with_file_and_page_and_survive_rebuild() {
    let dir = temp("attach-text");
    let id = Id(7);
    {
        let vault = Vault::open(&dir).unwrap();
        vault.apply(op("c1", vec![create(note(7, "读书笔记", "[甲](<../files/甲.pdf>) [乙](<../files/乙.pdf>)", vec![]))])).unwrap();
        assert!(vault.search("明月", 10).unwrap().is_empty());
        vault.put_extract("files/甲.pdf", STAMP, 1, Some(vec![page("序言"), page("春眠不觉晓")])).unwrap();
        vault.put_extract("files/乙.pdf", STAMP, 2, Some(vec![page("目录"), page("床前明月光\n疑是地上霜")])).unwrap();
        eventually("取完字后搜得到", || vault.search("明月", 10).unwrap() == vec![id]);
        let hit = vault.attachment_hit(id, "明月光").unwrap().unwrap();
        assert_eq!((Some(hit.0), hit.1.as_str()), (at("files/乙.pdf", 1), "床前明月光"));
        let hits = vault.retrieve("明月", 10, SearchMode::Text).unwrap();
        assert_eq!(hits[0].page, at("files/乙.pdf", 1));
        assert_eq!(vault.attachments(Some(id)).unwrap().len(), 2);
        // 原地替换：同一个名字换成新内容，旧文字不再命中
        vault.put_extract("files/乙.pdf", STAMP, 3, Some(vec![page("举头望山月")])).unwrap();
        eventually("替换后旧字搜不到", || vault.search("明月", 10).unwrap().is_empty());
        assert_eq!(vault.search("山月", 10).unwrap(), vec![id]);
        assert_eq!(vault.take_attachment_dirty(), vec![id]);
    }
    // 派生表版本过期：fts_file 等整组重建，名字到哈希和文字从权威表回填
    let c = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    c.execute_batch("UPDATE meta SET v=0 WHERE k='derived';").unwrap();
    drop(c);
    let vault = Vault::open(&dir).unwrap();
    assert_eq!(vault.search("山月", 10).unwrap(), vec![id]);
    assert_eq!(vault.attachment_hit(id, "山月").unwrap().map(|h| h.0), at("files/乙.pdf", 0));
    assert_eq!(vault.extract_stamps().unwrap().len(), 2);
    // 重建的卡也要通知检索线程重看
    assert_eq!(vault.take_attachment_dirty(), vec![id]);
}
