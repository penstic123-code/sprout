//! 页面接口：窗口外壳（window.rs）把事件和每一帧交给当前页面；`rows` 是那张页面表：顶部导航的入口只从这张表来，
//! 每行 = 名字、图标、打开什么（`Row`）。导航由外壳持有（`Nav`），画在每个页面的那一个 Ui 里（layers.rs `run`），
//! 点击由页面从事件里取出（`Nav::clicked`）放进 `Cx::open`，外壳路由：`Opens::Page` 切页面，其余交给当前页面的 `Page::open`。
//! 导航亮哪一行只有一个写者：外壳 `route` 按要去的地方 `Nav::mark`；页面要去哪只写 `Cx::open`，不碰亮的那一行。
//! 页面只说自己能打开什么，不画导航、不管别的页面。现在的页面是白板（board_page.rs）；
//! 闪卡（recall_page/）、日程（plan_page/）、收集盒（inbox_page/）、阅读（read_page/）、设置（settings_page/）盖在白板页面里（表在 overlays.rs），
//! 它们和白板共用白板露出来的那块地方（阅读页的一半还要露出活的白板）；
//! 聊天面板已归外壳（chatroute），以后可改成 `Opens::Page`。搜索、设置打开白板页面里已有的搜索框、设置面板；所有页面的 ＋ 和 Ctrl+Alt+N 打开独立速记窗。
//! 多页自建页面已归档（git 标签 `archive/user-pages`），导航只有主页和日程。
//! 页面拿到的共用部分（快照、主题、发给命令线程的口子、窗口那一份）由外壳持有，每次调用借给页面（`Cx`）。

use std::sync::Arc;

use kb_domain::{Id, Snapshot};
use kb_scene::space::Config;
use kb_theme::Theme;
use kb_ui::Icon;
use winit::event::WindowEvent;

use crate::{
    board_page::BoardPage,
    chat::ChatPane,
    measure::Measure,
    notice::Notice,
    read_page::ReadPage,
    ops::{Ops, Reply, Request, Ticket},
    window::Live,
};

/// 交给页面的事件。
pub enum Event<'e> {
    /// 窗口事件；第二项：egui 已经用掉了它。
    Window(&'e WindowEvent, bool),
    /// 命令线程做完了一个请求（快照已经换好）。
    Reply(Reply),
    /// 界面发的这一张票回来了：它发布的快照版本（没写成是 None）。乐观覆盖凭它撤（overlay.rs）。
    Applied(Ticket, Option<u64>),
    /// 主题文件重新读过了。
    Theme,
    /// 换上了知识库最新的快照。
    Snap,
}

/// 页面每次被调用时借到的共用部分。live：窗口建好之前是 None（命令线程的回复可能先到）。
pub struct Cx<'a> {
    pub snap: &'a Arc<Snapshot>,
    pub theme: &'a Theme,
    /// 白板的 `[space]` 设置。
    pub space: Config,
    /// 命令层的设置（打开时读的那一份）：视图后台出数要存好的查询和字段名（views.rs）。
    pub cmd: &'a Arc<kb_command::Settings>,
    pub out: &'a mut Outbox,
    /// 聊天面板的状态（外壳持有，每个页面画的是同一份）；命令线程的聊天回复外壳已经收进它。
    pub chat: &'a mut ChatPane,
    pub live: Option<&'a mut Live>,
    /// 导航（页面表 + 当前项）；页面把它交给 `layers::run`。
    pub nav: &'a mut Nav,
    /// 页面要打开的东西（导航点了一行）；外壳在这一帧之后路由。
    pub open: Option<Opens>,
}

pub trait Page {
    /// 处理一个事件；返回要不要再画一帧。
    fn event(&mut self, cx: &mut Cx, e: Event) -> bool;
    /// 画一帧（窗口一定在）。
    fn frame(&mut self, cx: &mut Cx);
    /// 底下要不要白板：要的页面，外壳每帧先给白板换上后台做好的缓存。
    fn wants_board(&self) -> bool;
    /// 打开自己里面的东西。`Opens::Page` 由外壳切页面，切到之后也告诉那个页面（回到它自己的首屏，比如白板页面收起闪卡页）。
    /// 返回 false = 这页没有它，外壳换回开机页再交给那一页（搜索、设置、＋现在都住在白板页面里，个人页上点它们就回白板做）。
    fn open(&mut self, what: Opens, theme: &Theme, snap: &Snapshot) -> bool;
    /// 外壳要切到别的页面了：这一页还没发出去的写入（白板卡里正编辑的字）现在发，不然离开的页面不再画帧、自动保存停摆。
    fn leave(&mut self, _cx: &mut Cx) {}
    /// 关窗口前收尾：还没发出去的写入（编辑页没写回的字）交出来，外壳发给命令线程、等它做完再退出。
    fn quit(&mut self, theme: &Theme, snap: &Snapshot) -> Vec<Request>;
    /// 当前页面是否有自绘文字编辑器接管键盘（避免 Space / Enter / Tab 漏进 kb-ui 误触已聚焦按钮）。
    fn wants_text_input(&self) -> bool {
        false
    }
}

