//! P6 的离屏截图（`kb-app --p6-shots <目录>`）：连线样式（七种风格）、预算超出时的聚合线、
//! 聚焦前 / 中途 / 后 / 退出中途、两层聚焦、搜索框有结果时、草稿和已确认的卡（七种风格各一张）。两种窗口大小。
//! 演示库里的卡都已确认，这里在内存里把一半改成草稿（不写库），两种样子才有对照。

use std::{collections::HashSet, path::Path, sync::Arc};

use kb_domain::{Id, Snapshot, Status};
use kb_scene::{Ui, Viewport};
use kb_theme::Theme;
use kb_ui::Input;

use crate::{
    board_bar::Bar,
    shots::{SIZES, Shooter, plain},
    spotlight::Spotlight,
    themes::Files,
};

pub fn run(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut mixed = Snapshot::clone(snap);
    for n in mixed.nodes.values_mut() {
        n.status = if n.id.seed() % 2 == 0 { Status::Confirmed } else { Status::Draft };
    }
    let mixed = Arc::new(mixed);
    let snap = &mixed;
    let mut s = Shooter::new(snap, dir);
    // 关系最多的那张卡：聚焦、选中都用它。
    let center = snap
        .instances
        .iter()
        .max_by_key(|i| snap.relations.iter().filter(|r| r.from == i.node || r.to == i.node).count())
        .expect("库里有卡");
    let picked: HashSet<Id> = [center.id].into();
    let at = |size: (u32, u32, f64), zoom: f64| {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on(center.pos);
        v
    };

    // 连线样式：每种风格一张，选中关系最多的卡（和它相连的线排在预算最前面）。
    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let t = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.shoot_with(&format!("edges-{name}"), snap, &t, &[(at(SIZES[0], 0.7), pick(&picked, None), 0.0)]);
        // 草稿和已确认在正常缩放下的对照：虚线要一眼看出"还没定"，又比已确认的框轻。
        s.shoot_with(&format!("drafts-{name}"), snap, &t, &[(at(SIZES[0], 1.0), plain(None), 0.0)]);
    }

    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        // 预算：同一个视野，默认预算一张、预算压到 30 一张（超出的聚合成带计数的粗线）。
        let v = s.view(size, 0.2);
        s.shoot_with(&format!("{tag}-budget-default"), snap, &theme, &[(v, plain(None), 0.0)]);
        let mut tight = theme.clone();
        tight.edge.budget = 30.0;
        s.shoot_with(&format!("{tag}-budget-30"), snap, &tight, &[(v, plain(None), 0.0)]);

        // 聚焦：前、中途、后；退出的中途；两层。
        let half = theme.transition("focus").ms as f64 / 2000.0;
        let mut spot = Spotlight::default();
        spot.enter(center.id, snap, &theme, (None, crate::vault::default_space()));
        spot.wait();
        let v = at(size, 0.45);
        s.shoot_with(&format!("{tag}-focus-before"), snap, &theme, &[(v, pick(&picked, None), 0.0)]);
        s.shoot_with(&format!("{tag}-focus-half"), snap, &theme, &[(v, pick(&picked, None), 0.0), (v, pick(&picked, spot.view()), 1.0), (v, pick(&picked, spot.view()), 1.0 + half)]);
        s.shoot_with(&format!("{tag}-focus-on"), snap, &theme, &[(v, pick(&picked, None), 0.0), (v, pick(&picked, spot.view()), 1.0), (v, pick(&picked, spot.view()), 3.0)]);
        let leave = [(v, pick(&picked, None), 0.0), (v, pick(&picked, spot.view()), 1.0), (v, pick(&picked, spot.view()), 3.0), (v, pick(&picked, None), 4.0), (v, pick(&picked, None), 4.0 + half)];
        s.shoot_with(&format!("{tag}-focus-leaving"), snap, &theme, &leave);
        let back = [(v, pick(&picked, None), 0.0), (v, pick(&picked, spot.view()), 1.0), (v, pick(&picked, spot.view()), 3.0), (v, pick(&picked, None), 4.0), (v, pick(&picked, None), 6.0)];
        s.shoot_with(&format!("{tag}-focus-after"), snap, &theme, &back);
        let mut two = Spotlight::default();
        two.depth = 2;
        two.enter(center.id, snap, &theme, (None, crate::vault::default_space()));
        two.wait();
        let v2 = at(size, 0.45);
        let steps = [(v2, pick(&picked, None), 0.0), (v2, pick(&picked, two.view()), 1.0), (v2, pick(&picked, two.view()), 3.0)];
        s.shoot_with(&format!("{tag}-focus-depth2"), snap, &theme, &steps);

        // 草稿和已确认混在一起（卡片级）。
        s.shoot_with(&format!("{tag}-drafts"), snap, &theme, &[(at(size, 1.2), plain(None), 0.0)]);

        search(&mut s, snap, &theme, size, &format!("{tag}-search"));
    }
}

/// 选中 picked 的界面状态，focus 是聚焦的临时位置。
fn pick<'a>(picked: &'a HashSet<Id>, focus: Option<&'a kb_scene::ui::Focus>) -> Ui<'a> {
    Ui { cursor: None, selected: picked, drag: None, marquee: None, editing: None, focus, sketch: None, proposals: &[], link: None, note_edit: None, ink: false }
}

/// 搜索框有结果时：结果按标题里含"学习"的卡摆（截图不跑检索模型），打的字直接写在框里（真窗口里是 egui 打的）。
fn search(s: &mut Shooter, snap: &Arc<Snapshot>, theme: &Theme, size: (u32, u32, f64), name: &str) {
    let mut bar = Bar::default();
    bar.search.query = "学习".into();
    let mut hits: Vec<(Id, String)> = snap.nodes.values().filter(|n| n.title.contains("学习")).map(|n| (n.id, n.title.clone())).collect();
    hits.sort_by(|a, b| a.1.cmp(&b.1));
    bar.search.found("学习".into(), hits);
    let v = s.view(size, 0.5);
    let mut board = kb_scene::Board::new(theme, v.zoom, crate::vault::default_space());
    let mut list = board.frame(snap, &v, theme, &plain(None), 0.0).list;
    let input = Input::default();
    let dpr = size.2 as f32;
    let mut st = std::mem::take(&mut bar.ui);
    let mut ui = kb_ui::Ui::new(theme, &mut st, &input, dpr, 0.0);
    let text = bar.frame(&mut ui, theme, [size.0 as f32, size.1 as f32], dpr, true);
    ui.label(text, &bar.search.query, "input");
    list.items.extend(ui.finish().list.items);
    s.save(name, &list, [size.0, size.1]);
}
