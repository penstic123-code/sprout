//! 离屏截图的唯一入口：`kb-app --shots <组> <目录>`，不开窗口，各组各场景画成 PNG（检查外观用，不进正式流程）。
//! 一张表 `GROUPS`：组 → [(场景名, fn)]；每个场景的图放在 `<目录>/<场景名>/` 下。新加场景只在这张表里加一行。
//! 画帧统一走 `Stage`（和窗口、bench 同一份每帧步骤）；这里的 `Shooter` 管无窗口的 GPU 设备、取景和存 PNG。
//! 各截图文件共用的搭架子也在这里：`scratch` / `demo_root`（每组自己的临时库）、`tag`（文件名里的尺寸）、`Rig`（盖页的聊天栏 + 页 + 导航）、
//! `plain`（空的界面状态）、`DAY` / `today` / `pin_clock`（固定的今天和时钟）。截图必须两遍一样：不读本机钟、不按散列表的遍历顺序取数据。

use std::{path::{Path, PathBuf}, sync::Arc};

use kb_command::Engine;
use kb_domain::{Snapshot, view::Feeds};
use kb_render::{Renderer, capture, device, readback};
use kb_scene::{Board, DrawList, Ui, Viewport};
use kb_ui::UiState;
use kb_theme::Theme;

use crate::{
    books::Books,
    chat::ChatPane,
    layers::{self, Pass},
    overlays::PageIn,
    page::Nav,
    stage::Stage,
    themes::Files,
};

/// （宽, 高, 系统缩放）
pub const SIZES: [(u32, u32, f64); 2] = [(1280, 800, 1.0), (1920, 1080, 1.5)];

/// 窗口能拖到的最小大小（`[ui.app_window_min]`）：设置这组补一张。
pub const NARROW: (u32, u32, f64) = (800, 560, 1.0);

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

/// 组 → 场景。白板：卡片、风格、纸卡片、框、画布对象、提议、视图、日程；地图档的区域一叠（pile）；编辑记号（选中、框选、改大小、锁住）；浮条和右键菜单（float）；聚焦看（focus）；空间：树状图、收起的框三档；线：批注、弯线；手绘；白板底部工具条；聊天：聊天栏、整窗、标题链接；闪卡首页；收集盒页；目录 + 卡片流；白板托盘；导入导出；设置页；日程；书架和阅读页。
const GROUPS: [(&str, &[(&str, Scene)]); 24] = [
    ("board", &[
        ("board", crate::board_shots::board),
        ("style", crate::board_shots::style),
        ("paper", crate::paper_shots::run),
        ("frame-look", crate::frame_look_shots::run),
        ("board-tint", crate::board_tint_shots::run),
        ("materials", crate::materials_shots::run),
        ("co2", crate::co2_shots::run),
        ("proposal", crate::proposal_shots::run),
        ("views", crate::views_shots::run),
        ("sheet", crate::sheet_shots::run),
    ]),
    ("map", &[("map-look", crate::map_shots::run)]),
    ("portal", &[("portal", crate::portal_shots::run)]),
    ("pile", &[("pile", crate::board_shots::pile), ("farlook", crate::board_shots::farlook), ("tutorial", crate::tutorial_shots::run)]),
    ("edit", &[("edit", crate::edit_shots::run)]),
    ("float", &[("float", crate::float_shots::run), ("stroke-bar", crate::stroke_bar_shots::run)]),
    ("focus", &[("focus", crate::focus_shots::run)]),
    ("play", &[("play", crate::play_shots::run)]),
    ("space", &[("peek", crate::peek_shots::run)]),
    ("room", &[("room", crate::room_shots::run)]),
    ("layer", &[("layer", crate::layer_shots::run)]),
    ("line", &[("edge-note", crate::edge_note_shots::run), ("bend", crate::bend_shots::run)]),
    ("ink", &[("brush", crate::brush_shots::run)]),
    ("toolbar", &[("toolbar", crate::toolbar_shots::run)]),
    ("chat", &[("chat", crate::chat_shots::run), ("link", crate::link_shots::run)]),
    ("cards", &[("cards", crate::recall_shots::run), ("study", crate::study_shots::run)]),
    ("inbox", &[("inbox", crate::inbox_shots::run)]),
    ("list", &[("list", crate::list_shots::run)]),
    ("tray", &[("tray", crate::tray_shots::run)]),
    ("import", &[("import", crate::import_shots::run), ("chats", crate::chat_import_shots::run), ("faces", crate::import_face_shots::run)]),
    ("settings", &[("settings", crate::settings_shots::run)]),
    ("plan", &[("plan", crate::plan_shots::run)]),
    ("read", &[("read", crate::read_shots::run)]),
    ("quick", &[("quick", crate::quick_shots::run)]),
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
    /// 位图从哪读（`images`）：白板也按它认图的比例（卡多高，同窗口）。
    root: Option<std::path::PathBuf>,
}