/// 导航的一行点了之后打开什么（也是页面要去哪里的那句话）。
#[derive(Clone, Copy, PartialEq)]
pub enum Opens {
    /// `pages` 返回的页面列表里的第几个。
    Page(usize),
    /// 白板页面里的搜索框：抓住键盘（Ctrl+F 做的事）。
    Search,
    /// 设置页：盖在白板露出来的那块上（同闪卡页），聊天面板留着。
    Settings,
    /// 右上 ＋、Ctrl+Alt+N：打开独立速记窗，不跳页。
    Memo,
    /// 闪卡首页：盖在白板露出来的那块上（同编辑页），聊天面板留着。
    Cards,
    /// 收集盒页：同闪卡页盖在白板露出来的那块上，几页（闪卡、设置、收集盒、日程、阅读、目录）同时只开一个。
    Inbox,
    /// 日程页（系统页 `plan`，plan_page/）：盖在白板露出来的那块上。
    Plan,
    /// 直接开始复习这个卡包（None = 未分类）：导航亮“闪卡”。
    Study(Option<Id>),
    /// 聊天里点的白板上的一张卡（预览标题）：回白板、镜头跳到它。
    Jump(Id),
    /// 目录视图里点的"在白板上看"：回白板、镜头跳到这个具体实例。
    JumpInst(Id),
    /// 聊天里点的嵌入白板（一块区域）：回白板、镜头对准它。
    Focus(Id),
    /// 书架（read_page/）：同收集盒盖在白板露出来的那块上；打开一本书是沉浸的阅读页。
    Read,
    /// 白板页右上的"目录"档（board_list/）：停在这块白板（区域 id 或框实例；None = 主白板）。导航还亮"白板"。
    List(Option<Id>),
    /// 直接打开这本书的阅读页（收集盒里点了读书白板）：导航亮"阅读"。
    Book(Id),
    /// 打开一块 AI 演示板（框实例）：它不在主白板上，镜头经路径直接进去（design/ai-demo.md）。
    Demo(Id),
}

impl Opens {
    /// 去一个地方（页面，或盖在白板上的闪卡页、设置页、收集盒页）：导航上亮这一行。搜索、＋只是动作，不换亮的那一行。
    pub fn is_place(self) -> bool {
        !matches!(self, Opens::Search | Opens::Memo)
    }
}

/// 页面表的一行。icon 为 None 时写名字（"我"）；corner：右上角的圆钮，不进胶囊。
pub struct Row {
    pub name: &'static str,
    pub icon: Option<Icon>,
    pub opens: Opens,
    pub corner: bool,
}

/// 导航：页面表的行、亮着的那一行（打开页面的行才会亮）、量名字宽的那一份。
pub struct Nav {
    pub rows: Vec<Row>,
    pub current: usize,
    pub measure: Measure,
    /// 全局状态条（notice.rs）：和导航一样由外壳持有、画在每页的那个 Ui 里；页面从 `Cx::nav` 取。
    pub notice: Notice,
    pub zones: crate::cross_drop::Zones,
    pub peeking: bool,
    /// 导航每帧交给 kb-ui 的那串项：留着复用，不每帧分配。
    pub items: Vec<kb_ui::NavItem<'static>>,
    /// 上一帧画出来的导航每一项屏幕矩形（下标对应 `rows` / `items`；沉浸隐藏时清空）。
    pub rects: Vec<kb_scene::draw::Rect>,
}

/// 收集盒的名字：导航那一行、收集盒新纸的路径共用。
pub const INBOX: &str = "收集盒";

/// 右上"＋"在主页和收集盒页的名字：点了就地开一张小浮窗写一笔（落进收集盒），不跳页；别的页（白板……）还是"新建"。
pub const MEMO: &str = "速记";

/// 打开程序时亮的那一行（也就打开它的东西）：主人定直接回到上次离开的白板（restyle-v3.md 第 5 节；镜头由 last_view.rs 还原），主页从导航进。
pub const START: &str = "白板";

impl Nav {
    pub fn new() -> Self {
        let rows = rows();
        let current = rows.iter().position(|r| r.name == START).expect("START 是页面表里的一行");
        Nav { rows, current, measure: Measure::default(), notice: Notice::default(), zones: Default::default(), peeking: false, items: Vec::new(), rects: Vec::new() }
    }

    /// 打开程序时打开什么（START 那一行）：外壳从第 0 个页面起，照常路由它（`App::route`）。
    pub fn start(&self) -> Opens {
        self.rows[self.current].opens
    }

