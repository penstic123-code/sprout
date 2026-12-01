//! 浮起的菜单（白板右键 / 页脚 ⋯、块 ⋯、工具条 ⋯ 共用）：状态、放的规则、画行、点了哪一行。
//! 调用方只管"有哪些项、点了做什么"（行里带 `act`，点了连同 `tag` 一起还回去）。
//! 放的规则只有 `place` 一条：先在锚点右下，放不下翻到另一侧，再夹进区域。样子在 `[ui.board_menu]` `[ui.board_item]`，列顶小标题 `[ui.user_page_menu_head]`。
//! 点别处收起走 `eat`（调用方在按下时问）；Esc 由调用方的退出顺序调 `close`。

use kb_scene::draw::Rect;
use kb_theme::{NodeStyle, Theme};
use kb_ui::{Event, Flags, Icon, Layer, Ui, id::Id as UiId};

/// 一行：点了发 act。
pub struct Row<A> {
    pub act: A,
    pub icon: Option<Icon>,
    pub label: String,
    pub selected: bool,
}

/// 一列：小标题（空串 = 不画）和它的行。
pub struct Col<A> {
    pub head: &'static str,
    pub rows: Vec<Row<A>>,
}

/// 单列无标题。
pub fn column<A>(rows: Vec<Row<A>>) -> Vec<Col<A>> {
    vec![Col { head: "", rows }]
}

struct Open<A, T> {
    /// 锚：点就是零大小的框；菜单放在它的右下，放不下翻到上 / 左。
    at: Rect,
    cols: Vec<Col<A>>,
    /// 各列底下另占一行的项（"拿掉"）。
    foot: Option<Row<A>>,
    tag: T,
    /// 第一列各行前面画的真卡面（工具条卡面菜单）：第 k 行用第 k 个；空 = 各行画自己的图标。
    faces: Vec<NodeStyle>,
}

pub struct PopMenu<A, T> {
    name: &'static str,
    open: Option<Open<A, T>>,
    /// 这一帧画出来的纸（点它外面就收起；没画 = 这一帧点不到）。
    rect: Option<Rect>,
}

/// 菜单矩形：左上在锚的右下，右边 / 下边放不下翻到锚的左 / 上，再夹进 area。
pub fn place(at: Rect, size: [f32; 2], area: Rect) -> Rect {
    let x = if at[2] + size[0] <= area[2] { at[2] } else { (at[0] - size[0]).max(area[0]) };
    let y = if at[3] + size[1] <= area[3] { at[3] } else { (at[1] - size[1]).max(area[1]) };
    [x, y, x + size[0], y + size[1]]
}

impl<A, T> PopMenu<A, T> {
    pub fn new(name: &'static str) -> Self {
        Self { name, open: None, rect: None }
    }

    fn id(&self, part: &str) -> UiId {
        UiId::new(self.name).part(part)
    }

    fn row_id(&self, c: usize, k: usize) -> UiId {
        self.id("item").part(&c.to_string()).child(k)
    }

    pub fn open(&mut self, at: Rect, cols: Vec<Col<A>>, foot: Option<Row<A>>, tag: T) {
        self.open = Some(Open { at, cols, foot, tag, faces: Vec::new() });
    }