impl<'a> Shooter<'a> {
    /// 无窗口的 GPU 设备 + 渲染器；截图存进 dir。
    pub fn new(snap: &'a Arc<Snapshot>, dir: &'a Path) -> Self {
        let (device, queue) = device::headless().expect("没有可用显卡");
        let renderer = Renderer::new(&device);
        Shooter { device, queue, renderer, snap, dir, root: None }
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
        let mut books = Books::start(crate::books::start_reader());
        self.renderer.set_images(root.clone(), crate::settings::RenderSettings::load(Some(&root)).image_cache_bytes(), || {});
        self.root = Some(root);
        self.renderer.add_source("page:", books.source());
        books
    }

    /// 一个当场建缓存的舞台（离屏不挂后台线程）：画帧、相机都走 Stage，和窗口同一份步骤。
    pub fn stage(view: Viewport) -> Stage {
        Stage::new(Board::new(crate::vault::default_space()), view)
    }

    /// 画一帧存盘，用给定的快照（不是 self.snap），在根空间里看。steps：依次用（视口、界面状态、时间）喂给同一个舞台，只存最后一帧。
    pub fn shoot_with(&mut self, name: &str, snap: &Arc<Snapshot>, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let board = crate::window::with_aspect(Board::new(crate::vault::default_space()), self.root.clone());
        let mut stage = Stage::new(board, steps[0].0);
        let mut list = None;
        for (view, ui, now) in steps {
            stage.view = *view;
            list = Some(stage.draw(snap, theme, ui, *now).list);
        }
        let view = steps[steps.len() - 1].0;
        // 先画一遍让渲染器把图都解完：有解不开的图，白板照着重画最后一步（同窗口里下一帧）。
        let size = [view.size[0] as u32, view.size[1] as u32];
        self.prime(list.as_ref().expect("至少一步"), size);
        let missing = self.renderer.missing_images();
        if !missing.is_empty() {
            stage.board.set_missing(missing);
            let (view, ui, now) = &steps[steps.len() - 1];
            stage.view = *view;
            list = Some(stage.draw(snap, theme, ui, *now).list);
        }
        self.save(name, &list.expect("至少一步"), [view.size[0] as u32, view.size[1] as u32]);
    }

    /// 画一帧存盘（self.snap）。
    pub fn shoot(&mut self, name: &str, theme: &Theme, steps: &[(Viewport, Ui, f64)]) {
        let snap = self.snap;
        self.shoot_with(name, snap, theme, steps);
    }

    /// 画一遍不存：让渲染器把这份清单要的图都解完。
    fn prime(&mut self, list: &DrawList, [w, h]: [u32; 2]) {
        let tex = readback::target(&self.device, w, h, wgpu::TextureFormat::Rgba8Unorm);
        self.renderer.render(&self.device, &self.queue, list, &tex.create_view(&Default::default()), [w, h]);
        self.renderer.wait_images();
    }

