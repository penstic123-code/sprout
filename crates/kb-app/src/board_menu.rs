//! 白板上的右键菜单（kb-ui 画，ui-redesign.md「更多 / 右键」）：在指针处出一张浮起的小纸，只放操作（图标 + 名字）：
//! 卡多"打开"，文件夹和区域多"进入"，其余同浮条"⋯"（board_act.rs 一份清单）。点一项 = 做它并收起；Esc、点别处也收起。
//! 摆、放、点中都在 pop_menu.rs；这里只把清单变成行，点了什么变成（操作，要改的实例）；做事在 board_act.rs。

use std::ops::{Deref, DerefMut};

use kb_domain::Id;
use kb_theme::Theme;

use crate::board_act::{Act, Item};
use crate::pop_menu::{PopMenu, Row, column};

/// 点了要做的事：（操作，要改的实例，单选的那个）。
type Tag = (Vec<Id>, Option<Id>);

pub struct BoardMenu(PopMenu<Act, Tag>);

impl Default for BoardMenu {
    fn default() -> Self {
        Self(PopMenu::new("board_menu"))
    }
}

impl Deref for BoardMenu {
    type Target = PopMenu<Act, Tag>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for BoardMenu {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl BoardMenu {
    /// at：指针按下的屏幕位置（菜单的角落）。
    pub fn open(&mut self, at: [f32; 2], items: Vec<Item>, targets: Vec<Id>, single: Option<Id>) {
        let rows = items.into_iter().map(|it| Row { act: it.act, icon: Some(it.icon), label: it.label.into(), selected: false }).collect();
        self.0.open([at[0], at[1], at[0], at[1]], column(rows), None, (targets, single));
    }

    /// 类型菜单：行是主题 `[float_bar] kinds` 的功能（显示名取 [kind.*]），current 那行勾上；点了回 `Act::SetKind(第几个)`。
    pub fn open_kinds(&mut self, at: [f32; 2], theme: &Theme, current: Option<&str>, targets: Vec<Id>, single: Option<Id>) {
        let rows = theme.float_bar.kinds.iter().enumerate().map(|(i, k)| Row { act: Act::SetKind(i), icon: None, label: theme.kind_name(k).into(), selected: current == Some(k.as_str()) }).collect();
        self.0.open([at[0], at[1], at[0], at[1]], column(rows), None, (targets, single));
    }

    /// 点了哪一项：（操作，要改的实例，单选的那个）。
    pub fn handle(&mut self, events: &[kb_ui::Event]) -> Option<(Act, Vec<Id>, Option<Id>)> {
        self.0.handle(events).map(|(act, (targets, single))| (act, targets, single))
    }
}
