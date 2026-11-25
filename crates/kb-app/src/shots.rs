//! 离屏截图：不开窗口，把白板在几个缩放级别、两种窗口尺寸下画成 PNG，
//! 外加级别过渡的中间帧、悬停、干净线条对照。检查外观用，不进正式流程。

use std::{
    collections::HashSet,
    path::Path,
    sync::Arc,
};

use kb_domain::{Id, Snapshot};
use kb_scene::DrawList;
use kb_store::Feed;
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, Ui, Viewport};
use kb_theme::Theme;

use crate::themes::Files;

/// （宽, 高, 系统缩放）
pub const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];
const ZOOMS: [f64; 6] = [0.06, 0.25, 0.5, 0.8, 1.6, 3.0];

pub struct Shooter<'a> {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    pub snap: &'a Arc<Snapshot>,
    dir: &'a Path,
}

impl<'a> Shooter<'a> {
    /// 无窗口的 GPU 设备 + 渲染器；截图存进 dir。
    pub fn new(snap: &'a Arc<Snapshot>, dir: &'a Path) -> Self {
        let (device, queue) = device::headless();
        let renderer = Renderer::new(&device);
        Shooter { device, queue, renderer, snap, dir }
    }

    pub fn view(&self, (w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
        // 整块白板放得进窗口就看整块，否则看一个中心主题（focus::frame）。
        v.center_on(crate::focus::frame(self.snap, zoom, dpr, v.size));
        v
    }

    /// 画一帧存盘，用给定的快照（不是 self.snap）：P6 截图要在演示库上改出草稿、确认的混合。
    pub fn shoot_with(&mut self, name: &str, snap: &Arc<Snapshot>, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let mut board = Board::new(theme, steps[0].0.zoom);
        let mut list = None;
        for (view, ui, now) in steps {
            list = Some(board.frame(snap, view, theme, ui, *now).list);
        }
        let view = steps[steps.len() - 1].0;
        self.save(name, &list.expect("至少一步"), [view.size[0] as u32, view.size[1] as u32]);
    }

    /// 画一帧存盘。steps：依次用（视口、界面状态、时间）喂给同一块白板，只存最后一帧。
    fn shoot(&mut self, name: &str, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let snap = self.snap;
        self.shoot_with(name, snap, theme, steps);
    }

    /// 把一份绘制清单画成 PNG。
    pub fn save(&mut self, name: &str, list: &DrawList, [w, h]: [u32; 2]) {
        let tex = readback::target(&self.device, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let target = tex.create_view(&Default::default());
        self.renderer.render(&self.device, &self.queue, list, &target, [w, h]);
        let px = readback::read(&self.device, &self.queue, &tex);
        readback::save_png(&self.dir.join(format!("{name}.png")), w, h, &px);
        println!("{name}");
    }
}

/// 没有选中、没有悬停的界面状态。
pub fn plain(cursor: Option<[f32; 2]>) -> Ui<'static> {
    static NONE: std::sync::LazyLock<HashSet<Id>> = std::sync::LazyLock::new(HashSet::new);
    Ui { cursor, selected: &NONE, drag: None, marquee: None, editing: None, focus: None, sketch: None }
}

/// engine：开着知识库时有（聊天栏的截图要真的跑一轮假模型，会写进这个知识库，所以截图用临时知识库）。
pub fn run(feed: &Arc<Feed>, files: &Files, dir: &Path) {
    let theme = files.load().expect("主题有错");
    let first = feed.load_full();
    let snap: &Arc<Snapshot> = &first;
    let (device, queue) = device::headless();
    let renderer = Renderer::new(&device);
    let mut s = Shooter { device, queue, renderer, snap, dir };

    for size in SIZES {
        for zoom in ZOOMS {
            let v = s.view(size, zoom);
            s.shoot(&format!("{}x{}-z{zoom}", size.0, size.1), &theme, &[(v, plain(None), 0.0)]);
        }
    }

    let size = SIZES[0];
    // 标签 → 卡片的过渡走到一半：先停在标签级，再放大越过阈值，取过渡时长一半处的一帧。
    let half = theme.transition("lod").ms as f64 / 2000.0;
    let (a, b) = (s.view(size, theme.lod.label_to_card * 0.9), s.view(size, theme.lod.label_to_card * 1.2));
    s.shoot("transition-label-card-half", &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);
    let (a, b) = (s.view(size, theme.lod.dot_to_label * 0.9), s.view(size, theme.lod.dot_to_label * 1.2));
    s.shoot("transition-dot-label-half", &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);

    // 悬停：鼠标放在屏幕中心（中心主题）右边一格的卡片上。
    let v = s.view(size, 1.0);
    let cursor = Some([v.size[0] as f32 / 2.0 + 300.0, v.size[1] as f32 / 2.0]);
    s.shoot("hover", &theme, &[(v, plain(None), 0.0), (v, plain(cursor), 0.1), (v, plain(cursor), 2.0)]);

    // 选中三张卡、拖动预览偏移、框选框。
    let v = s.view(size, 1.0);
    let c = crate::focus::home(s.snap);
    let mut near: Vec<_> = s.snap.instances.iter().collect();
    near.sort_by(|x, y| (x.pos[0] - c[0]).hypot(x.pos[1] - c[1]).total_cmp(&(y.pos[0] - c[0]).hypot(y.pos[1] - c[1])));
    let picked: HashSet<Id> = near.iter().skip(2).take(3).map(|i| i.id).collect();
    let ui = Ui { cursor: None, selected: &picked, drag: Some((&picked, [40.0, 30.0])), marquee: Some([300.0, 200.0, 700.0, 500.0]), editing: None, focus: None, sketch: None };
    s.shoot("selected-drag-marquee", &theme, &[(v, ui, 0.0)]);

    // 对照：铅笔参数全关，就是干净的标准线。
    let mut clean = theme.clone();
    clean.pencil = kb_theme::Pencil { passes: 1.0, jitter: 0.0, width_var: 0.0, overshoot: 0.0, ..theme.pencil };
    s.shoot("clean-lines-z1.6", &clean, &[(s.view(size, 1.6), plain(None), 0.0)]);
    s.shoot("pencil-z1.6", &theme, &[(s.view(size, 1.6), plain(None), 0.0)]);

    crate::chat_shots::run(&mut s, &theme);
}

/// 每种风格一张白板、一张"功能 × 皮肤"矩阵（`kb-app --style-shots <目录>`），和实验室 lab/out/ 的同名截图对照。
/// 主题只用内置的默认 + 风格，不读磁盘上的文件，截图可以复现。
pub fn styles(snap: &Arc<Snapshot>, _files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    // 皮肤按主题文件里写的顺序排成列（同实验室 Object.keys 的顺序）。
    let skins: Vec<&str> = kb_theme::EMBEDDED.lines().filter_map(|l| l.strip_prefix("[skin.")?.strip_suffix(']')).collect();
    let (wall, bounds) = crate::wall::snapshot(&skins);
    let wall = Arc::new(wall);
    let (device, queue) = device::headless();
    let renderer = Renderer::new(&device);
    let mut s = Shooter { device, queue, renderer, snap, dir };
    let names = std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n));
    for name in names {
        let theme = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        s.snap = snap;
        let v = s.view(SIZES[0], 0.8);
        s.shoot(&format!("{name}-board"), &theme, &[(v, plain(None), 0.0)]);
        // 矩阵永远是卡片级（同实验室样式墙），镜头框住整张矩阵，留 60 像素边（同 lab/camera.js 的 fit）。
        let mut card = theme.clone();
        card.lod.dot_to_label = 0.0;
        card.lod.label_to_card = 0.0;
        card.lod.hysteresis = 0.0;
        let (w, h, margin) = (1600.0, 1000.0, 60.0);
        let zoom = ((w - margin * 2.0) / (bounds[2] - bounds[0])).min((h - margin * 2.0) / (bounds[3] - bounds[1]));
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr: 1.0, size: [w, h] };
        v.center_on([(bounds[0] + bounds[2]) / 2.0, (bounds[1] + bounds[3]) / 2.0]);
        s.snap = &wall;
        s.shoot(&format!("{name}-matrix"), &card, &[(v, plain(None), 0.0)]);
    }
}

