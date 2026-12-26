//! 窗口外壳：winit 回调和事件路由。窗口自己的事（建窗口、改大小、缩放比、修饰键、鼠标离开、关窗、主题变了重读、换快照）在这里做，
//! 其余事件和每一帧交给当前页面（page.rs；白板页面在 board_page.rs）。
//! 静止时不刷新：只有输入、主题变化、数据更新、页面还有过渡在跑、或输入框要闪光标时才画下一帧。
//! 后台线程（主题监视、知识库发布、命令线程、AI）都只发一个 `Changed` 叫醒这里。

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use kb_command::Engine;
use kb_domain::Snapshot;
use kb_scene::Board;
use kb_store::Feed;
use kb_theme::Theme;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

use crate::{
    books::Books,
    chat::ChatPane,
    egui_layer::Egui,
    hotkey::{self, HotkeyEvent},
    ops::{Applied, Ops, Reply, Request},
    page::{self, BOARD, Cx, Event, Nav, Opens, Outbox, Page},
    quick_memo::QuickWindow,
    stage::{self, Stage},
    surface::Surface,
    sys_tray::{self, TrayEvent},
    themes::{self, Files},
    ui_input::UiInput,
};

/// 后台线程发来的事件。
enum Changed {
    /// 主题文件或字体、桌面设置变了：要重新加载。
    Theme,
    /// 后台加载好了（成功或带错误）。
    ThemeLoaded(Result<Theme, String>),
    /// 知识库发布了新快照。
    Data,
    /// 命令线程做完了一个请求（快照已经发布）。
    Applied(Applied),
    /// 只叫醒重画：AI 一轮里来了新事件、文档线程回了信（醒来重画时取走）。
    Ai,
    /// 系统全局速记热键按下或发生冲突。
    Hotkey(HotkeyEvent),
    /// 系统托盘图标或右键菜单事件。
    Tray(TrayEvent),
}