    /// 把一份绘制清单画成 PNG。
    pub fn save(&mut self, name: &str, list: &DrawList, [w, h]: [u32; 2]) {
        let px = capture::render_rgba(&self.device, &self.queue, &mut self.renderer, list, [w, h], true);
        self.save_rgba(name, [w, h], &px);
    }

    /// 把真实编辑框叠在离屏界面上，避免截图给文字另写一份样式。
    pub fn save_input(&mut self, name: &str, list: &DrawList, [w, h]: [u32; 2], input: crate::egui_layer::EguiFrame) {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let target = readback::target(&self.device, w, h, format);
        let view = target.create_view(&Default::default());
        self.renderer.render(&self.device, &self.queue, list, &view, [w, h]);
        let mut painter = egui_wgpu::Renderer::new(&self.device, format, Default::default());
        let enc = self.device.create_command_encoder(&Default::default());
        input.draw(&mut painter, &self.device, &self.queue, enc, &view, [w, h]);
        self.save_rgba(name, [w, h], &readback::read(&self.device, &self.queue, &target));
    }

    fn save_rgba(&self, name: &str, [w, h]: [u32; 2], px: &[u8]) {
        // 名字里带目录（full/…）就在截图目录下建子目录。
        let path = self.dir.join(format!("{name}.png"));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("建截图子目录");
        }
        readback::save_png(&path, w, h, px).expect("存截图失败");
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
    Ui { cursor, ..Default::default() }
}

/// 盖层页截图的共用输入（overlays.rs `PageIn`）：白板露出来的那块按聊天展开算（窄窗口和窗口里一样自动收起，不给聊天留位置），页没用到的几样给空的；
/// 调用方用 `PageIn { now, unix, .. }` 改自己要的。
pub fn page_in<'a>(theme: &'a Theme, snap: &'a Arc<Snapshot>, input: &'a kb_ui::Input, (w, h, dpr): (u32, u32, f64)) -> PageIn<'a> {
    static FEEDS: std::sync::LazyLock<Feeds> = std::sync::LazyLock::new(Default::default);
    static COMPS: std::sync::LazyLock<crate::comps::Parsed> = std::sync::LazyLock::new(Default::default);
    static CMD: std::sync::LazyLock<Arc<kb_command::Settings>> = std::sync::LazyLock::new(|| Arc::new(crate::vault::default_settings()));
    static AI: std::sync::LazyLock<crate::ai::AiInfo> = std::sync::LazyLock::new(Default::default);
    static IMPORT: crate::transfer::Phase = crate::transfer::Phase::Idle;
    let (win, d) = ([w as f32, h as f32], dpr as f32);
    let side = Some(layers::chat_open(theme)).filter(|_| !layers::chat_auto_fold(theme, win, d));
    let area = layers::board_area(theme, side, win, d);
    PageIn { theme, snap, area, win, input, pointer: input.pointer, dpr: d, now: 0.0, unix: 0, reduced: false, root: None, feeds: &FEEDS, feeds_rev: 0, comps: &COMPS, cfg: &CMD.page, settings: &CMD, space: crate::vault::default_space(), today: "", ai: &AI, import: &IMPORT, floats: false }
}

/// 聊天面板拖到最宽、窗口又窄（用户展开后拖宽）：面板和白板露出来那块按 `layers::chat_max` 排；页要的 area 同步换。
pub fn widest_chat<'a>(f: PageIn<'a>) -> (ChatPane, PageIn<'a>) {
    let pane = ChatPane { width: Some(f32::MAX), narrow: true, ..ChatPane::default() };
    let area = layers::board_area(f.theme, pane.side(f.theme, f.win[0] / f.dpr), f.win, f.dpr);
    (pane, PageIn { area, ..f })
}

/// 盖页截图的壳（Rig：架子）：盖页、聊天面板、导航与主窗口按同一顺序绘制。页自己的状态由各截图文件管。
pub struct Rig {
    pub ui: UiState,
    pub nav: Nav,
    pub pane: ChatPane,
    /// 要一起画的搜索浮层。
    pub search: Option<crate::search::Search>,
}

