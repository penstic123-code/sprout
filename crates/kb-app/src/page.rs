//! 页面接口：窗口外壳（window.rs）把事件和每一帧交给当前页面；`pages` 是那张页面表：侧边导航栏的入口只从这张表来，
//! 每行 = 名字、图标、打开什么（`Row`）。现在的页面只有白板（board_page.rs）；会话、搜索、设置三行先打开白板页面里已有的东西，
//! 等各自的页面做出来再改成 `Opens::Page`；收集盒、阅读、回忆、用户自建页面做出来时加行，不改导航栏。
//! 页面拿到的共用部分（快照、主题、发给命令线程的口子、窗口那一份）由外壳持有，每次调用借给页面（`Cx`）。

use std::sync::Arc;

use kb_domain::Snapshot;
use kb_scene::space::Config;
use kb_theme::Theme;
use kb_ui::Icon;
use winit::event::WindowEvent;

use crate::{
    board_page::BoardPage,
    ops::{Ops, Reply, Request},
    window::Live,
};

/// 交给页面的事件。
pub enum Event<'e> {
    /// 窗口事件；第二项：egui 已经用掉了它。
    Window(&'e WindowEvent, bool),
    /// 命令线程做完了一个请求（快照已经换好）。
    Reply(Reply),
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
    pub out: &'a mut Outbox,
    pub live: Option<&'a mut Live>,
    /// 页面表（导航栏画它）和当前页面在 `pages` 里的下标。
    pub rows: &'a [Row],
    pub page: usize,
    /// 页面要求切到的页面（外壳在这一帧之后切换）。
    pub go: Option<usize>,
}

pub trait Page {
    /// 处理一个事件；返回要不要再画一帧。
    fn event(&mut self, cx: &mut Cx, e: Event) -> bool;
    /// 画一帧（窗口一定在）。
    fn frame(&mut self, cx: &mut Cx);
    /// 底下要不要白板：要的页面，外壳每帧先给白板换上后台做好的缓存。
    fn wants_board(&self) -> bool;
}

/// 导航栏的一行点了之后打开什么。
#[derive(Clone, Copy)]
pub enum Opens {
    /// `pages` 返回的页面列表里的第几个。
    Page(usize),
    /// 白板页面里的聊天栏：展开。
    Chat,
    /// 白板页面里的搜索框：抓住键盘（Ctrl+F 做的事）。
    Search,
    /// 聊天栏里的设置面板：展开聊天栏并打开它。
    Settings,
}

/// 页面表的一行。bottom：钉在导航栏底部。
pub struct Row {
    pub name: &'static str,
    pub icon: Icon,
    pub opens: Opens,
    pub bottom: bool,
}

/// 页面表：导航栏的行，从上到下；导航栏的入口只从这里来。
pub fn rows() -> Vec<Row> {
    vec![
        Row { name: "白板", icon: Icon::Board, opens: Opens::Page(0), bottom: false },
        Row { name: "会话", icon: Icon::Chat, opens: Opens::Chat, bottom: false },
        Row { name: "搜索", icon: Icon::Search, opens: Opens::Search, bottom: false },
        Row { name: "设置", icon: Icon::Settings, opens: Opens::Settings, bottom: true },
    ]
}

/// 页面列表（`Opens::Page(i)` 指的就是它）：打开时建好，第一个是打开时的页面。notice：打开时的一句状态。
pub fn pages(notice: Option<String>) -> Vec<Box<dyn Page>> {
    vec![Box::new(BoardPage::new(notice))]
}

/// 发给命令线程的口子；假数据（没有知识库）时 ops 是 None，什么也不发。
pub struct Outbox {
    pub ops: Option<Ops>,
    /// 发出还没做完的请求数。不为零时不换快照（等 Applied 一起换），免得预览偏移和新位置叠加一帧。
    pub pending: usize,
}

impl Outbox {
    /// 返回发出去没有。
    pub fn send(&mut self, req: Request) -> bool {
        let Some(ops) = &self.ops else { return false };
        ops.send(req);
        self.pending += 1;
        true
    }
}