/// engine 是 None（假数据）时只能看、能选、能拖着玩，不写库。
pub fn run(feed: Arc<Feed>, engine: Option<(Arc<Engine>, PathBuf)>, files: Files, reader: kb_reader::Reader, close_after: Option<f64>, notice: Option<String>) {
    let el = EventLoop::<Changed>::with_user_event().build().expect("事件循环");
    let proxy = el.create_proxy();
    let data = proxy.clone();
    feed.subscribe(move || {
        let _ = data.send_event(Changed::Data);
    });
    let snap = feed.load_full();
    let theme = files.load().unwrap_or_else(|e| {
        eprintln!("主题有错，用内置主题: {e}");
        kb_theme::load(&[]).expect("内置主题")
    });
    let folder = engine.as_ref().map(|(_, f)| f.clone());
    // 用户字体在建页面之前装上：页面里量字的、编辑页排字的、渲染器画字的都从 kb-text 取同一批字体。
    kb_text::fonts::install(folder.as_deref().map(|f| files.fonts.read_files(f)).unwrap_or_default());
    let mut books = Books::start(reader);
    let pages = page::pages(crate::read_page::ReadPage::new({
        let wake = proxy.clone();
        books.reading(move || {
            let _ = wake.send_event(Changed::Ai);
        })
    }));
    let mut nav = Nav::new();
    if let Some(n) = notice {
        nav.notice.show(n, false);
    }
    // 白板的 `[space]` 设置：和命令层同一份，打开时读一次（改了要重开，design/space-build.md「框的几何」）。
    let cmd = Arc::new(engine.as_ref().map_or_else(crate::vault::default_settings, |(e, _)| e.settings().clone()));
    let space = crate::vault::space(&cmd);
    // 量卡的人（kb-scene ruler.rs）：白板和命令层共用一个——命令层放卡、让位、长高顶边不动量的和白板画的同一个尺寸（design/canvas-objects.md「卡多高」）。
    let sizer = Arc::new(kb_scene::ruler::Sizer::new(folder.clone().map(crate::image_aspect::reader)));
    sizer.set_theme(Arc::new(theme.clone()));
    let ops = engine.map(|(e, folder)| {
        e.set_measure(crate::card_measure::of(sizer.clone()));
        let (p, w) = (proxy.clone(), proxy.clone());
        Ops::spawn(
            e,
            folder,
            move |r| {
                let _ = p.send_event(Changed::Applied(r));
            },
            Arc::new(move || {
                let _ = w.send_event(Changed::Ai);
            }),
        )
    });
    let close_at = close_after.map(|s| Instant::now() + Duration::from_secs_f64(s));
    let initial_look = crate::settings::Look::load_or_default(folder.as_deref());
    let hk_proxy = proxy.clone();
    let hotkey = Some(hotkey::Listener::start(&initial_look.quick_hotkey, move |ev| {
        let _ = hk_proxy.send_event(Changed::Hotkey(ev));
    }));
    let tray_proxy = proxy.clone();
    let sys_tray = sys_tray::SysTray::start(move |ev| {
        let _ = tray_proxy.send_event(Changed::Tray(ev));
    });
    let mut app = App {
        feed,
        snap,
        folder,
        files,
        books,
        theme,
        space,
        sizer,
        cmd,
        proxy,
        close_at,
        quit_requested: false,
        theme_busy: false,
        theme_again: false,
        out: Outbox::new(ops),
        chat: ChatPane::startup(),
        live: None,
        quick: None,
        hotkey,
        sys_tray,
        close_tray: initial_look.close_tray,
        pages,
        page: 0,
        nav,
    };
    let start = app.nav.start();
    app.route(Some(start));
    // 打开时读最近的会话、准备 AI（命令线程上做）。
    app.out.send(Request::Open(None));
    el.run_app(&mut app).expect("运行失败");
    // 上次离开的白板和镜头只在这里记一次（last_view.rs），下次打开从这里接着。
    app.save_last_view();
    // 收尾顺序：先把独立速记小窗里还没存的草稿和各页没发出去的写入交给命令线程，再放下页面（停掉正在跑的 AI 一轮），
    // 最后让命令线程按顺序做完手上的写入、退出（Ops 的 drop 发 Quit 并等它，Quit 排在这些写入后面，知识库随之关掉）。
    // 所有退出的路（关窗口、--close-after、托盘退出）都从 run_app 返回到这里，所以只此一处。
    app.hotkey = None;
    app.sys_tray = None;
    if let Some(q) = &mut app.quick {
        for req in q.take_deferred_saves(&app.snap, &app.cmd.space.default_board) {
            app.out.send(req);
        }
        if let Some(req) = q.state.take_save(&app.snap, &app.cmd.space.default_board) {
            app.out.send(req);
        }
    }
    app.quick = None;
    for p in &mut app.pages {
        for r in p.quit(&app.theme, &app.snap) {
            app.out.send(r);
        }
    }
    app.pages.clear();
    app.out.ops = None;
}

struct App {
    feed: Arc<Feed>,
    /// 量卡的人：主白板拿着（换主题时更新它），命令层装着同一个（`Engine::set_measure`）。
    sizer: Arc<kb_scene::ruler::Sizer>,
    snap: Arc<Snapshot>,
    /// 知识库文件夹（卡片上的图从这里读）；假数据时没有。
    folder: Option<PathBuf>,
    files: Files,
    /// 书页位图来源（books.rs）；文档线程由 main 起。
    books: Books,
    theme: Theme,
    space: kb_scene::space::Config,
    /// 命令层的设置（打开时读一次，同 space）：页面经 Cx 拿去给视图出数。
    cmd: Arc<kb_command::Settings>,
    proxy: EventLoopProxy<Changed>,
    close_at: Option<Instant>,
    /// 正常退出前保持事件循环，直到速记的粘贴与保存全部有结果。
    quit_requested: bool,
    /// 后台正在加载主题；期间又来了变化就记 again，回来后再加载一次（`reload_theme`）。
    theme_busy: bool,
    theme_again: bool,
    out: Outbox,
    /// 聊天面板的状态：归外壳，所有页面共用；聊天的回复在 `reply` 里先收进它。
    chat: ChatPane,
    live: Option<Live>,
    /// 独立置顶速记副窗口（第一次按全局热键时创建，平时隐藏常驻，秒开秒关）。
    quick: Option<QuickWindow>,
    /// 系统全局速记热键监听器。
    hotkey: Option<hotkey::Listener>,
    /// 系统托盘图标驻留与右键菜单。
    sys_tray: Option<sys_tray::SysTray>,
    /// 点主窗关闭按钮时是否退到托盘驻留。
    close_tray: bool,
    /// 页面表（page.rs）：导航、页面列表、当前页面在列表里的下标。
    nav: Nav,
    pages: Vec<Box<dyn Page>>,
    page: usize,
}

