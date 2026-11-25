//! 页面接口：窗口外壳（window.rs）把事件和每一帧交给当前页面；`pages` 是那张页面表。白板是唯一的页面（board_page.rs）。
//! 页面拿到的共用部分（快照、主题、发给命令线程的口子、窗口那一份）由外壳持有，每次调用借给页面（`Cx`）。

use std::{path::Path, sync::Arc};

use kb_domain::Snapshot;
use kb_scene::space::Config;
use kb_theme::Theme;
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
}

pub trait Page {
    /// 处理一个事件；返回要不要再画一帧。
    fn event(&mut self, cx: &mut Cx, e: Event) -> bool;
    /// 画一帧（窗口一定在）。
    fn frame(&mut self, cx: &mut Cx);
    /// 底下要不要白板：要的页面，外壳每帧先给白板换上后台做好的缓存。
    fn wants_board(&self) -> bool;
}

/// 页面表：打开时建好，第一个是打开时的页面。folder：知识库文件夹（假数据时没有）；notice：打开时的一句状态。
pub fn pages(folder: Option<&Path>, notice: Option<String>) -> Vec<Box<dyn Page>> {
    vec![Box::new(BoardPage::new(folder, notice))]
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
