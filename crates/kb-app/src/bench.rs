//! 离屏基准（`kb-app --fake --bench --nodes 10000`）：不开窗口，按一段写好的使用过程一帧一帧量界面线程。
//! 过程：打开 → 卡片级平移 → 从卡片一路缩到全景再放回来（三级、地图各层都过）→ 点级平移 → 选中 500 张卡拖动、
//! 松手（发布一份新快照）→ 聚焦一张卡、再退出 → 跳到搜索结果（远处的一张卡）→ 进一个框放大、再退回根空间放大
//! （进出框的相机归界面，这里直接换当前空间）→ 一下一下按键缩到全景再放回来 → 深层摊开：从最里层的卡片级按键一路缩到根空间全景
//! （进出框按白板报的走）、再放回来，然后在挑出来画的最多的那一级平移（design/recursive-expand.md「性能」）。另量一段没整理过的平铺一万张（`fake::flat`）的全景平移，单独一行，也算进门槛
//! （restyle-v3.md 2.10：远看小到几像素的卡只画一块平涂的面，开销只看屏上几千个矩形）。再量一段视图（`views_pan`：列表 + 表格，行在后台出），也单独一行、算进门槛。
//! 和真窗口一样走后台重建（background.rs）。
//! 一帧 = 白板出绘制清单 + 渲染提交（界面线程的活）；报整段的 P50 / P99 / 最大毫秒，两种窗口尺寸。另报提交后 GPU 还要画多久（不算门槛；每帧等 GPU 画完再下一帧，CPU 和 GPU 串行，真窗口里两者是重叠的）。
//! 门槛（负责人：整体使用时不能有一丝卡顿和停帧）：最大 ≤ 16 ms，P99 ≤ 8 ms；不过就以 1 退出（scripts/perf-gate.ps1）。

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, Ui, Viewport};

use crate::{spotlight::Spotlight, stage::Stage, themes::Files};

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
    /// 一下一下按键缩放（主人反馈的"按 - 缩到全景再放大回来"）：从此刻缩到 zoom_min，再放回原来的倍数；
    /// 每下一步跳 KEY_STEP 倍（不是滚轮那样每帧一点点），中间停 n 帧，换级的重建都挤在跳的那一帧之后。
    Keys(usize),
    /// 深层摊开：从最里层框里的一张卡（卡片级）按键缩到根空间全景、再放回同样多下，每下停 n 帧；
    /// 再回到这一路上挑出来画的最多（`Board::counts`）的那一下，平移 PAN 帧。最差情况在这里：框都够大、全部摊开，只靠 `[frame] budget` 封顶。
    Deep(usize),
}

/// 深层摊开最后在最满的那一级平移多少帧。
const PAN: usize = 120;

/// 按一下键缩放的倍数（缩小时取倒数）：e^0.5，约滚轮三格。
const KEY_STEP: f64 = 1.648_721_270_700_128_1;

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
            Step::Keys(_) => "按键缩放",
            Step::Deep(_) => "深层摊开",
        }
    }
}

const SCRIPT: [Step; 11] = [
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
    Step::Keys(8),
    Step::Deep(8),
];

