//! 离屏截图的唯一入口：`kb-app --shots <组> <目录>`，不开窗口，各组各场景画成 PNG（检查外观用，不进正式流程）。
//! 一张表 `GROUPS`：组 → [(场景名, fn)]；每个场景的图放在 `<目录>/<场景名>/` 下。新加场景只在这张表里加一行。
//! 画帧统一走 `Stage`（和窗口、bench 同一份每帧步骤）；这里的 `Shooter` 管无窗口的 GPU 设备、取景和存 PNG。

use std::{collections::HashSet, path::Path, sync::Arc};

use kb_command::Engine;
use kb_domain::{Id, Snapshot};
use kb_render::{Renderer, device, readback};
use kb_scene::{Board, DrawList, Ui, Viewport};
use kb_theme::Theme;

use crate::{books::Books, stage::Stage, themes::Files};

/// （宽, 高, 系统缩放）
pub const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];

/// 场景拿到的一切：知识库快照、主题文件、存图的目录（场景自己的子目录，已建好）；
/// engine / folder 只有开着知识库时有（手绘要走命令层预览，卡片上的图要从知识库文件夹读）。
pub struct Env<'a> {
    pub snap: Arc<Snapshot>,
    pub files: &'a Files,
    pub dir: &'a Path,
    pub engine: Option<&'a Arc<Engine>>,
    pub folder: Option<std::path::PathBuf>,
}

type Scene = fn(&Env);

/// 组 → 场景。白板：卡片、风格、纸卡片、框、画布对象、提议、视图、日程；编辑记号（选中、框选、改大小、锁住）；浮条和右键菜单（float）；聚焦看和子白板的交叉淡化（focus）；空间：进出框、树状图、收起的框三档；线：批注、弯线；手绘；白板底部工具条；聊天：聊天栏、整窗、标题链接；编辑页；闪卡首页；收集盒页；目录 + 卡片流；白板托盘；导入导出；个人页；设置页；自建页面；日程；书架和阅读页。
const GROUPS: [(&str, &[(&str, Scene)]); 20] = [
    ("board", &[
        ("board", crate::board_shots::board),
        ("style", crate::board_shots::style),
        ("paper", crate::paper_shots::run),
        ("frame-look", crate::frame_look_shots::run),
        ("co2", crate::co2_shots::run),
        ("proposal", crate::proposal_shots::run),
        ("views", crate::views_shots::run),
        ("sheet", crate::sheet_shots::run),
    ]),
    ("edit", &[("edit", crate::edit_shots::run)]),
    ("float", &[("float", crate::float_shots::run)]),
    ("focus", &[("focus", crate::focus_shots::run)]),
    ("space", &[("camera", crate::camera_shots::run), ("tree", crate::tree_shots::run), ("peek", crate::peek_shots::run)]),
    ("line", &[("edge-note", crate::edge_note_shots::run), ("bend", crate::bend_shots::run)]),
    ("ink", &[("brush", crate::brush_shots::run)]),
    ("toolbar", &[("toolbar", crate::toolbar_shots::run)]),
    ("chat", &[("chat", crate::chat_shots::run), ("link", crate::link_shots::run)]),
    ("page", &[("page", crate::page_shots::run)]),
    ("cards", &[("cards", crate::recall_shots::run), ("study", crate::study_shots::run)]),
    ("inbox", &[("inbox", crate::inbox_shots::run)]),
    ("list", &[("list", crate::list_shots::run)]),
    ("tray", &[("tray", crate::tray_shots::run)]),
    ("import", &[("import", crate::import_shots::run)]),
    ("me", &[("me", crate::me_shots::run)]),
    ("settings", &[("settings", crate::settings_shots::run)]),
    ("home", &[("home", crate::user_page_shots::run)]),
    ("plan", &[("plan", crate::plan_shots::run)]),
    ("read", &[("read", crate::read_shots::run)]),
];