/// 窗口建好之后才有的那些：窗口、画布、egui、输入、白板这一块。
pub struct Live {
    pub window: Arc<Window>,
    pub surface: Surface,
    pub egui: Egui,
    pub uin: UiInput,
    pub stage: Stage,
    pub cursor: Option<[f64; 2]>,
    pub shift: bool,
    /// 主修饰键按着：Windows 的 Ctrl，macOS 的 Command（只在 `primary_modifier` 一处定）。
    pub ctrl: bool,
    /// Alt 按着（Ctrl+Alt+N 打开速记）。
    pub alt: bool,
    /// egui 要求的下一次重绘时间（光标闪烁）。
    pub next_repaint: Option<Instant>,
    /// 窗口有没有焦点（没焦点光标不闪，page_typing.rs）。
    pub focused: bool,
    /// 窗口被盖住（Occluded 事件）：和最小化一样不画、不定时醒（取不到下一张图时 16ms 重试会满帧空转重建场景）。
    pub occluded: bool,
    /// 连着几帧没取到下一张图（`retry`）。
    present_fails: u32,
    /// 待合并的窗口尺寸：拖改大小或最大化/还原连发多次 Resized 时，只在真正画那一帧前重建一次交换链。
    pending_size: Option<[u32; 2]>,
    pub start: Instant,
}

impl Live {
    /// 最小化或被盖住：不画、不定时醒。
    fn hidden(&self) -> bool {
        self.occluded || self.window.is_minimized() == Some(true)
    }

    /// 这一帧没取到下一张图（被盖住、交换链过期）时多久后再试：16ms 起每连败一次翻倍，到约 1 秒封顶，
    /// 免得盖住的窗口满帧重建场景空转；画上了就清零、不再试。
    pub fn retry(&mut self, presented: bool) -> Option<std::time::Duration> {
        if presented {
            self.present_fails = 0;
            return None;
        }
        let wait = std::time::Duration::from_millis(16 << self.present_fails.min(6));
        self.present_fails += 1;
        Some(wait)
    }
}

