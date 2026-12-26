//! 浮起的菜单（白板右键 / 页脚 ⋯、块 ⋯、工具条 ⋯ 共用）：状态、放的规则、画行、点了哪一行。
//! 调用方只管"有哪些项、点了做什么"（行里带 `act`，点了连同 `tag` 一起还回去）。
//! 放的规则只有 kb_ui::geom::place 一条：先在锚点右下，放不下翻到另一侧，再夹进区域。样子在 `[ui.board_menu]` `[ui.board_item]`，列顶小标题 `[ui.user_page_menu_head]`。
//! 点别处收起走 `eat`（调用方在按下时问）；Esc 由调用方的退出顺序调 `close`。

use kb_scene::draw::{Prim, Rect};
use kb_theme::{NodeStyle, Theme};
use kb_ui::{Cursor, Event, Flags, Icon, Sample, Ui, geom::place, id::Id as UiId};

use crate::float_bar::panel;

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

/// 点中菜单里的哪一处。
enum Hit {
    Row(usize, usize),
    Swatch(usize),
    Foot,
}

struct Open<A, T> {
    /// 锚：点就是零大小的框；菜单放在它的右下，放不下翻到上 / 左。
    at: Rect,
    cols: Vec<Col<A>>,
    /// 各列底下另占一行的项（"拿掉"）。
    foot: Option<Row<A>>,
    tag: T,
    /// 卡面缩略图（工具条卡面菜单）：第一列第 k 行是第 k 个，整个菜单改画成浮条卡面面板那样的缩略图格（`panel::face_panel`）；空 = 普通的行。
    faces: Vec<NodeStyle>,
    /// 各列底下一行色点（卡包颜色）：点了发 act；选中的点里有小点。
    swatches: Vec<Swatch<A>>,
    /// 色点：直径、点距、选中小点占直径的比例（theme 给，调用方原样递进来）。
    swatch_size: [f32; 3],
    /// 打开它的那个钮（`opener`）：菜单开着时盖满平面，按在这钮上它自己收不到，由菜单记下（`take_opener_press`）。
    opener: Option<Rect>,
    /// 点了行不收起（`keep_open`）：只有点外面、Esc、底项收起。
    keep: bool,
}

/// 色点一格：点了发 act，color 是它的色。
pub struct Swatch<A> {
    pub act: A,
    pub color: [f32; 4],
    pub selected: bool,
}

pub struct PopMenu<A, T> {
    name: &'static str,
    open: Option<Open<A, T>>,
    /// 这一帧画出来的纸（点它外面就收起；没画 = 这一帧点不到）。
    rect: Option<Rect>,
    /// 收起它的那一下按在打开它的钮上（双击那个钮的第二下）。
    opener_press: bool,
    /// 这一帧画出来的各行（[列][行]，物理像素）：调用方把输入框摆到某一行上用（`row_rect`）。
    rows: Vec<Vec<Rect>>,
}

impl<A, T> PopMenu<A, T> {
    pub fn new(name: &'static str) -> Self {
        Self { name, open: None, rect: None, opener_press: false, rows: Vec::new() }
    }

    fn id(&self, part: &str) -> UiId {
        UiId::new(self.name).part(part)
    }

    fn row_id(&self, c: usize, k: usize) -> UiId {
        self.id("item").part(&c.to_string()).child(k)
    }

    pub fn open(&mut self, at: Rect, cols: Vec<Col<A>>, foot: Option<Row<A>>, tag: T) {
        self.open = Some(Open { at, cols, foot, tag, faces: Vec::new(), swatches: Vec::new(), swatch_size: [0.0; 3], opener: None, keep: false });
    }

    /// 刚 `open` 完接着设：点了行照样报（`pick`），菜单不收起。
    pub fn keep_open(&mut self) {
        if let Some(o) = &mut self.open {
            o.keep = true;
        }
    }

    /// 第 c 列第 k 行这一帧画在哪（物理像素）；没画出来是 None。
    pub fn row_rect(&self, c: usize, k: usize) -> Option<Rect> {
        self.rect?;
        self.rows.get(c)?.get(k).copied()
    }

