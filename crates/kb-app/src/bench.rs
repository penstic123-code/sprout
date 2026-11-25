//! 离屏基准（`kb-app --fake --bench`，一万节点加 `--nodes 10000`）：不开窗口，一段一段量每帧的时间。
//! 段：三个级别（点、标签、卡片）各平移一段；从全景一路放大到卡片一段；选中 500 张卡一路拖动（卡片级、全景各一段）。
//! 分开报：白板出绘制清单（kb-scene，含命中索引重建）、渲染提交（kb-render）、两者之和（界面线程的预算，16.7 ms），
//! 和连读回在内的整帧（GPU 做完为止的上限）。每项 P50 / P95 / 最大毫秒。两种窗口尺寸。

use std::{collections::HashSet, time::{Duration, Instant}};

use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, Ui, Viewport};

use crate::themes::Files;

const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];
const PICK: usize = 500;
const FRAMES: usize = 90;
const WARMUP: usize = 10;

/// 一段：起始缩放、每帧缩放倍数、每帧平移（屏幕像素）、拖不拖。
struct Segment {
    name: &'static str,
    zoom: f64,
    zoom_step: f64,
    pan_step: [f64; 2],
    drag: bool,
}

const SEGMENTS: [Segment; 6] = [
    Segment { name: "平移 点级", zoom: 0.15, zoom_step: 1.0, pan_step: [6.0, 4.0], drag: false },
    Segment { name: "平移 标签级", zoom: 0.45, zoom_step: 1.0, pan_step: [6.0, 4.0], drag: false },
    Segment { name: "平移 卡片级", zoom: 1.0, zoom_step: 1.0, pan_step: [6.0, 4.0], drag: false },
    // 0.06 → 约 1.6：90 帧乘 1.037，三次换级、两次换层都在里面。
    Segment { name: "缩放 全景到卡片", zoom: 0.06, zoom_step: 1.037, pan_step: [0.0, 0.0], drag: false },
    Segment { name: "拖动 500 卡片级", zoom: 1.0, zoom_step: 1.0, pan_step: [0.0, 0.0], drag: true },
    Segment { name: "拖动 500 全景", zoom: 0.25, zoom_step: 1.0, pan_step: [0.0, 0.0], drag: true },
];

pub fn run(snap: &Snapshot, files: &Files) {
    let theme = files.load().expect("主题有错");
    let (device, queue) = device::headless();
    let mut renderer = Renderer::new(&device);
    let home = crate::focus::home(snap);
    let mut near: Vec<_> = snap.instances.iter().collect();
    near.sort_by(|a, b| (a.pos[0] - home[0]).hypot(a.pos[1] - home[1]).total_cmp(&(b.pos[0] - home[0]).hypot(b.pos[1] - home[1])));
    let picked: HashSet<Id> = near.iter().take(PICK).map(|i| i.id).collect();
    let none = HashSet::new();
    println!("{} 个实例、{} 条关系；每段 {FRAMES} 帧，P50 / P95 / 最大毫秒", snap.instances.len(), snap.relations.len());
    for (w, h, dpr) in SIZES {
        let tex = readback::target(&device, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let target = tex.create_view(&Default::default());
        for seg in &SEGMENTS {
            let mut view = Viewport { pan: [0.0, 0.0], zoom: seg.zoom, dpr, size: [w as f64, h as f64] };
            view.center_on(home);
            let mut board = Board::new(&theme, seg.zoom);
            let (mut scene, mut render, mut ui_thread, mut total) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            // 前几帧热身（排版缓存、着色器），不计。
            for f in 0..FRAMES + WARMUP {
                if f >= WARMUP {
                    let k = (f - WARMUP) as f64;
                    view.zoom = seg.zoom * seg.zoom_step.powf(k);
                    view.center_on(home);
                    view.pan = [view.pan[0] - seg.pan_step[0] * k, view.pan[1] - seg.pan_step[1] * k];
                }
                let selected = if seg.drag { &picked } else { &none };
                let drag = seg.drag.then(|| (&picked, [f as f64 * 3.0, f as f64 * 2.0]));
                let ui = Ui { cursor: None, selected, drag, marquee: None, editing: None, focus: None, sketch: None };
                let t0 = Instant::now();
                let list = board.frame(snap, &view, &theme, &ui, f as f64 / 60.0).list;
                let t1 = Instant::now();
                renderer.render(&device, &queue, &list, &target, [w, h]);
                let t2 = Instant::now();
                readback::read(&device, &queue, &tex);
                let t3 = Instant::now();
                if f >= WARMUP {
                    scene.push(t1 - t0);
                    render.push(t2 - t1);
                    ui_thread.push(t2 - t0);
                    total.push(t3 - t0);
                }
            }
            println!(
                "{w}x{h}@{dpr} {}: 白板 {}  渲染提交 {}  界面线程 {}  整帧含读回 {}",
                seg.name,
                stats(&mut scene),
                stats(&mut render),
                stats(&mut ui_thread),
                stats(&mut total)
            );
        }
    }
}

/// P50 / P95 / 最大，毫秒。
fn stats(v: &mut [Duration]) -> String {
    v.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let at = |q: f64| ms(v[((v.len() - 1) as f64 * q).round() as usize]);
    format!("{:.1}/{:.1}/{:.1}", at(0.5), at(0.95), ms(v[v.len() - 1]))
}
