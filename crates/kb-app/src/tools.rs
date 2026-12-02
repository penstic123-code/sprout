//! 开发工具的入口（只在 `--features shots` 的构建里有，正式程序不编进去）：假数据窗口、离屏基准、离屏截图。
//! 三样都不挂检索和取文字（不下载模型、不补算向量、不 OCR），离屏的也不起文档线程（截图自己在 shots.rs 起）。

use std::sync::Arc;

use kb_store::Feed;

use crate::{cli::Cli, themes::Files};

/// 命令行要的是开发工具就跑完它返回 true；否则 false，由 main 走正常窗口。
pub fn run(cli: &Cli, files: Files) -> Result<(), Files> {
    let bench = cli.has("--bench");
    let shots = cli.values("--shots");
    if !(cli.has("--fake") || bench || shots.is_some()) {
        return Err(files);
    }
    // 截图开库就要用：临时库里新建的卡 id 按计数出，两遍的图才一样（kb-command ids.rs）。
    if shots.is_some() {
        kb_command::fix_for_shots();
    }
    let (feed, vault) = if cli.has("--fake") {
        let count = cli.value("--nodes").and_then(|n| n.parse().ok()).unwrap_or(crate::fake::COUNT);
        (Arc::new(Feed::new(crate::fake::snapshot(count))), None)
    } else {
        let folder = cli.folder.clone().unwrap_or_else(crate::vault::dev_folder);
        crate::crash::set_vault(folder.clone());
        let (v, engine) = crate::open_or_exit(&folder, !cli.has("--empty"), false);
        (v.feed(), Some((v, engine, folder)))
    };
    if bench {
        let passed = if cli.has("--map") {
            let snap = feed.load_full();
            // 量的时候关掉知识库：写入线程的后台维护不能掺进帧时间。
            drop(vault);
            let out = cli.value("--map-shots").map(std::path::PathBuf::from);
            if let Some(dir) = &out {
                std::fs::create_dir_all(dir).expect("建存图目录");
            }
            crate::bench_map::run(&snap, &files, out.as_deref())
        } else {
            crate::bench::run(&feed.load_full(), &files)
        };
        // 门槛没过以 1 退出（scripts/perf-gate.ps1 看退出码）。
        if !passed {
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some([group, dir]) = shots {
        let engine = vault.as_ref().map(|(_, e, _)| e);
        crate::shots::run(group, feed.load_full(), engine, vault.as_ref().map(|(_, _, f)| f.clone()), &files, dir.as_ref());
        return Ok(());
    }
    // 只有 --fake：假数据开窗口，看、选、拖着玩，不写库。
    crate::window::run(feed, None, files, crate::books::start_reader(), cli.value("--close").and_then(|s| s.parse().ok()), None);
    Ok(())
}
