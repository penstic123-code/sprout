//! 离屏基准（`kb-app --fake --bench --nodes 10000`）：不开窗口，按一段写好的使用过程一帧一帧量界面线程。
//! 过程：打开 → 卡片级平移 → 从卡片一路缩到全景再放回来（三级、地图各层都过）→ 点级平移 → 选中 500 张卡拖动、
//! 松手（发布一份新快照）→ 聚焦一张卡、再退出 → 跳到搜索结果（远处的一张卡）→ 进一个框放大、再退回根空间放大
//! （进出框的相机归界面，这里直接换当前空间）。另量一段没整理过的平铺一万张（`fake::flat`）的全景平移，单独报，不算进门槛
//! （design/space-build.md「两层裁剪」第 6 条：过不了就报回来，真正的解是整理长出枢纽）。和真窗口一样走后台重建（background.rs）。
//! 一帧 = 白板出绘制清单 + 渲染提交（界面线程的活）；报整段的 P50 / P99 / 最大毫秒，两种窗口尺寸。另报提交后 GPU 还要画多久（不算门槛）。
//! 门槛（负责人：整体使用时不能有一丝卡顿和停帧）：最大 ≤ 16 ms，P99 ≤ 8 ms；不过就以 1 退出（scripts/perf-gate.ps1）。
//! `--inline`：缓存当场重建、聚焦当场排（改前的做法），量对比用，不判门槛。

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, Ui, Viewport, cull::Cull};

use crate::{background::Latest, spotlight::Spotlight, themes::Files};

const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];
const PICK: usize = 500;
const MAX_MS: f64 = 16.0;
const P99_MS: f64 = 8.0;

/// 过程里的一步：多少帧、每帧怎么动。
enum Step {
    /// 每帧平移（屏幕像素）。
    Pan(usize, [f64; 2]),
    /// 每帧缩放倍数。
    Zoom(usize, f64),
    /// 拖着选中的卡走，最后松手（新快照）。
    Drag(usize),
    /// 聚焦离视野中心最近的卡，停几帧，再退出停几帧。
    Focus(usize),
    /// 跳到远处一张卡（搜索选中），停几帧。
    Jump(usize),
    /// 进第一个框（框里放大 n 帧），再回根空间（放大 n 帧）。
    Enter(usize),
}

impl Step {
    fn name(&self) -> &'static str {
        match self {
            Step::Pan(..) => "平移",
            Step::Zoom(_, k) if *k < 1.0 => "缩小到全景",
            Step::Zoom(..) => "放大回卡片",
            Step::Drag(_) => "拖动松手",
            Step::Focus(_) => "聚焦进出",
            Step::Jump(_) => "跳到结果",
            Step::Enter(_) => "进框出框",
        }
    }
}

const SCRIPT: [Step; 9] = [
    Step::Pan(120, [6.0, 4.0]),
    // 1.0 → 约 0.06：120 帧乘 0.977；再放回来。
    Step::Zoom(120, 0.977),
    Step::Pan(60, [6.0, 4.0]),
    Step::Zoom(140, 1.0 / 0.977),
    Step::Drag(90),
    Step::Focus(90),
    Step::Jump(60),
    Step::Pan(60, [-6.0, -4.0]),
    Step::Enter(90),
];

