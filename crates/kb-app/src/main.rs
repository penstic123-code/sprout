#![cfg_attr(all(not(debug_assertions), not(feature = "shots")), windows_subsystem = "windows")]

//! Sprout 程序入口（名字在 brand.rs）。
//!
//!   kb-app [知识库文件夹]     打开知识库画出来（不写就开上次开的库；第一次是文档文件夹里的"Sprout 教程库"，library.rs）
//!   kb-app --relaunch         切换库后程序自己重新启动用的：等旧进程放开库再开
//!   kb-app --close 5          5 秒后自动关
//!   kb-app --theme <文件>     用户主题文件（默认是程序旁边的 theme.toml）
//!   kb-app --style <风格>     桌面风格（离屏截图看深色、冷灰；默认读设置 [look] style）
//!
//! 开发工具（`cargo build -p kb-app --features shots` 才有，正式程序不带；开关表在 cli.rs，入口在 tools.rs）：
//!   kb-app --fake             不开知识库，画 2000 个假节点（--nodes 10000 改数量）
//!   kb-app --fake --bench     不开窗口，按一段写好的使用过程量界面线程每帧的时间（P50 / P99 / 最大，门槛不过以 1 退出）
//!   kb-app <库> --bench --map [--map-shots <目录>]  不开窗口，量"一张大地图"（嵌套库用 kb-cli synth layout=nested 造，bench_map.rs）
//!   kb-app [--fake] --shots <组> <目录>  不开窗口，把一组场景画成 PNG（shots.rs 一张表有哪些组）

mod board_act;
mod brand;
mod card_measure;
mod image_aspect;
mod selection;
mod board_menu;
mod board_list;
#[cfg(feature = "shots")]
mod list_shots;
mod board_after;
mod board_input;
mod board_page;
mod board_reply;
mod board_scene;
mod float_bar;
mod board_status;
mod board_create;
mod board_frame;
mod canvas;
mod cross_drop;
mod cursor;
mod intents;
mod layers;
mod escape;
mod nav;
mod page_head;
mod overlay;
mod overlays;
mod page;
mod page_edit;
mod page_ink;
mod page_keys;
mod page_pen;
mod page_shell;
mod page_doc;
#[cfg(feature = "shots")]
mod focus_shots;
mod play_order;
mod press;
#[cfg(feature = "shots")]
mod play_shots;
mod play_view;
mod page_text;
mod page_typing;
mod paint;
mod panel_rows;
mod modal;
mod pop_menu;
mod terminal;
mod inbox_page;
#[cfg(feature = "shots")]
mod inbox_shots;
#[cfg(feature = "shots")]
mod import_shots;
#[cfg(feature = "shots")]
mod chat_import_shots;
#[cfg(feature = "shots")]
mod import_face_shots;
mod recall_page;
mod region_crop;
mod region_color;
#[cfg(feature = "shots")]
mod recall_shots;
mod plan_page;
#[cfg(feature = "shots")]
mod plan_shots;
mod user_page;
#[cfg(feature = "shots")]
mod study_shots;
mod stage;
mod ai;
mod background;
#[cfg(feature = "shots")]
mod bench;
#[cfg(feature = "shots")]
mod bench_map;
#[cfg(feature = "shots")]
mod bench_pages;
mod board_bar;
mod camera;
mod last_view;
#[cfg(feature = "shots")]
mod aidemo_board_shots;
#[cfg(feature = "shots")]
mod aidemo_shots;
#[cfg(feature = "shots")]
mod chat_shots;
mod chat;
mod crash;
mod crumbs;
mod dates;
mod demo;
mod edge_bar;
mod edge_tags;
#[cfg(feature = "shots")]
mod bend_shots;
#[cfg(feature = "shots")]
mod board_shots;
#[cfg(feature = "shots")]
mod board_tint_shots;
mod card_face;
mod card_looks;
#[cfg(feature = "shots")]
mod edge_note_shots;
#[cfg(feature = "shots")]
mod float_shots;
#[cfg(feature = "shots")]
mod frame_look_shots;
#[cfg(feature = "shots")]
mod materials_shots;
#[cfg(feature = "shots")]
mod co2_shots;
mod proposal_bar;
#[cfg(feature = "shots")]
mod proposal_shots;
mod edit;
mod edit_flow;
mod edit_press;
mod egui_layer;
#[cfg(feature = "shots")]
mod fake;
#[cfg(feature = "shots")]
mod full_shots;
#[cfg(feature = "shots")]
mod map_shots;
mod focus;
mod toolbar;
mod toolbar_set;
mod tray;
mod image_pick;
mod ink_pop;
mod stroke_bar;
#[cfg(feature = "shots")]
mod stroke_bar_shots;
mod stroke_save;
mod pen;
mod interact;
mod me_data;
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
#[cfg(test)]
mod claim_tests;
mod ai_motion;
#[cfg(feature = "shots")]
mod layer_shots;
mod room_button;
#[cfg(feature = "shots")]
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
#[cfg(feature = "shots")]
mod views_shots;
#[cfg(feature = "shots")]
mod portal_shots;
#[cfg(feature = "shots")]
mod sheet_shots;
mod player;
mod organize_event;
mod organize_gate;
mod organize_timer;
mod os_motion;
#[cfg(feature = "shots")]
mod brush_shots;
#[cfg(feature = "shots")]
mod toolbar_shots;
#[cfg(feature = "shots")]
mod tutorial_shots;
#[cfg(feature = "shots")]
mod tray_shots;
#[cfg(feature = "shots")]
mod link_shots;
#[cfg(feature = "shots")]
mod paper_shots;
#[cfg(feature = "shots")]
mod edit_shots;
#[cfg(feature = "shots")]
mod peek_shots;
mod search;
mod search_overlay;
mod books;
mod read_page;
#[cfg(feature = "shots")]
mod read_shots;
mod settings;
mod settings_page;
#[cfg(feature = "shots")]
mod settings_shots;
#[cfg(feature = "shots")]
mod shot_seed;
#[cfg(feature = "shots")]
mod shots;
mod sketch;
mod spotlight;
mod surface;
mod themes;
mod open_folder;
mod transfer;
mod tree_popup;
mod tree_rows;
mod progress_row;
mod ui_input;
mod restore;
mod library;
mod library_move;
mod vault;
#[cfg(feature = "shots")]
mod wall;
mod hotkey;
mod quick_memo;
#[cfg(feature = "shots")]
mod quick_shots;
mod sys_tray;
mod window;
mod cli;
#[cfg(feature = "shots")]
mod tools;