impl ApplicationHandler<Changed> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() {
            return;
        }
        // 起始大小和最小大小是主题数（窄到最小还要排得下：聊天面板自动收起、导航只留图标，见 `[ui.narrow]`）。
        let [(w, h), (mw, mh)] = ["app_window", "app_window_min"].map(|n| {
            let [w, h] = self.theme.ui_style(n, &[]).size;
            (w as f64, h as f64)
        });
        let attrs = Window::default_attributes().with_title(crate::brand::NAME).with_window_icon(crate::brand::window_icon()).with_inner_size(LogicalSize::new(w, h)).with_min_inner_size(LogicalSize::new(mw, mh));
        let window = Arc::new(el.create_window(attrs).expect("建窗口"));
        crate::background::set_ui_wake(window.clone());
        let surface = Surface::new(window.clone(), self.folder.clone(), &mut self.books);
        let [w, h] = surface.size();
        let view = stage::start_view(&self.theme, &self.snap, window.scale_factor(), [w as f64, h as f64]);
        let proxy = self.proxy.clone();
        kb_theme::watch(self.files.watched(), move || {
            let _ = proxy.send_event(Changed::Theme);
        });
        let wake_win = window.clone();
        self.live = Some(Live {
            egui: Egui::new(&window, &self.theme),
            window,
            surface,
            uin: UiInput::default(),
            stage: {
                let mut stage = Stage::new(Board::new(self.space).background().with_sizer(self.sizer.clone()), view).with_wake(move || wake_win.request_redraw());
                // 建第一帧之前就还原上次的镜头：打开不跳。
                if let Some(f) = &self.folder {
                    crate::last_view::restore(f, &mut stage.camera, &mut stage.view, &self.snap);
                }
                stage
            },
            cursor: None,
            shift: false,
            ctrl: false,
            alt: false,
            next_repaint: None,
            focused: true,
            occluded: false,
            present_fails: 0,
            pending_size: None,
            start: Instant::now(),
        });
    }

    fn user_event(&mut self, el: &ActiveEventLoop, event: Changed) {
        let mut redraw = true;
        match event {
            Changed::Theme => self.reload_theme(),
            Changed::ThemeLoaded(loaded) => {
                themes::swap_in(loaded, &mut self.theme);
                if let Some(l) = &self.live {
                    l.egui.look(&self.theme);
                }
                if let Some(q) = &self.quick {
                    q.egui.look(&self.theme);
                    if q.visible {
                        q.window.request_redraw();
                    }
                }
                self.to_all(|| Event::Theme);
                self.theme_busy = false;
                if std::mem::take(&mut self.theme_again) {
                    self.reload_theme();
                }
            }
            Changed::Data if !self.out.busy() => self.take_snap(),
            Changed::Data => redraw = false,
            Changed::Ai => {}
            Changed::Hotkey(HotkeyEvent::Pressed) | Changed::Tray(TrayEvent::QuickMemo) => {
                self.quit_requested = false;
                self.toggle_quick(el);
                redraw = false;
            }
            Changed::Hotkey(HotkeyEvent::Conflict(msg)) => {
                self.nav.notice.say(msg, crate::notice::Tail::Settings);
            }
            Changed::Tray(TrayEvent::ShowMain) => {
                self.quit_requested = false;
                if let Some(l) = &mut self.live {
                    l.occluded = false;
                    l.window.set_visible(true);
                    l.window.set_minimized(false);
                    l.window.focus_window();
                    l.window.request_redraw();
                }
                redraw = false;
            }
            Changed::Tray(TrayEvent::Quit) => {
                self.quit_requested = true;
                return;
            }
            // 界面的请求回来了：换快照（等着的 Data 也在这里一起换），再告诉各页这张票发布的版本（乐观覆盖凭它撤，overlay.rs）。
            // 没有票号的（后台整理推来的会话列表、导入导出进度、命令线程自己排的登录检查）不换快照，数据变了 Changed::Data 会来。
            Changed::Applied(a) => {
                if let Some(t) = a.ticket {
                    self.out.answered(t);
                    self.take_snap();
                    self.to_all(|| Event::Applied(t, a.rev));
                }
                let r = a.reply;
                if let Reply::Look(s) | Reply::Opened { settings: s, .. } = &r {
                    self.close_tray = s.look.close_tray;
                    if let Some(hk) = &mut self.hotkey {
                        hk.rebind(&s.look.quick_hotkey);
                    }
                }
                if let Some(q) = &mut self.quick
                    && let Some(t) = a.ticket
                    && let Some(req) = q.finish_paste(t, match &r {
                        Reply::QuickPasted(files) => Some(files.as_slice()),
                        _ => None,
                    })
                {
                    self.out.send(req);
                }
                if let Reply::QuickRetry { message, text, files, target } = r {
                    self.quit_requested = false;
                    self.nav.notice.show(message, false);
                    if let Some(q) = self.quick.as_mut() {
                        q.recover(text, files, target.as_deref(), &self.snap, &self.cmd.space.default_board);
                    }
                    return;
                }
                if let Reply::QuickPasted(_) = r {
                    return;
                }
                // 设置页改了字体或桌面：命令线程写完设置发回新的一份，这里换主题层、重新合并（themes.rs 是唯一生成这层的地方）。
                if let Reply::Look(s) | Reply::Opened { settings: s, .. } = &r
                    && self.files.set_look(&s.look)
                {
                    self.reload_theme();
                }
                self.reply(r);
            }
        }
        if let (true, Some(l)) = (redraw, &self.live)
            && !l.hidden()
        {
            l.window.request_redraw();
        }
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, window_id: WindowId, event: WindowEvent) {
        if let Some(q) = self.quick.as_mut()
            && q.id() == window_id
        {
            q.on_event(event, &self.theme, &self.snap, &self.cmd.space.default_board, &mut self.out);
            return;
        }
        let Some(l) = self.live.as_mut() else { return };
        // RedrawRequested 必须早于 egui_winit 处理：egui_winit 对 RedrawRequested 固定返回 repaint = true，
        // 若喂给 egui 并落入下方 `redraw || egui_resp.repaint`，会每画一帧立刻请求下一帧，静止时吃满 CPU/GPU。
        if matches!(event, WindowEvent::RedrawRequested) {
            if l.hidden() {
                l.next_repaint = None;
            } else {
                self.redraw();
            }
            return;
        }
        // 最小化时尺寸是 0：视口、surface 都不动（白板按 0 大小裁剪会清掉展开和层级，还原时整片重算、动画重放）。
        if matches!(event, WindowEvent::Resized(s) if s.width == 0 || s.height == 0) {
            return;
        }
        if matches!(event, WindowEvent::CloseRequested) {
            if self.close_tray && self.sys_tray.is_some() && self.close_at.is_none() && !crate::library::pending() {
                self.hide_to_tray();
            } else {
                self.quit_requested = true;
            }
            return;
        }
        if let WindowEvent::Occluded(o) = event {
            l.occluded = o;
        }
        let egui_resp = l.egui.on_event(&l.window, &event);
        let consumed = egui_resp.consumed;
        let typing = l.egui.ctx().egui_wants_keyboard_input() || self.pages[self.page].wants_text_input();
        l.uin.on_event(&event, l.stage.view.dpr as f32, typing, l.shift);
        let suppress_repaint = matches!(event, WindowEvent::Occluded(true) | WindowEvent::Destroyed);
        let redraw = match event {
            WindowEvent::Focused(false) => {
                l.focused = false;
                l.shift = false;
                l.ctrl = false;
                l.alt = false;
                l.uin.blur();
                self.to_page(Event::Window(&WindowEvent::Focused(false), consumed));
                true
            }
            WindowEvent::Resized(s) => {
                // 合并连发的 Resized：尺寸先记下，真正画这一帧时再配一次交换链，避免拖动边框或最大化还原时连着堵 GPU 队列。
                l.pending_size = Some([s.width, s.height]);
                l.stage.view.size = [s.width as f64, s.height as f64];
                true
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                l.stage.view.dpr = scale_factor;
                true
            }
            WindowEvent::ModifiersChanged(m) => {
                l.shift = m.state().shift_key();
                l.ctrl = primary_modifier(m.state());
                l.alt = m.state().alt_key();
                true
            }
            WindowEvent::CursorLeft { .. } => {
                l.cursor = None;
                true
            }
            e => {
                if let WindowEvent::Focused(true) = e {
                    l.focused = true;
                }
                self.to_page(Event::Window(&e, consumed))
            }
        };
        if !suppress_repaint
            && let (true, Some(l)) = (redraw || egui_resp.repaint, &self.live)
            && !l.hidden()
        {
            l.window.request_redraw();
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        // 退出或换库前先收速记。读剪贴板和存卡是两次请求，中间不能停事件循环。
        if self.quit_requested || self.close_at.is_some_and(|t| Instant::now() >= t) || crate::library::pending() {
            self.close_at = None;
            if let Some(q) = &mut self.quick {
                q.save_for_exit(&self.theme, &self.snap, &self.cmd.space.default_board, &mut self.out, self.quit_requested);
            }
            // 保存失败时会重新打开原草稿。等用户处理，不能自动重试到死循环。
            self.quit_requested = !self.quick.as_ref().is_some_and(|q| q.visible);
            if self.quit_requested && !self.out.quick_busy() {
                return el.exit();
            }
        }
        // 最小化时不跑闪烁定时器，否则 RedrawRequested 被挡掉、next_repaint 永远不清，事件循环会空转吃满 CPU。
        let minimized = self.live.as_ref().is_some_and(|l| l.hidden());
        let blink = if minimized { None } else { self.live.as_ref().and_then(|l| l.next_repaint) };
        if let (Some(t), Some(l)) = (blink, &self.live)
            && Instant::now() >= t
        {
            l.window.request_redraw();
        }
        let q_blink = self.quick.as_ref().filter(|q| q.visible).and_then(|q| q.next_repaint);
        if let (Some(t), Some(q)) = (q_blink, &self.quick)
            && Instant::now() >= t
        {
            q.window.request_redraw();
        }
        match [self.close_at, blink, q_blink].into_iter().flatten().min() {
            Some(t) => el.set_control_flow(ControlFlow::WaitUntil(t)),
            None => el.set_control_flow(ControlFlow::Wait),
        }
    }
}

