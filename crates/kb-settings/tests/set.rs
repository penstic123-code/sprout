//! 设置的写：原子写后读回来一致；文件不存在才当没有，读不了是错（B-S23）。

use std::fs;

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("kb-settings-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn set_then_load_round_trips_and_leaves_no_temp() {
    let d = dir("roundtrip");
    kb_settings::set(&d, &["a", "b"], toml::Value::Integer(7)).unwrap();
    kb_settings::set(&d, &["a", "c"], toml::Value::Integer(8)).unwrap();
    let all = kb_settings::load("[a]\nd = 1", Some(&d)).unwrap();
    let a = all["a"].as_table().unwrap();
    assert_eq!((a["b"].as_integer(), a["c"].as_integer(), a["d"].as_integer()), (Some(7), Some(8), Some(1)));
    assert!(fs::read_dir(&d).unwrap().flatten().all(|e| e.path().extension().is_none_or(|x| x != "tmp")));
}

#[test]
fn unreadable_file_is_an_error_not_defaults() {
    let d = dir("unreadable");
    fs::create_dir(d.join("settings.toml")).unwrap(); // 读它不是 NotFound
    assert!(kb_settings::load("", Some(&d)).is_err());
    assert!(kb_settings::set(&d, &["a"], toml::Value::Integer(1)).is_err());
}