use std::sync::Arc;

use kb_store::Vault;
use kb_command::Engine;

/// 打开知识库；打不开（常见原因是同一个库已经在另一个窗口里开着）说一句话就退出。
/// `patient`：切换库后重新启动的新进程，旧进程还在收尾、库还没放开，多等一会儿（library.rs `RELAUNCH_WAIT`）。
fn open_or_exit(folder: &std::path::Path, demo: bool, patient: bool) -> (Arc<Vault>, Arc<Engine>) {
    // 旧进程的管道还开着时 claim 立刻回"已经在程序里开着"，所以重启的新进程在限期内反复试；限期到了的 Busy 由 claim 自己限时（kb-bridge `CLAIM_WAIT`）。
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(if patient { library::RELAUNCH_WAIT.into() } else { 0 });
    let opened = loop {
        match vault::open(folder, demo) {
            Err(_) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(200)),
            done => break done,
        }
    };
    opened.unwrap_or_else(|msg| {
        eprintln!("{msg}");
        _ = rfd::MessageDialog::new().set_title("知识库").set_description(&msg).show();
        std::process::exit(1)
    })
}

fn main() {
    crash::install();
    kb_render::device::prefer_discrete();
    // 界面线程每帧要准时出画：机器忙时不被同级线程挤掉（kb-render urgent.rs）。窗口、截图、基准都在这条线程上跑。
    kb_render::urgent();
    let cli = cli::Cli::parse();

    #[cfg(feature = "shots")]
    let mut files = {
        let look = settings::Look::load_or_default(cli.folder.as_deref());
        // 桌面风格：--style 给了就用它，否则读设置 [look] style。
        let style = cli.value("--style").map(Into::into).unwrap_or(look.style);
        let files = themes::Files::new(cli.value("--theme").map(Into::into), look.fonts, style);
        match tools::run(&cli, files) {
            Ok(()) => return,
            Err(files) => files,
        }
    };

    // 文档线程全程序只在这里起一条；书页位图和取文字各取自己的客户端。
    let mut reader = books::start_reader();
    let (folder, missing) = cli.folder.clone().map_or_else(|| {
        // 没给文件夹：上次开的库，第一次是教程库（建它要几秒，窗口还没出来）。
        library::startup(&library::state_dir(), &library::home(), cli.has("--relaunch")).unwrap_or_else(|msg| {
            eprintln!("{msg}");
            _ = rfd::MessageDialog::new().set_title("知识库").set_description(&msg).show();
            std::process::exit(1)
        })
    }, |f| (f, None));
    // 正常启动与重启换库时用解析出来的真实知识库路径加载主题风格和字体设置。
    let look = settings::Look::load_or_default(Some(folder.as_path()));
    let style = cli.value("--style").map(Into::into).unwrap_or(look.style);
    #[cfg(not(feature = "shots"))]
    let files = themes::Files::new(cli.value("--theme").map(Into::into), look.fonts, style);
    #[cfg(feature = "shots")]
    {
        files.fonts = look.fonts;
        files.style = style;
    }
    crash::set_vault(folder.clone());
    let (v, engine) = open_or_exit(&folder, false, cli.has("--relaunch"));
    vault::attach_retrieval(&v, &folder);
    vault::attach_extract(&v, &folder, &mut reader);
    let notice = vault::lost_notice(&v).or(missing);
    window::run(v.feed(), Some((engine, folder)), files, reader, cli.value("--close").and_then(|s| s.parse().ok()), notice);
    // 窗口关了：先等备份 / 恢复线程做完（不然进程一走备份停在半路），再放开知识库；要换库就再起一个自己（library.rs）。
    ops::wait_backups();
    drop(v);
    library::relaunch();
}