/// 返回过没过门槛。
pub fn run(snap: &Arc<Snapshot>, files: &Files) -> bool {
    let theme = files.load().expect("主题有错");
    let (device, queue) = device::headless();
    let mut renderer = Renderer::new(&device);
    let home = crate::focus::home(snap);
    let mut near: Vec<_> = snap.instances.iter().collect();
    near.sort_by(|a, b| (a.pos[0] - home[0]).hypot(a.pos[1] - home[1]).total_cmp(&(b.pos[0] - home[0]).hypot(b.pos[1] - home[1])));
    let picked: HashSet<Id> = near.iter().take(PICK).map(|i| i.id).collect();
    let (center, far) = (near[0].id, near[near.len() - 1].pos);
    let none = HashSet::new();
    println!("{} 个实例、{} 条关系；后台重建；界面线程每帧 P50 / P99 / 最大毫秒", snap.instances.len(), snap.relations.len());
    let mut pass = true;
    for (w, h, dpr) in SIZES {
        let tex = readback::target(&device, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let target = tex.create_view(&Default::default());
        let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] };
        view.center_on(home);
        let mut stage = Stage::new(Board::new(crate::vault::default_space()).background(), view);
        let mut spot = Spotlight::default();
        let mut cur = snap.clone();
        // 每帧（总、白板、渲染提交、提交后等 GPU 画完）；RefCell：一帧的闭包在写，每段结束时要读。
        let times: RefCell<Vec<[Duration; 4]>> = RefCell::default();
        let mut frame_no = 0usize;
        // 一帧：和窗口同一份白板步骤（stage.rs：取后台做好的、出清单、重建交后台），再提交渲染；读回不计（等 GPU）。
        let mut frame_fn = |stage: &mut Stage, spot: &mut Spotlight, cur: &Arc<Snapshot>, ui_drag: Option<[f64; 2]>, count: Option<Duration>| {
            let t0 = Instant::now();
            stage.take_built();
            spot.poll(stage.camera.here());
            let drag = ui_drag.map(|d| (&picked, d));
            let selected = if ui_drag.is_some() { &picked } else { &none };
            let ui = Ui { cursor: None, selected, drag, marks: Default::default(), size: None, editing: None, focus: spot.view(), sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false, sound: Default::default(), views: None, lift: None, preview: None, hidden: None };
            let list = stage.draw(cur, &theme, &ui, None, frame_no as f64 / 60.0).list;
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
        while stage.board.rev().is_none() {
            frame_fn(&mut stage, &mut spot, &cur, None, None);
        }
        for _ in 0..10 {
            frame_fn(&mut stage, &mut spot, &cur, None, None);
        }
        for step in &SCRIPT {
            let from = times.borrow().len();
            match *step {
                Step::Pan(n, d) => {
                    for _ in 0..n {
                        stage.view.pan = [stage.view.pan[0] - d[0], stage.view.pan[1] - d[1]];
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                }
                Step::Zoom(n, k) => {
                    for _ in 0..n {
                        let c = stage.view.to_world([stage.view.size[0] / 2.0, stage.view.size[1] / 2.0]);
                        stage.view.zoom *= k;
                        stage.view.center_on(c);
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                }
                Step::Drag(n) => {
                    let d = |f: usize| [f as f64 * 3.0, f as f64 * 2.0];
                    for f in 0..n {
                        frame_fn(&mut stage, &mut spot, &cur, Some(d(f)), Some(Duration::ZERO));
                    }
                    // 松手：写入线程发布新快照（这里在计时外做），界面拿它换掉，预览偏移留到白板画上新快照为止。
                    let mut next = Snapshot::clone(&cur);
                    next.rev += 1;
                    for i in next.instances.iter_mut().filter(|i| picked.contains(&i.id)) {
                        i.pos = [i.pos[0] + d(n)[0], i.pos[1] + d(n)[1]];
                    }
                    cur = Arc::new(next);
                    spot.refresh(&cur, &theme, (None, crate::vault::default_space()));
                    while stage.board.rev() != Some(cur.rev) {
                        frame_fn(&mut stage, &mut spot, &cur, Some(d(n)), Some(Duration::ZERO));
                    }
                }
                Step::Focus(n) => {
                    // 点聚焦那一下（排在后台，这里只是登记）算在下一帧里。
                    let t = Instant::now();
                    spot.enter(center, &cur, &theme, (None, crate::vault::default_space()));
                    let extra = t.elapsed();
                    for f in 0..n {
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(if f == 0 { extra } else { Duration::ZERO }));
                    }
                    spot.exit();
                    for _ in 0..n {
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                }
                Step::Enter(n) => {
                    let Some(frame) = cur.instances.iter().find(|i| i.parent.is_none() && cur.instances.iter().any(|k| k.parent == Some(i.id))) else { continue };
                    let back = stage.view;
                    let kids: Vec<[f64; 2]> = cur.instances.iter().filter(|i| i.parent == Some(frame.id)).map(|i| i.pos).collect();
                    let c = kids.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / kids.len() as f64, a[1] + p[1] / kids.len() as f64]);
                    // 进框走相机（和窗口一样记下路径）：当前空间只有相机路径一份，白板每帧从它取。
                    let kid = cur.instances.iter().find(|i| i.parent == Some(frame.id)).expect("框里有子项").id;
                    let s = &mut stage;
                    s.camera.show(kid, 0.2, &mut s.view, &cur);
                    stage.view.center_on(c);
                    for _ in 0..n {
                        let c = stage.view.to_world([stage.view.size[0] / 2.0, stage.view.size[1] / 2.0]);
                        stage.view.zoom *= 1.01;
                        stage.view.center_on(c);
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                    stage.camera.home();
                    stage.view = back;
                    for _ in 0..n {
                        let c = stage.view.to_world([stage.view.size[0] / 2.0, stage.view.size[1] / 2.0]);
                        stage.view.zoom *= 1.01;
                        stage.view.center_on(c);
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                }
                Step::Keys(n) => {
                    let back = stage.view.zoom;
                    let min = theme.view.zoom_min;
                    let press = |stage: &mut Stage, zoom: f64| {
                        let c = stage.view.to_world([stage.view.size[0] / 2.0, stage.view.size[1] / 2.0]);
                        stage.view.zoom = zoom;
                        stage.view.center_on(c);
                    };
                    while stage.view.zoom > min {
                        let z = (stage.view.zoom / KEY_STEP).max(min);
                        press(&mut stage, z);
                        for _ in 0..n {
                            frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                        }
                    }
                    while stage.view.zoom < back {
                        let z = (stage.view.zoom * KEY_STEP).min(back);
                        press(&mut stage, z);
                        for _ in 0..n {
                            frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                        }
                    }
                }
                Step::Deep(n) => {
                    // 最里层：根 → 第一个有子项的实例 → 再往里，直到里面只有卡；取最里面那个框的第一张卡。
                    let has_kids = |id: Id| cur.instances.iter().any(|i| i.parent == Some(id));
                    let mut here = None;
                    while let Some(f) = cur.instances.iter().find(|i| i.parent == here && has_kids(i.id)) {
                        here = Some(f.id);
                    }
                    let Some(leaf) = cur.instances.iter().find(|i| i.parent == here && !has_kids(i.id)).map(|i| i.id) else { continue };
                    let (back, min) = (stage.view.zoom, theme.view.zoom_min);
                    let s = &mut stage;
                    s.camera.show(leaf, back, &mut s.view, &cur);
                    let mut press = |stage: &mut Stage, spot: &mut Spotlight, k: f64| {
                        let c = stage.view.to_world([stage.view.size[0] / 2.0, stage.view.size[1] / 2.0]);
                        stage.view.zoom = (stage.view.zoom * k).max(min);
                        stage.view.center_on(c);
                        for _ in 0..n {
                            frame_fn(stage, spot, &cur, None, Some(Duration::ZERO));
                        }
                        stage.board.counts().0
                    };
                    // 缩到根空间全景：进出框由白板报、相机换系（stage.draw），这里只管按键。记下挑出来最多的是第几下。
                    let (mut presses, mut most) = (0, (0, 0));
                    while stage.camera.here().is_some() || stage.view.zoom > min {
                        let picks = press(&mut stage, &mut spot, 1.0 / KEY_STEP);
                        presses += 1;
                        if picks > most.0 {
                            most = (picks, presses);
                        }
                    }
                    for _ in 0..presses {
                        press(&mut stage, &mut spot, KEY_STEP);
                    }
                    // 回到最满的那一级：从同一张卡重按同样几下（展开带回差，要走同一条路才是同一个状态）。
                    let s = &mut stage;
                    s.camera.show(leaf, back, &mut s.view, &cur);
                    for _ in 0..most.1 {
                        press(&mut stage, &mut spot, 1.0 / KEY_STEP);
                    }
                    // 来回平移（每 30 帧换个方向），一直停在最满的那块上。
                    for f in 0..PAN {
                        let k = if f / 30 % 2 == 0 { 1.0 } else { -1.0 };
                        stage.view.pan = [stage.view.pan[0] - 4.0 * k, stage.view.pan[1] - 3.0 * k];
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
                    }
                    let (picks, opened) = stage.board.counts();
                    println!("  深层摊开：{presses} 下到全景，最满在第 {} 下 {} 样，平移完 {picks} 样、{opened} 个展开的框（缩放 {:.3}，第 {} 层）", most.1, most.0, stage.view.zoom, stage.camera.path().len());
                    stage.camera.home();
                }
                Step::Jump(n) => {
                    stage.view.center_on(far);
                    for _ in 0..n {
                        frame_fn(&mut stage, &mut spot, &cur, None, Some(Duration::ZERO));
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
        let flat_ok = flat_pan(&theme, &device, &queue, &mut renderer, (w, h, dpr));
        let views_ok = views_pan(snap, &theme, &device, &queue, &mut renderer, (w, h, dpr));
        println!("{w}x{h}@{dpr}：{} 帧  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  {}", times.borrow().len(), if ok { "过" } else { "没过" });
        pass &= ok && flat_ok && views_ok;
    }
    println!("门槛 最大 ≤ {MAX_MS} ms、P99 ≤ {P99_MS} ms：{}", if pass { "过" } else { "没过" });
    pass
}

/// 没整理过的平铺一万张：全景（字都看不清，卡只剩平涂的面或纸形）平移 120 帧，单独一行，算进门槛（restyle-v3.md 2.10）。
/// 返回过没过门槛。
fn flat_pan(theme: &kb_theme::Theme, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, (w, h, dpr): (u32, u32, f64)) -> bool {
    let snap = Arc::new(crate::fake::flat(10_000));
    let tex = readback::target(device, w, h, wgpu::TextureFormat::Rgba8Unorm);
    let target = tex.create_view(&Default::default());
    let mut view = Viewport { pan: [0.0, 0.0], zoom: theme.view.zoom_min, dpr, size: [w as f64, h as f64] };
    view.center_on(crate::focus::home(&snap));
    let mut stage = Stage::new(Board::new(crate::vault::default_space()), view);
    let none = HashSet::new();
    // 每帧（总、白板、渲染提交）。
    let mut times: Vec<[Duration; 3]> = Vec::new();
    for f in 0..130 {
        stage.view.pan = [stage.view.pan[0] - 4.0, stage.view.pan[1] - 3.0];
        let t0 = Instant::now();
        let ui = Ui { cursor: None, selected: &none, drag: None, marks: Default::default(), size: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false, sound: Default::default(), views: None, lift: None, preview: None, hidden: None };
        let list = stage.draw(&snap, theme, &ui, None, f as f64 / 60.0).list;
        let tb = Instant::now();
        renderer.render(device, queue, &list, &target, [w, h]);
        let t1 = Instant::now();
        readback::read(device, queue, &tex);
        // 头几帧是当场建缓存（离屏模式），不计。
        if f >= 10 {
            times.push([t1 - t0, tb - t0, t1 - tb]);
        }
    }
    let worst = *times.iter().max_by_key(|t| t[0]).expect("至少一帧");
    let (p50, p99, max) = stats(&mut times.iter().map(|t| t[0]).collect::<Vec<_>>());
    let ok = max <= MAX_MS && p99 <= P99_MS;
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    println!("  平铺一万张全景平移  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}（白板 {:.1} + 渲染 {:.1}）  {}", ms(worst[1]), ms(worst[2]), if ok { "过" } else { "没过" });
    ok
}

/// 视图（design/views.md「性能」）：同一个一万张卡的库，每张卡写上属性，上面放一个列表、一个表格；行在后台出（views.rs，和窗口同一份）。
/// 卡片级在两个视图上来回平移 120 帧，中途一张卡改了截止日期（命令层写回一份新快照，计时外做），视图在后台重出、界面照常画。单独一行，算进门槛。
fn views_pan(snap: &Snapshot, theme: &kb_theme::Theme, device: &wgpu::Device, queue: &wgpu::Queue, renderer: &mut Renderer, (w, h, dpr): (u32, u32, f64)) -> bool {
    let today = chrono::Local::now().date_naive();
    let mut base = snap.clone();
    let home = crate::focus::home(&base);
    let at = [home[0], home[1] - 600.0];
    crate::fake::with_views(&mut base, at, today);
    let mut cur = Arc::new(base);
    let settings = Arc::new(crate::vault::default_settings());
    let tex = readback::target(device, w, h, wgpu::TextureFormat::Rgba8Unorm);
    let target = tex.create_view(&Default::default());
    let mut view = Viewport { pan: [0.0, 0.0], zoom: 1.0, dpr, size: [w as f64, h as f64] };
    view.center_on([at[0] + 30.0, at[1]]);
    let mut stage = Stage::new(Board::new(crate::vault::default_space()).background(), view);
    let mut views = crate::views::Views::default();
    let none = HashSet::new();
    let mut times: Vec<[Duration; 3]> = Vec::new();
    let mut frame = |stage: &mut Stage, views: &mut crate::views::Views, cur: &Arc<Snapshot>, f: usize, count: bool| {
        let t0 = Instant::now();
        stage.take_built();
        views.tick(cur, &settings, theme, &Default::default(), || {});
        let ui = Ui { cursor: None, selected: &none, drag: None, marks: Default::default(), size: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false, sound: Default::default(), views: Some(views.feeds()), lift: None, preview: None, hidden: None };
        let list = stage.draw(cur, theme, &ui, None, f as f64 / 60.0).list;
        let tb = Instant::now();
        renderer.render(device, queue, &list, &target, [w, h]);
        let t1 = Instant::now();
        readback::read(device, queue, &tex);
        if count {
            times.push([t1 - t0, tb - t0, t1 - tb]);
        }
    };
    // 打开：等白板的第一份缓存和视图的第一份行（不计）。
    let mut f = 0;
    while stage.board.rev().is_none() || views.feeds().is_empty() {
        frame(&mut stage, &mut views, &cur, f, false);
        f += 1;
    }
    for i in 0..120 {
        let k = if i / 30 % 2 == 0 { 1.0 } else { -1.0 };
        stage.view.pan = [stage.view.pan[0] - 4.0 * k, stage.view.pan[1] - 2.0 * k];
        if i == 60 {
            // 拖一张卡换一天：写回的快照里只有它的 due 变了。
            let mut next = Snapshot::clone(&cur);
            next.rev += 1;
            if let Some(props) = next.props.values_mut().next() {
                props.retain(|(k, _)| k != "due");
                props.push(("due".into(), (today + chrono::Days::new(1)).format("%Y-%m-%d").to_string()));
            }
            cur = Arc::new(next);
        }
        frame(&mut stage, &mut views, &cur, f, true);
        f += 1;
    }
    let worst = *times.iter().max_by_key(|t| t[0]).expect("至少一帧");
    let (p50, p99, max) = stats(&mut times.iter().map(|t| t[0]).collect::<Vec<_>>());
    let ok = max <= MAX_MS && p99 <= P99_MS;
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    println!("  视图（列表 + 表格）平移、改一天  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}（白板 {:.1} + 渲染 {:.1}）  {}", ms(worst[1]), ms(worst[2]), if ok { "过" } else { "没过" });
    ok
}

/// P50 / P99 / 最大，毫秒。
fn stats(v: &mut [Duration]) -> (f64, f64, f64) {
    v.sort();
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let at = |q: f64| ms(v[((v.len() - 1) as f64 * q).round() as usize]);
    (at(0.5), at(0.99), ms(v[v.len() - 1]))
}