impl App {
    fn toggle_quick(&mut self, el: &ActiveEventLoop) {
        if self.quick.is_none() {
            self.quick = Some(QuickWindow::create(el, &self.theme, self.folder.clone()));
        }
        if let Some(q) = &mut self.quick {
            q.toggle(&self.theme, &self.snap, &self.cmd.space.default_board, &mut self.out);
        }
    }

    fn save_last_view(&self) {
        if let (Some(f), Some(l)) = (&self.folder, &self.live) {
            let v = &l.stage.view;
            let area = crate::layers::board_area(&self.theme, app_chat_side(&self.chat, &self.theme, v), [v.size[0] as f32, v.size[1] as f32], v.dpr as f32);
            let board = crate::crumbs::located(l.stage.board.index(), &self.snap, area, None, self.theme.map.here).last().copied();
            crate::last_view::save(f, &l.stage.camera, v, board);
        }
    }

    /// 关窗退到托盘驻留：立刻刷盘未存编辑并记下视野，随后隐藏主窗口并停掉闪烁定时器（CPU/GPU 零空转）。
    fn hide_to_tray(&mut self) {
        let mut cx = Cx {
            snap: &self.snap,
            theme: &self.theme,
            space: self.space,
            cmd: &self.cmd,
            out: &mut self.out,
            chat: &mut self.chat,
            live: self.live.as_mut(),
            nav: &mut self.nav,
            open: None,
        };
        self.pages[self.page].leave(&mut cx);
        self.save_last_view();
        if let Some(l) = &mut self.live {
            l.window.set_visible(false);
            l.occluded = true;
            l.next_repaint = None;
        }
    }

