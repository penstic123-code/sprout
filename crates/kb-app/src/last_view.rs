//! 上次离开的白板和镜头（restyle-v3.md 第 5 节）：退出时记一次，打开时还原，打开第一帧就落在原处、马上能记。
//! 记在库自己的 `.kb/view.toml`：每个库一份，跟着库走；它只是方便，读不到、读坏了就当没记过（从主白板开）。
//! 只在退出时写（window.rs `run` 的收尾，所有退出的路都从那里过），不按帧写。

use std::path::Path;

use kb_domain::{Id, Snapshot};
use kb_scene::Viewport;

use crate::camera::{Camera, Shot};

const FILE: &str = ".kb/view.toml";

/// 退出时记下：此刻的镜头，加上眼前所在最里层的白板 / 子白板（框实例，位置栏同一个算法 `crumbs::located`）。
pub fn save(folder: &Path, camera: &Camera, view: &Viewport, board: Option<Id>) {
    let s = camera.save(view);
    let mut t = toml::Table::new();
    let id = |i: Id| toml::Value::String(i.0.to_string());
    let pair = |p: [f64; 2]| toml::Value::Array(vec![p[0].into(), p[1].into()]);
    if let Some(f) = s.sheet {
        t.insert("sheet".into(), id(f));
    }
    if let Some((pan, zoom)) = s.under {
        t.insert("under_pan".into(), pair(pan));
        t.insert("under_zoom".into(), zoom.into());
    }
    if let Some(b) = board {
        t.insert("board".into(), id(b));
    }
    t.insert("pan".into(), pair(s.pan));
    t.insert("zoom".into(), s.zoom.into());
    if let Err(e) = kb_settings::write_atomic(&folder.join(FILE), t.to_string().as_bytes()) {
        eprintln!("记不下上次的白板镜头：{e}");
    }
}

/// 打开时还原：记的子白板或单独的板没了就回主白板（`Camera::restore` 管单独的板，这里管地图上的子白板）；没记过什么都不做。
pub fn restore(folder: &Path, camera: &mut Camera, view: &mut Viewport, snap: &Snapshot) {
    let Some(t) = std::fs::read_to_string(folder.join(FILE)).ok().and_then(|s| s.parse::<toml::Table>().ok()) else { return };
    let id = |k: &str| t.get(k).and_then(|v| v.as_str()).and_then(|s| s.parse().ok()).map(Id);
    let num = |k: &str| t.get(k).and_then(|v| v.as_float());
    let pair = |k: &str| match t.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_float()).collect::<Vec<_>>()).as_deref() {
        Some(&[x, y]) => Some([x, y]),
        _ => None,
    };
    let (Some(pan), Some(zoom)) = (pair("pan"), num("zoom")) else { return };
    // 地图上的子白板删了或收进了收集盒（实例还在、但不在地图上了）：保持 start_view 的主白板。单独打开的板由 `Camera::restore` 认。
    let sheet = id("sheet");
    if sheet.is_none() && id("board").is_some_and(|b| !snap.instance(b).is_some_and(|i| kb_domain::board::on_map(snap, i))) {
        return;
    }
    let under = pair("under_pan").zip(num("under_zoom"));
    camera.restore(&Shot { sheet, under, pan, zoom }, view, snap);
}
