//! 白板编辑记号的离屏截图（`--shots edit`，ui-redesign.md「白板编辑规矩」）：选中一张（选中框 + 四个手柄）、
//! 没写标题的新卡（灰的"无标题"）、Shift 框选（卡碰到就选、区域整块框进来，区域也出选中框）、改大小（正文跟着重排、"宽 × 高"小签、对齐细线）、锁住的卡（淡墨 + 小锁）。
//! 用样张 j 那块白板（paper_shots.rs 的快照）；两种窗口（shots::SIZES），近看一档。手势的状态按松手前那一刻直接摆进 Ui。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{fit, Ui, Viewport, draw::Rect, marks::{Handles, Marks}};
use kb_theme::Theme;

use crate::{
    paper_shots::{snapshot, view},
    shots::{Env, SIZES, Shooter, plain},
};

const ZOOM: f64 = 1.06;
/// 改大小、选中的那张（散卡，局部就是世界）、锁住的那张、框选进来的区域：按标题从快照里找，位置和尺寸只认 paper_shots 那一份
/// （以前抄了一份坐标，样张版面挪了以后手柄和卡对不上）。
const CARD: &str = "十一月";
const LOCKED: &str = "周末去建材市场";
const REGION: &str = "工作 · 第四季度";

/// 标题是 title 的那个实例。
fn find(snap: &Snapshot, title: &str) -> Id {
    snap.instances.iter().find(|i| snap.nodes[&i.node].title == title).expect("paper_shots 里有这张").id
}

fn rect(v: &Viewport, c: [f64; 2], z: [f64; 2]) -> Rect {
    let (a, b) = (v.to_screen([c[0] - z[0] / 2.0, c[1] - z[1] / 2.0]), v.to_screen([c[0] + z[0] / 2.0, c[1] + z[1] / 2.0]));
    [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32]
}

/// 把"十一月"换成一段自由文字（功能 text，皮肤 bare：没有纸）：正文 body，宽 280、高一行。
fn free_text(theme: &Theme, snap: &Snapshot, id: Id, body: &str) -> Arc<Snapshot> {
    let mut b = snap.clone();
    let i = b.instances.iter_mut().find(|i| i.id == id).expect("刚找到");
    let node = b.nodes.get_mut(&i.node).expect("卡的笔记");
    (node.kind, node.title, node.body) = ("text".into(), body.lines().next().unwrap_or("").into(), body.into());
    // 高度和保存时同一条规矩（edit.rs into_requests）：按字算；空的新建文字是皮肤的默认一行高 40。
    let h = if body.is_empty() { 40.0 } else { fit::height(theme, "text", &node.title, body, 280.0, None) };
    (i.size, i.style) = (Some([280.0, h]), None);
    b.rev += 1;
    Arc::new(b)
}

