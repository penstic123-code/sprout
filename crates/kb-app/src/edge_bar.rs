//! 建议关系线上的悬停按钮（kb-ui 画）：鼠标停在一条建议线上，线的中点出一块小底，里面确认、拒绝两个图标。
//! 只摆控件、把点了什么变成意图；线在哪由白板给（kb-scene edge_hit），写库交给命令线程。
//! 摆在 `layers::LINES` 这一层（和提议框按钮、调色盘同层）。

use kb_domain::RelationStatus;
use kb_scene::{edge_hit::EdgeKey, Board};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Layer, Ui, id::Id as UiId};

use crate::layers::LINES;

pub enum Intent {
    Confirm(EdgeKey),
    Reject(EdgeKey),
}

#[derive(Default)]
pub struct EdgeBar {
    /// 正在给哪条线出按钮。鼠标移到按钮上时线可能已经不在容差里，所以记住它。
    shown: Option<(EdgeKey, [f32; 2])>,
}

fn id(name: &str) -> UiId {
    UiId::new("edge_bar").part(name)
}

impl EdgeBar {
    /// cursor：鼠标位置（拖动中是 None）。鼠标在这一层的按钮上：接着出原来那条线的；在白板上：找它下面的建议线，
    /// 停在卡上时不出（卡优先）；在更高的层上（聊天栏、工具条……）不出。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, cursor: Option<[f32; 2]>, d: f32) {
        let top = cursor.map(|p| ui.top(p));
        if top != Some(LINES) {
            let on_board = cursor.filter(|_| top == Some(Layer::BASE));
            self.shown = on_board.filter(|p| board.top(*p).is_none()).and_then(|p| board.edge_at(p)).filter(|l| board.relation(l).status == RelationStatus::Suggested).map(|l| (EdgeKey::of(board.relation(l)), l.mid()));
        }
        let Some((_, m)) = self.shown else { return };
        let btn = ui.size("edge_button").map(|v| v * d);
        let pad = theme.ui_style("edge_actions", &[]).padding * d;
        let (w, h) = (btn[0] * 2.0 + pad * 3.0, btn[1] + pad * 2.0);
        let back = [m[0] - w / 2.0, m[1] - h / 2.0, m[0] + w / 2.0, m[1] + h / 2.0];
        ui.surface(id("back"), back, "edge_actions");
        let ok = [back[0] + pad, back[1] + pad, back[0] + pad + btn[0], back[1] + pad + btn[1]];
        let no = [ok[2] + pad, ok[1], ok[2] + pad + btn[0], ok[3]];
        ui.icon_button_as(id("confirm"), ok, Icon::Check, "edge_button", Flags::default());
        ui.icon_button_as(id("reject"), no, Icon::Close, "edge_button", Flags::default());
        ui.claim(back);
    }

    /// 这一帧的控件事件 → 意图。点过的线不再出按钮（等快照更新后它要么变实线、要么消失）。
    pub fn handle(&mut self, events: &[Event]) -> Option<Intent> {
        let (s, _) = self.shown.clone()?;
        let it = events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == id("confirm") => Some(Intent::Confirm(s.clone())),
            Event::Clicked(i) if i == id("reject") => Some(Intent::Reject(s.clone())),
            _ => None,
        });
        if it.is_some() {
            self.shown = None;
        }
        it
    }
}
