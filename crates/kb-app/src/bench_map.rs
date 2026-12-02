//! "一张大地图"的基准（design/map.md 第 10 节）：`kb-app <库> --bench --map [--map-shots <目录>]`，离屏、不开窗口。
//! 库用 `synth layout=nested` 造。同一段过程跑两遍：`全部摊开`（内存里改主题 [lod] read = 0、[frame] budget 无限大，
//! 等于今天的代码去掉收起和上限）和 `今天默认`（对照）。过程：全景静止 → 键盘一下下缩到近看再缩回 → 全景 / 中间 / 近看三级平移
//! → 近看拖一张卡松手 → 在几张远处的卡之间跳。每段报界面线程每帧 P50 / P99 / 最大、挑出几样、图元数、换代表重算几帧，
//! 以及最慢那帧花在哪。GPU 是提交后还要等多久（不算进门槛，同 bench.rs）。
//! 主题的 zoom_min 在两遍里都放低到整张地图装得下（今天夹在 0.04，大地图装不下，量不到"全景"）。

use std::{
    cell::RefCell,
    collections::HashSet,
    path::Path,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, Split, device, readback};
use kb_scene::{
    Board, Ui, Viewport,
    board::{Phase, Probe},
};
use kb_theme::Theme;

use crate::{
    bench::{MAX_MS, P99_MS, stats},
    shots::SIZES,
    stage::Stage,
    themes::Files,
};

/// 按一下键缩放的倍数（同 bench.rs）。
const KEY_STEP: f64 = 1.648_721_270_700_128_1;
/// 按一下之后停几帧；每级平移几帧、每 30 帧换向；拖几帧；跳几次、每次停几帧；全景静止几帧。
const HOLD: usize = 6;
const PAN: usize = 90;
const DRAG: usize = 60;
const JUMPS: usize = 8;
const AFTER_JUMP: usize = 8;
const STILL: usize = 30;
/// 全景四周留一点边。
const FIT: f64 = 0.95;

/// 白板一帧里各步花的时间：按 `Phase` 的下标累加，每帧开头清零。
struct Clock {
    at: Instant,
    spent: [Duration; 8],
}

struct Rec {
    phases: [Duration; 8],
    total: Duration,
    board: Duration,
    probe: Probe,
    submit: Duration,
    split: Split,
    gpu: Duration,
    prims: usize,
}

struct Run<'a> {
    theme: &'a Theme,
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    renderer: Renderer,
    tex: wgpu::Texture,
    target: wgpu::TextureView,
    size: [u32; 2],
    stage: Stage,
    clock: Rc<RefCell<Clock>>,
    snap: Arc<Snapshot>,
    frame_no: usize,
    all: Vec<Rec>,
}

