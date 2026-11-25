//! 框的样式和背景的离屏截图（`kb-app --frame-look-shots <目录>`，design/canvas-objects.md「框的样式和背景」）：
//! 四种框皮肤（[frame] 本身的细线和 [paint] frames）各两个框——上面涂一种纸色，下面无背景——
//! 在展开、收起成目录卡、远看三种距离下各一张；再加一张选中框时的调色盘。两种窗口。不碰知识库，快照在内存里造。

use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use kb_domain::{Id, Instance, Node, Snapshot, Status};
use kb_scene::{Viewport, ui::Ui};
use kb_theme::Theme;

use crate::{
    paint_shots,
    shots::{SIZES, Shooter, plain},
    themes::Files,
};

/// 展开（框里的卡标题看得清）、收起成目录卡、远看。
const STATES: [(&str, f64); 3] = [("open", 1.25), ("closed", 0.7), ("far", 0.2)];
/// 两个框的背景：涂一种纸色、无背景。
const BACKS: [&str; 2] = ["tint = \"sage\"\nfill = \"@bg\"", "fill = \"$clear\""];
/// 框和框的间距（世界单位）：一列一种皮肤，一行一种背景。
const STEP: [f64; 2] = [900.0, 330.0];
const TITLES: [&str; 3] = ["平行结构", "每天写一段", "删掉多余的词"];

fn node(snap: &mut Snapshot, id: Id, kind: &str, title: &str) {
    snap.nodes.insert(id, Node { id, kind: kind.to_string(), status: Status::Confirmed, title: title.to_string(), body: String::new(), aliases: vec![] });
}

/// 第 col 列是皮肤 looks[col]（None = [frame] 本身），第 row 行是背景 BACKS[row]；每个框里三张卡。
fn snapshot(looks: &[Option<&str>]) -> Snapshot {
    let mut snap = Snapshot { rev: 1, nodes: HashMap::new(), ..Snapshot::default() };
    let mut n = 300_000u128;
    for (col, look) in looks.iter().enumerate() {
        for (row, back) in BACKS.iter().enumerate() {
            let frame = Id(n);
            n += 1;
            node(&mut snap, frame, "group", &format!("写作 {}", col + 1));
            let style = look.map_or(back.to_string(), |l| format!("{back}\nframe = \"{l}\""));
            let pos = [col as f64 * STEP[0], row as f64 * STEP[1]];
            snap.instances.push(Instance { id: frame, node: frame, region: Id(0), parent: None, pos, size: None, style: Some(style), pad: None });
            for (i, title) in TITLES.iter().enumerate() {
                let id = Id(n);
                n += 1;
                node(&mut snap, id, "note", title);
                snap.instances.push(Instance { id, node: id, region: Id(0), parent: Some(frame), pos: [i as f64 * 280.0, 0.0], size: None, style: None, pad: None });
            }
        }
    }
    snap
}

pub fn run(files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme: Theme = files.load().expect("主题有错");
    let names: Vec<Option<&str>> = std::iter::once(None).chain(theme.paint.frames.iter().map(|s| Some(s.as_str()))).collect();
    let snap = Arc::new(snapshot(&names));
    let mut s = Shooter::new(&snap, dir);
    let none = HashSet::new();
    for size in SIZES {
        let tag = format!("{}x{}", size.0, size.1);
        for (col, look) in names.iter().enumerate() {
            for (state, zoom) in STATES {
                let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
                v.center_on([col as f64 * STEP[0], STEP[1] / 2.0]);
                let ui = || Ui { selected: &none, ..plain(None) };
                // 展开 / 收起有过渡：喂几帧让它走完再存。
                let steps = [(v, ui(), 0.0), (v, ui(), 1.0), (v, ui(), 2.0)];
                s.shoot_with(&format!("{tag}-{}-{state}", look.unwrap_or("thin")), &snap, &theme, &steps);
            }
        }
        // 选中一个框：调色盘出框的三排（背景、框皮肤、纹理和留白）。
        let mut v = Viewport { pan: [0.0, 0.0], zoom: 0.7, dpr: size.2, size: [size.0 as f64, size.1 as f64] };
        v.center_on([0.0, 0.0]);
        let selected: HashSet<Id> = [snap.instances[0].id].into();
        paint_shots::shoot(&mut s, &snap, &theme, v, size, &selected, &format!("{tag}-palette"));
    }
}
