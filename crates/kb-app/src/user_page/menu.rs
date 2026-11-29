//! 块的 ⋯ 菜单：指着一块时右上的 ⋯ 点开一张小纸：切换内容…（开选面板弹窗，picker.rs）、拿掉。
//! 摆、放、点中都在 pop_menu.rs（样子 `[ui.board_menu]` `[ui.board_item]`）。

use std::ops::{Deref, DerefMut};

use kb_domain::Id;
use kb_ui::{Event, Icon};

use crate::pop_menu::{column, PopMenu, Row};

pub enum Act {
    Switch,
    Drop,
}

/// 点了哪一项、哪一块。
pub enum Chosen {
    Switch(Id),
    Drop(Id),
}

/// 点了拿 tag（块）交出结果。
pub struct BlockMenu(PopMenu<Act, Id>);

impl Default for BlockMenu {
    fn default() -> Self {
        Self(PopMenu::new("page_menu"))
    }
}

impl Deref for BlockMenu {
    type Target = PopMenu<Act, Id>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for BlockMenu {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl BlockMenu {
    /// 在 at 处为 block 开菜单。
    pub fn show(&mut self, block: Id, at: [f32; 2]) {
        let rows = vec![Row { act: Act::Switch, icon: Some(Icon::Reset), label: "切换内容…".into(), selected: false }];
        let foot = Some(Row { act: Act::Drop, icon: Some(Icon::Trash), label: "拿掉".into(), selected: false });
        self.0.open([at[0], at[1], at[0], at[1]], column(rows), foot, block);
    }

    /// 点了哪一项。点了就收起。
    pub fn handle(&mut self, events: &[Event]) -> Option<Chosen> {
        let (act, block) = self.0.handle(events)?;
        Some(match act {
            Act::Switch => Chosen::Switch(block),
            Act::Drop => Chosen::Drop(block),
        })
    }
}
