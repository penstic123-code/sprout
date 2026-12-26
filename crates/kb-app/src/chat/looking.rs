//! 把"用户正在看什么"告诉命令线程：外部工具（`board_summary`、`kb here`）问的时候主人答得出。只在变了时说一次。

use kb_bridge::View;

use super::ChatPane;
use crate::{ops::Request, page::Outbox};

impl ChatPane {
    /// 页面画完这一帧后调：这一帧在白板页上就报眼前的白板和选中，不在就记着刚才那块、不带选中。
    pub fn report_view(&mut self, out: &Outbox) {
        let view = match self.board {
            Some(b) => View { here: b.here, selected: self.selection.clone(), on_board: true, centre: b.centre },
            // 不在白板页：眼前那块沿用，视野中心不再算数（AI 放卡按那张地图记着的镜头）。
            None => View { here: self.viewed.here, selected: Vec::new(), on_board: false, centre: None },
        };
        if view != self.viewed {
            out.tell(Request::Viewing(view.clone()));
            self.viewed = view;
        }
    }
}
