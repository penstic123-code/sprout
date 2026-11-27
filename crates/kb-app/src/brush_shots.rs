//! 手绘的离屏截图（`kb-app <库> --brush-shots <目录>`，design/ink.md）：每种画笔一笔、形状辅助前后、贴纸和胶带、
//! AI 用 draw 命令画的批注（框、带手写字的箭头、贴纸、下划线）以及卡移动后批注跟着走。两种窗口大小、几个缩放级别。
//! 笔迹只加在内存里的快照上（不写库）；AI 那几笔经命令层算出改动（Engine::preview_changes）再盖上去，和真的一样。

use std::{sync::Arc};

use kb_command::{Ctx};
use kb_domain::{Actor, Id, Snapshot, Stroke};
use kb_scene::{Viewport, ink::snap};
use serde_json::json;

use crate::{
    shots::{SIZES, Shooter, plain, Env},
    };

pub fn run(c: &Env) {
    let (snap0, files, dir) = (&*c.snap, c.files, c.dir);
    let engine = c.engine.expect("截图要一个知识库");
    let theme = files.load().expect("主题有错");
    // 批注要的卡得在同一个空间里：取卡最多的那个空间（根空间或某个框）。
    let kids = |p: Option<Id>| snap0.instances.iter().filter(move |i| i.parent == p).count();
    // 批注挑根空间里卡最多的框：镜头在根空间，框里的卡用框的位置换算；框角的贴纸也贴在这个框上。
    let frame = snap0.instances.iter().filter(|f| f.parent.is_none()).max_by_key(|f| kids(Some(f.id))).expect("库里有框");
    let parent = Some(frame.id);
    let a = snap0.instances.iter().find(|i| i.parent == parent).expect("库里有卡");
    let region = a.region;
    let mut cards: Vec<_> = snap0.instances.iter().filter(|i| i.parent == parent).collect();
    // AI 批注挑挨在一起的几张卡：第一张卡和离它最近的几张，一屏看得全。
    let d = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]);
    let hub = cards.iter().map(|c| c.pos).min_by(|p, q| cards.iter().map(|c| d(*p, c.pos)).sum::<f64>().total_cmp(&cards.iter().map(|c| d(*q, c.pos)).sum::<f64>())).expect("库里有卡");
    cards.sort_by(|x, y| d(x.pos, hub).total_cmp(&d(y.pos, hub)));
    // 空白处：所有卡的下方，画笔、形状、贴纸画在那里。
    let floor = cards.iter().map(|i| i.pos[1]).fold(f64::MIN, f64::max) + 400.0;
    let left = cards.iter().map(|i| i.pos[0]).fold(f64::MAX, f64::min);
    let id = |n: u64| Id(((a.id.0 >> 64) << 64) | (0xB005_0000 + n as u128));
    let mut s = snap0.clone();
    let add = |s: &mut Snapshot, st: Stroke| _ = s.strokes.insert(st.id, st);

    // 每种画笔一笔波浪线，压力由轻到重再到轻；最后一行同一支笔换几种色板。
    let st = &theme.stroke;
    let wave = |y: f64, x0: f64| -> Vec<[f64; 3]> { (0..=40).map(|k| k as f64 / 40.0).map(|t| [x0 + t * 520.0, y + 22.0 * (t * 9.0).sin(), 0.25 + 0.75 * (t * std::f64::consts::PI).sin()]).collect() };
    for (k, b) in st.brushes.iter().enumerate() {
        add(&mut s, Stroke::new(id(k as u64), region, b, wave(floor + k as f64 * 70.0, left)));
    }
    for (k, c) in st.colors.iter().enumerate().skip(1) {
        let mut x = Stroke::new(id(20 + k as u64), region, "marker", wave(floor + st.brushes.len() as f64 * 70.0 + k as f64 * 26.0, left));
        x.color = Some(c.clone());
        add(&mut s, x);
    }

    // 形状辅助：左边是手画的样子，右边是认出来之后的标准形状。
    let sx = left + 700.0;
    let wob = |k: usize, amp: f64| ((k * 7919) % 13) as f64 / 13.0 * amp - amp / 2.0;
    let rough: Vec<Vec<[f64; 3]>> = vec![
        (0..=30).map(|k| [k as f64 * 8.0 + wob(k, 6.0), wob(k + 1, 10.0), 1.0]).collect(),
        (0..=30).map(|k| [k as f64 * 8.0, wob(k, 8.0) + k as f64 * 1.5, 1.0]).chain([[226.0, 30.0, 1.0], [212.0, 18.0, 1.0]]).collect(),
        (0..=80).map(|k| (k, k as f64 / 80.0)).map(|(k, t)| {
            let (x, y) = match (t * 4.0) as usize { 0 => (t * 4.0 * 220.0, 0.0), 1 => (220.0, (t * 4.0 - 1.0) * 130.0), 2 => (220.0 - (t * 4.0 - 2.0) * 220.0, 130.0), _ => (0.0, 130.0 - (t * 4.0 - 3.0) * 130.0) };
            [x + wob(k, 7.0), y + wob(k + 2, 7.0), 1.0]
        }).collect(),
        (0..=64).map(|k| (k, k as f64 / 60.0 * std::f64::consts::TAU)).map(|(k, t)| [110.0 + 110.0 * t.cos() + wob(k, 8.0), 70.0 + 100.0 * t.sin() + wob(k + 5, 8.0), 1.0]).collect(),
    ];
    for (k, r) in rough.iter().enumerate() {
        let y = floor + k as f64 * 250.0;
        let shift = |p: &[f64; 3], dx: f64| [p[0] + sx + dx, p[1] + y, p[2]];
        add(&mut s, Stroke::new(id(40 + k as u64), region, "pen", r.iter().map(|p| shift(p, 0.0)).collect()));
        let got = snap::snap(r, st.snap as f64, st.close as f64).expect("截图里的形状应该认得出");
        let mut x = Stroke::new(id(50 + k as u64), region, "pen", got.points.iter().map(|p| shift(p, 320.0)).collect());
        x.arrow = got.arrow;
        add(&mut s, x);
    }

    // 贴纸一排，下面再一排换了色板的。
    let dx = left + 1400.0;
    for (k, d) in st.decos.iter().enumerate() {
        let wide = theme.deco[d].aspect < st.deco_slant;
        let (x, y, size) = (dx + (k % 6) as f64 * 150.0, floor + (k / 6) as f64 * 150.0, if wide { 120.0 } else { 70.0 });
        let mut t = Stroke::new(id(60 + k as u64), region, "pen", vec![[x - size / 2.0, y, 1.0], [x + size / 2.0, y, 1.0]]);
        t.deco = Some(d.clone());
        add(&mut s, t);
    }

    // AI 的批注：走 draw 命令，和模型调用工具时一模一样。
    let ctx = Ctx::new(Actor::Ai);
    let frame_id = frame.id.to_string();
    let title = |i: usize| cards.get(i).map(|c| c.id.to_string()).unwrap_or_default();
    let calls = [
        json!({ "shape": "box", "target": title(0), "brush": "pencil" }),
        json!({ "shape": "arrow", "from": title(0), "to": title(1), "note": "这就是例子" }),
        json!({ "shape": "sticker", "name": "star", "target": title(1) }),
        json!({ "shape": "underline", "target": title(2), "brush": "highlighter" }),
        json!({ "shape": "sticker", "name": "tape", "target": title(2) }),
        json!({ "shape": "circle", "target": title(3), "brush": "crayon" }),
        json!({ "shape": "sticker", "name": "pin", "target": title(0) }),
        json!({ "shape": "sticker", "name": "washi_stripes", "target": frame_id }),
        json!({ "shape": "sticker", "name": "star", "target": frame_id, "at": "bottom_left" }),
        json!({ "shape": "sticker", "name": "binder", "target": title(1), "color": "teal" }),
        json!({ "shape": "sticker", "name": "washi_dots", "target": title(3) }),
        json!({ "shape": "sticker", "name": "flower", "target": title(3), "at": "bottom_right" }),
        json!({ "shape": "sticker", "name": "postage", "target": title(2), "at": "top_left" }),
    ];
    let mut ai = snap0.clone();
    for c in calls {
        for ch in engine.preview_changes("draw", c.clone(), &ctx).unwrap_or_else(|e| panic!("draw {c}：{e:?}")) {
            ai.apply(&ch);
        }
    }
    let mut moved = ai.clone();
    if let Some(i) = moved.instances.iter_mut().find(|i| i.id == cards[0].id) {
        i.pos = [i.pos[0] - 120.0, i.pos[1] + 90.0];
    }

    // 截图器和白板都按 Arc 拿快照（背景裁剪线程共享同一份）。
    let (s, ai, moved) = (Arc::new(s), Arc::new(ai), Arc::new(moved));
    let mut sh = Shooter::new(&s, dir);
    let view = |size: (u32, u32, f64), zoom: f64, at: [f64; 2]| {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on(at);
        v
    };
    let ai_at = frame.size.map_or(frame.pos, |z| [frame.pos[0] + z[0] / 2.0, frame.pos[1] + z[1] / 2.0]);
    for size in SIZES {
        let tag = crate::shots::tag(size);
        for zoom in [0.6, 1.0, 2.0] {
            sh.shoot_with(&format!("{tag}-brushes-{zoom}"), &s, &theme, &[(view(size, zoom, [left + 260.0, floor + 260.0]), plain(None), 0.0)]);
            sh.shoot_with(&format!("{tag}-ai-{zoom}"), &ai, &theme, &[(view(size, zoom, ai_at), plain(None), 0.0)]);
        }
        sh.shoot_with(&format!("{tag}-snap"), &s, &theme, &[(view(size, 0.7, [sx + 280.0, floor + 400.0]), plain(None), 0.0)]);
        sh.shoot_with(&format!("{tag}-decos"), &s, &theme, &[(view(size, 1.0, [dx + 400.0, floor + 300.0]), plain(None), 0.0)]);
        sh.shoot_with(&format!("{tag}-ai-moved"), &moved, &theme, &[(view(size, 1.0, ai_at), plain(None), 0.0)]);
    }
}
