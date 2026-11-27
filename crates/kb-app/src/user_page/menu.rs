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
        let left = page_template::presets()
            .iter()
            .filter(|p| p.block.kind == view::KIND)
            .filter_map(|p| {
                let v: View = serde_json::from_value(p.block.data.clone()).ok()?;
                let here = v.source == view.source && v.query == view.query;
                // 换了来源，原来的画法配不上就换成这一项自己的。
                let show = if v.source.fits(view.show) { view.show } else { v.show };
                // 整份预设照原样带上（以后预设多了字段也跟着走）；只有 show 可能保留当前画法，limit 不写出来的是"不限"，要明说 0 才会清掉旧的。
                let mut args = serde_json::to_value(&v).ok()?;
                args["show"] = json!(show);
                args["limit"] = json!(v.limit.unwrap_or(0));
                Some(row(here, p.name.clone(), Act::View(args)))
            })
            .collect();
        let right = view::SHOWS
            .into_iter()
            .filter(|s| view.source.fits(*s))
            .map(|s| row(s == view.show, page_template::show_name(s).into(), Act::View(json!({ "show": s }))))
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