    /// 刚 `open` 完接着记下打开它的钮（物理像素）：之后按在这钮上收起菜单时 `take_opener_press` 为真。
    pub fn opener(&mut self, r: Rect) {
        if let Some(o) = &mut self.open {
            o.opener = Some(r);
        }
    }

    /// 上一次收起是不是按在打开它的钮上（取一次就清）。
    pub fn take_opener_press(&mut self) -> bool {
        std::mem::take(&mut self.opener_press)
    }

    /// 刚 `open` 完接着给菜单底下加一行色点（size = 直径、点距、选中小点占比，逻辑像素）。
    pub fn swatches(&mut self, row: Vec<Swatch<A>>, size: [f32; 3]) {
        if let Some(o) = &mut self.open {
            (o.swatches, o.swatch_size) = (row, size);
        }
    }

    /// 刚 `open` 完接着给第一列每行配一张卡面缩略图，菜单画成缩略图格。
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
            self.opener_press = self.open.take().and_then(|o| o.opener).is_some_and(|b| !ui.pressed_outside(b));
            ui.popup(self.id("pop"), None, |_| [0.0; 4]);
            return;
        }
        self.rect = None;
        self.rows.clear();
        let Some(m) = &self.open else { return };
        if !m.faces.is_empty() {
            self.faces_frame(ui, theme, d, area);
            return;
        }
        let (pad, w, ih) = (theme.ui_style("board_menu", &[]).padding * d, ui.size("board_menu")[0], ui.size("board_item")[1]);
        let head = m.cols.iter().any(|c| !c.head.is_empty()) as usize;
        let body = m.cols.iter().map(|c| c.rows.len()).max().unwrap_or(0) + head;
        let rows = body + !m.swatches.is_empty() as usize + m.foot.is_some() as usize;
        let height = rows as f32 * ih + pad * 2.0;
        let limit = (area[3] - area[1]).max(ih + pad * 2.0);
        let scroll = height > limit && m.cols.len() == 1 && head == 0 && m.foot.is_none() && m.swatches.is_empty();
        let size = [w * m.cols.len().max(1) as f32, if scroll { limit } else { height }];
        let rect = place(m.at, size, area);
        // 菜单是弹出层（kb-ui `popup`）：点菜单项不会同时点到底下的东西，点菜单外面也只是收起、不点穿。
        let mut drawn = Vec::new();
        ui.popup(self.id("pop"), None, |ui| {
            ui.surface(self.id("bg"), rect, "board_menu");
            for (c, col) in m.cols.iter().enumerate() {
                let (l, r) = (rect[0] + c as f32 * w + pad, rect[0] + (c + 1) as f32 * w - pad);
                if head == 1 {
                    ui.label([l, rect[1] + pad, r, rect[1] + pad + ih], col.head, "user_page_menu_head");
                }
                let mut here = Vec::new();
                let view = [l, rect[1] + pad, r, rect[3] - pad];
                let mut draw = |ui: &mut Ui, dy: f32| {
                    for (k, row) in col.rows.iter().enumerate() {
                        let top = view[1] + (k + head) as f32 * ih - dy;
                        let rr = [l, top, r, top + ih];
                        if !scroll || (rr[3] > view[1] && rr[1] < view[3]) {
                            ui.button_as(self.row_id(c, k), rr, row.icon, &row.label, "board_item", Flags { selected: row.selected, disabled: false });
                        }
                        here.push(rr);
                    }
                };
                if scroll {
                    ui.scroll(self.id("list"), view, rows as f32 * ih, draw);
                } else {
                    draw(ui, 0.0);
                }
                drawn.push(here);
            }
            if !m.swatches.is_empty() {
                let [dia, gap, mark] = m.swatch_size.map(|v| v * d);
                let mid = rect[1] + pad + (body as f32 + 0.5) * ih;
                let mut out = Vec::new();
                for (k, s) in m.swatches.iter().enumerate() {
                    let x = rect[0] + pad * 2.0 + k as f32 * (dia + gap);
                    let r = [x, mid - dia / 2.0, x + dia, mid + dia / 2.0];
                    ui.hit(self.id("swatch").child(k), r, "menu_swatch", Flags::default(), Cursor::Hand);
                    out.push(Prim::Fill { rect: r, radius: dia, corner: 1.0, color: s.color });
                    if s.selected {
                        let c = [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0];
                        let h = dia * mark / 2.0;
                        out.push(Prim::Fill { rect: [c[0] - h, c[1] - h, c[0] + h, c[1] + h], radius: h, corner: 1.0, color: theme.ui_style("menu_swatch", &[]).fill.0 });
                    }
                }
                ui.prims(out);
            }
            if let Some(f) = &m.foot {
                let top = rect[3] - pad - ih;
                ui.button_as(self.id("foot"), [rect[0] + pad, top, rect[0] + w - pad, top + ih], f.icon, &f.label, "board_item", Flags::default());
            }
            rect
        });
        self.rect = Some(rect);
        self.rows = drawn;
    }

    /// 卡面缩略图格：同浮条卡面面板一份摆法（panel.rs）、一种画法（`captioned_capsule`），底是浮条的纸。
    fn faces_frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, area: Rect) {
        let Some(m) = &self.open else { return };
        let (st, cell) = (theme.ui_style("float_bar", &[]), theme.float_bar.cell.map(|v| v * d));
        let pad = st.padding * d;
        let grid = panel::face_panel(m.faces.len(), theme.float_bar.face_cols as usize, cell, None, None, pad, pad * 2.0);
        let size = [grid.size[0] + pad * 2.0, grid.size[1] + pad * 2.0];
        let rect = place(m.at, size, area);
        ui.popup(self.id("pop"), None, |ui| {
            ui.surface(self.id("bg"), rect, "float_bar");
            for (k, (look, row)) in m.faces.iter().zip(&m.cols[0].rows).enumerate() {
                let r = grid.faces[k];
                let r = [r[0] + rect[0] + pad, r[1] + rect[1] + pad, r[2] + rect[0] + pad, r[3] + rect[1] + pad];
                ui.captioned_capsule(self.row_id(0, k), r, &row.label, Sample::Face, look, 1.0, Flags { selected: row.selected, disabled: false });
            }
            rect
        });
        self.rect = Some(rect);
    }

    /// 点了哪一行：（它的 act，开菜单时给的 tag）。点了就收起；这一帧没画出来的菜单点不到。
    pub fn handle(&mut self, events: &[Event]) -> Option<(A, T)> {
        let hit = self.hit(events)?;
        self.take(hit)
    }

    /// 这一帧点中了哪一处（没画出来的菜单点不到）。
    fn hit(&self, events: &[Event]) -> Option<Hit> {
        self.rect?;
        let m = self.open.as_ref()?;
        events.iter().find_map(|e| match *e {
            Event::Clicked(i) if i == self.id("foot") => m.foot.as_ref().map(|_| Hit::Foot),
            Event::Clicked(i) => (0..m.swatches.len())
                .find(|&k| i == self.id("swatch").child(k))
                .map(Hit::Swatch)
                .or_else(|| m.cols.iter().enumerate().find_map(|(c, col)| (0..col.rows.len()).find(|&k| i == self.row_id(c, k)).map(|k| Hit::Row(c, k)))),
            _ => None,
        })
    }

    /// 点中了：收起，交出那一处的 act 和 tag。
    fn take(&mut self, hit: Hit) -> Option<(A, T)> {
        let m = self.open.take()?;
        self.rect = None;
        let act = match hit {
            Hit::Row(c, k) => m.cols.into_iter().nth(c)?.rows.into_iter().nth(k)?.act,
            Hit::Swatch(k) => m.swatches.into_iter().nth(k)?.act,
            Hit::Foot => m.foot?.act,
        };
        Some((act, m.tag))
    }
}

impl<A: Clone, T: Clone> PopMenu<A, T> {
    /// 同 `handle`，但 `keep_open` 的菜单点了行不收起：交出 act、tag 和第几列第几行（调用方要把输入框摆到这一行上）。
    pub fn pick(&mut self, events: &[Event]) -> Option<(A, T, Option<(usize, usize)>)> {
        let hit = self.hit(events)?;
        if let (Hit::Row(c, k), Some(m)) = (&hit, &self.open)
            && m.keep
        {
            return Some((m.cols[*c].rows[*k].act.clone(), m.tag.clone(), Some((*c, *k))));
        }
        self.take(hit).map(|(a, t)| (a, t, None))
    }
}