    /// 借出页面要的共用部分，交给当前页面一个事件；返回页面要不要再画一帧。
    /// 起一次后台加载；已经有一次在跑就记一笔，它回来后再加载一次（保证最后换上的是最新的文件和设置）。
    fn reload_theme(&mut self) {
        if std::mem::replace(&mut self.theme_busy, true) {
            self.theme_again = true;
            return;
        }
        let proxy = self.proxy.clone();
        self.files.reload_in_background(move |loaded| _ = proxy.send_event(Changed::ThemeLoaded(loaded)));
    }

    fn to_page(&mut self, e: Event) -> bool {
        self.to_page_at(self.page, e)
    }

    /// 交给第 i 页一个事件（不一定是当前页：回复、换主题都要送到管它的那一页）。
    fn to_page_at(&mut self, i: usize, e: Event) -> bool {
        let mut cx = Cx { snap: &self.snap, theme: &self.theme, space: self.space, cmd: &self.cmd, out: &mut self.out, chat: &mut self.chat, live: self.live.as_mut(), nav: &mut self.nav, open: None };
        let redraw = self.pages[i].event(&mut cx, e);
        let open = cx.open;
        self.route(open);
        redraw
    }

    /// 每一页都收到的事件（主题、快照变了）：没开着的页面回来时不能还拿着旧的算结果（"我"页的区域颜色）。
    fn to_all(&mut self, e: impl Fn() -> Event<'static>) {
        for i in 0..self.pages.len() {
            self.to_page_at(i, e());
        }
    }

    /// 命令线程的回复：失败的一句话进全局状态条，聊天的那部分收进聊天面板（不管开着哪一页），其余交给管它的那一页（`page::owner`）。
    fn reply(&mut self, r: Reply) {
        match &r {
            Reply::Undoable(msg) => return self.nav.notice.show(msg.as_str(), true),
            Reply::Failed(msg) | Reply::Said(msg) => return self.nav.notice.show(msg.as_str(), false),
            Reply::Restored(dir) => {
                if let Err(msg) = crate::library::switch(dir) {
                    self.nav.notice.show(msg, false);
                }
                return;
            }
            Reply::NoModel(missing) => return self.nav.notice.say(missing.as_str(), crate::notice::Tail::Settings),
            // 编辑页的一次写回没写进去：字还留着、停手后重写（page_typing.rs `rewrote`），这里只说一句。
            Reply::Rewrote { ok: false, .. } => self.nav.notice.show("没存上，稍后重试", false),
            // 选的 AI 连接用不了（没密钥、没装、没登录）：缺的是什么变了才说一句（这时聊天和整理都不用别的连接），带"去设置"。
            // 启动后几秒的"正在检查"不说：发话时才会碰到它。
            Reply::Ai(ai) | Reply::Opened { ai, .. } => {
                let problem = ai.conns.problem().filter(|p| *p != kb_ai::Status::Checking);
                if problem.is_some() && problem != self.chat.ai.conns.problem() {
                    self.nav.notice.say(problem.map(|p| p.to_string()).unwrap_or_default(), crate::notice::Tail::Settings);
                }
            }
            _ => {}
        }
        if let Some(r) = self.chat.reply(r) {
            self.to_page_at(page::owner(&r), Event::Reply(r));
        }
    }

