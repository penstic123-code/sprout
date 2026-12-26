//! "让开"钮的离屏截图（`kb-app <库> --shots room <目录>`，design/map.md 第 8 节）：两块区域，把乙拖到压着甲（松手后区域旁出钮）、
//! 按"让开"之后（乙不动，甲被推开，钮没了）。每帧走 full_shots.rs 的窗口；写入走真的命令层，在一个临时空库里（不碰传进来的库）。

use std::sync::Arc;

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_scene::cull::Job;
use kb_store::Vault;
use kb_theme::Theme;
use serde_json::json;

use crate::{chat::ChatPane, full_shots::Win, shot_seed::act, shots::{Env, SIZES, Shooter}};

/// 一块区域：建一个框、里面放两张卡；返回框的实例 id。
fn region(engine: &Engine, title: &str, at: [f64; 2]) -> Id {
    let made = act(engine, "batch", json!({ "commands": [
        { "name": "create", "args": { "title": title, "kind": kb_domain::board::KIND } },
        { "name": "place", "args": { "node": "$0", "region": "main", "pos": at } },
    ] }));
    let frame = made["results"][1]["instance"].as_str().expect("框的实例").to_string();
    for (k, x) in [-140.0, 140.0].into_iter().enumerate() {
        act(engine, "batch", json!({ "commands": [
            { "name": "create", "args": { "title": format!("{title}{}", k + 1), "status": "confirmed" } },
            { "name": "place", "args": { "node": "$0", "parent": frame, "pos": [x, 0.0] } },
        ] }));
    }
    frame.parse().expect("实例 id")
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let root = crate::shots::demo_root("room");
    let engine = Engine::new(Arc::new(Vault::open(&root).expect("临时库打得开")), kb_command::Settings::load(None).expect("默认设置"));
    let (a, b) = (region(&engine, "甲", [0.0, 0.0]), region(&engine, "乙", [900.0, 0.0]));
    let start = engine.store().snapshot();
    let cull = |snap: &Arc<Snapshot>| Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
    // 拖乙压到甲上松手（一条 move，和界面松手发的一样）；按钮盯着乙。
    let at = start.instance(b).expect("乙在").pos;
    act(&engine, "move", json!({ "instance": b, "pos": [at[0] - 450.0, at[1] + 60.0] }));
    let dropped = engine.store().snapshot();
    act(&engine, "make_room", json!({ "frame": b }));
    let pushed = engine.store().snapshot();

    let mut s = Shooter::new(&c.snap, c.dir);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        let mut w = Win::new(&theme, &engine, cull(&start), ChatPane::default(), size);
        w.room.arm(&start, [b]);
        for (name, snap) in [("before", &dropped), ("after", &pushed)] {
            w.load(snap.clone());
            let left = w.area()[0];
            let spread = |snap: &Snapshot| [a, b].map(|i| snap.instance(i).expect("在").pos);
            let at: Vec<[f64; 2]> = spread(&dropped).into_iter().chain(spread(&pushed)).flat_map(|p| [[p[0] - 420.0, p[1] - 220.0], [p[0] + 420.0, p[1] + 220.0]]).collect();
            crate::shots::fit_points(&mut w.stage.view, at, 120.0, left);
            w.settle();
            w.shoot(&mut s, &format!("{tag}-{name}"));
        }
    }
    compose_shots(&theme, &mut s);
}

