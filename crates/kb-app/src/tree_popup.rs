//! 居中的树形选择弹层：顶上搜索框，左边缩进的树，右边画什么由调用方给。两种用法：
//! `frame`：右边是停着那一项的大预览，指到哪行光标到哪行，点一行就是选定（切换白板）。
//! `browse`：点左边只是打开看，右边是调用方的内容、在那里选定；打了字换成一整列搜索结果，点结果就是选定（「移到…」）。
//! 行数据和键盘规则在 tree_rows.rs；这里只管状态和画。几百行也只画看得见的。方向键 / 回车 / Esc 从 egui 那一趟取
//! （焦点一直在搜索框里）；搜索框里有字时左右键归文字光标。

use std::{collections::HashSet, hash::Hash};

use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Layer, TreeRow, Ui, id::Id as UiId};

use crate::{
    egui_layer::{bare, line_field},
    search::fuzzy_score,
    tree_rows::{self, Move, Row, TreeNode},
};

/// 浏览式这一帧要摆的东西。
pub struct Browse<'a, K> {
    /// 左边树里列的（能打开看的层级）。
    pub tree: &'a [TreeNode<K>],
    /// 搜索在哪里找（全部能选定的）。
    pub found: &'a [TreeNode<K>],
    /// 打开时停在树里哪一层。
    pub start: &'a K,
    /// 左边树多宽（物理像素）；None = 不要左栏，右边铺满。
    pub side: Option<f32>,
    /// 右边内容要多大、整张纸最大多大（物理像素）：纸的大小随内容走。
    pub body: [f32; 2],
    pub max: [f32; 2],
}

/// 两种用法只差在这几项。
struct Shape<'a, K> {
    tree: &'a [TreeNode<K>],
    found: &'a [TreeNode<K>],
    start: Option<&'a K>,
    /// 浏览式的尺寸要求；None = 预览式（尺寸全照主题）。
    browse: Option<(Option<f32>, [f32; 2], [f32; 2])>,
}

pub struct TreePopup<K> {
    tag: &'static str,
    /// 搜索框空着时的提示、什么都没搜到时的那一行。
    hint: &'static str,
    none: &'static str,
    open: bool,
    query: String,
    /// 上一帧列的是哪个搜索词（换了词光标回到第一条）。
    listed: String,
    focus: bool,
    closed: HashSet<K>,
    cursor: usize,
    /// 刚打开：光标放到当前那一项上。
    seek: bool,
    /// 光标是键盘挪的：滚到看得见。
    follow: bool,
    pointer: Option<[f32; 2]>,
    field: Option<Rect>,
    rows: Vec<Row<K>>,
    /// 上一帧点一行只是打开看（浏览式、而且没在搜索）。
    opens: bool,
    moves: Vec<Move>,
    /// 回车选的，下一次 handle 交出去。
    entered: Option<K>,
}

impl<K: Clone + Eq + Hash> TreePopup<K> {
    pub fn new(tag: &'static str, hint: &'static str, none: &'static str) -> Self {
        Self {
            tag,
            hint,
            none,
            open: false,
            query: String::new(),
            listed: String::new(),
            focus: false,
            closed: HashSet::new(),
            cursor: 0,
            seek: false,
            follow: false,
            pointer: None,
            field: None,
            rows: Vec::new(),
            opens: false,
            moves: Vec::new(),
            entered: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.listed.clear();
        self.focus = true;
        self.seek = true;
        self.moves.clear();
        self.entered = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.field = None;
        self.moves.clear();
    }

    /// 截图用：当作已经打了这些字。
    pub fn set_query(&mut self, q: &str) {
        self.query = q.to_string();
    }

    fn id(&self, part: &str) -> UiId {
        UiId::new(self.tag).part(part)
    }

    /// 画弹层（没开着什么也不做；win 是整窗）。icon：行首图标；preview：在给定框里画停着那一项。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        d: f32,
        win: [f32; 2],
        roots: &[TreeNode<K>],
        current: Option<&K>,
        pointer: Option<[f32; 2]>,
        icon: &dyn Fn(&K) -> Option<Icon>,
        preview: &mut dyn FnMut(&mut Ui, Rect, &K),
    ) {
        let shape = Shape { tree: roots, found: roots, start: current, browse: None };
        self.draw(ui, theme, d, win, shape, current, pointer, icon, preview);
    }

