//! 块的 ⋯ 菜单（design/views.md「页面」、restyle-v3.md 5 节"每块显示什么点开改"）：指着一块时右上的 ⋯ 点开一张浮起的纸，
//! 左列"显示什么"（blocks.toml 的几种：来源 + 查询 + 标题 + 列），右列"怎么排"（这块来源配得上的画法，`Source::fits`），底下"拿掉"。
//! 摆、放、点中都在 pop_menu.rs（样子 `[ui.board_menu]` `[ui.board_item]`，小标题 `[ui.user_page_menu_head]`）；
//! 这里只有哪些项，和把点了什么变成请求（update_view 一次一个动作、可撤销；拿掉走 update_page）。

use std::ops::{Deref, DerefMut};

use kb_command::page_template;
use kb_domain::{view::{self, View}, Id};
use kb_ui::Event;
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

fn row(selected: bool, label: String, act: Act) -> Row<Act> {
    Row { act, icon: None, label, selected }
}

impl BlockMenu {
    /// 在 at 处为 block（它现在的视图数据 view）开菜单。
    pub fn show(&mut self, block: Id, view: Option<&View>, at: [f32; 2]) {
        let at = [at[0], at[1], at[0], at[1]];
        let foot = Some(row(false, "拿掉".into(), Act::Drop));
        // 不是视图的块（进度组件）只有"拿掉"。
        let Some(view) = view else {
            self.0.open(at, Vec::new(), foot, block);
            return;
        };
        // 左列"显示什么"只列互相独立的数据范围（不和右列"怎么排"重复，也不让多个预设同时命中）。
        let scopes: [(&str, View); 6] = [
            (
                "全部",
                serde_json::from_value(json!({ "title": "全部", "show": "list", "query": { "sort": [{ "key": "updated", "desc": true }] } })).expect("preset"),
            ),
            (
                "今天",
                serde_json::from_value(json!({ "title": "今天", "show": "list", "query": { "view": "today" } })).expect("preset"),
            ),
            (
                "待办与日程",
                serde_json::from_value(json!({ "title": "待办与日程", "show": "table", "query": { "filter": [{ "key": "due", "op": "exists" }], "sort": [{ "key": "due" }] }, "columns": ["due", "done"] })).expect("preset"),
            ),
            (
                "最近",
                serde_json::from_value(json!({ "title": "最近", "show": "gallery", "limit": 6, "query": { "sort": [{ "key": "updated", "desc": true }] } })).expect("preset"),
            ),
            (
                "待确认",
                serde_json::from_value(json!({ "title": "待确认", "source": "waiting", "show": "proposals" })).expect("preset"),
            ),
            (
                "学习进度",
                serde_json::from_value(json!({ "title": "学习进度", "source": "progress", "show": "bars" })).expect("preset"),
            ),
        ];
        let left = scopes
            .into_iter()
            .filter_map(|(label, v)| {
                let here = v.source == view.source && v.query == view.query && v.limit == view.limit;
                // 换了来源、或从日历/时间线切到不限日期的"全部/最近"时，换成该预设自己的画法，避免切完变空白。
                let needs_date = matches!(view.show, view::Show::Calendar | view::Show::Timeline);
                let has_date = v.query.view.is_some() || v.query.query.filter.iter().any(|c| c.key == "due");
                let show = if v.source.fits(view.show) && (!needs_date || has_date) { view.show } else { v.show };
                let mut args = serde_json::to_value(&v).ok()?;
                args["show"] = json!(show);
                args["limit"] = json!(v.limit.unwrap_or(0));
                Some(row(here, label.into(), Act::View(args)))
            })
            .collect();
        let right = view::SHOWS
            .into_iter()
            .filter(|s| view.source.fits(*s))
            .map(|s| {
                let mut args = json!({ "show": s });
                if matches!(s, view::Show::Calendar | view::Show::Timeline) && view.span.is_none() {
                    args["span"] = json!(view::Span::Month);
                }
                row(s == view.show, page_template::show_name(s).into(), Act::View(args))
            })
            .collect();
        self.0.open(at, vec![Col { head: "显示什么", rows: left }, Col { head: "怎么排", rows: right }], foot, block);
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