/// 跑一组；组名不对就列出有哪些。
pub fn run(group: &str, snap: Arc<Snapshot>, engine: Option<&Arc<Engine>>, folder: Option<std::path::PathBuf>, files: &Files, dir: &Path) {
    let Some((_, scenes)) = GROUPS.iter().find(|(g, _)| *g == group) else {
        eprintln!("没有这一组：{group}（有 {}）", GROUPS.map(|(g, _)| g).join("、"));
        std::process::exit(2);
    };
    for (name, scene) in *scenes {
        let dir = dir.join(name);
        std::fs::create_dir_all(&dir).expect("建截图目录");
        scene(&Env { snap: snap.clone(), files, dir: &dir, engine, folder: folder.clone() });
    }
}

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

    /// 位图从 root 读（src 相对它）；不设就只有占位。返回书页来源的那份 `Books`（阅读页的截图从它拿文档线程的口子，登记的书和渲染器共用）。
    pub fn images(&mut self, root: std::path::PathBuf) -> Books {
        let mut books = Books::start(Some(&root), crate::books::start_reader());
        self.renderer.set_images(root.clone(), crate::settings::RenderSettings::load(Some(&root)).image_cache_bytes(), || {});
        self.renderer.add_source("page:", books.source());
        books
    }

    /// 一个当场建缓存的舞台（离屏不挂后台线程）：画帧、相机、进出框都走 Stage，和窗口同一份步骤。
    pub fn stage(view: Viewport) -> Stage {
        Stage::new(Board::new(crate::vault::default_space()), view)
    }

    /// 画一帧存盘，用给定的快照（不是 self.snap），在根空间里看。steps：依次用（视口、界面状态、时间）喂给同一个舞台，只存最后一帧。
    pub fn shoot_with(&mut self, name: &str, snap: &Arc<Snapshot>, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let mut stage = Self::stage(steps[0].0);
        let mut list = None;
        for (view, ui, now) in steps {
            stage.view = *view;
            list = Some(stage.draw(snap, theme, ui, None, *now).list);
        }
        let view = steps[steps.len() - 1].0;
        self.save(name, &list.expect("至少一步"), [view.size[0] as u32, view.size[1] as u32]);
    }

    /// 画一帧存盘（self.snap）。
    pub fn shoot(&mut self, name: &str, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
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
    Ui { cursor, selected: &NONE, drag: None, marks: Default::default(), size: None, editing: None, focus: None, sketch: None, proposals: &[], link: None, note_edit: None, bend: None, ink: false, sound: Default::default(), views: None, lift: None, preview: None, hidden: None }
}

/// 盖层页截图的共用输入（overlays.rs `PageIn`）：白板露出来的那块按聊天展开算，页没用到的几样给空的；
/// 调用方用 `PageIn { now, unix, .. }` 改自己要的。
pub fn page_in<'a>(theme: &'a Theme, snap: &'a Arc<Snapshot>, input: &'a kb_ui::Input, win: [f32; 2], d: f32) -> crate::overlays::PageIn<'a> {
    static FEEDS: std::sync::LazyLock<kb_domain::view::Feeds> = std::sync::LazyLock::new(Default::default);
    static COMPS: std::sync::LazyLock<crate::comps::Parsed> = std::sync::LazyLock::new(Default::default);
    static CMD: std::sync::LazyLock<kb_command::Settings> = std::sync::LazyLock::new(crate::vault::default_settings);
    static AI: std::sync::LazyLock<crate::ai::AiInfo> = std::sync::LazyLock::new(Default::default);
    let area = crate::layers::board_area(theme, false, win, d);
    crate::overlays::PageIn { theme, snap, area, win, input, pointer: input.pointer, dpr: d, now: 0.0, unix: 0, reduced: false, root: None, feeds: &FEEDS, comps: &COMPS, cfg: &CMD.page, today: "", ai: &AI }
}