/// 返回过没过门槛（`--inline` 时总是 true）。
pub fn run(snap: &Arc<Snapshot>, files: &Files, inline: bool) -> bool {
    let theme = files.load().expect("主题有错");
    let (device, queue) = device::headless();
    let mut renderer = Renderer::new(&device);
    let home = crate::focus::home(snap);
    let mut near: Vec<_> = snap.instances.iter().collect();
    near.sort_by(|a, b| (a.pos[0] - home[0]).hypot(a.pos[1] - home[1]).total_cmp(&(b.pos[0] - home[0]).hypot(b.pos[1] - home[1])));
    let picked: HashSet<Id> = near.iter().take(PICK).map(|i| i.id).collect();
    let (center, far) = (near[0].id, near[near.len() - 1].pos);
    let none = HashSet::new();
    let mode = if inline { "当场重建（改前）" } else { "后台重建" };
    println!("{} 个实例、{} 条关系；{mode}；界面线程每帧 P50 / P99 / 最大毫秒", snap.instances.len(), snap.relations.len());
    let mut pass = true;
    for (w, h, dpr) in SIZES {
        let tex = readback::target(&device, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let target = tex.create_view(&Default::default());
        let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] };
        view.center_on(home);
        let board = Board::new(crate::vault::default_space());
        let mut board = if inline { board } else { board.background() };
        let mut work: Latest<Cull> = Latest::default();
        let mut spot = Spotlight::default();
        let mut cur = snap.clone();
        // 每帧（总、白板、渲染提交、提交后等 GPU 画完）；RefCell：一帧的闭包在写，每段结束时要读。
        let times: RefCell<Vec<[Duration; 4]>> = RefCell::default();
        let mut frame_no = 0usize;
        // 一帧：取后台做好的、出清单、提交渲染；读回不计（等 GPU）。
        let mut frame_fn = |board: &mut Board, spot: &mut Spotlight, cur: &Arc<Snapshot>, view: &Viewport, ui_drag: Option<[f64; 2]>, count: Option<Duration>| {
            let t0 = Instant::now();
            if let Some(c) = work.take()
                && let Some(old) = board.install(c)
            {
                work.discard(old);
            }
            spot.poll(None);
            let drag = ui_drag.map(|d| (&picked, d));
            let selected = if ui_drag.is_some() { &picked } else { &none };
            let ui = Ui { cursor: None, selected, drag, marquee: None, editing: None, focus: spot.view(), sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false };
            let list = board.frame(cur, view, &theme, &ui, frame_no as f64 / 60.0).list;
            if let Some(job) = board.take_job() {
                work.submit(move || job.run());
            }
            let tb = Instant::now();
            renderer.render(&device, &queue, &list, &target, [w, h]);
            let t1 = Instant::now();
            // 单独量 GPU 还要画多久：门槛只量界面线程，GPU 跟不上时真窗口照样掉帧（垂直同步下 get_current_texture 会等），这里报出来但不判门槛。
            device.poll(wgpu::PollType::wait_indefinitely()).expect("等待 GPU 失败");
            let t2 = Instant::now();
            readback::read(&device, &queue, &tex);
            frame_no += 1;
            if let Some(extra) = count {
                times.borrow_mut().push([t1 - t0 + extra, tb - t0 + extra, t1 - tb, t2 - t1]);
            }
        };
        // 打开：等第一份缓存（不计）。
        while board.rev().is_none() {
            frame_fn(&mut board, &mut spot, &cur, &view, None, None);
        }
        for _ in 0..10 {
            frame_fn(&mut board, &mut spot, &cur, &view, None, None);
        }
        for step in &SCRIPT {
            let from = times.borrow().len();
            match *step {
                Step::Pan(n, d) => {
                    for _ in 0..n {
                        view.pan = [view.pan[0] - d[0], view.pan[1] - d[1]];
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                }
                Step::Zoom(n, k) => {
                    for _ in 0..n {
                        let c = view.to_world([view.size[0] / 2.0, view.size[1] / 2.0]);
                        view.zoom *= k;
                        view.center_on(c);
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                }
                Step::Drag(n) => {
                    let d = |f: usize| [f as f64 * 3.0, f as f64 * 2.0];
                    for f in 0..n {
                        frame_fn(&mut board, &mut spot, &cur, &view, Some(d(f)), Some(Duration::ZERO));
                    }
                    // 松手：写入线程发布新快照（这里在计时外做），界面拿它换掉，预览偏移留到白板画上新快照为止。
                    let mut next = Snapshot::clone(&cur);
                    next.rev += 1;
                    for i in next.instances.iter_mut().filter(|i| picked.contains(&i.id)) {
                        i.pos = [i.pos[0] + d(n)[0], i.pos[1] + d(n)[1]];
                    }
                    cur = Arc::new(next);
                    spot.refresh(&cur, &theme, (None, crate::vault::default_space()));
                    while board.rev() != Some(cur.rev) {
                        frame_fn(&mut board, &mut spot, &cur, &view, Some(d(n)), Some(Duration::ZERO));
                    }
                }
                Step::Focus(n) => {
                    // 改前：点聚焦那一下当场排，算在下一帧里。
                    let t = Instant::now();
                    spot.enter(center, &cur, &theme, (None, crate::vault::default_space()));
                    if inline {
                        spot.wait();
                    }
                    let extra = t.elapsed();
                    for f in 0..n {
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(if f == 0 { extra } else { Duration::ZERO }));
                    }
                    spot.exit();
                    for _ in 0..n {
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                }
                Step::Enter(n) => {
                    let Some(frame) = cur.instances.iter().find(|i| i.parent.is_none() && cur.instances.iter().any(|k| k.parent == Some(i.id))) else { continue };
                    let back = view;
                    let kids: Vec<[f64; 2]> = cur.instances.iter().filter(|i| i.parent == Some(frame.id)).map(|i| i.pos).collect();
                    let c = kids.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / kids.len() as f64, a[1] + p[1] / kids.len() as f64]);
                    board.set_space(Some(frame.id));
                    view.zoom = 0.2;
                    view.center_on(c);
                    for _ in 0..n {
                        let c = view.to_world([view.size[0] / 2.0, view.size[1] / 2.0]);
                        view.zoom *= 1.01;
                        view.center_on(c);
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                    board.set_space(None);
                    view = back;
                    for _ in 0..n {
                        let c = view.to_world([view.size[0] / 2.0, view.size[1] / 2.0]);
                        view.zoom *= 1.01;
                        view.center_on(c);
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                }
                Step::Jump(n) => {
                    view.center_on(far);
                    for _ in 0..n {
                        frame_fn(&mut board, &mut spot, &cur, &view, None, Some(Duration::ZERO));
                    }
                }
            }
            // 每段一行：总的 P50 / 最大，最慢那帧里白板和渲染提交各占多少（找尖峰用）。
            let seg = &times.borrow()[from..];
            let worst = seg.iter().max_by_key(|t| t[0]).expect("每段至少一帧");
            let (p50, _, max) = stats(&mut seg.iter().map(|t| t[0]).collect::<Vec<_>>());
            let ms = |d: Duration| d.as_secs_f64() * 1e3;
            let (g50, g99, gmax) = stats(&mut seg.iter().map(|t| t[3]).collect::<Vec<_>>());
            println!("  {:<10} P50 {p50:.1}  最大 {max:.1}（白板 {:.1} + 渲染 {:.1}）  GPU P50 {g50:.1} P99 {g99:.1} 最大 {gmax:.1}", step.name(), ms(worst[1]), ms(worst[2]));
        }
        let (p50, p99, max) = stats(&mut times.borrow().iter().map(|t| t[0]).collect::<Vec<_>>());
        let ok = max <= MAX_MS && p99 <= P99_MS;
        let (g50, g99, gmax) = stats(&mut times.borrow().iter().map(|t| t[3]).collect::<Vec<_>>());
        println!("  GPU 全段 P50 {g50:.1} P99 {g99:.1} 最大 {gmax:.1}");
        flat_pan(&theme, &device, &queue, &mut renderer, (w, h, dpr));
        println!("{w}x{h}@{dpr}：{} 帧  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  {}", times.borrow().len(), if ok { "过" } else { "没过" });
        pass &= ok;
    }
    if !inline {
        println!("门槛 最大 ≤ {MAX_MS} ms、P99 ≤ {P99_MS} ms：{}", if pass { "过" } else { "没过" });
    }
    inline || pass
}

/// 没整理过的平铺一万张：全景（字都看不清，每张一个纸形）平移 120 帧，单独报一行，不算进门槛。
fn flat_pan(theme: &kb_theme::Theme, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, (w, h, dpr): (u32, u32, f64)) {
    let snap = Arc::new(crate::fake::flat(10_000));
    let tex = readback::target(device, w, h, wgpu::TextureFormat::Rgba8Unorm);
    let target = tex.create_view(&Default::default());
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_min, dpr, size: [w as f64, h as f64] };
    view.center_on(crate::focus::home(&snap));
    let mut board = Board::new(crate::vault::default_space());
    let none = HashSet::new();
    let mut times = Vec::new();
    for f in 0..130 {
        view.pan = [view.pan[0] - 4.0, view.pan[1] - 3.0];
        let t0 = Instant::now();
        let ui = Ui { cursor: None, selected: &none, drag: None, marquee: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false };
        let list = board.frame(&snap, &view, theme, &ui, f as f64 / 60.0).list;
        renderer.render(device, queue, &list, &target, [w, h]);
        let t = t0.elapsed();
        readback::read(device, queue, &tex);
        // 头几帧是当场建缓存（离屏模式），不计。
        if f >= 10 {
            times.push(t);
        }
    }
    let (p50, p99, max) = stats(&mut times);
    let ok = max <= MAX_MS && p99 <= P99_MS;
    println!("  平铺一万张全景平移  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  {}（单独报，不算门槛）", if ok { "过" } else { "没过" });
}

/// P50 / P99 / 最大，毫秒。
fn stats(v: &mut [Duration]) -> (f64, f64, f64) {
    v.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let at = |q: f64| ms(v[((v.len() - 1) as f64 * q).round() as usize]);
    (at(0.5), at(0.99), ms(v[v.len() - 1]))
}
