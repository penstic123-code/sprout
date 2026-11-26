//! 块的 ⋯ 菜单（design/views.md「页面」、restyle-v3.md 5 节"每块显示什么点开改"）：指着一块时右上的 ⋯ 点开一张浮起的纸，
//! 左列"显示什么"（blocks.toml 的几种：来源 + 查询 + 标题 + 列），右列"怎么排"（这块来源配得上的画法，`Source::fits`），底下"拿掉"。
//! 纸和项的样子同白板右键菜单（`[ui.board_menu]` `[ui.board_item]`），小标题是 `[ui.user_page_menu_head]`。
//! 只摆控件、把点了什么变成请求（update_view 一次一个动作、可撤销；拿掉走 update_page）；点别处、Esc 收起。

use kb_command::page_template;
use kb_domain::{view::{self, View}, Id};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Ui};
use serde_json::{json, Value};

use crate::ops::Request;

fn id(part: &str) -> kb_ui::Id {
    kb_ui::Id::new("page_menu").part(part)
}

/// 一项：点了发什么。
enum Act {
    /// update_view 的参数（不含 component）。
    View(Value),
    Drop,
}

struct Item {
    /// 现在就是这样（画成选中）。
    here: bool,
    label: String,
    act: Act,
}

struct Open {
    block: Id,
    /// 菜单左上角想放的位置（物理像素）。
    at: [f32; 2],
    /// 两列各自的小标题和项；"拿掉"另占底下一行。
    columns: [(&'static str, Vec<Item>); 2],
    drop: Item,
}

#[derive(Default)]
pub struct BlockMenu {
    open: Option<Open>,
    /// 上一帧画出来的纸（点它外面就收起）。
    rect: Option<Rect>,
}

impl BlockMenu {
    /// 在 at 处为 block（它现在的视图数据 view）开菜单。
    pub fn show(&mut self, block: Id, view: Option<&View>, at: [f32; 2]) {
        // 不是视图的块（进度组件）只有"拿掉"。
        let Some(view) = view else {
            self.open = Some(Open { block, at, columns: [("", Vec::new()), ("", Vec::new())], drop: Item { here: false, label: "拿掉".into(), act: Act::Drop } });
            return;
        };
        let shows = |s: view::Show| (view.source.fits(s), s);
        let left = page_template::presets()
            .iter()
            .filter(|p| p.block.kind == view::KIND)
            .filter_map(|p| {
                let v: View = serde_json::from_value(p.block.data.clone()).ok()?;
                let here = v.source == view.source && v.query == view.query;
                // 换了来源，原来的画法配不上就换成这一项自己的。
                let show = if v.source.fits(view.show) { view.show } else { v.show };
                let args = json!({ "title": v.title, "source": v.source, "query": v.query, "columns": v.columns, "limit": v.limit.unwrap_or(0), "show": show });
                Some(Item { here, label: p.name.clone(), act: Act::View(args) })
            })
            .collect();
        let right = view::SHOWS
            .into_iter()
            .map(shows)
            .filter(|(fits, _)| *fits)
            .map(|(_, s)| Item { here: s == view.show, label: page_template::show_name(s).into(), act: Act::View(json!({ "show": s })) })
            .collect();
        self.open = Some(Open { block, at, columns: [("显示什么", left), ("怎么排", right)], drop: Item { here: false, label: "拿掉".into(), act: Act::Drop } });
    }

    pub fn close(&mut self) -> bool {
        self.rect = None;
        self.open.take().is_some()
    }

    /// 这一帧的按下要不要由菜单吃掉：开着就吃；落在纸外面同时收起。
    pub fn eat(&mut self, q: [f32; 2]) -> bool {
        if self.open.is_none() {
            return false;
        }
        if self.rect.is_none_or(|r| !super::inside(r, q)) {
            self.close();
        }
        true
    }

    /// 摆菜单：area 里放得下就在 at，放不下往里收。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, area: Rect) {
        self.rect = None;
        let Some(m) = &self.open else { return };
        let (pad, w, ih) = (theme.ui_style("board_menu", &[]).padding * d, ui.size("board_menu")[0], ui.size("board_item")[1]);
        let rows = m.columns.iter().map(|(_, items)| items.len()).max().unwrap_or(0) + 2;
        let (full, h) = (w * 2.0 + pad * 2.0, rows as f32 * ih + pad * 2.0);
        let x = if m.at[0] + full <= area[2] { m.at[0] } else { (area[2] - full).max(area[0]) };
        let y = if m.at[1] + h <= area[3] { m.at[1] } else { (area[3] - h).max(area[1]) };
        let rect = [x, y, x + full, y + h];
        ui.surface(id("bg"), rect, "board_menu");
        for (c, (head, items)) in m.columns.iter().enumerate() {
            let left = x + pad + c as f32 * w;
            ui.label([left, y + pad, left + w, y + pad + ih], head, "user_page_menu_head");
            for (k, it) in items.iter().enumerate() {
                let top = y + pad + (k + 1) as f32 * ih;
                ui.button_as(id("item").part(&c.to_string()).child(k), [left, top, left + w, top + ih], None, &it.label, "board_item", Flags { selected: it.here, ..Flags::default() });
            }
        }
        let top = y + h - pad - ih;
        ui.button_as(id("drop"), [x + pad, top, x + pad + w, top + ih], None, &m.drop.label, "board_item", Flags::default());
        ui.claim(rect);
        self.rect = Some(rect);
    }

    /// 点了哪一项：发给命令线程的请求（页面 region 给"拿掉"用）。点了就收起。
    pub fn handle(&mut self, events: &[Event], region: Id) -> Option<Request> {
        let m = self.open.as_ref()?;
        let act = events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == id("drop") => Some(&m.drop.act),
            Event::Clicked(i) => (0..2).find_map(|c| m.columns[c].1.iter().enumerate().find(|(k, _)| i == id("item").part(&c.to_string()).child(*k)).map(|(_, it)| &it.act)),
            _ => None,
        })?;
        let req = match act {
            Act::View(args) => {
                let mut a = args.clone();
                a["component"] = json!(m.block);
                Request::Act("update_view", a)
            }
            Act::Drop => Request::Page(json!({ "page": region, "drop": [m.block] })),
        };
        self.close();
        Some(req)
    }
}
