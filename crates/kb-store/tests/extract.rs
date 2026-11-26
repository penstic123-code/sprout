//! 取出的文字 extract（design/inbox.md 5.5）：写进去重开还在、派生表升级不丢；往 files/ 放文件时通知取文字排队。

mod common;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use common::*;
use kb_domain::{
    extract::{FileStamp, Page},
    Import, Store,
};
use kb_store::Vault;

#[test]
fn extract_survives_reopen_and_derived_upgrade() {
    let dir = temp("extract");
    let pages = vec![
        Page { text: "床前明月光\n疑是地上霜".into(), lines: vec![[72.0, 700.0, 270.0, 22.0], [72.0, 660.0, 270.0, 22.0]], engine: "pdfium".into() },
        Page { text: String::new(), lines: vec![], engine: "ocr:zh-Hans-CN".into() },
    ];
    let hash = u64::MAX - 7; // 存成 INTEGER，高位为 1 的哈希也要原样回来
    {
        let vault = Vault::open(&dir).unwrap();
        let seen = Arc::new(Mutex::new(Vec::<PathBuf>::new()));
        let s = seen.clone();
        vault.on_import(move |p| s.lock().unwrap().push(p.to_path_buf()));
        let name = vault.import_file(Import::Bytes { name: "页.png", data: b"png" }).unwrap();
        assert_eq!(*seen.lock().unwrap(), vec![dir.join("files").join(&name)]);
        assert!(!vault.has_extract(hash).unwrap());
        vault.put_extract(&format!("files/{name}"), FileStamp { size: 3, mtime: 9 }, hash, Some(pages.clone())).unwrap();
    } // drop 等写入线程做完排着的活
    // 派生表版本过期：索引表整组重建，extract 不跟着丢
    let c = rusqlite::Connection::open(dir.join(".kb/kb.sqlite")).unwrap();
    c.execute_batch("UPDATE meta SET v=0 WHERE k='derived';").unwrap();
    drop(c);
    let vault = Vault::open(&dir).unwrap();
    assert!(vault.has_extract(hash).unwrap());
    assert_eq!(vault.extract(hash).unwrap(), pages);
    assert_eq!(vault.extract_stamps().unwrap().into_values().collect::<Vec<_>>(), vec![FileStamp { size: 3, mtime: 9 }]);
}
