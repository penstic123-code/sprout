//! 白板的乐观覆盖：一次写入发出去、白板还没画上它之前，先按写完的样子画（拖完的卡留在落点、改完的尺寸、弯好的线）。
//! 每条覆盖挂在发它的那张票上（page.rs `Outbox::send`）。命令线程回来时带回这次写入发布的快照版本（ops/request.rs `Applied`），
//! 白板画上的版本追上它，这条就撤；没写成（版本是 None）当场撤，卡回原处。票没回来之前不换快照（window.rs），所以不会先画上新位置再叠一次偏移。
//! 手势只管发请求、按票号推一条覆盖；这一帧的 `Ui` 只在 `fill` 一处从这里取。

use std::collections::HashSet;

use kb_domain::Id;
use kb_scene::{Ui, Viewport, edge_hit::EdgeKey};

use crate::ops::Ticket;

/// 写完的样子。
pub enum Patch {
    /// 这些实例挪了这么多（当前空间的世界单位）。
    Move(HashSet<Id>, [f64; 2]),
    /// 这张卡改成这么大（它自己的局部单位）；中心的挪动另推一条 Move。
    Size(Id, [f64; 2]),
    /// 这条线弯过这一点（曲线中点，当前空间的世界单位；画时按此刻的镜头换到屏幕）。
    Bend(EdgeKey, [f64; 2]),
    /// 这张卡改完字：只占着位子，白板画上之前收起编辑的卡还按输入框的字画（`holds`，board_scene.rs）。
    Hold(Id),
}

struct Entry {
    ticket: Ticket,
    /// 这次写入发布的版本；票还没回来是 None。
    rev: Option<u64>,
    patch: Patch,
}

#[derive(Default)]
pub struct Overlay {
    list: Vec<Entry>,
}

impl Overlay {
    /// 发出去的请求写完会是这个样子。ticket 是 None（没有知识库可写，什么也没发）就不记。
    pub fn push(&mut self, ticket: Option<Ticket>, patch: Patch) {
        if let Some(ticket) = ticket {
            self.list.push(Entry { ticket, rev: None, patch });
        }
    }

    /// 这张票回来了：记下它发布的版本；没写成就当场撤掉它的覆盖。
    pub fn applied(&mut self, ticket: Ticket, rev: Option<u64>) {
        match rev {
            None => self.list.retain(|e| e.ticket != ticket),
            Some(r) => self.list.iter_mut().filter(|e| e.ticket == ticket).for_each(|e| e.rev = Some(r)),
        }
    }

    /// 每帧画之前：白板画上的版本（drawn）追上了的覆盖撤掉。
    pub fn tick(&mut self, drawn: Option<u64>) {
        self.list.retain(|e| e.rev.is_none_or(|r| drawn < Some(r)));
    }

    /// 填进这一帧的 `Ui`：手上正进行的手势已经填了的格子不动，其余按最新的一条。
    pub fn fill<'a>(&'a self, ui: &mut Ui<'a>, view: &Viewport) {
        for e in self.list.iter().rev() {
            match &e.patch {
                Patch::Move(ids, d) => _ = ui.drag.get_or_insert((ids, *d)),
                Patch::Size(id, z) => _ = ui.size.get_or_insert((*id, *z)),
                Patch::Bend(key, p) => _ = ui.bend.get_or_insert((key, view.to_screen(*p).map(|v| v as f32))),
                Patch::Hold(_) => {}
            }
        }
    }

    /// 这张卡改的字还没画上白板。
    pub fn holds(&self, id: Id) -> bool {
        self.list.iter().any(|e| matches!(e.patch, Patch::Hold(h) if h == id))
    }
}