impl Run<'_> {
    /// 一帧：和窗口同一份白板步骤，再提交渲染；`drag` 是拖着的卡和偏移。
    fn frame(&mut self, drag: Option<(&HashSet<Id>, [f64; 2])>) -> Rec {
        let t0 = Instant::now();
        self.stage.take_built();
        let none = HashSet::new();
        let ui = Ui { selected: drag.map_or(&none, |d| d.0), drag, ..Default::default() };
        let list = self.stage.draw(&self.snap, self.theme, &ui, self.frame_no as f64 / 60.0).list;
        let tb = Instant::now();
        self.renderer.render(self.device, self.queue, &list, &self.target, self.size);
        let t1 = Instant::now();
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("等待 GPU 失败");
        let t2 = Instant::now();
        self.frame_no += 1;
        let phases = self.clock.borrow().spent;
        Rec { phases, total: t1 - t0, board: tb - t0, probe: self.stage.board.probe(), submit: t1 - tb, split: self.renderer.split(), gpu: t2 - t1, prims: list.items.len() }
    }

    fn count(&mut self, seg: &mut Vec<Rec>, drag: Option<(&HashSet<Id>, [f64; 2])>) {
        seg.push(self.frame(drag));
    }

    /// 缩放到 zoom，世界点 c 保持在视口中心。
    fn look(&mut self, c: [f64; 2], zoom: f64) {
        self.stage.view.zoom = zoom;
        self.stage.view.center_on(c);
    }

    /// 以世界点 c 为中心，一下下按键缩到 to。
    fn keys(&mut self, seg: &mut Vec<Rec>, c: [f64; 2], to: f64) {
        while (self.stage.view.zoom - to).abs() > 1e-12 {
            let z = self.stage.view.zoom;
            let next = if to > z { (z * KEY_STEP).min(to) } else { (z / KEY_STEP).max(to) };
            self.look(c, next);
            for _ in 0..HOLD {
                self.count(seg, None);
            }
        }
    }

    fn pan(&mut self, seg: &mut Vec<Rec>) {
        for f in 0..PAN {
            let k = if f / 30 % 2 == 0 { 1.0 } else { -1.0 };
            self.stage.view.pan = [self.stage.view.pan[0] - 6.0 * k, self.stage.view.pan[1] - 4.0 * k];
            self.count(seg, None);
        }
    }

    /// 打印一段并并进总表。
    fn report(&mut self, name: &str, seg: Vec<Rec>) {
        line(name, &seg);
        self.all.extend(seg);
    }

    fn shot(&mut self, dir: Option<&Path>, name: &str) {
        let Some(dir) = dir else { return };
        // 图要看换档走完之后的样子：按每帧 1/60 秒走过一秒，淡入淡出都停下。
        for _ in 0..60 {
            self.frame(None);
        }
        let px = readback::read(self.device, self.queue, &self.tex);
        let path = dir.join(format!("{name}.png"));
        if let Err(e) = image::save_buffer(&path, &px, self.size[0], self.size[1], image::ExtendedColorType::Rgba8) {
            eprintln!("存图 {} 失败：{e}", path.display());
        }
    }
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// 一段一组两行：帧时间和这一段的量；最慢那帧的时间去向。
fn line(name: &str, seg: &[Rec]) {
    let (p50, p99, max) = stats(&mut seg.iter().map(|r| r.total).collect::<Vec<_>>());
    let (g50, _, gmax) = stats(&mut seg.iter().map(|r| r.gpu).collect::<Vec<_>>());
    let range = |f: &dyn Fn(&Rec) -> usize| (seg.iter().map(f).min().unwrap_or(0), seg.iter().map(f).max().unwrap_or(0));
    let (picks, opened, prims) = (range(&|r| r.probe.picks), range(&|r| r.probe.opened), range(&|r| r.prims));
    let redone = seg.iter().filter(|r| r.probe.lift_redone).count();
    let over = seg.iter().filter(|r| ms(r.total) > MAX_MS).count();
    println!(
        "  {name}：{} 帧  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  超 {MAX_MS} ms 的 {over} 帧｜picks {}–{}  框 {}–{}  图元 {}–{}  lift 重算 {redone} 帧｜GPU P50 {g50:.1} 最大 {gmax:.1}",
        seg.len(), picks.0, picks.1, opened.0, opened.1, prims.0, prims.1
    );
    // 各项取这一段的中位数（稳态花在哪）和最慢那帧（尖峰是什么）。
    let parts: [(&str, &dyn Fn(&Rec) -> Duration); 11] = [
        ("白板", &|r| r.board),
        ("挑", &|r| r.phases[Phase::Walk as usize]),
        ("卡和框", &|r| r.phases[Phase::Cards as usize]),
        ("组件笔迹", &|r| r.phases[Phase::Comps as usize]),
        ("lift", &|r| r.phases[Phase::Lift as usize]),
        ("连线", &|r| r.phases[Phase::Edges as usize]),
        ("命中表和记号", &|r| r.phases[Phase::Hit as usize]),
        ("收尾", &|r| r.phases[Phase::Rest as usize]),
        ("渲染", &|r| r.submit),
        ("编码", &|r| r.submit.saturating_sub(r.split.vello)),
        ("vello 提交", &|r| r.split.vello),
    ];
    let worst = seg.iter().max_by_key(|r| r.total).expect("每段至少一帧");
    let median: Vec<String> = parts.iter().map(|(n, f)| format!("{n} {:.1}", stats(&mut seg.iter().map(f).collect::<Vec<_>>()).0)).collect();
    let spike: Vec<String> = parts.iter().map(|(n, f)| format!("{n} {:.1}", ms(f(worst)))).collect();
    let passes = seg.iter().map(|r| r.split.passes).max().unwrap_or(0);
    let dropped = seg.iter().map(|r| r.split.dropped).max().unwrap_or(0);
    println!("      中位：{}", median.join("  "));
    println!("      最慢帧（GPU {:.1}，{passes} 批，跳过图元 {dropped}）：{}", ms(worst.gpu), spike.join("  "));
}

