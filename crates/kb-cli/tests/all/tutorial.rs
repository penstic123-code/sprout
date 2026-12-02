//! 教程库（design/tutorial.md）：`kb <空文件夹> tutorial` 能建成，区域、卡、收集盒里的卡都在；非空文件夹拒绝。

use std::process::Command;

use kb_domain::Store;
use kb_store::Vault;

use crate::common::{remove, temp};

#[test]
fn tutorial_builds_into_an_empty_folder_and_refuses_a_used_one() {
    let dir = temp("tutorial");
    let kb = |d: &std::path::Path| Command::new(env!("CARGO_BIN_EXE_kb")).arg(d).arg("tutorial").output().unwrap();
    let first = kb(&dir);
    assert!(first.status.success(), "{}", String::from_utf8_lossy(&first.stderr));
    {
        let snap = Vault::open(&dir).unwrap().snapshot();
        let frames = snap.nodes.values().filter(|n| n.kind == kb_domain::board::KIND).count();
        let cards = snap.nodes.values().filter(|n| n.kind == kb_domain::node::NOTE).count();
        // 20 个区域（含两层子白板）里至少 20 块框；一百张左右练习卡 + 3 张收集盒卡；传送门是组件，不算卡。
        assert!(frames >= 20, "区域太少：{frames}");
        assert!(cards >= 90, "卡太少：{cards}");
        assert!(snap.components.values().any(|c| c.kind == kb_domain::portal::KIND), "没有传送门");
        assert!(snap.nodes.values().any(|n| n.title == "枇杷"), "自动链接的练习卡没了");
    }
    let again = kb(&dir);
    assert!(!again.status.success(), "非空文件夹必须拒绝");
    remove(dir);
}
