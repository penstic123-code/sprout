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

    pub fn view(&self, size: (u32, u32, f64), zoom: f64) -> Viewport {
        self.view_of(self.snap, size, zoom)
    }

    /// 按给定的快照取景（截图用的快照不是 self.snap 时用，比如聊天截图在临时库上跑）。
    pub fn view_of(&self, snap: &Snapshot, (w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
        let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
        // 整块白板放得进窗口就看整块，否则看一个中心主题（focus::frame）。
        v.center_on(crate::focus::frame(snap, zoom, dpr, v.size));
        v
    }

    /// 位图从 root 读（src 相对它）；不设就只有占位。
    pub fn images(&mut self, root: std::path::PathBuf) {
        self.renderer.set_images(root, || {});
    }

    /// 画一帧存盘，用给定的快照（不是 self.snap）：P6 截图要在演示库上改出草稿、确认的混合。
    pub fn shoot_with(&mut self, name: &str, snap: &Arc<Snapshot>, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let mut board = Board::new(crate::vault::default_space());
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
        // 位图在后台解：截图不能停在占位上，等解完再画一遍。
        if self.renderer.wait_images() {
            self.renderer.render(&self.device, &self.queue, list, &target, [w, h]);
        }
        let px = readback::read(&self.device, &self.queue, &tex);
        // 名字里带目录（full/…）就在截图目录下建子目录。
        let path = self.dir.join(format!("{name}.png"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("建截图子目录");
        }
        readback::save_png(&path, w, h, &px);
        println!("{name}");
    }
}

/// 把一批点（树状图 / 聚焦临时摆的位置）整个放进视口：left 是左边被聊天栏盖住的物理像素，margin 是四周留的逻辑像素。
/// 窗口里是用户自己平移缩放，截图取"整个放满"这一个镜头（tree_shots、full_shots 共用）。
pub fn fit_points(view: &mut Viewport, points: impl IntoIterator<Item = [f64; 2]>, margin: f64, left: f64) {
    let (lo, hi) = points.into_iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]));
    let room = [(view.size[0] - left) / view.dpr - margin, view.size[1] / view.dpr - margin];
    view.zoom = (room[0] / (hi[0] - lo[0]).max(1.0)).min(room[1] / (hi[1] - lo[1]).max(1.0));
    view.center_on([(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]);
    // center_on 对准整个窗口的中心：露出来的那块比窗口少了 left，往右挪一半。
    view.pan[0] += left / 2.0;
}

/// 没有选中、没有悬停的界面状态。
pub fn plain(cursor: Option<[f32; 2]>) -> Ui<'static> {
    static NONE: std::sync::LazyLock<HashSet<Id>> = std::sync::LazyLock::new(HashSet::new);
    Ui { cursor, selected: &NONE, drag: None, marquee: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false }
}

