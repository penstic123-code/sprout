//! 白板本体的离屏截图（`--shots board` 的 board、style 两个场景）：几个缩放级别 × 两种窗口、级别过渡的中间帧、悬停、选中拖动框选、
//! 铅笔对照；另一张"功能 × 皮肤"矩阵（和实验室 lab/out/ 的同名截图对照）；`--shots pile`：区域一叠从中间档切进地图档的一串缩放。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::{Ui, Viewport};

use crate::shots::{Env, SIZES, Shooter, plain};

const ZOOMS: [f64; 6] = [0.06, 0.25, 0.5, 0.8, 1.6, 3.0];
/// 平铺一万张的远看：最远（zoom_min）、平涂面和纸形交界两边、刚换成纸形。
const FLAT_ZOOMS: [f64; 4] = [0.04, 0.07, 0.1, 0.14];

pub fn board(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    if let Some(f) = c.folder.clone() {
        s.images(f);
    }

    for size in SIZES {
        for zoom in ZOOMS {
            let v = s.view(size, zoom);
            s.shoot(&format!("{}-z{zoom}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
        }
    }

    // 没整理过的平铺一万张（bench 的「平铺一万张全景平移」同一份数据）：远看的纸形、平涂的面（[lod] flat）两档和它们的交界。
    let flat = std::sync::Arc::new(crate::fake::flat(10_000));
    for size in SIZES {
        for zoom in FLAT_ZOOMS {
            let mut v = s.view_of(&flat, size, zoom);
            v.center_on(crate::focus::home(&flat));
            s.shoot_with(&format!("flat-{}-z{zoom}", crate::shots::tag(size)), &flat, &theme, &[(v, plain(None), 0.0)]);
        }
    }

    let size = SIZES[0];
    // 标签 → 卡片的过渡走到一半：先停在标签级，再放大越过阈值，取过渡时长一半处的一帧。
    let half = theme.transition("lod").ms as f64 / 2000.0;
    let (a, b) = (s.view(size, theme.lod.label_to_card * 0.9), s.view(size, theme.lod.label_to_card * 1.2));
    s.shoot("transition-label-card-half", &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);

    // 悬停：鼠标放在屏幕中心（中心主题）右边一格的卡片上。
    let v = s.view(size, 1.0);
    let cursor = Some([v.size[0] as f32 / 2.0 + 300.0, v.size[1] as f32 / 2.0]);
    s.shoot("hover", &theme, &[(v, plain(None), 0.0), (v, plain(cursor), 0.1), (v, plain(cursor), 2.0)]);

    // 选中三张卡、拖动预览偏移、框选框。
    let v = s.view(size, 1.0);
    let home = crate::focus::home(&c.snap);
    let mut near: Vec<_> = c.snap.instances.iter().collect();
    near.sort_by(|x, y| (x.pos[0] - home[0]).hypot(x.pos[1] - home[1]).total_cmp(&(y.pos[0] - home[0]).hypot(y.pos[1] - home[1])));
    let picked: HashSet<Id> = near.iter().skip(2).take(3).map(|i| i.id).collect();
    let ui = Ui { selected: &picked, drag: Some((&picked, [40.0, 30.0])), marks: kb_scene::marks::Marks { marquee: Some([300.0, 200.0, 700.0, 500.0]), ..Default::default() }, ..plain(None) };
    s.shoot("selected-drag-marquee", &theme, &[(v, ui, 0.0)]);

    // 对照：铅笔参数全关，就是干净的标准线。
    let mut clean = theme.clone();
    clean.pencil = kb_theme::Pencil { passes: 1.0, jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    s.shoot("clean-lines-z1.6", &clean, &[(s.view(size, 1.6), plain(None), 0.0)]);
    s.shoot("pencil-z1.6", &theme, &[(s.view(size, 1.6), plain(None), 0.0)]);
}

/// 区域一叠（地图档，cover.rs）：门槛两边到最远的一串缩放 × 两种窗口；再一张从中间档缩进地图档、过渡走到一半的帧。
const PILE_ZOOMS: [f64; 8] = [0.04, 0.06, 0.1, 0.15, 0.2, 0.25, 0.28, 0.32];

pub fn pile(c: &Env) {
    let theme = c.files.load().expect("主题有错");
    let mut s = Shooter::new(&c.snap, c.dir);
    if let Some(f) = c.folder.clone() {
        s.images(f);
    }
    for size in SIZES {
        for zoom in PILE_ZOOMS {
            let v = s.view(size, zoom);
            s.shoot(&format!("{}-z{zoom}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
        }
    }
    let half = theme.transition("unfold").ms as f64 / 2000.0;
    let (a, b) = (s.view(SIZES[0], 0.32), s.view(SIZES[0], 0.25));
    s.shoot("enter-map-half", &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);
}

/// 远看对照（主人看样子用）：三处（"写作"区域、"甲午战争"那张卡、"机器学习"区域——框里套框，库里没有就取总览）各在两种窗口大小的
/// 近看、中间档（几档）、地图档拍一张。
const FAR_ZOOMS: [f64; 8] = [1.0, 0.7, 0.45, 0.32, 0.3, 0.25, 0.2, 0.1];
const FAR_SPOTS: [(&str, &str); 3] = [("a", "写作"), ("b", "甲午战争"), ("c", "机器学习")];

pub fn farlook(c: &Env) {
    use kb_scene::cull::Job;
    let theme = c.files.load().expect("主题有错");
    let cull = Job { key: (theme.version, c.snap.rev), snap: c.snap.clone(), theme: std::sync::Arc::new(theme.clone()), config: crate::vault::default_space(), link: Some(crate::settings::default_link()), prev: None, aspect: None }.run();
    let mut s = Shooter::new(&c.snap, c.dir);
    if let Some(f) = c.folder.clone() {
        s.images(f);
    }
    for (tag, title) in FAR_SPOTS {
        let at = c.snap.instances.iter().find(|i| c.snap.nodes.get(&i.node).is_some_and(|n| n.title == title)).and_then(|i| cull.spaces.at.get(&i.id)).map(|&k| cull.spaces.pos_in(&c.snap, k, 0));
        for size in SIZES {
            for zoom in FAR_ZOOMS {
                let mut v = s.view(size, zoom);
                if let Some(p) = at {
                    v.center_on(p);
                }
                s.shoot(&format!("{tag}-{}-z{zoom}", crate::shots::tag(size)), &theme, &[(v, plain(None), 0.0)]);
            }
        }
    }
}

/// 一张白板、一张"功能 × 皮肤"矩阵。主题只用内置的默认，不读磁盘上的文件，截图可以复现。
pub fn style(c: &Env) {
    // 皮肤按主题文件里写的顺序排成列（同实验室 Object.keys 的顺序）。
    let skins: Vec<&str> = kb_theme::EMBEDDED.lines().filter_map(|l| l.strip_prefix("[skin.")?.strip_suffix(']')).collect();
    let (wall, bounds) = crate::wall::snapshot(&skins);
    let wall = std::sync::Arc::new(wall);
    let mut s = Shooter::new(&c.snap, c.dir);
    let theme = kb_theme::load(&[]).expect("内置主题有错");
    let v = s.view(SIZES[0], 0.8);
    s.shoot("default-board", &theme, &[(v, plain(None), 0.0)]);
    // 矩阵永远是卡片级（同实验室样式墙），镜头框住整张矩阵，留 60 像素边（同 lab/archive/old-canvas/camera.js 的 fit）。
    let mut card = theme.clone();
    card.lod.label_to_card = 0.0;
    card.lod.hysteresis = 0.0;
    let (w, h, margin) = (1600.0, 1000.0, 60.0);
    let zoom = ((w - margin * 2.0) / (bounds[2] - bounds[0])).min((h - margin * 2.0) / (bounds[3] - bounds[1]));
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: 1.0, size: [w, h] };
    v.center_on([(bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0]);
    s.shoot_with("default-matrix", &wall, &card, &[(v, plain(None), 0.0)]);
}
