//! P5 包 ②③ 的离屏截图（`kb-app --p5b-shots <目录>`）：白板上的进度组件（七种风格）、聊天里的进度卡、
//! 几种笔迹（画笔、荧光笔、圈住卡片的语义笔迹）、圈住的卡移动后圈跟着变、套索正在圈。两种窗口大小、几个缩放级别。
//! 组件和笔迹只加在内存里的快照上（不写库）；笔迹的点按真实手势的路子走 kb-scene ink 的采样、拟合规则。

use std::{collections::HashSet, f64::consts::TAU, path::Path, sync::Arc};

use kb_domain::{
    progress::{Evidence, Progress, Proof, State, Track},
    Component, Id, Snapshot, Stroke,
};
use kb_scene::{
    Viewport,
    ink::{fit, follow},
    ui::{InkTool, Sketch},
};

use crate::{
    chat::{ChatPane, Entry},
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    // 选一张有近邻的卡：圈住它和离它最近的那张。
    let a = snap.instances.iter().max_by_key(|i| snap.instances.iter().filter(|j| j.region == i.region && d(i.pos, j.pos) < 260.0).count()).expect("库里有卡");
    let b = snap.instances.iter().filter(|j| j.id != a.id && j.region == a.region).min_by(|x, y| d(x.pos, a.pos).total_cmp(&d(y.pos, a.pos))).expect("还有一张卡");
    let mut s0 = Snapshot::clone(snap);
    let id = |n: u64| Id(((a.id.0 >> 64) << 64) | (0xF00D_0000 + n as u128));
    let progress = |n: u64, dx: f64, dy: f64, p: Progress| Component { id: id(n), kind: "progress".into(), region: a.region, parent: None, pos: [a.pos[0] + dx, a.pos[1] + dy], data: serde_json::to_string(&p).unwrap() };
    let ev = |kind, note: &str, state| vec![Evidence { kind, note: note.into(), message: None, state }];
    let learn = Progress { title: "学习进度".into(), track: Track::Learning, state: State::Practicing, done: Some(2), total: Some(5), evidence: ev(Proof::SelfReport, "做完了两节练习", State::Practicing) };
    let ask = Progress { title: "反向传播".into(), track: Track::Learning, state: State::Questioning, done: None, total: None, evidence: ev(Proof::Message, "链式法则那里还是没懂", State::Questioning) };
    let task = Progress { title: "整理笔记".into(), track: Track::Task, state: State::Done, done: Some(4), total: Some(4), evidence: ev(Proof::SelfReport, "四篇都改完了", State::Done) };
    for (n, (dx, dy, p)) in [(0.0, 230.0, learn), (250.0, 230.0, ask), (-250.0, 230.0, task)].into_iter().enumerate() {
        let c = progress(n as u64, dx, dy, p);
        s0.components.insert(c.id, c);
    }

    // 笔迹：圈住两张卡的圈（语义）、一道荧光笔、一笔波浪线（压力由细到粗再到细）。
    let st = &theme.stroke;
    let finish = |raw: Vec<[f64; 3]>| fit::finish(&raw, st.smooth as usize, st.tolerance as f64);
    let (c, r) = ([(a.pos[0] + b.pos[0]) / 2.0, (a.pos[1] + b.pos[1]) / 2.0], d(a.pos, b.pos) / 2.0 + 120.0);
    let ring = finish((0..=90).map(|k| k as f64 / 90.0).map(|t| {
        let ang = t * TAU * 1.04 - 0.4;
        let w = 1.0 + 0.05 * (t * 17.0).sin();
        [c[0] + r * 1.15 * w * ang.cos(), c[1] + r * 0.75 * w * ang.sin(), 0.6 + 0.4 * (t * 3.0).sin().abs()]
    }).collect());
    let at = |i: &kb_domain::Instance| i.pos;
    let members = if follow::closed(&ring, st.close as f64) { follow::enclosed(&s0, None, &ring, &at) } else { Vec::new() };
    assert!(!members.is_empty(), "截图的圈应该圈住卡");
    let centers: Vec<[f64; 3]> = members.iter().filter_map(|m| s0.instances.iter().find(|i| i.id == *m)).map(|i| [i.pos[0], i.pos[1], 0.0]).collect();
    let anchor = Some(follow::bounds(&centers));
    let wave = finish((0..=60).map(|k| k as f64 / 60.0).map(|t| [c[0] - r * 1.2 + t * r * 2.4, c[1] - r - 60.0 + 18.0 * (t * 9.0).sin(), (t * std::f64::consts::PI).sin()]).collect());
    let mark = finish((0..=20).map(|k| k as f64 / 20.0).map(|t| [c[0] - r + t * r * 1.6, c[1] + r + 40.0 + 4.0 * t, 1.0]).collect());
    for (n, (tool, points, members, anchor)) in [("pen", ring, members.clone(), anchor), ("highlighter", mark, vec![], None), ("pen", wave, vec![], None)].into_iter().enumerate() {
        let s = Stroke { members, anchor, ..Stroke::new(id(10 + n as u64), a.region, tool, points) };
        s0.strokes.insert(s.id, s);
    }

    let s0 = Arc::new(s0);
    let mut s = Shooter::new(&s0, dir);
    let view = |size: (u32, u32, f64), zoom: f64, at: [f64; 2]| {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on(at);
        v
    };
    let mid = [c[0], c[1] + 80.0];
    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let t = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.shoot_with(&format!("board-{name}"), &s0, &t, &[(view(SIZES[0], 0.9, mid), plain(None), 0.0)]);
    }
    // 圈住的卡移动后：第一张成员往右下挪一大段，圈按成员现在的位置重建。
    let mut moved = Snapshot::clone(&s0);
    if let Some(i) = moved.instances.iter_mut().find(|i| i.id == members[0]) {
        i.pos = [i.pos[0] + 260.0, i.pos[1] + 140.0];
    }
    let moved = Arc::new(moved);
    let none = HashSet::new();
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        for zoom in [0.35, 0.9, 2.0] {
            s.shoot_with(&format!("{tag}-ink-{zoom}"), &s0, &theme, &[(view(size, zoom, mid), plain(None), 0.0)]);
        }
        s.shoot_with(&format!("{tag}-moved"), &moved, &theme, &[(view(size, 0.9, mid), plain(None), 0.0)]);
        // 套索正在圈（还没松手）：虚线跟着手。
        let lasso = Sketch { tool: InkTool::Lasso, brush: String::new(), color: None, points: (0..=40).map(|k| k as f64 / 40.0 * TAU * 0.9).map(|t| [c[0] + 200.0 * t.cos(), c[1] + 150.0 * t.sin(), 1.0]).collect(), erasing: HashSet::new() };
        s.shoot_with(&format!("{tag}-lasso"), &s0, &theme, &[(view(size, 0.9, mid), kb_scene::Ui { sketch: Some(&lasso), selected: &none, ..plain(None) }, 0.0)]);

        // 聊天里的进度卡：和白板上同一个组件，按嵌入时的版本取。
        let mut pane = ChatPane {
            entries: vec![Entry::User("反向传播那里还是没懂".into()), Entry::Ai("那我们先把练习做完，再回头看链式法则。".into()), Entry::Component { component: id(0), rev: s0.rev, kind: "progress".into() }],
            ..ChatPane::default()
        };
        crate::chat_shots::shoot(&mut s, &s0, &theme, size, &format!("chat-progress-{tag}"), &mut pane, &[]);
    }
}

fn d(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