/// engine：开着知识库时有（聊天栏的截图要真的跑一轮假模型，会写进这个知识库，所以截图用临时知识库）。
/// folder：知识库文件夹，卡片上的图从这里读（假数据时没有）。
pub fn run(feed: &Arc<Feed>, folder: Option<std::path::PathBuf>, files: &Files, dir: &Path) {
    let theme = files.load().expect("主题有错");
    let first = feed.load_full();
    let snap: &Arc<Snapshot> = &first;
    let (device, queue) = device::headless();
    let renderer = Renderer::new(&device);
    let mut s = Shooter { device, queue, renderer, snap, dir };
    if let Some(f) = folder {
        s.images(f);
    }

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
    let ui = Ui { cursor: None, selected: &picked, drag: Some((&picked, [40.0, 30.0])), marquee: Some([300.0, 200.0, 700.0, 500.0]), editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false };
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

/// 嵌套空间（`kb-app --map-shots <目录>`，design/space.md）：两种窗口 × 根空间几种缩放（全景、主题展开），
/// 再进到第一个主题、它的第一个分支、分支里第一个小枢纽各看几种缩放（进出框的相机归界面，这里直接换当前空间），
/// 一张展开动画一半处的中间帧，每种风格一张根空间的。
pub fn map(snap: &Arc<Snapshot>, files: &Files, dir: &Path) {
    std::fs::create_dir_all(dir).expect("建截图目录");
    let theme = files.load().expect("主题有错");
    let mut s = Shooter::new(snap, dir);
    let space = crate::vault::default_space();
    // 进框的路：根 → 第一个有子项的根空间实例 → 它的第一个有子项的子项 → 再一层。
    let mut path: Vec<Option<Id>> = vec![None];
    let has_kids = |id: Id| snap.instances.iter().any(|i| i.parent == Some(id));
    while path.len() < 4 {
        let here = *path.last().expect("非空");
        let Some(next) = snap.instances.iter().find(|i| i.parent == here && has_kids(i.id)) else { break };
        path.push(Some(next.id));
    }
    let half = theme.transition("unfold").ms as f64 / 2000.0;
    for size in SIZES {
        for (depth, &here) in path.iter().enumerate() {
            let zooms: &[f64] = if depth == 0 { &[0.04, 0.12, 0.3, 0.5] } else { &[0.2, 0.45, 0.58, 0.9, 1.6] };
            for &zoom in zooms {
                let v = local_view(snap, here, path.get(depth + 1).copied().flatten(), size, zoom);
                shoot_in(&mut s, &format!("{}x{}-d{depth}-z{zoom}", size.0, size.1), &theme, space, here, &[(v, 0.0)]);
            }
        }
        // 展开动画走到一半：根空间停在路上第一个框的展开门槛下面，放大越过它，取一半处。门槛按白板同一条规则从缓存里算。
        let open_at = {
            let mut probe = Board::new(space);
            probe.frame(snap, &local_view(snap, None, path[1], size, 1.0), &theme, &plain(None), 0.0);
            let sp = &probe.drawn().expect("离屏当场建好缓存").spaces;
            let inner = path[1].and_then(|id| sp.at.get(&id)).and_then(|&k| sp.items[k].frame).map(|f| &sp.spaces[f]);
            let k = space.geometry.scale;
            match inner {
                Some(i) if i.nested => (theme.frame.tall + theme.frame.hysteresis) as f64 / (i.least * k),
                _ => (theme.frame.readable + theme.frame.hysteresis) as f64 / (sp.title as f64 * k),
            }
        };
        let (a, b) = (local_view(snap, None, path[1], size, open_at * 0.85), local_view(snap, None, path[1], size, open_at * 1.1));
        shoot_in(&mut s, &format!("{}x{}-unfold-half", size.0, size.1), &theme, space, None, &[(a, 0.0), (b, 1.0), (b, 1.0 + half)]);
    }
    for name in std::iter::once("default").chain(kb_theme::STYLES.iter().map(|(n, _)| *n)) {
        let theme = kb_theme::load_styled(&[], Some(name), &[]).expect("内置风格有错");
        let v = local_view(snap, path.get(1).copied().flatten(), path.get(2).copied().flatten(), SIZES[0], 0.45);
        shoot_in(&mut s, &format!("style-{name}"), &theme, space, path.get(1).copied().flatten(), &[(v, 0.0)]);
    }
}

/// 当前空间 here 里看：给了 at（路上的下一个框）就看它，否则看内容的中心。
pub fn local_view(snap: &Snapshot, here: Option<Id>, at: Option<Id>, (w, h, dpr): (u32, u32, f64), zoom: f64) -> Viewport {
    let mut v = Viewport { pan: [0.0, 0.0], zoom, dpr, size: [w as f64, h as f64] };
    let kids: Vec<[f64; 2]> = snap.instances.iter().filter(|i| i.parent == here).map(|i| i.pos).collect();
    let n = kids.len().max(1) as f64;
    let c = kids.iter().fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
    v.center_on(at.and_then(|id| snap.instances.iter().find(|i| i.id == id)).map_or(c, |i| i.pos));
    v
}

/// 在当前空间 here 里画一串（视口、时间），存最后一帧。
pub fn shoot_in(s: &mut Shooter, name: &str, theme: &Theme, space: kb_scene::space::Config, here: Option<Id>, steps: &[(Viewport, f64)]) {
    let mut board = Board::new(space);
    board.set_space(here);
    let mut list = None;
    for (view, now) in steps {
        list = Some(board.frame(s.snap, view, theme, &plain(None), *now).list);
    }
    let v = steps[steps.len() - 1].0;
    s.save(name, &list.expect("至少一步"), [v.size[0] as u32, v.size[1] as u32]);
}
