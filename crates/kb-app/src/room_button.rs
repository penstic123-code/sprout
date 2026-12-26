//! "让开"钮（design/map.md 第 8 节）：用户改大小、拖动、放卡后，一块区域压着同一空间的兄弟，区域旁出一颗图标钮（指着出名字）；
//! 按了发 `make_room`，兄弟被推开；不再压了钮自己消失。不按就一直压着，不自动推。只画和认点了哪颗，推多少在命令层（kb-layout `room`）。
//! 另外把"正在拖、正在编辑的实例"报给命令层（`Request::Busy`），AI 排版时绕开它们。

use std::collections::HashSet;

use kb_domain::{Id, Snapshot};
use kb_scene::{board::Board, draw::Rect};
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};

use crate::measure::Measure;

#[derive(Default)]
pub struct RoomButton {
    /// 松手后要看看压没压着的区域（松手那一下的实例和它们外面各层的框）。
    watch: Vec<Id>,
    /// 松手时的快照版本：快照追过它（写入落地）才开始判断，免得拿落地前的旧位置判成"没压着"。
    armed: u64,
    checked: u64,
    /// 此刻压着兄弟、出钮的区域。
    shown: Vec<Id>,
    /// 上一次报给命令层的"正在动"。
    busy: HashSet<Id>,
}

fn id(frame: Id) -> kb_ui::Id {
    kb_ui::Id::new("room").part(&frame.to_string())
}

impl RoomButton {
    /// 松手发出去的这一下动了 `ids`：它们和外面各层的框都盯着。
    pub fn arm(&mut self, snap: &Snapshot, ids: impl IntoIterator<Item = Id>) {
        for i in ids {
            self.watch.extend(kb_layout::space::ancestors(snap, i).map(|a| a.id));
        }
        self.watch.sort();
        self.watch.dedup();
        self.armed = snap.rev;
    }

    /// 撤销 / 重做不知道动了谁：盯着所有当父级的实例（= 区域），落地后判一遍，压着的出钮，其余自己退出。
    pub fn arm_all(&mut self, snap: &Snapshot) {
        let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
        self.arm(snap, []);
        self.watch.extend(parents);
        self.watch.sort();
        self.watch.dedup();
    }

    /// 每帧：快照换了、写入都落地了，就重新判一遍盯着的区域；不再压着的不再盯。
    /// 按白板后台重建好的几何判（卡按量好的尺寸）：重建还没赶上这份快照就等下一帧。
    pub fn update(&mut self, snap: &Snapshot, drawn: Option<&kb_scene::cull::Cull>, busy: bool) {
        if self.watch.is_empty() || busy || snap.rev <= self.armed || snap.rev == self.checked {
            return;
        }
        let Some(c) = drawn.filter(|c| c.snap.rev == snap.rev) else { return };
        self.checked = snap.rev;
        self.shown = kb_command::crowded(snap, c.spaces.layout(), &self.watch);
        self.watch = self.shown.clone();
    }

    /// 此刻"正在动"的实例变了才返回新的集合（交给命令层，只在变的那一帧发）。
    pub fn busy(&mut self, now: HashSet<Id>) -> Option<HashSet<Id>> {
        (now != self.busy).then(|| {
            self.busy = now.clone();
            now
        })
    }

    /// 钮画在区域右边挨着它（放不下就缩进右缘），顶边对齐。
    pub fn buttons(&self, ui: &mut Ui, theme: &Theme, board: &Board, area: [f32; 4], d: f32, m: &mut Measure) {
        let b = theme.ui_style("icon_button", &[]);
        let (side, gap) = (b.size[0] * d, b.padding * d);
        for &f in &self.shown {
            let Some(r) = board.index().rect(f) else { continue };
            let x = (r[2] + gap).min(area[2] - side - gap * 2.0);
            let y = r[1].max(area[1] + gap);
            let bar: Rect = [x, y, x + side + gap, y + side + gap];
            ui.surface(id(f).part("bar"), bar, "float_bar");
            let k: Rect = [x + gap / 2.0, y + gap / 2.0, x + gap / 2.0 + side, y + gap / 2.0 + side];
            ui.icon_button(id(f), k, Icon::Apart, Default::default());
            ui.hover_tag(id(f).part("tag"), k, [(k[0] + k[2]) / 2.0, y - gap / 2.0], "让开", "toolbar_tag", m);
        }
    }

    /// 这一帧点了哪颗钮（哪块区域要让开）。
    pub fn clicked(&self, events: &[Event]) -> Option<Id> {
        events.iter().find_map(|e| match e {
            Event::Clicked(c) => self.shown.iter().copied().find(|&f| *c == id(f)),
            _ => None,
        })
    }
}