    /// 浏览式地画弹层（见模块开头）。current：现在待着的地方，只在搜索结果里标出来；right：在给定框里画打开着的那一层。
    #[allow(clippy::too_many_arguments)]
    pub fn browse(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        d: f32,
        win: [f32; 2],
        b: &Browse<K>,
        current: Option<&K>,
        pointer: Option<[f32; 2]>,
        icon: &dyn Fn(&K) -> Option<Icon>,
        right: &mut dyn FnMut(&mut Ui, Rect, &K),
    ) {
        let shape = Shape { tree: b.tree, found: b.found, start: Some(b.start), browse: Some((b.side, b.body, b.max)) };
        self.draw(ui, theme, d, win, shape, current, pointer, icon, right);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        d: f32,
        win: [f32; 2],
        shape: Shape<K>,
        current: Option<&K>,
        pointer: Option<[f32; 2]>,
        icon: &dyn Fn(&K) -> Option<Icon>,
        right: &mut dyn FnMut(&mut Ui, Rect, &K),
    ) {
        self.field = None;
        if !self.open {
            return;
        }
        let searching = !self.query.trim().is_empty();
        let opens = shape.browse.is_some() && !searching;
        self.opens = opens;
        let list = |closed: &HashSet<K>, q: &str| {
            if searching { tree_rows::search(shape.found, |name, path| fuzzy_score(name, path, q)) } else { tree_rows::visible(shape.tree, closed) }
        };
        self.rows = list(&self.closed, &self.query);
        if self.listed != self.query {
            self.listed = self.query.clone();
            self.cursor = 0;
            self.follow = true;
        }
        if std::mem::take(&mut self.seek) && !searching {
            // 有重复（最近）时停在树里那一行。
            let at = shape.start.and_then(|c| self.rows.iter().enumerate().find(|(_, r)| &r.key == c && !r.repeat).map(|(k, _)| k));
            self.cursor = at.unwrap_or(0);
            self.follow = true;
        }
        for m in std::mem::take(&mut self.moves) {
            self.cursor = tree_rows::step(&self.rows, &mut self.closed, self.cursor, m);
            self.rows = list(&self.closed, &self.query);
            self.follow = true;
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));

        let st = theme.ui_style("tree_pop", &[]);
        let column = theme.ui_style("tree_pop_column", &[]);
        let find = theme.ui_style("tree_find", &[]);
        let (pad, find_h, row_h) = (st.padding * d, find.size[1] * d, ui.size("list_item")[1]);
        let mut indent = column.padding * d;
        // 整张纸想要多大：预览式照主题；浏览式按右边内容和左栏算。
        let want = match shape.browse {
            None => [st.size[0] * d, st.size[1] * d],
            Some((side, body, max)) => {
                let side = side.map_or(0.0, |s| s + pad);
                [(body[0] + side + 2.0 * pad).min(max[0]), (body[1] + find_h + 3.0 * pad).min(max[1])]
            }
        };
        // 离窗口边至少留 band。
        let margin = st.band * d;
        let w = want[0].min(win[0] - 2.0 * margin).max(1.0);
        let h = want[1].min(win[1] - 2.0 * margin).max(1.0);
        let (x0, y0) = (((win[0] - w) / 2.0).round(), ((win[1] - h) / 2.0).round());
        let panel: Rect = [x0, y0, x0 + w, y0 + h];
        let full = [0.0, 0.0, win[0], win[1]];
        let line: Rect = [panel[0] + pad, panel[1] + pad, panel[2] - pad, panel[1] + pad + find_h];
        // split：左栏右沿（没有左栏就是纸的左沿）。
        let split = match shape.browse {
            None => panel[0] + (column.size[0] * d).min(w * 0.5),
            Some((side, ..)) => panel[0] + side.map_or(0.0, |s| pad + s.min(w * 0.5)),
        };
        // 浏览式里搜索时：结果占整张纸的宽，右边不画。
        let wide = shape.browse.is_some() && searching;
        let listed = wide || split > panel[0];
        let list_r: Rect = [panel[0] + pad, line[3] + pad, if wide { panel[2] - pad / 2.0 } else { split }, panel[3] - pad];
        let view_r: Rect = [split + pad, line[3] + pad, panel[2] - pad, panel[3] - pad];

        // 指针真的动了才跟着换光标：滚轮、方向键挪动列表时，停着不动的指针不抢。
        let moved = pointer != self.pointer;
        self.pointer = pointer;
        let scroll = self.id("scroll");
        if std::mem::take(&mut self.follow) {
            let top = self.cursor as f32 * row_h;
            ui.scroll_into(scroll, top, top + row_h, list_r[3] - list_r[1]);
        }

        // 浏览式的左栏窄：层数深时缩进收窄，最深那行也至少留一半给名字。
        if opens {
            let deepest = self.rows.iter().map(|r| r.depth).max().unwrap_or(0).max(1);
            indent = indent.min((list_r[2] - list_r[0]) / 2.0 / deepest as f32);
        }

