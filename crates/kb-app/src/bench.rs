//! 离屏基准（`kb-app --fake --bench`）：不开窗口，选中 500 张卡一路拖动，量每帧的时间。
//! 分开报：白板出绘制清单（kb-scene，含命中索引重建）、渲染提交（kb-render）、连读回在内的整帧（GPU 做完为止的上限）。
//! 两个缩放：卡片级别（拖的卡大多在屏外）和全景（2000 个都在屏内），两种窗口尺寸。

use std::{collections::HashSet, time::Instant};

use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, Ui, Viewport};

use crate::themes::Files;

const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];
const ZOOMS: [f64; 2] = [1.0, 0.25];
const PICK: usize = 500;
const FRAMES: usize = 60;

pub fn run(snap: &Snapshot, files: &Files) {
    let theme = files.load().expect("主题有错");
    let (device, queue) = device::headless();
    let mut renderer = Renderer::new(&device);
    let home = crate::focus::home(snap);
    let mut near: Vec<_> = snap.instances.iter().collect();
    near.sort_by(|a, b| (a.pos[0] - home[0]).hypot(a.pos[1] - home[1]).total_cmp(&(b.pos[0] - home[0]).hypot(b.pos[1] - home[1])));
    let picked: HashSet<Id> = near.iter().take(PICK).map(|i| i.id).collect();
    println!("{} 个实例，拖动其中 {}；每项 {FRAMES} 帧的平均 / 最大毫秒", snap.instances.len(), picked.len());
    for (w, h, dpr) in SIZES {
        for zoom in ZOOMS {
            let mut view = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
            view.center_on(home);
            let tex = readback::target(&device, w, h, wgpu::TextureFormat::Rgba8Unorm);
            let target = tex.create_view(&Default::default());
            let mut board = Board::new(&theme, zoom);
            let (mut scene, mut render, mut total) = (Vec::new(), Vec::new(), Vec::new());
            // 前 10 帧热身（排版缓存、着色器），不计。
            for f in 0..FRAMES + 10 {
                let ui = Ui { cursor: None, selected: &picked, drag: Some((&picked, [f as f64 * 3.0, f as f64 * 2.0])), marquee: None, editing: None, focus: None, sketch: None };
                let t0 = Instant::now();
                let list = board.frame(snap, &view, &theme, &ui, f as f64 / 60.0).list;
                let t1 = Instant::now();
                renderer.render(&device, &queue, &list, &target, [w, h]);
                let t2 = Instant::now();
                readback::read(&device, &queue, &tex);
                let t3 = Instant::now();
                if f >= 10 {
                    scene.push(t1 - t0);
                    render.push(t2 - t1);
                    total.push(t3 - t0);
                }
            }
            let ms = |v: &[std::time::Duration]| {
                let avg = v.iter().map(|d| d.as_secs_f64()).sum::<f64>() / v.len() as f64 * 1e3;
                let max = v.iter().map(|d| d.as_secs_f64()).fold(0.0, f64::max) * 1e3;
                format!("{avg:.2} / {max:.2}")
            };
            println!("{w}x{h}@{dpr} 缩放 {zoom}: 白板 {}  渲染提交 {}  整帧含读回 {}", ms(&scene), ms(&render), ms(&total));
        }
    }
}
