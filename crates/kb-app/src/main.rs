//! Knowledge Engine 程序入口。
//!
//!   kb-app [知识库文件夹]     打开知识库画出来（不写就用 %APPDATA%\knowledge-engine\demo-vault，
//!                             空的知识库第一次打开时写进演示笔记）
//!   kb-app <库> --empty       空库保持空的，不写演示笔记
//!   kb-app --fake             不开知识库，画 2000 个假节点（性能测试用；--nodes 10000 改数量）
//!   kb-app --close 5          5 秒后自动关
//!   kb-app --fake --bench     不开窗口，按一段写好的使用过程量界面线程每帧的时间（P50 / P99 / 最大，门槛不过以 1 退出）
//!   kb-app <库> --bench --map [--map-shots <目录>]  不开窗口，量"一张大地图"（嵌套库用 kb-cli synth layout=nested 造，bench_map.rs）
//!   kb-app --theme <文件>     用户主题文件（默认是程序旁边的 theme.toml）
//!   kb-app [--fake] --shots <组> <目录>  不开窗口，把一组场景画成 PNG（shots.rs 一张表；组：board / pile / edit / float / space / line / ink / chat / page / cards / inbox / list / tray / import / me / settings / home / plan / toolbar / focus / play / read / room / layer）

mod board_act;
mod selection;
mod board_menu;
mod board_list;
mod list_shots;
mod board_after;
mod board_input;
mod board_page;
mod board_reply;
mod board_scene;
mod float_bar;
mod board_status;
mod canvas;
mod cursor;
mod intents;
mod layers;
mod escape;
mod nav;
mod page_head;
mod overlays;
mod page;
mod page_edit;
mod page_ink;
mod page_keys;
mod page_pen;
mod page_shell;
mod page_view;
mod page_doc;
mod focus_view;
mod focus_shots;
mod play_order;
mod press;
mod play_shots;
mod play_view;
mod page_shots;
mod page_text;
mod page_typing;
mod paint;
mod panel_rows;
mod modal;
mod pop_menu;
mod inbox_page;
mod inbox_shots;
mod import_shots;
mod chat_import_shots;
mod import_face_shots;
mod recall_page;
mod region_color;
mod recall_shots;
mod plan_page;
mod plan_shots;
mod user_page;
mod user_page_shots;
mod study_shots;
mod stage;
mod ai;
mod background;
mod bench;
mod bench_map;
mod bench_pages;
mod board_bar;
mod camera;
mod aidemo_board_shots;
mod aidemo_shots;
mod chat_shots;
mod chat;
mod crash;
mod crumbs;
mod dates;
mod demo;
mod edge_bar;
mod edge_tags;
mod bend_shots;
mod board_shots;
mod card_face;
mod edge_note_shots;
mod float_shots;
mod frame_look_shots;
mod materials_shots;
mod co2_shots;
mod proposal_bar;
mod proposal_shots;
mod edit;
mod egui_layer;
mod fake;
mod full_shots;
mod focus;
mod toolbar;
mod tray;
mod image_pick;
mod ink_pop;
mod pen;
mod interact;
mod me_data;
mod me_layout;
mod me_page;
mod me_shots;
mod measure;
mod name_edit;
mod note_edit;
mod sheet_edit;
mod board_picker;
mod attach_files;
mod board_steps;
mod float_window;
mod demo_steps;
mod ai_board;
mod ai_board_view;
mod ai_motion;
mod layer_shots;
mod room_button;
mod room_shots;
mod comps;
mod notice;
mod ops;
mod turn_changes;
mod paste;
mod drop_in;
mod drop_overlay;
mod media_probe;
mod views;
mod views_shots;
mod portal_shots;
mod sheet_shots;
mod player;
mod organize_timer;
mod os_motion;
mod brush_shots;
mod toolbar_shots;
mod tray_shots;
mod link_shots;
mod paper_shots;
mod edit_shots;
mod peek_shots;
mod search;
mod search_overlay;
mod books;
mod read_page;
mod read_shots;
mod settings;
mod settings_page;
mod settings_shots;
mod shot_seed;
mod shots;
mod sketch;
mod spotlight;
mod surface;
mod themes;
mod transfer;
mod tree_popup;
mod tree_rows;
mod progress_row;
mod ui_input;
mod restore;
mod vault;
mod wall;
mod window;