impl Rig {
    pub fn new(nav: Nav, pane: ChatPane) -> Self {
        Rig { ui: UiState::default(), nav, pane, search: None }
    }

    /// 画一帧：page 摆盖页（返回它还在动没有）；zen 开着（复习页）导航和聊天退下。返回合成好的输出和 page 的返回值。
    pub fn frame(&mut self, f: &PageIn, zen: bool, page: impl FnOnce(&mut kb_ui::Ui) -> bool) -> (kb_ui::Output, bool) {
        let pass = Pass { theme: f.theme, input: f.input, dpr: f.dpr, now: f.now, reduced: f.reduced, win: f.win, search: self.search.as_ref(), zen, peek: false };
        let pane = &mut self.pane;
        // 和窗口同一步：窗口窄到该收起，聊天面板先收（外壳每帧排版前调）。
        pane.fit(f.theme, f.win, f.dpr);
        self.nav.zones.chat = Some(match pane.side(f.theme, f.win[0] / f.dpr) {
            Some(width) => layers::chat_panel(f.theme, width, f.win, f.dpr),
            None => layers::chat_fab(f.theme, f.win, f.dpr),
        });
        let mut busy = false;
        let (_, out) = layers::run(&pass, &mut self.ui, &mut self.nav, |ui| {
            layers::cover_back(ui, f.theme, f.win);
            busy = ui.layer(layers::COVER, page);
            if !zen {
                layers::chat(ui, pane, f.snap, f.theme, f.win, f.dpr);
            }
        });
        (out, busy)
    }
}

/// 尺寸标签（文件名里的 `1280x800`）。
pub fn tag(size: (u32, u32, f64)) -> String {
    format!("{}x{}", size.0, size.1)
}

/// 截图里的"今天"：假数据按它排日期，不读本机钟（两次跑出来才一样）。
pub const DAY: &str = "2026-11-26";

pub fn today() -> chrono::NaiveDate {
    chrono::NaiveDate::parse_from_str(DAY, "%Y-%m-%d").expect("DAY 是合法日期")
}

/// 视图的"现在"定在 15:40（views.rs 平时每分钟盖本机钟）。
pub fn pin_clock<'a>(feeds: impl IntoIterator<Item = &'a mut Arc<kb_domain::view::Feed>>) {
    for f in feeds {
        if let Some(clock) = Arc::make_mut(f).clock.as_mut() {
            clock.now = format!("{DAY}T15:40");
        }
    }
}

/// 一组截图自己的临时目录（每次先清空）：各组用各自的名字，两组同时跑也不会互相覆盖。
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("kb-shots-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时目录");
    dir
}

/// 临时演示库：笔记文件夹里有演示图片，`files/cup.png` 是同一张（笔记里写 `../files/cup.png`，和 attach 写的一样）。
pub fn demo_root(name: &str) -> PathBuf {
    let root = scratch(name);
    crate::demo::images(&root);
    let files = root.join(kb_domain::media::FILES_DIR);
    std::fs::create_dir_all(&files).expect("建 files 文件夹");
    std::fs::copy(root.join(kb_domain::note::NOTES_DIR).join("cup.png"), files.join("cup.png")).expect("复制演示图片");
    root
}

/// 基准里盖页平移的帧数、每帧的滚轮：每 30 帧换一个方向，指针放在窗口中间（bench_pages.rs）。
pub const PAN_FRAMES: usize = 130;

pub fn pan_wheel(size: (u32, u32, f64), frame: usize) -> kb_ui::Input {
    let wheel = if frame / 30 % 2 == 0 { 40.0 } else { -40.0 };
    kb_ui::Input { pointer: Some([size.0 as f32 / 2.0, size.1 as f32 / 2.0]), wheel, ..Default::default() }
}