/// 所有根空间子项的外接框（世界坐标）。
fn bounds(snap: &Snapshot, sizes: &dyn Fn(Id) -> [f64; 2]) -> [f64; 4] {
    snap.instances.iter().filter(|i| i.parent.is_none()).fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, i| {
        let s = sizes(i.id);
        [b[0].min(i.pos[0] - s[0] / 2.0), b[1].min(i.pos[1] - s[1] / 2.0), b[2].max(i.pos[0] + s[0] / 2.0), b[3].max(i.pos[1] + s[1] / 2.0)]
    })
}

/// 返回"全部摊开"过没过门槛。
pub fn run(snap: &Arc<Snapshot>, files: &Files, shots: Option<&Path>) -> bool {
    let base = files.load().expect("主题有错");
    let (device, queue) = device::headless().expect("没有可用显卡");
    let config = crate::vault::default_space();
    let layout = kb_layout::space::Spaces::of(snap, config.geometry);
    let b = bounds(snap, &|id| layout.size(id));
    let center = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
    let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    // 卡（不是框的实例）和它在根空间里的位置。
    let cards: Vec<(Id, [f64; 2])> = snap.instances.iter().filter(|i| !parents.contains(&i.id)).map(|i| (i.id, layout.convert(i.parent, None, i.pos))).collect();
    let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    // 近看对准离地图中心最近的卡；跳转轮着去离四个角最近的卡。
    let near = *cards.iter().min_by(|x, y| dist(x.1, center).total_cmp(&dist(y.1, center))).expect("库里有卡");
    let far: Vec<[f64; 2]> = [[b[0], b[1]], [b[2], b[3]], [b[2], b[1]], [b[0], b[3]]]
        .iter()
        .map(|&corner| cards.iter().min_by(|x, y| dist(x.1, corner).total_cmp(&dist(y.1, corner))).expect("库里有卡").1)
        .collect();
    println!("{} 个实例（{} 张卡、{} 个框）、{} 条关系；地图 {:.0} × {:.0}", snap.instances.len(), cards.len(), parents.len(), snap.relations.len(), b[2] - b[0], b[3] - b[1]);
    let mut pass = true;
    for (w, h, dpr) in SIZES {
        let fit = FIT * (w as f64 / dpr / (b[2] - b[0])).min(h as f64 / dpr / (b[3] - b[1]));
        for (mode, expanded) in [("全部摊开", true), ("今天默认", false)] {
            let mut theme = base.clone();
            theme.view.zoom_min = theme.view.zoom_min.min(fit);
            if expanded {
                theme.lod.read = 0.0;
                theme.frame.budget = f32::MAX;
            }
            let reading = theme.view.reading as f64;
            let middle = (fit * reading).sqrt();
            println!("== {w}x{h}@{dpr} {mode}：全景缩放 {fit:.4}，中间 {middle:.3}，近看 {reading:.2}");
            let tex = readback::target(&device, w, h, wgpu::TextureFormat::Rgba8Unorm);
            let target = tex.create_view(&Default::default());
            let mut view = Viewport { pan: [0.0, 0.0], zoom: fit, dpr, size: [w as f64, h as f64] };
            view.center_on(center);
            let clock = Rc::new(RefCell::new(Clock { at: Instant::now(), spent: [Duration::ZERO; 8] }));
            let mut board = Board::new(config).background();
            let writer = clock.clone();
            board.on_phase(move |p| {
                let mut c = writer.borrow_mut();
                let now = Instant::now();
                if p == Phase::Begin {
                    c.spent = [Duration::ZERO; 8];
                } else {
                    let took = now - c.at;
                    c.spent[p as usize] += took;
                }
                c.at = now;
            });
            let mut run = Run {
                clock,
                theme: &theme,
                device: &device,
                queue: &queue,
                renderer: Renderer::new(&device),
                tex,
                target,
                size: [w, h],
                stage: Stage::new(board, view),
                snap: snap.clone(),
                frame_no: 0,
                all: Vec::new(),
            };
            // 打开：等第一份后台缓存；第一张画全的帧单独报（冷：字还没排过）。
            let opening = Instant::now();
            while run.stage.board.rev().is_none() {
                run.frame(None);
                std::thread::sleep(Duration::from_millis(1));
            }
            let built = opening.elapsed();
            // 刚装上缓存的那一帧在上面的循环里（take_built 之后立刻画），这里再画几帧稳下来。
            let first: Vec<Rec> = (0..5).map(|_| run.frame(None)).collect();
            println!("  打开：后台缓存 + 第一帧 {:.0} ms；随后第一帧 {:.1} ms", ms(built), ms(first[0].total));
            let (picks, opened) = run.stage.board.counts();
            println!("  核对：全景挑出 {picks} 样、展开 {opened} 个框（库里 {} 张卡、{} 个框）{}", cards.len(), parents.len(), match expanded {
                true if picks == cards.len() && opened == parents.len() => "= 全部摊开",
                true => "！！没有全部摊开",
                false => "",
            });
            let tag = format!("{w}-{}", if expanded { "all" } else { "default" });
            run.shot(shots, &format!("{tag}-whole"));

            let mut seg = Vec::new();
            for _ in 0..STILL {
                run.count(&mut seg, None);
            }
            run.report("全景静止", seg);

            let mut seg = Vec::new();
            run.keys(&mut seg, near.1, reading);
            run.report("按键缩到近看", seg);
            run.shot(shots, &format!("{tag}-reading"));
            let mut seg = Vec::new();
            run.keys(&mut seg, near.1, fit);
            run.report("按键缩回全景", seg);

            for (name, zoom, at) in [("平移·全景", fit, center), ("平移·中间", middle, near.1), ("平移·近看", reading, near.1)] {
                run.look(at, zoom);
                // 换级的那一帧算在缩放段里，这里先稳住。
                run.frame(None);
                if name == "平移·中间" {
                    run.shot(shots, &format!("{tag}-middle"));
                }
                let mut seg = Vec::new();
                run.pan(&mut seg);
                run.report(name, seg);
            }

            run.look(near.1, reading);
            run.frame(None);
            let picked: HashSet<Id> = [near.0].into();
            let offset = |f: usize| [f as f64 * 3.0, f as f64 * 2.0];
            let mut seg = Vec::new();
            for f in 0..DRAG {
                run.count(&mut seg, Some((&picked, offset(f))));
            }
            // 松手：写入线程发布新快照（计时外做），后台重建期间照旧画、拖动预览留着。
            let mut next = Snapshot::clone(&run.snap);
            next.rev += 1;
            for i in next.instances.iter_mut().filter(|i| picked.contains(&i.id)) {
                i.pos = [i.pos[0] + offset(DRAG)[0], i.pos[1] + offset(DRAG)[1]];
            }
            run.snap = Arc::new(next);
            let released = Instant::now();
            let from = seg.len();
            while run.stage.board.rev() != Some(run.snap.rev) {
                run.count(&mut seg, Some((&picked, offset(DRAG))));
            }
            let (rebuild, waited) = (released.elapsed(), seg.len() - from);
            for _ in 0..HOLD {
                run.count(&mut seg, None);
            }
            run.report("拖一张卡松手", seg);
            println!("      松手到新缓存换上 {:.0} ms（期间画了 {waited} 帧）", ms(rebuild));

            let mut seg = Vec::new();
            for k in 0..JUMPS {
                run.look(far[k % far.len()], reading);
                for _ in 0..AFTER_JUMP {
                    run.count(&mut seg, None);
                }
            }
            run.report("跳到远处", seg);

            let all = std::mem::take(&mut run.all);
            let (p50, p99, max) = stats(&mut all.iter().map(|r| r.total).collect::<Vec<_>>());
            let ok = max <= MAX_MS && p99 <= P99_MS;
            println!("{w}x{h}@{dpr} {mode} 全段 {} 帧  P50 {p50:.1}  P99 {p99:.1}  最大 {max:.1}  {}", all.len(), if ok { "过" } else { "没过" });
            if expanded {
                pass &= ok;
            }
        }
    }
    println!("门槛（全部摊开）最大 ≤ {MAX_MS} ms、P99 ≤ {P99_MS} ms：{}", if pass { "过" } else { "没过" });
    pass
}
