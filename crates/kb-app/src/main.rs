//! Knowledge Engine 程序入口。
//!
//!   kb-app [知识库文件夹]     打开知识库画出来（不写就用 %APPDATA%\knowledge-engine\demo-vault，
//!                             空的知识库第一次打开时写进演示笔记）
//!   kb-app --fake             不开知识库，画 2000 个假节点（性能测试用；--nodes 10000 改数量）
//!   kb-app --close 5          5 秒后自动关
//!   kb-app --shots <目录>     不开窗口，把几个缩放级别、两种窗口尺寸画成 PNG
//!   kb-app --fake --bench     不开窗口，按一段写好的使用过程量界面线程每帧的时间（P50 / P99 / 最大，门槛不过以 1 退出；--inline 量改前的当场重建）
//!   kb-app --theme <文件>     用户主题文件（默认是程序旁边的 theme.toml）
//!   kb-app --style-shots <目录>  不开窗口，画一张白板、一张"功能 × 皮肤"矩阵
//!   kb-app --map-shots <目录>    不开窗口，地图层级和地名：几种缩放、两次换层的中间帧
//!   kb-app --camera-shots <目录> 不开窗口，进出框：根空间、双击飞进一层（带面包屑）、再进一层、Esc 飞出一层
//!   kb-app --p6-shots <目录>     不开窗口，连线样式、连线预算、聚焦、搜索框、草稿卡
//!   kb-app --brush-shots <目录>  不开窗口，每种画笔、形状辅助前后、贴纸和胶带、AI 画的批注（design/ink.md）
//!   kb-app --p5b-shots <目录>    不开窗口，进度组件（七种风格）、聊天里的进度卡、几种笔迹、圈住的卡移动后圈跟着变
//!   kb-app --rb-shots <目录>     不开窗口，白板上的关系白板组件（七种风格、两种布局、节点很多）、聊天里的预览卡
//!   kb-app --link-shots <目录>   不开窗口，聊天里的标题自动链接、点开后的卡片预览
//!   kb-app --p7b2-shots <目录>   不开窗口，整理摘要的待确认按钮、主题 / 被合并 / 被取代的卡
//!   kb-app --ui-shots <目录>    不开窗口，对准一棵树：七个缩放 × 两种窗口、用户窗口大小的一张、换级中间帧、各风格
//!   kb-app --paper-shots <目录>  不开窗口，纸卡片：各种功能各一张（构图各不同，含日期、清单、选中、悬停），四个缩放 × 两种窗口
//!   kb-app --edge-note-shots <目录> 不开窗口，悬停的连接点、从连接点拖线、带批注的线
//!   kb-app --paint-shots <目录>  不开窗口，选区下方的调色盘：涂色前、涂色后、换皮肤后
//!   kb-app --frame-look-shots <目录>  不开窗口，四种框皮肤 × 有 / 无背景 × 展开、收起、远看，和选中框时的调色盘
//!   kb-app --co2-shots <目录>  不开窗口，自由文字和照片（根空间和框里）× 卡片级、标签级、远看
//!   kb-app --p7b-shots <目录>    不开窗口，建议关系的淡虚线（七种风格）、悬停的确认 / 拒绝按钮、确认之后

mod board_page;
mod canvas;
mod intents;
mod layers;
mod nav;
mod page;
mod stage;
mod ai;
mod background;
mod bench;
mod board_bar;
mod camera;
mod camera_shots;
mod chat_shots;
mod chat;
mod crumbs;
mod demo;
mod edge_bar;
mod bend_shots;
mod edge_note_shots;
mod paint_bar;
mod paint_shots;
mod frame_look_shots;
mod co2_shots;
mod proposal_bar;
mod proposal_shots;
mod edit;
mod egui_layer;
mod fake;
mod full_shots;
mod focus;
mod ink_bar;
mod interact;
mod measure;
mod note_edit;
mod ops;
mod paste;
mod drop_in;
mod organize_timer;
mod os_motion;
mod p6_shots;
mod p5b_shots;
mod brush_shots;
mod link_shots;
mod rb_shots;
mod p7b_shots;
mod paper_shots;
mod p7b2_shots;
mod search;
mod settings;
mod shots;
mod sketch;
mod spotlight;
mod surface;
mod tree_shots;
mod tree_view;
mod themes;
mod ui_input;
mod ui_shots;
mod restore;
mod vault;
mod wall;
mod window;

