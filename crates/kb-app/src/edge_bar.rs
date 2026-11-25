//! 建议关系线上的悬停按钮（kb-ui 画）：鼠标停在一条建议线上，线的中点出一块小底，里面确认、拒绝两个图标。
//! 只摆控件、把点了什么变成意图；线在哪由白板给（kb-scene edge_hit），写库交给命令线程。

use kb_domain::RelationStatus;
use kb_scene::{draw::Rect, edge_hit::EdgeKey, Board};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, UiState, id::Id as UiId};

pub enum Intent {
    Confirm(EdgeKey),
    Reject(EdgeKey),
}

#[derive(Default)]
pub struct EdgeBar {
    pub ui: UiState,
    /// 正在给哪条线出按钮。鼠标移到按钮上时线可能已经不在容差里，所以记住它。
    shown: Option<(EdgeKey, [f32; 2])>,
    /// 上一帧按钮占的地方（含提议框的按钮，proposal_bar.rs 往里加）：落在这里的鼠标不给白板。
    pub hits: Vec<Rect>,
}

fn id(name: &str) -> UiId {
    UiId::new("edge_bar").part(name)
}

impl EdgeBar {
    pub fn over(&self, p: [f64; 2]) -> bool {
        let p = [p[0] as f32, p[1] as f32];
        self.hits.iter().any(|r| p[0] >= r[0] && p[0] < r[2] && p[1] >= r[1] && p[1] < r[3])
    }

    /// cursor：已经排除了聊天栏、工具条、拖动中的鼠标位置。停在卡上时不出按钮（卡优先）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, cursor: Option<[f32; 2]>, d: f32) {
        let on_buttons = cursor.is_some_and(|p| self.over([p[0] as f64, p[1] as f64]));
        if !on_buttons {
            self.shown = cursor.filter(|p| board.top(*p).is_none()).and_then(|p| board.edge_at(p)).filter(|l| board.relation(l).status == RelationStatus::Suggested).map(|l| (EdgeKey::of(board.relation(l)), l.mid()));
        }
        self.hits.clear();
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
        self.hits.push(back);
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
            self.hits.clear();
        }
        it
    }
}
