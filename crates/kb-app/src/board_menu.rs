//! 白板上的右键菜单（kb-ui 画，ui-redesign.md「更多 / 右键」）：在指针处出一张浮起的小纸，只放操作（图标 + 名字）：
//! 卡多"打开"，文件夹和区域多"进入"，其余同浮条"⋯"（board_act.rs 一份清单）。点一项 = 做它并收起；Esc、点别处也收起。
//! 只摆控件、把点了什么变成（操作，要改的实例）；做事在 board_act.rs。样子在 `[ui.board_menu]` `[ui.board_item]`。

use kb_domain::Id;
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Ui, id::Id as UiId};

use crate::board_act::{Act, Item};

fn id(part: &str) -> UiId {
    UiId::new("board_menu").part(part)
}

struct Open {
    /// 指针按下的屏幕位置（菜单的角落）。
    at: [f32; 2],
    items: Vec<Item>,
    targets: Vec<Id>,
    single: Option<Id>,
}

#[derive(Default)]
pub struct BoardMenu {
    open: Option<Open>,
    shown: bool,
}

impl BoardMenu {
    pub fn open(&mut self, at: [f32; 2], items: Vec<Item>, targets: Vec<Id>, single: Option<Id>) {
        self.open = Some(Open { at, items, targets, single });
    }

    /// 收起；返回原来有没有开着（Esc 顺序用）。
    pub fn close(&mut self) -> bool {
        self.open.take().is_some()
    }

    /// 摆菜单：左上角在指针处，放不下就往里收（右边、下边出窗口时翻到指针另一侧）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, win: Rect) {
        self.shown = false;
        let Some(m) = &self.open else { return };
        let st = theme.ui_style("board_menu", &[]);
        let (pad, w, ih) = (st.padding * d, ui.size("board_menu")[0], ui.size("board_item")[1]);
        let h = m.items.len() as f32 * ih + pad * 2.0;
        let x = if m.at[0] + w <= win[2] { m.at[0] } else { (m.at[0] - w).max(win[0]) };
        let y = if m.at[1] + h <= win[3] { m.at[1] } else { (m.at[1] - h).max(win[1]) };
        let rect = [x, y, x + w, y + h];
        ui.surface(id("bg"), rect, "board_menu");
        for (k, it) in m.items.iter().enumerate() {
            let r = [x + pad, y + pad + k as f32 * ih, x + w - pad, y + pad + (k + 1) as f32 * ih];
            ui.button_as(id("item").part(&k.to_string()), r, Some(it.icon), it.label, "board_item", Flags::default());
        }
        ui.claim(rect);
        self.shown = true;
    }

    /// 点了哪一项：（操作，要改的实例，单选的那个）。点了就收起。
    pub fn handle(&mut self, events: &[Event]) -> Option<(Act, Vec<Id>, Option<Id>)> {
        if !self.shown {
            return None;
        }
        let m = self.open.as_ref()?;
        let k = events.iter().find_map(|e| match *e {
            Event::Clicked(i) => (0..m.items.len()).find(|k| i == id("item").part(&k.to_string())),
            _ => None,
        })?;
        let m = self.open.take()?;
        Some((m.items[k].act, m.targets, m.single))
    }
}
