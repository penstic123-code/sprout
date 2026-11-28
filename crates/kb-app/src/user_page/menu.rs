//! 块的 ⋯ 菜单：指着一块时右上的 ⋯ 点开一张浮起的纸，
//! 单列常用预设（每项自带合适的数据范围与排法，不会切完变空白），底下"拿掉"。
//! 摆、放、点中都在 pop_menu.rs（样子 `[ui.board_menu]` `[ui.board_item]`，小标题 `[ui.user_page_menu_head]`）；
//! 这里只有哪些项，和把点了什么变成请求（update_view 一次一个动作、可撤销；拿掉走 update_page）。

use std::ops::{Deref, DerefMut};

use kb_domain::{view::{Show, Source, View}, Id};
use kb_ui::{Event, Icon};
use serde_json::{json, Value};

use crate::ops::Request;
use crate::pop_menu::{Col, PopMenu, Row};

/// 一项：点了发什么。
pub enum Act {
    /// update_view 的参数（不含 component）。
    View(Value),
    Drop,
}

/// 点了拿 tag（块）补全请求。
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

fn row(selected: bool, icon: Option<Icon>, label: String, act: Act) -> Row<Act> {
    Row { act, icon, label, selected }
}

impl BlockMenu {
    /// 在 at 处为 block（它现在的视图数据 view）开菜单。
    pub fn show(&mut self, block: Id, view: Option<&View>, at: [f32; 2]) {
        let at = [at[0], at[1], at[0], at[1]];
        let foot = Some(row(false, Some(Icon::Trash), "拿掉".into(), Act::Drop));
        // 不是视图的块（表格 / 进度组件）只有"拿掉"。
        let Some(view) = view else {
            self.0.open(at, Vec::new(), foot, block);
            return;
        };
        // 单列只保留最常用、不会切完变空白的几种；每项一次写全 source / show / query / columns / fields / limit，彻底清掉旧配置。
        let items: [(&str, Icon, Show, Value); 5] = [
            (
                "最近卡片",
                Icon::History,
                Show::Gallery,
                json!({
                    "title": "最近卡片",
                    "source": "cards",
                    "show": "gallery",
                    "limit": 6,
                    "columns": [],
                    "fields": {},
                    "query": { "sort": [{ "key": "updated", "desc": true }] }
                }),
            ),
            (
                "全部卡片",
                Icon::Doc,
                Show::List,
                json!({
                    "title": "全部卡片",
                    "source": "cards",
                    "show": "list",
                    "limit": 0,
                    "columns": [],
                    "fields": {},
                    "query": { "sort": [{ "key": "updated", "desc": true }] }
                }),
            ),
            (
                "表格列表",
                Icon::Rows,
                Show::Table,
                json!({
                    "title": "表格列表",
                    "source": "cards",
                    "show": "table",
                    "limit": 0,
                    "columns": ["due", "done"],
                    "fields": {},
                    "query": { "sort": [{ "key": "updated", "desc": true }] }
                }),
            ),
            (
                "今天待办",
                Icon::Check,
                Show::Todo,
                json!({
                    "title": "今天待办",
                    "source": "cards",
                    "show": "todo",
                    "limit": 0,
                    "columns": [],
                    "fields": {},
                    "query": { "view": "today" }
                }),
            ),
            (
                "本月日历",
                Icon::Plan,
                Show::Calendar,
                json!({
                    "title": "本月日历",
                    "source": "cards",
                    "show": "calendar",
                    "span": "month",
                    "limit": 0,
                    "columns": [],
                    "fields": {},
                    "query": { "filter": [{ "key": "due", "op": "exists" }] }
                }),
            ),
        ];
        let rows = items
            .into_iter()
            .map(|(label, icon, show, args)| {
                let here = view.source == Source::Cards && view.show == show;
                row(here, Some(icon), label.into(), Act::View(args))
            })
            .collect();
        self.0.open(at, vec![Col { head: "切换内容", rows }], foot, block);
    }

    /// 点了哪一项：发给命令线程的请求（页面 region 给"拿掉"用）。点了就收起。
    pub fn handle(&mut self, events: &[Event], region: Id) -> Option<Request> {
        let (act, block) = self.0.handle(events)?;
        Some(match act {
            Act::View(mut a) => {
                a["component"] = json!(block);
                Request::Act("update_view", a)
            }
            Act::Drop => Request::Page(json!({ "page": region, "drop": [block] })),
        })
    }
}
