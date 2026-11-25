//! P7b ②③④ 的离屏截图（`kb-app --p7b2-shots <目录>`）：
//! - 整理摘要：演示库加两张草稿（一张和已有卡同名），假模型跑一次整理，摘要消息里每条待确认带确认按钮；确认之后按钮亮起；
//! - 白板：确认后的主题卡（topic，草稿虚线框）、被取代的卡（真跑 supersede）、被合并的卡（都在主题卡旁边）。
//!   合并会把被并的卡从白板上挪走（实例改指主卡），所以"被合并的样子"只在内存里给一张看得见的卡换上 merged 状态，不写库。
//! 两种窗口大小，三个缩放。知识库在临时文件夹里，跑完不留。

use std::{path::Path, sync::Arc};

use kb_ai::{Settings, providers};
use kb_domain::{Block, Status};
use kb_scene::Viewport;
use serde_json::json;

use crate::{
    ai::AiInfo,
    chat::ChatPane,
    chat_shots::shoot,
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let tmp = std::env::temp_dir().join("kb-p7b2-shots");
    let _ = std::fs::remove_dir_all(&tmp);
    let (vault, engine) = crate::vault::open(&tmp);
    let feed = vault.feed();
    let settings = Settings::load(None).expect("默认设置");
    crate::demo::drafts(&engine, &["线性回归", "过拟合的新理解"]);
    let fake_organize = || Arc::from(providers::make("fake-organize", &settings, kb_ai::Task::Routine).expect("整理假模型"));
    kb_ai::organize(engine.clone(), fake_organize(), fake_organize(), &settings, &std::sync::atomic::AtomicBool::new(false)).expect("整理");
    let sessions = engine.store().sessions().expect("会话");
    let organized = sessions.iter().find(|s| s.title == kb_ai::SESSION_TITLE).cloned().expect("整理会话");
    let ai = AiInfo { model: settings.claude.task.chat.model.clone(), routine: settings.claude.task.routine.model.clone(), choices: settings.claude.conn.choices.clone(), fake: true, ..AiInfo::default() };
    let before = feed.load_full();
    let mut s = Shooter::new(&before, dir);
    let messages = engine.store().messages(organized.id).expect("消息");
    for size in SIZES {
        let mut pane = ChatPane::default();
        pane.opened(Some(organized.clone()), &messages, sessions.clone(), ai.clone());
        shoot(&mut s, &before, &theme, size, &format!("summary-pending-{}x{}", size.0, size.1), &mut pane, &[]);
    }

    // 用户逐条确认，再把一张旧卡标成被新草稿取代。
    let last = messages.last().expect("待确认消息");
    for (i, b) in last.blocks.iter().enumerate() {
        if matches!(b, Block::Proposal { .. }) {
            crate::demo::act(&engine, "accept", json!({ "message": last.id.to_string(), "index": i }));
        }
    }
    // 白板对准新主题卡；离它最近的两张普通卡：第一张真的被新草稿取代，第二张只在内存里换上 merged 的样子。
    let snap = feed.load_full();
    let topic = snap.instances.iter().find(|i| snap.nodes[&i.node].kind == "topic" && snap.nodes[&i.node].status == Status::Draft).cloned().expect("确认后的主题卡在白板上");
    let mut near: Vec<_> = snap.instances.iter().filter(|i| i.region == topic.region && snap.nodes[&i.node].kind == "note" && !snap.nodes[&i.node].status.retired()).collect();
    near.sort_by(|a, b| dist(a.pos, topic.pos).total_cmp(&dist(b.pos, topic.pos)));
    let (old, merged) = (near[0].node, near[1].node);
    crate::demo::act(&engine, "supersede", json!({ "old": old.to_string(), "new": "过拟合的新理解" }));
    let messages = engine.store().messages(organized.id).expect("消息");
    let mut snap = (*feed.load_full()).clone();
    let shown = Arc::new(snap.clone());
    for size in SIZES {
        let mut pane = ChatPane::default();
        pane.opened(Some(organized.clone()), &messages, sessions.clone(), ai.clone());
        shoot(&mut s, &shown, &theme, size, &format!("summary-accepted-{}x{}", size.0, size.1), &mut pane, &[]);
    }

    snap.nodes.get_mut(&merged).expect("有这张卡").status = Status::Merged { into: topic.node };
    let snap = Arc::new(snap);
    for size in SIZES {
        for zoom in [0.4, 0.7, 1.2] {
            let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
            v.center_on(topic.pos);
            s.shoot_with(&format!("board-{}x{}-{zoom}", size.0, size.1), &snap, &theme, &[(v, plain(None), 0.0)]);
        }
    }
    drop((vault, engine));
    let _ = std::fs::remove_dir_all(&tmp);
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