use std::sync::Arc;

use kb_store::Feed;

/// 知识库文件夹：第一个不是开关、也不是开关的值的参数（`--shots` 带两个值：组和目录）。
fn folder_arg(args: &[String]) -> Option<std::path::PathBuf> {
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--shots" => i += 3,
            "--close" | "--theme" | "--nodes" | "--map-shots" => i += 2,
            a if a.starts_with("--") => i += 1,
            a => return Some(a.into()),
        }
    }
    None
}

fn main() {
    crash::install();
    kb_render::device::prefer_discrete();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned());
    let folder = folder_arg(&args);

    let look = settings::Look::load_or_default(folder.as_deref());
    // 桌面风格：--style 给了就用它（离屏截图看深色、冷灰），否则读设置 [look] style。
    let style = arg("--style").unwrap_or(look.style);
    let fonts = look.fonts;
    let files = themes::Files::new(arg("--theme").map(Into::into), fonts, style);
    // 假数据和知识库都通过 Feed 给画面：画面只管"拿最新快照、有更新就重画"。
    // 文档线程全程序只在这里起一条（离屏的 --bench 不要，--shots 自己在 shots.rs 起）；书页位图和取文字各取自己的客户端。
    let offscreen = args.iter().any(|a| a == "--bench" || a == "--shots");
    let mut reader = (!offscreen).then(books::start_reader);
    // 截图开库就要用：临时库里新建的卡 id 按计数出，两遍的图才一样（kb-command ids.rs）。
    if args.iter().any(|a| a == "--shots") {
        kb_command::fix_for_shots();
    }
    let (feed, vault, notice) = if args.iter().any(|a| a == "--fake") {
        let count = arg("--nodes").and_then(|n| n.parse().ok()).unwrap_or(fake::COUNT);
        (Arc::new(Feed::new(fake::snapshot(count))), None, None)
    } else {
        let folder: std::path::PathBuf = folder.unwrap_or_else(vault::default_folder);
        crash::set_vault(folder.clone());
        let (v, engine) = vault::open(&folder, !args.iter().any(|a| a == "--empty")).unwrap_or_else(|msg| {
            // 常见原因是同一个库已经在另一个窗口里开着：说一句话就退出。
            eprintln!("{msg}");
            _ = rfd::MessageDialog::new().set_title("知识库").set_description(&msg).show();
            std::process::exit(1)
        });
        // 离屏的（--bench 和 --shots）不挂检索和取文字：不下载模型、不补算向量、不 OCR。
        if let Some(reader) = reader.as_mut() {
            vault::attach_retrieval(&v, &folder);
            vault::attach_extract(&v, &folder, reader);
        }
        (v.feed(), Some((engine, folder)), vault::lost_notice(&v))
    };
    if args.iter().any(|a| a == "--bench") {
        let passed = if args.iter().any(|a| a == "--map") {
            let snap = feed.load_full();
            // 量的时候关掉知识库：写入线程的后台维护不能掺进帧时间。
            drop(vault);
            let shots = arg("--map-shots").map(std::path::PathBuf::from);
            if let Some(dir) = &shots {
                std::fs::create_dir_all(dir).expect("建存图目录失败");
            }
            bench_map::run(&snap, &files, shots.as_deref())
        } else {
            bench::run(&feed.load_full(), &files)
        };
        // 门槛没过以 1 退出（scripts/perf-gate.ps1 看退出码）。
        if !passed {
            std::process::exit(1);
        }
        return;
    }
    if let Some(i) = args.iter().position(|a| a == "--shots") {
        let (Some(group), Some(dir)) = (args.get(i + 1), args.get(i + 2)) else { panic!("用法：--shots <组> <目录>") };
        let engine = vault.as_ref().map(|(e, _)| e);
        return shots::run(group, feed.load_full(), engine, vault.as_ref().map(|(_, f)| f.clone()), &files, dir.as_ref());
    }
    window::run(feed, vault, files, reader.expect("窗口模式有文档线程"), arg("--close").and_then(|s| s.parse().ok()), notice)
}
