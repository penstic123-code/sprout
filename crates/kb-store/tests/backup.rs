//! 备份往返：库里有一张卡、一条复习记录、一个阅读位置 → 备份 → 恢复到别的文件夹 → 打开 → 笔记、复习状态、阅读位置都一样；
//! 锁和日志不进备份；库开着（WAL 里有没合进主文件的写入）时备份也一致；坏包、旧文件夹被占都报错而不是写半截。

mod common;

use std::{fs, io::Write};

use common::*;
use kb_domain::{recall::{Grade, Review}, Change, Id, Store};
use kb_store::{backup, Vault};

#[test]
fn backup_restores_cards_reviews_and_reading() {
    let dir = temp("backup-src");
    let out = temp("backup-out");
    fs::create_dir_all(&out).unwrap();
    let vault = Vault::open(&dir).unwrap();
    let review = Review { id: Id(77), node: Id(1), card: String::new(), at: 1_700_000_000, grade: Grade::Good, stability: 4.25, difficulty: 6.5, due: 1_700_400_000 };
    vault.apply(op("seed", vec![create(note(1, "备份卡", "正文 备份", vec![])), Change::Review { before: None, after: Some(review.clone()) }])).unwrap();
    vault.set_reading(Id(1), "p12").unwrap();
    fs::create_dir_all(dir.join("files")).unwrap();
    fs::write(dir.join("files/a.bin"), [1u8, 2, 3]).unwrap();
    fs::write(dir.join("settings.toml"), "[look]\nstyle = \"x\"\n").unwrap();

    // 库开着（写入线程拿着连接）就备份：副本经写入线程做。
    let zip = out.join(backup::backup_name("Sprout"));
    backup::backup(&vault, &dir, &zip).unwrap();
    assert!(backup::backup(&vault, &dir, &zip).is_err(), "不覆盖已有的备份");
    let names: Vec<String> = zip::ZipArchive::new(fs::File::open(&zip).unwrap()).unwrap().file_names().map(|n| n.unwrap().into_owned()).collect();
    assert!(names.iter().any(|n| n == ".kb/kb.sqlite") && names.iter().any(|n| n == "notes/备份卡.md") && names.iter().any(|n| n == "files/a.bin") && names.iter().any(|n| n == "settings.toml"));
    assert!(!names.iter().any(|n| n.contains("owner.lock") || n.ends_with("-wal") || n.ends_with("-shm")), "{names:?}");

    let back = backup::restore_dir_for(&zip);
    assert_eq!(backup::restore(&zip, &back).unwrap(), back);
    assert!(backup::restore(&zip, &back).is_err(), "不覆盖已有文件夹");
    let restored = Vault::open(&back).unwrap();
    assert!(restored.recovery().is_none());
    assert_eq!(canon(&restored.snapshot()).split_once('\n').unwrap().1, canon(&vault.snapshot()).split_once('\n').unwrap().1, "笔记、实例、区域一样");
    assert_eq!(restored.last_reviews().unwrap(), vec![review]);
    assert_eq!(restored.readings().unwrap(), vec![(Id(1), "p12".to_string())]);
    assert_eq!(fs::read(back.join("files/a.bin")).unwrap(), [1u8, 2, 3]);
    assert_eq!(files(&back), files(&dir));
}

#[test]
fn bad_zip_is_refused_and_leaves_nothing() {
    let out = temp("backup-bad");
    fs::create_dir_all(&out).unwrap();
    let zip = out.join("x.zip");
    fs::File::create(&zip).unwrap().write_all(b"not a zip").unwrap();
    let to = out.join("x 恢复");
    assert!(backup::restore(&zip, &to).is_err());
    assert!(!to.exists() && !out.join("x 恢复.partial").exists());
}

#[test]
fn backup_into_the_vault_is_refused_and_leaves_nothing() {
    let dir = temp("backup-inside");
    let vault = Vault::open(&dir).unwrap();
    vault.apply(op("seed", vec![create(note(1, "卡", "正文", vec![]))])).unwrap();
    fs::create_dir_all(dir.join("notes/备份")).unwrap();
    for inside in [dir.join("a.zip"), dir.join("notes/备份/a.zip")] {
        let e = backup::backup(&vault, &dir, &inside).unwrap_err();
        assert!(e.contains("知识库里面"), "{e}");
        assert!(!inside.exists());
    }
    assert!(!dir.join("a.zip.partial").exists() && !dir.join("a.db.tmp").exists());
}

/// 备份的是同一个时间点：打包期间写入排队，包里的数据库和笔记文件一致。
#[test]
fn backup_is_one_point_in_time_while_writes_continue() {
    let dir = temp("backup-pit");
    let out = temp("backup-pit-out");
    fs::create_dir_all(&out).unwrap();
    let vault = std::sync::Arc::new(Vault::open(&dir).unwrap());
    vault.apply(op("seed", vec![create(note(1, "起点", "x", vec![]))])).unwrap();
    let writer = {
        let (v, stop) = (vault.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let flag = stop.clone();
        let h = std::thread::spawn(move || {
            let mut n = 2;
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                let _ = v.apply(op(&format!("w{n}"), vec![create(note(n, &format!("写{n}"), "y", vec![]))]));
                n += 1;
            }
        });
        (h, stop)
    };
    let zip = out.join("pit.zip");
    backup::backup(&*vault, &dir, &zip).unwrap();
    writer.1.store(true, std::sync::atomic::Ordering::Relaxed);
    writer.0.join().unwrap();
    let restored = Vault::open(&backup::restore(&zip, &out.join("r")).unwrap()).unwrap();
    // 库里每张卡都有对应的文件，每个文件都有对应的卡：数据库和 notes/ 是同一刻的。
    let titles: std::collections::BTreeSet<String> = restored.snapshot().nodes.values().map(|n| n.title.clone()).collect();
    let on_disk: std::collections::BTreeSet<String> = fs::read_dir(out.join("r/notes")).unwrap().map(|e| e.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(titles, on_disk);
}

/// 同一分钟的两次备份重名：后来的不能踩先来的临时文件。
#[test]
fn a_second_backup_with_the_same_name_does_not_touch_the_running_one() {
    let (dir, out) = (temp("backup-twice-src"), temp("backup-twice-out"));
    fs::create_dir_all(&out).unwrap();
    let vault = Vault::open(&dir).unwrap();
    let zip = out.join("same.zip");
    let part = zip.with_extension("zip.partial");
    fs::write(&part, "先来的还在写").unwrap();
    assert!(backup::backup(&vault, &dir, &zip).is_err());
    assert_eq!(fs::read_to_string(&part).unwrap(), "先来的还在写");
    assert!(!zip.exists());
    drop(vault);
    let _ = (fs::remove_dir_all(&dir), fs::remove_dir_all(&out));
}