use std::sync::Arc;

use kb_store::Feed;

/// 带值的开关，它们的值不算知识库文件夹；所有 `--*shots` 也带值（目录），按后缀认，新加截图开关不用改这里。
const VALUED: [&str; 3] = ["--close", "--theme", "--nodes"];

fn valued(a: &str) -> bool {
    VALUED.contains(&a) || a.ends_with("shots")
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let folder = args.iter().enumerate().find(|(i, a)| !a.starts_with("--") && (*i == 0 || !valued(&args[i - 1]))).map(|(_, a)| a.into());

    let files = themes::Files::new(arg("--theme").map(Into::into));
    // 假数据和知识库都通过 Feed 给画面：画面只管"拿最新快照、有更新就重画"。
    let (feed, vault, notice) = if args.iter().any(|a| a == "--fake") {
        let count = arg("--nodes").and_then(|n| n.parse().ok()).unwrap_or(fake::COUNT);
        (Arc::new(Feed::new(fake::snapshot(count))), None, None)
    } else {
        let folder: std::path::PathBuf = folder.unwrap_or_else(vault::default_folder);
        let (v, engine) = vault::open(&folder);
        // 离屏的（--bench 和各种 --*shots）不挂检索：不下载模型、不补算向量。名单不再逐个列，新加截图开关不用改这里。
        if !args.iter().any(|a| a == "--bench" || a.ends_with("shots")) {
            vault::attach_retrieval(&v, &folder);
        }
        (v.feed(), Some((engine, folder)), vault::lost_notice(&v))
    };
    if args.iter().any(|a| a == "--bench") {
        // 门槛没过以 1 退出（scripts/perf-gate.ps1 看退出码）。
        if !bench::run(&feed.load_full(), &files, args.iter().any(|a| a == "--inline")) {
            std::process::exit(1);
        }
        return;
    }
    if let Some(dir) = arg("--style-shots") {
        return shots::styles(&feed.load_full(), dir.as_ref());
    }
    if let Some(dir) = arg("--p6-shots") {
        return p6_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--brush-shots") {
        let engine = vault.as_ref().map(|(e, _)| e).expect("截图要一个知识库");
        return brush_shots::run(&feed.load_full(), engine, &files, dir.as_ref());
    }
    if let Some(dir) = arg("--p5b-shots") {
        return p5b_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--link-shots") {
        return link_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--rb-shots") {
        return rb_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--p7b2-shots") {
        return p7b2_shots::run(&files, dir.as_ref());
    }
    if let Some(dir) = arg("--bend-shots") {
        return bend_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--edge-note-shots") {
        return edge_note_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--frame-look-shots") {
        return frame_look_shots::run(&files, dir.as_ref());
    }
    if let Some(dir) = arg("--co2-shots") {
        return co2_shots::run(&files, dir.as_ref());
    }
    if let Some(dir) = arg("--paint-shots") {
        return paint_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--p7b-shots") {
        return p7b_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--proposal-shots") {
        return proposal_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--paper-shots") {
        return paper_shots::run(&files, dir.as_ref());
    }
    if let Some(dir) = arg("--ui-shots") {
        return ui_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--tree-shots") {
        return tree_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--camera-shots") {
        return camera_shots::run(&feed.load_full(), &files, dir.as_ref());
    }
    if let Some(dir) = arg("--map-shots") {
        return shots::map(&feed.load_full(), &files, dir.as_ref());
    }
    match arg("--shots") {
        Some(dir) => shots::run(&feed, vault.as_ref().map(|(_, f)| f.clone()), &files, dir.as_ref()),
        None => window::run(feed, vault, files, arg("--close").and_then(|s| s.parse().ok()), notice),
    }
}