/// 地图层级和地名（`kb-app --map-shots <目录>`，design/visual.md「按层级显示和地图文字」）：
/// 两种窗口 × 几种缩放（最远、区域、主题里、分支里），两次换层各取过渡一半处的一帧，每种风格一张主题里的。
pub fn map(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let (device, queue) = device::headless();
    let renderer = Renderer::new(&device);
    let mut s = Shooter { device, queue, renderer, snap, dir };
    let enter = theme.map.enter.clone();
    let half = theme.transition("map").ms as f64 / 2000.0;
    for size in SIZES {
        for zoom in [0.06, 0.15, 0.3, 0.45, 0.7, 1.0] {
            let v = s.view(size, zoom);
            s.shoot(&format!("{}x{}-z{zoom}", size.0, size.1), &theme, &[(v, plain(None), 0.0)]);
        }
        // 换层的中间帧：停在阈值下面，放大越过阈值，取过渡一半处。
        for (k, e) in enter.iter().enumerate() {
            let (a, b) = (s.view(size, e * 0.9), s.view(size, e * 1.15));
            s.shoot(&format!("{}x{}-switch{}-half", size.0, size.1, k + 1), &theme, &[(a, plain(None), 0.0), (b, plain(None), 1.0), (b, plain(None), 1.0 + half)]);
        }
    }
    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let theme = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        for zoom in [0.15, 0.45, 1.0] {
            s.shoot(&format!("style-{name}-z{zoom}"), &theme, &[(s.view(SIZES[0], zoom), plain(None), 0.0)]);
        }
    }
}