pub fn run(c: &Env) {
    let theme: Theme = c.files.load().expect("主题有错");
    let mut snap = snapshot();
    let (id, locked, region) = (find(&snap, CARD), find(&snap, LOCKED), find(&snap, REGION));
    let card = snap.instances.iter().find(|i| i.id == id).expect("刚找到");
    let (at, size) = (card.pos, card.size.expect("paper_shots 的卡都写了尺寸"));
    // 区域里的卡（比例 1，局部即世界）合起来的外框：框选框盖住它、再碰到"十一月"的右上角。
    let kids: Vec<Id> = snap.instances.iter().filter(|i| i.parent == Some(region)).map(|i| i.id).collect();
    let (lo, hi) = snap.instances.iter().filter(|i| i.parent == Some(region)).fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), i| {
        let z = i.size.unwrap_or_default();
        ([lo[0].min(i.pos[0] - z[0] / 2.0), lo[1].min(i.pos[1] - z[1] / 2.0)], [hi[0].max(i.pos[0] + z[0] / 2.0), hi[1].max(i.pos[1] + z[1] / 2.0)])
    });
    snap.props.insert(locked, vec![(kb_domain::prop::LOCKED.to_string(), "true".to_string())]);
    let snap = Arc::new(snap);
    let blank = { let mut b = (*snap).clone(); let node = b.instances.iter().find(|i| i.id == id).expect("刚找到").node; b.nodes.get_mut(&node).expect("卡的笔记").title.clear(); b.rev += 1; Arc::new(b) };
    let mut s = Shooter::new(&snap, c.dir);
    let root = crate::shots::demo_root("edit");
    s.images(root);
    resized_prose(&mut s, &theme, &snap, id);
    for sz in SIZES {
        let v = view(sz, ZOOM);
        let tag = crate::shots::tag(sz);
        // 选中一张：光晕；指针在卡上时再加四个角手柄（白板先画一帧让状态过渡走完）。
        let one: HashSet<Id> = [id].into();
        let quiet = || Ui { selected: &one, ..plain(None) };
        s.shoot_with(&format!("select-rest-{tag}"), &snap, &theme, &[(v, quiet(), 0.0), (v, quiet(), 1.0)]);
        let ui = || Ui { selected: &one, marks: Marks { handles: Some((rect(&v, at, size), Handles::All)), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("select-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // Shift 框选：框盖住"工作"整块区域和"十一月"的一角——区域整块进来才选，卡碰到就选。
        let picked: HashSet<Id> = kids.iter().copied().chain([region, id]).collect();
        let m = 60.0;
        let r = { let (a, b) = (v.to_screen([at[0] + size[0] / 2.0 - 30.0, lo[1] - 2.0 * m]), v.to_screen([hi[0] + m, at[1] - size[1] / 2.0 + 30.0])); [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32] };
        let ui = || Ui { selected: &picked, marks: Marks { marquee: Some(r), ..Marks::default() }, ..plain(None) };
        s.shoot_with(&format!("marquee-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 改大小：拖右下角，左上不动，宽高吸到 8 的倍数（264 × 176）；正文跟着重排，指针旁"宽 × 高"，右边对上别的卡出一条竖线。
        let to = [264.0, 176.0];
        let shift = [(to[0] - size[0]) / 2.0, (to[1] - size[1]) / 2.0];
        let now = [at[0] + shift[0], at[1] + shift[1]];
        let r = rect(&v, now, to);
        let tip = [r[2], r[3]];
        let x = r[2];
        let guide = [[x, v.to_screen([0.0, hi[1]])[1] as f32], [x, r[3]]];
        let ui = || Ui {
            selected: &one,
            drag: Some((&one, shift)),
            size: Some((id, to)),
            marks: Marks { handles: Some((r, Handles::All)), pill: Some((tip, [264, 176])), guides: [Some(guide), None], ..Marks::default() },
            ..plain(None)
        };
        s.shoot_with(&format!("resize-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 锁住的卡选中：淡墨选中框 + 右上角小锁，没有手柄。
        let lock: HashSet<Id> = [locked].into();
        let ui = || Ui { selected: &lock, ..plain(None) };
        s.shoot_with(&format!("locked-{tag}"), &snap, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 新建的卡还没写标题：卡上标题位写灰的"无标题"（kb-theme untitled.rs），选中着。
        let ui = || Ui { selected: &one, ..plain(None) };
        s.shoot_with(&format!("untitled-{tag}"), &blank, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);

        // 自由文字（没有纸）：选中着、刚用文字工具建好（空，只有光标）、写了几个字。
        // 编辑那两张在输入框的位置补一道细竖线代替 egui 的光标（截图不跑 egui）：它该落在字要写的那一行里。
        let quiet_text = free_text(&theme, &snap, id, "写一行字");
        s.shoot_with(&format!("text-select-{tag}"), &quiet_text, &theme, &[(v, ui(), 0.0), (v, ui(), 1.0)]);
        let plain_card = snap.clone();
        for (name, body) in [("text-new", ""), ("text-typed", "写一行字"), ("card-edit", "")] {
            let t = if name == "card-edit" { plain_card.clone() } else { free_text(&theme, &snap, id, body) };
            let ui = || Ui { selected: &one, editing: Some(id), ..plain(None) };
            let mut stage = Shooter::stage(v);
            let mut frame = None;
            for now in [0.0, 1.0] {
                stage.view = v;
                frame = Some(stage.draw(&t, &theme, &ui(), now));
            }
            let mut frame = frame.expect("两帧");
            let e = frame.edit.take().expect("编辑中的卡在视野里");
            let b = e.body.as_ref().map(|s| s.rect);
            for slot in [&e.title, &e.body].into_iter().flatten() {
                let r = slot.rect;
                frame.list.items.push(kb_scene::draw::Prim::Fill { rect: [r[0], r[1], r[0] + 2.0, r[1] + slot.size * 1.3], radius: 0.0, corner: 1.0, color: [0.0, 0.0, 0.0, 1.0] });
            }
            println!("{name}-{tag}: 卡 {:?} 正文槽 {:?}", e.card, b);
            s.save(&format!("{name}-{tag}"), &frame.list, [v.size[0] as u32, v.size[1] as u32]);
        }
    }
}

/// 同一篇笔记的两个实例：一窄一宽，等高。重建后直接画，不用拖动中的临时尺寸。
fn resized_prose(s: &mut Shooter, theme: &Theme, snap: &Snapshot, id: Id) {
    let inst = snap.instance(id).unwrap();
    let mut note = snap.nodes[&inst.node].clone();
    note.kind = "note".into();
    note.title = "间隔复习".into();
    note.body = "重读时的熟悉感容易让人高估自己记住的内容。试着\n合上书，先用自己的话复述，再回到**原文**核对。\n\n\
                 Spaced practice works best when you\ntry to recall the idea before reading it again.\n\n\
                 隔一天，再问自己同一个问题。想不起来的地方，才是\n下次复习的重点。".into();
    let mut sample = Snapshot::default();
    sample.rev = snap.rev + 1;
    sample.nodes.insert(note.id, note);
    for (id, x, w) in [(Id(1), -280.0, 260.0), (Id(2), 150.0, 520.0)] {
        sample.instances.push(kb_domain::Instance { id, pos: [x, 0.0], size: Some([w, 320.0]), style: None, parent: None, ..inst.clone() });
    }
    let sample = Arc::new(sample);
    for (size, zoom) in [((900, 400, 1.0), 1.0), ((1620, 720, 1.5), 1.2), ((800, 360, 1.0), 0.88)] {
        let mut v = s.view_of(&sample, size, zoom);
        v.center_on([0.0, 0.0]);
        s.shoot_with(&format!("prose-{}", crate::shots::tag(size)), &sample, theme, &[(v, plain(None), 0.0)]);
    }
}
