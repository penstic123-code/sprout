//! 套索圈中笔迹后的「存为图片」条的离屏截图（`kb-app <库> --shots float <目录>`，图在 `float/` 下的 `*-stroke-bar`）：
//! 白板空地上三笔（钢笔波浪、天蓝马克笔、带箭头的线）都圈中，条在笔迹上方；两种窗口加一档 200%。笔迹只加在内存快照里，不写库。

use std::{collections::HashSet, sync::Arc};

use kb_domain::{Id, Snapshot, Stroke};
use kb_scene::{Ui, Viewport, ink::export};
use kb_ui::Input;

use crate::{
    shots::{Env, SIZES, Shooter, plain},
    stroke_bar::{In, StrokeBar},
};

pub fn run(c: &Env) {
    let (files, dir) = (c.files, c.dir);
    let theme = files.load().expect("主题有错");
    let mut base = Snapshot::clone(&c.snap);
    let region = base.instances.first().expect("库里有卡").region;
    // 空地：所有卡的下面，镜头里只有纸和笔迹。
    let right = base.instances.iter().map(|i| i.pos[0]).fold(f64::MAX, f64::min);
    let down = base.instances.iter().filter(|i| i.parent.is_none()).map(|i| i.pos[1]).fold(f64::MIN, f64::max) + 2500.0;
    let id = |n: u128| Id(0xB00B_0000 + n);
    let wave = |y: f64| -> Vec<[f64; 3]> { (0..=30).map(|k| f64::from(k) / 30.0).map(|t| [right + t * 360.0, down + y + 26.0 * (t * 7.0).sin(), 1.0]).collect() };
    let mut marker = Stroke::new(id(2), region, "marker", wave(90.0));
    marker.color = Some("sky".into());
    let mut arrow = Stroke::new(id(3), region, "pen", vec![[right, down + 190.0, 1.0], [right + 360.0, down + 170.0, 1.0]]);
    arrow.arrow = true;
    for s in [Stroke::new(id(1), region, "pen", wave(0.0)), marker, arrow] {
        base.strokes.insert(s.id, s);
    }
    let snap = &Arc::new(base);
    let picked: HashSet<Id> = [id(1), id(2), id(3)].into();
    let none = HashSet::new();
    let mut s = Shooter::new(snap, dir);
    for size in SIZES.into_iter().chain([(2560, 1440, 2.0)]) {
        let dpr = size.2 as f32;
        let win = [size.0 as f32, size.1 as f32];
        let mut v = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on([right + 180.0, down + 90.0]);
        let mut stage = Shooter::stage(v);
        let ui = Ui { selected: &none, selected_strokes: &picked, ..plain(None) };
        stage.draw(snap, &theme, &ui, 0.0);
        let mut list = stage.draw(snap, &theme, &ui, 0.0).list;
        let placed = stage.board.placed_strokes(Some(&picked), &v);
        let bounds = export::bounds(&placed, &theme).map(|b| {
            let (a, z) = (v.to_screen([b[0], b[1]]), v.to_screen([b[2], b[3]]));
            [a[0] as f32, a[1] as f32, z[0] as f32, z[1] as f32]
        });
        let (input, mut st) = (Input::default(), kb_ui::UiState::default());
        st.set_reduced(true);
        let mut kui = kb_ui::Ui::new(&theme, &mut st, &input, dpr, 0.0);
        StrokeBar::default().frame(&mut kui, &In { theme: &theme, bounds, with_cards: false, d: dpr, side: 0.0, win });
        list.items.extend(kui.finish().list.items);
        s.save(&format!("{}-stroke-bar", crate::shots::tag(size)), &list, [size.0, size.1]);
    }
}