    /// 去 what 那里：亮它那一行（白板上的卡、区域亮"白板"，一本书亮"阅读"）。搜索、＋只是动作，不换亮的那一行。
    /// 只有外壳 `route` 调它（截图取景也用：整窗截图拍的是白板，导航要亮"白板"）。
    pub fn mark(&mut self, what: Opens) {
        let row = match what {
            Opens::Jump(_) | Opens::JumpInst(_) | Opens::Focus(_) | Opens::Demo(_) | Opens::List(_) => Opens::Page(BOARD),
            Opens::Book(_) => Opens::Read,
            Opens::Study(_) => Opens::Cards,
            w if w.is_place() => w,
            _ => return,
        };
        self.current = self.rows.iter().position(|r| r.opens == row).expect("每个去处在页面表里有一行");
    }

    /// 这一帧事件里点了页面表的哪一行，打开什么。
    pub fn clicked(&self, events: &[kb_ui::Event]) -> Option<Opens> {
        events.iter().find_map(|e| match *e {
            kb_ui::Event::Picked(id, i) if id == crate::layers::nav_id() => Some(self.rows[i].opens),
            _ => None,
        })
    }

    /// 导航上 `what` 那一项上一帧画出来的屏幕矩形（沉浸隐藏或不在表里为 None）。
    pub fn rect_of(&self, what: Opens) -> Option<kb_scene::draw::Rect> {
        let i = self.rows.iter().position(|r| r.opens == what)?;
        self.rects.get(i).copied().filter(|r| r[2] > r[0])
    }
}

/// 页面表：胶囊里五项从左到右，再是右上三枚；导航的入口只从这里来。
pub fn rows() -> Vec<Row> {
    let row = |name, icon, opens, corner| Row { name, icon, opens, corner };
    vec![
        row("白板", Some(Icon::Board), Opens::Page(BOARD), false),
        row("日程", Some(Icon::Plan), Opens::Plan, false),
        row("闪卡", Some(Icon::Cards), Opens::Cards, false),
        row("阅读", Some(Icon::Book), Opens::Read, false),
        row(INBOX, Some(Icon::Inbox), Opens::Inbox, false),
        row("搜索", Some(Icon::Search), Opens::Search, true),
        row(MEMO, Some(Icon::Plus), Opens::Memo, true),
        row("设置", Some(Icon::Settings), Opens::Settings, true),
    ]
}

/// 白板页面在页面列表里的下标：盖层页、搜索、＋都住在它里面。
pub const BOARD: usize = 0;

/// 命令线程的回复都送到白板页面（设置、闪卡、收集盒等盖层页都住在白板页面里）。
pub fn owner(_r: &Reply) -> usize {
    BOARD
}

/// 页面列表（`Opens::Page(i)` 指的就是它）：打开时建好。
/// read：阅读页（要文档线程的口子，外壳从 `Books::reading` 拿了交进来）。
pub fn pages(read: ReadPage) -> Vec<Box<dyn Page>> {
    vec![Box::new(BoardPage::new(read))]
}

/// 发给命令线程的口子；假数据（没有知识库）时 ops 是 None，什么也不发。
/// 要回音的请求按发出顺序编票号；命令线程按同一顺序做完回来，所以只记最后发出的和最后回来的两张就知道还有没有在路上的。
pub struct Outbox {
    pub ops: Option<Ops>,
    sent: Ticket,
    answered: Ticket,
    quick: Ticket,
}

impl Outbox {
    pub fn new(ops: Option<Ops>) -> Self {
        Self { ops, sent: 0, answered: 0, quick: 0 }
    }

    /// 发出一个要回音的请求，返回它的票号；没有知识库可写时什么也没发，是 None。
    pub fn send(&mut self, req: Request) -> Option<Ticket> {
        let ops = self.ops.as_ref()?;
        self.sent += 1;
        if matches!(req, Request::QuickPaste | Request::QuickSave { .. }) {
            self.quick = self.sent;
        }
        ops.send(Some(self.sent), req);
        Some(self.sent)
    }

    /// 只告诉命令线程一声、没有回复的话：不带票号（不然会白白推迟换快照）。
    pub fn tell(&self, req: Request) {
        if let Some(ops) = &self.ops {
            ops.send(None, req);
        }
    }

    /// 命令线程回了这张票。
    pub fn answered(&mut self, ticket: Ticket) {
        self.answered = ticket;
    }

    /// 还有发出去没回来的请求。这期间不换快照（window.rs）：白板若先画上写完的样子，那次写入的覆盖还没拿到版本、撤不掉，偏移会叠上去。
    pub fn busy(&self) -> bool {
        self.answered < self.sent
    }

    /// 速记粘贴的回复还可能触发一次保存。事件循环需留到最后一次保存的回执。
    pub fn quick_busy(&self) -> bool {
        self.answered < self.quick
    }
}