        let (pop_id, panel_id, row_id, away) = (self.id("pop"), self.id("panel"), self.id("row"), self.id("away"));
        let (rows, cursor) = (&self.rows, &mut self.cursor);
        let empty_query = self.query.is_empty();
        let (hint, none) = (self.hint, self.none);
        ui.layer(Layer::POPUP, |ui| {
            ui.pop(pop_id, Some((full, "tree_veil")), |ui| {
                ui.claim(full);
                ui.surface(panel_id, panel, "tree_pop");
                let side = ui.size("icon")[0];
                ui.icon([line[0], line[1], line[0] + side, line[3]], Icon::Search, "tree_find");
                if empty_query {
                    ui.label([line[0] + side + find.padding * d, line[1], line[2], line[3]], hint, "input_hint");
                }

                if listed && rows.is_empty() {
                    ui.label([list_r[0], list_r[1], list_r[2], list_r[1] + row_h], none, "input_hint");
                }
                if listed {
                    ui.scroll(scroll, list_r, rows.len() as f32 * row_h, |ui, top| {
                        let first = (top / row_h).floor() as usize;
                        let last = (((top + list_r[3] - list_r[1]) / row_h).ceil() as usize).min(rows.len());
                        for i in first..last {
                            let y = list_r[1] + i as f32 * row_h - top;
                            let r = &rows[i];
                            if r.heading {
                                let left = list_r[0] + theme.ui_style("list_item", &[]).padding * d / 2.0;
                                ui.label([left, y, list_r[2], y + row_h], &r.name, "tree_note");
                                continue;
                            }
                            let row = TreeRow {
                                indent: r.depth as f32 * indent,
                                fold: r.fold,
                                icon: icon(&r.key),
                                name: &r.name,
                                note: if searching { &r.path } else { &r.note },
                                // 打开看的时候左边只标打开着的那一层（光标），现在待着的地方由右边的内容标。
                                selected: !opens && current == Some(&r.key),
                                cursor: *cursor == i,
                            };
                            // 右边让出滚动条。
                            if ui.tree_row(row_id.child(i), [list_r[0], y, list_r[2] - pad / 2.0, y + row_h], &row) && moved && !opens {
                                *cursor = i;
                            }
                        }
                    });
                }
                if !wide && let Some(r) = rows.get(*cursor) {
                    right(ui, view_r, &r.key);
                }
                ui.away(away, &[panel]);
                panel
            });
        });
        let side = ui.size("icon")[0];
        self.field = Some([line[0] + side + find.padding * d, line[1], line[2], line[3]]);
    }

    /// 这一帧的事件：返回选中的项（并收起）；点箭头只折叠；点外面、按 Esc 收起。
    pub fn handle(&mut self, events: &[Event]) -> Option<K> {
        if !self.open {
            return None;
        }
        if let Some(k) = self.entered.take() {
            self.close();
            return Some(k);
        }
        let (row, away) = (self.id("row"), self.id("away").part("away"));
        for e in events {
            if matches!(e, Event::Picked(i, 0) if *i == away) {
                self.close();
                return None;
            }
            let Event::Clicked(i) = *e else { continue };
            for (k, r) in self.rows.iter().enumerate() {
                if i == row.child(k) && self.opens {
                    // 只是打开看：光标挪过去，打字还归搜索框。
                    (self.cursor, self.focus) = (k, true);
                    return None;
                }
                if i == row.child(k).part("fold") {
                    if !self.closed.remove(&r.key) {
                        self.closed.insert(r.key.clone());
                    }
                    return None;
                }
                if i == row.child(k) {
                    let key = r.key.clone();
                    self.close();
                    return Some(key);
                }
            }
        }
        None
    }

    /// egui 那一趟：搜索框打字；方向键、回车、Esc 在输入框之前取走。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        if !self.open {
            return;
        }
        let Some(rect) = self.field else { return };
        let sideways = self.query.is_empty();
        let mut moves = Vec::new();
        let (enter, esc) = ctx.input_mut(|i| {
            use egui::{Key, Modifiers};
            let mut take = |k| i.consume_key(Modifiers::NONE, k);
            for (k, m) in [(Key::ArrowUp, Move::Up), (Key::ArrowDown, Move::Down), (Key::ArrowLeft, Move::Left), (Key::ArrowRight, Move::Right)] {
                if (sideways || matches!(m, Move::Up | Move::Down)) && take(k) {
                    moves.push(m);
                }
            }
            (take(Key::Enter), take(Key::Escape))
        });
        if esc {
            self.close();
            ctx.request_repaint();
            return;
        }
        if enter {
            self.entered = self.rows.get(self.cursor).map(|r| r.key.clone());
        }
        if enter || !moves.is_empty() {
            self.moves.append(&mut moves);
            ctx.request_repaint();
        }
        let resp = line_field(ctx, self.tag, rect, theme, dpr, "tree_find", |ui, size| ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.query))));
        if std::mem::take(&mut self.focus) {
            crate::egui_layer::grab(&resp);
        }
    }
}