    /// 换上知识库最新的快照：解不开的图下次再试；页面按新快照重算它的临时结果。
    fn take_snap(&mut self) {
        self.snap = self.feed.load_full();
        if let Some(l) = &mut self.live {
            l.surface.retry_images();
        }
        if let Some(q) = &mut self.quick {
            q.surface.retry_images();
            if q.visible {
                q.window.request_redraw();
            }
        }
        self.to_all(|| Event::Snap);
    }

    fn redraw(&mut self) {
        let page = &mut self.pages[self.page];
        let Some(l) = self.live.as_mut() else { return };
        if let Some([w, h]) = l.pending_size.take() {
            l.surface.resize(w, h);
        }
        // 换上后台做好的白板缓存（旧的送回后台释放）。
        if page.wants_board() {
            l.stage.take_built();
        }
        self.chat.pump(&mut self.out, self.space);
        let mut cx = Cx { snap: &self.snap, theme: &self.theme, space: self.space, cmd: &self.cmd, out: &mut self.out, chat: &mut self.chat, live: Some(l), nav: &mut self.nav, open: None };
        page.frame(&mut cx);
        let open = cx.open.or(self.chat.take_settings().then_some(Opens::Settings));
        self.chat.report_view(&self.out);
        self.route(open);
    }

    /// 页面报上来的"打开什么"：导航亮它那一行（唯一写亮哪一行的地方）；另一个页面由外壳切，页面里的东西交给当前页面，
    /// 当前页面没有它就换到白板页面交给它。
    fn route(&mut self, open: Option<Opens>) {
        let Some(what) = open else { return };
        // 热键、托盘、导航「＋」共用独立速记。请求经事件循环交给窗口线程。
        if matches!(what, Opens::Memo) {
            if self.proxy.send_event(Changed::Tray(TrayEvent::QuickMemo)).is_err() {
                self.nav.notice.show("暂时无法打开速记", false);
            }
            return;
        }
        self.nav.mark(what);
        match what {
            Opens::Page(i) => {
                self.leave_for(i);
                self.pages[i].open(what, &self.theme, &self.snap);
            }
            _ if self.pages[self.page].open(what, &self.theme, &self.snap) => {}
            _ => {
                self.leave_for(BOARD);
                self.pages[BOARD].open(what, &self.theme, &self.snap);
            }
        }
        if let Some(l) = &self.live {
            l.window.request_redraw();
        }
    }

    /// 换到第 i 页：真换页时先让离开的那页交出没发的写入（`Page::leave`）。
    fn leave_for(&mut self, i: usize) {
        if i != self.page {
            let mut cx = Cx { snap: &self.snap, theme: &self.theme, space: self.space, cmd: &self.cmd, out: &mut self.out, chat: &mut self.chat, live: self.live.as_mut(), nav: &mut self.nav, open: None };
            self.pages[self.page].leave(&mut cx);
        }
        self.page = i;
    }
}

/// 快捷键的"主修饰键"：macOS 上是 Command，别处是 Ctrl。全软件只在这里分平台。
fn primary_modifier(m: winit::keyboard::ModifiersState) -> bool {
    if cfg!(target_os = "macos") { m.super_key() } else { m.control_key() }
}

fn app_chat_side(chat: &ChatPane, theme: &Theme, v: &kb_scene::Viewport) -> Option<f32> {
    chat.side(theme, v.size[0] as f32 / v.dpr as f32)
}

/// 白板认得库里图片的宽高比（卡按图的比例长高）；没有知识库就不认。
pub(crate) fn with_aspect(board: Board, folder: Option<std::path::PathBuf>) -> Board {
    match folder {
        Some(f) => board.with_sizer(Arc::new(kb_scene::ruler::Sizer::new(Some(crate::image_aspect::reader(f))))),
        None => board,
    }
}