    /// 刚 `open` 完接着给第一列每行配一小块真卡面。
    pub fn faces(&mut self, faces: Vec<NodeStyle>) {
        if let Some(o) = &mut self.open {
            o.faces = faces;
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// 这一帧画出来的纸（没开、没画是 None）：调用方判断"点在菜单外面"用。
    #[allow(dead_code)]
    pub fn rect(&self) -> Option<Rect> {
        self.rect
    }

    /// 收起；返回原来有没有开着（Esc 顺序用）。
    pub fn close(&mut self) -> bool {
        self.rect = None;
        self.open.take().is_some()
    }

    /// 这一帧的按下要不要由菜单吃掉：开着就吃；落在纸外面同时收起。
    pub fn eat(&mut self, q: [f32; 2]) -> bool {
        if self.open.is_none() {
            return false;
        }
        if self.rect.is_none_or(|r| !kb_ui::geom::contains(r, q)) {
            self.close();
        }
        true
    }

    /// 摆菜单（每帧）：宽 = 列数 × `[ui.board_menu]` 的宽，高 = 最高一列 + 小标题行 + 底项行。
    /// 上一帧画出来的纸外面按了一下（左键或右键）：菜单自己收起，所有菜单同一条，调用方不用各自记得收。
    /// 收起的这一帧照样占满平面，这一下不点穿到底下。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, area: Rect) {
        if self.open.is_some() && self.rect.take().is_some_and(|r| ui.pressed_outside(r)) {
            self.open = None;
            let all = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];
            ui.layer(Layer::POPUP, |ui| ui.pop(self.id("pop"), None, |ui| {
                ui.claim(all);
                all
            }));
            return;
        }
        self.rect = None;
        let Some(m) = &self.open else { return };
        let (pad, w, ih) = (theme.ui_style("board_menu", &[]).padding * d, ui.size("board_menu")[0], ui.size("board_item")[1]);
        let head = m.cols.iter().any(|c| !c.head.is_empty()) as usize;
        let rows = m.cols.iter().map(|c| c.rows.len()).max().unwrap_or(0) + head + m.foot.is_some() as usize;
        let size = [w * m.cols.len().max(1) as f32, rows as f32 * ih + pad * 2.0];
        let rect = place(m.at, size, area);
        // 菜单一律摆在 POPUP 层并占满整个平面：下面各层的按钮（含同层的）这一帧都拿不到指针，点菜单项不会同时点到底下的东西，
        // 点菜单外面也只是收起、不点穿。层在这里定，各页调用方不用各自记得包。
        ui.layer(Layer::POPUP, |ui| ui.pop(self.id("pop"), None, |ui| {
            ui.claim([f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY]);
            ui.surface(self.id("bg"), rect, "board_menu");
            for (c, col) in m.cols.iter().enumerate() {
                let (l, r) = (rect[0] + c as f32 * w + pad, rect[0] + (c + 1) as f32 * w - pad);
                if head == 1 {
                    ui.label([l, rect[1] + pad, r, rect[1] + pad + ih], col.head, "user_page_menu_head");
                }
                for (k, row) in col.rows.iter().enumerate() {
                    let top = rect[1] + pad + (k + head) as f32 * ih;
                    let (rid, rect, flags) = (self.row_id(c, k), [l, top, r, top + ih], Flags { selected: row.selected, disabled: false });
                    match m.faces.get(k).filter(|_| c == 0) {
                        Some(look) => ui.face_button(rid, rect, look, &row.label, "board_item", flags),
                        None => ui.button_as(rid, rect, row.icon, &row.label, "board_item", flags),
                    }
                }
            }
            if let Some(f) = &m.foot {
                let top = rect[3] - pad - ih;
                ui.button_as(self.id("foot"), [rect[0] + pad, top, rect[0] + w - pad, top + ih], f.icon, &f.label, "board_item", Flags::default());
            }
            ui.claim(rect);
    rect
        }));
        self.rect = Some(rect);
    }

    /// 点了哪一行：（它的 act，开菜单时给的 tag）。点了就收起；这一帧没画出来的菜单点不到。
    pub fn handle(&mut self, events: &[Event]) -> Option<(A, T)> {
        self.rect?;
        let m = self.open.as_ref()?;
        let hit = events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == self.id("foot") => m.foot.as_ref().map(|_| None),
            Event::Clicked(i) => m.cols.iter().enumerate().find_map(|(c, col)| (0..col.rows.len()).find(|&k| i == self.row_id(c, k)).map(|k| Some((c, k)))),
            _ => None,
        })?;
        let m = self.open.take()?;
        self.rect = None;
        let act = match hit {
            Some((c, k)) => m.cols.into_iter().nth(c)?.rows.into_iter().nth(k)?.act,
            None => m.foot?.act,
        };
        Some((act, m.tag))
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn flips_then_clamps() {
        let area = [0.0, 0.0, 100.0, 100.0];
        // 放得下：在锚的右下。
        assert_eq!(place([10.0, 10.0, 10.0, 10.0], [30.0, 20.0], area), [10.0, 10.0, 40.0, 30.0]);
        // 右边、下边放不下：翻到锚的左 / 上。
        assert_eq!(place([90.0, 90.0, 90.0, 90.0], [30.0, 20.0], area), [60.0, 70.0, 90.0, 90.0]);
        // 两侧都放不下：夹进区域。
        assert_eq!(place([10.0, 10.0, 10.0, 95.0], [30.0, 120.0], area), [10.0, 0.0, 40.0, 120.0]);
    }
}