/// `compose` 结构化阵型离屏验收：横向层级导图（带外框与不同字高卡片）与多栏自动分框看板（顶边齐平、自动配色）。
fn compose_shots(theme: &Theme, s: &mut Shooter) {
    let sizer = Arc::new(kb_scene::ruler::Sizer::new(None));
    sizer.set_theme(Arc::new(theme.clone()));
    let (_, tree_eng) = crate::vault::open(&crate::shots::scratch("compose-tree"), true).expect("临时库");
    tree_eng.set_measure(crate::card_measure::of(sizer.clone()));
    let tree_res = act(&tree_eng, "compose", json!({
        "frame_title": "人机协作白板架构",
        "layout": "tree",
        "cards": [
            { "key": "root", "title": "可视化协作白板", "body": "人指方向，AI 按结构排阵型，一轮一撤销。" },
            { "key": "a", "parent_key": "root", "title": "输入捕获", "body": "- 全局 Ctrl+Alt+N 速记\n- PDF 与 EPUB 双模阅读摘录\n- 剪贴板截图直贴" },
            { "key": "b", "parent_key": "root", "title": "空间排布", "body": "五种阵型按真实字高对齐，不猜坐标、不叠压。" },
            { "key": "a1", "parent_key": "a", "title": "收集盒沉淀", "body": "按时间与主题收拢碎片。" },
            { "key": "b1", "parent_key": "b", "title": "局部框选重排", "body": "多选一键排成网格或导图。" },
            { "key": "b2", "parent_key": "b", "title": "对话提炼上板", "body": "单条悬停上板，多轮拆成原子卡并记住原会话。" },
        ]
    }));
    let tree_frame: Id = tree_res["frames"][0].as_str().expect("外框实例").parse().expect("id");
    let tree_snap = tree_eng.store().snapshot();

    let (_, col_eng) = crate::vault::open(&crate::shots::scratch("compose-cols"), true).expect("临时库");
    col_eng.set_measure(crate::card_measure::of(sizer));
    let col_res = act(&col_eng, "compose", json!({
        "layout": "columns",
        "cards": [
            { "group": "阅读与输入", "title": "双模电子书", "body": "PDF 与 EPUB 共享竖滚和左右翻页。" },
            { "group": "阅读与输入", "title": "五色高亮与批注", "body": "选字即摘，双击卡片出处飞回原文重划一笔。" },
            { "group": "白板共创", "title": "结构化建板", "body": "支持层级树、步骤流、对比分栏与网格墙，整块找空位飞落。" },
            { "group": "白板共创", "title": "双通道 AI", "body": "内置 Gemini / Claude / DeepSeek，外接 Antigravity MCP 实时同步。" },
            { "group": "白板共创", "title": "安全撤回网", "body": "整轮改动合并为一次 Ctrl+Z。" },
            { "group": "记忆内化", "title": "FSRS 闪卡排期", "body": "读书选字秒制卡，或让 AI 从摘录生成闪卡草稿。" },
        ]
    }));
    let col_frames: Vec<Id> = col_res["frames"].as_array().expect("分栏框").iter().map(|v| v.as_str().unwrap().parse().unwrap()).collect();
    let col_snap = col_eng.store().snapshot();

    let cull = |snap: &Arc<Snapshot>| Arc::new(Job { key: (theme.version, snap.rev), snap: snap.clone(), theme: Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run());
    let bounds_pts = |c: &kb_scene::cull::Cull, ids: &[Id]| -> Vec<[f64; 2]> {
        ids.iter()
            .filter_map(|&id| {
                let inst = c.snap.instance(id)?;
                let sz = c.spaces.items.iter().find(|it| c.snap.instances[it.inst].id == id).map_or([320.0, 240.0], |it| it.size);
                Some((inst.pos, sz))
            })
            .flat_map(|(p, sz)| [[p[0] - sz[0] / 2.0, p[1] - sz[1] / 2.0], [p[0] + sz[0] / 2.0, p[1] + sz[1] / 2.0]])
            .collect()
    };

    for size in SIZES {
        let tag = crate::shots::tag(size);
        let tc = cull(&tree_snap);
        let mut wt = Win::new(theme, &tree_eng, tc.clone(), ChatPane { folded: true, ..ChatPane::default() }, size);
        wt.load(tree_snap.clone());
        let left = wt.area()[0];
        crate::shots::fit_points(&mut wt.stage.view, bounds_pts(&tc, &[tree_frame]), 90.0, left);
        wt.settle();
        wt.shoot(s, &format!("{tag}-compose-tree"));

        let cc = cull(&col_snap);
        let mut wc = Win::new(theme, &col_eng, cc.clone(), ChatPane { folded: true, ..ChatPane::default() }, size);
        wc.load(col_snap.clone());
        let left = wc.area()[0];
        crate::shots::fit_points(&mut wc.stage.view, bounds_pts(&cc, &col_frames), 90.0, left);
        wc.settle();
        wc.shoot(s, &format!("{tag}-compose-columns"));
    }
}
