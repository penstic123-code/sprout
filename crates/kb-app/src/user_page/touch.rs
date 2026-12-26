//! 固定页（日程）里点了什么：UserPages 只认"点在哪"，交给页面自己的规则（日程的就地增删改在 plan_page/）。
//! 这里有三样：`Touch`（点了什么）、条目右键菜单（改名 / 打开 / 删除，样子同块菜单，pop_menu.rs）、块右上的＋钮的认法。

use kb_domain::Id;
use kb_scene::{components::Hit, draw::Rect};
use kb_ui::Event;

use crate::pop_menu::{column, PopMenu, Row};

/// 固定页里的一下点按（没拖）。
#[derive(Clone, Debug, PartialEq)]
pub enum Touch {
    /// 点了某块里的一张卡（行）。
    Card { block: Id, node: Id },
    /// 点在某块里没有卡的地方（屏幕像素）：双击在这里新写一项（含落点属性）。
    Blank { block: Id, at: [f32; 2], drop_props: Vec<(String, String)> },
    /// 条目菜单：改名（就地编辑）、删除。
    Rename { node: Id },
    Delete { node: Id },
}

/// 点在这一处上算不算"空处"：没有东西，或只是收卡的落点（拖卡才用的底）。
pub fn is_blank(hit: Option<&Hit>) -> bool {
    matches!(hit, None | Some(Hit::Drop(_) | Hit::Plane(..) | Hit::Slots(_) | Hit::Pager(_)))
}

/// 菜单的项。
enum Act {
    Rename,
    Open,
    Delete,
}

/// 条目右键菜单：tag = 哪张卡。
pub struct ItemMenu(PopMenu<Act, Id>);

impl Default for ItemMenu {
    fn default() -> Self {
        Self(PopMenu::new("plan_item_menu"))
    }
}

impl ItemMenu {
    /// 在 at（屏幕像素）为 node 开菜单。
    pub fn show(&mut self, node: Id, at: [f32; 2]) {
        let row = |act, label: &str| Row { act, icon: None, label: label.into(), selected: false };
        self.0.open([at[0], at[1], at[0], at[1]], column(vec![row(Act::Rename, "改名"), row(Act::Open, "打开"), row(Act::Delete, "删除")]), None, node);
    }

    /// 按下归不归菜单（开着就吃；点纸外同时收起）。
    pub fn eat(&mut self, q: [f32; 2]) -> bool {
        self.0.eat(q)
    }

    pub fn frame(&mut self, ui: &mut kb_ui::Ui, theme: &kb_theme::Theme, d: f32, area: Rect) {
        self.0.frame(ui, theme, d, area);
    }

    pub fn close(&mut self) -> bool {
        self.0.close()
    }

    /// 点了哪一项：改名、删除变成 `Touch`；打开返回 Some(Err(node))，由调用方发 `Effect::Open`。
    pub fn handle(&mut self, events: &[Event]) -> Option<Result<Touch, Id>> {
        let (act, node) = self.0.handle(events)?;
        Some(match act {
            Act::Rename => Ok(Touch::Rename { node }),
            Act::Delete => Ok(Touch::Delete { node }),
            Act::Open => Err(node),
        })
    }
}
