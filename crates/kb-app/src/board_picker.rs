//! 统一的可搜索分组白板切换浮窗（阅读页「本书白板」与对话「演示白板」共用）：
//! 面向近百个白板的场景：顶部模糊搜索框 + 可折叠「常用（置顶 + 最近 5 个）」+ 可折叠「全部白板（按层级缩进/路径、过滤空标题）」，
//! 限高可滚、绝不超屏。

use std::collections::{HashMap, HashSet};

use kb_domain::{Id, Snapshot, board, demo};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Ui, id::Id as UiId};

use crate::{
    egui_layer::{bare, line_field},
    search::fuzzy_score,
};

/// 切换器里可选的一项。
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Choice {
    /// 书本专属白板（仅阅读页置顶）。
    Book,
    /// 新建独立演示白板（仅对话演示弹窗置顶）。
    NewDemo,
    /// 主白板。
    Main,
    /// 任意具体白板（区域 id、框实例 id 或演示板枢纽卡 id）。
    Board { id: Id, name: String },
}

/// 置顶入口配置。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Demo,
    Read,
}

enum RowKind {
    Header { pinned: bool, label: String },
    Item { choice: Choice, label: String, selected: bool },
}

fn id(tag: &'static str, part: &str) -> UiId {
    UiId::new(tag).part(part)
}

pub struct BoardPicker {
    tag: &'static str,
    open: bool,
    query: String,
    focus: bool,
    pinned_collapsed: bool,
    all_collapsed: bool,
    /// 最近选过的白板 id（最多 5 个，新的在前）。
    recent: Vec<Id>,
    /// 本帧画出来的区域（供 egui 搜索框与外部点击收起）。
    panel: Option<Rect>,
    field: Option<Rect>,
    rows: Vec<RowKind>,
}

impl BoardPicker {
    pub fn new(tag: &'static str) -> Self {
        Self {
            tag,
            open: false,
            query: String::new(),
            focus: false,
            pinned_collapsed: false,
            all_collapsed: false,
            recent: Vec::new(),
            panel: None,
            field: None,
            rows: Vec::new(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
            self.query.clear();
            self.focus = true;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.panel = None;
        self.field = None;
    }

    pub fn remember(&mut self, id: Id) {
        self.recent.retain(|&x| x != id);
        self.recent.insert(0, id);
        self.recent.truncate(5);
    }

    /// 画浮窗：锚在 `anchor` 下方（放不下就翻到上方），夹在 `bounds` 内，高度自动封顶可滚动。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        d: f32,
        bounds: Rect,
        anchor: Rect,
        snap: &Snapshot,
        mode: Mode,
        current: &Choice,
        here: Option<Id>,
        book_title: Option<&str>,
    ) {
        self.panel = None;
        self.field = None;
        self.rows.clear();
        if !self.open {
            return;
        }

        let entries = hierarchy_boards(snap, book_title);
        let q = self.query.trim();
        let searching = !q.is_empty();

        if searching {
            // 搜索态：扁平列出全部命中的白板（含路径，按匹配度排序）。
            let mut scored: Vec<(u32, Choice, String)> = Vec::new();
            if mode == Mode::Read
                && let Some(s) = fuzzy_score("本书专属白板", "", q)
            {
                scored.push((s + 50, Choice::Book, "本书专属白板".into()));
            }
            if mode == Mode::Demo
                && let Some(s) = fuzzy_score("新演示白板", "", q)
            {
                scored.push((s + 50, Choice::NewDemo, "新演示白板".into()));
            }
            if let Some(s) = fuzzy_score("主白板", "main", q) {
                scored.push((s + 40, Choice::Main, "主白板".into()));
            }
            for e in &entries {
                if let Some(s) = fuzzy_score(&e.path, &e.name, q) {
                    scored.push((s, Choice::Board { id: e.id, name: e.name.clone() }, e.path.clone()));
                }
            }
            scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
            for (_, choice, label) in scored {
                let selected = &choice == current;
                self.rows.push(RowKind::Item { choice, label, selected });
            }
        } else {
            // 1) 常用分组（置顶 + 最近使用 5 个）
            let mut pinned_items: Vec<(Choice, String)> = Vec::new();
            match mode {
                Mode::Read => {
                    pinned_items.push((Choice::Book, "本书专属白板".into()));
                    pinned_items.push((Choice::Main, "主白板".into()));
                }
                Mode::Demo => {
                    pinned_items.push((Choice::NewDemo, "新演示白板".into()));
                    if let Some(h) = here
                        && let Some((_, name)) = board::space(snap, h)
                        && !name.trim().is_empty()
                    {
                        pinned_items.push((Choice::Board { id: h, name: name.clone() }, format!("当前 · {name}")));
                    }
                    pinned_items.push((Choice::Main, "主白板".into()));
                }
            }
            let by_id: HashMap<Id, &BoardEntry> = entries.iter().map(|e| (e.id, e)).collect();
            let mut seen_recent: HashSet<Id> = here.into_iter().collect();
            for &rid in &self.recent {
                if seen_recent.insert(rid)
                    && let Some(e) = by_id.get(&rid)
                {
                    pinned_items.push((Choice::Board { id: e.id, name: e.name.clone() }, format!("最近 · {}", e.path)));
                }
            }
            let p_mark = if self.pinned_collapsed { "▸" } else { "▾" };
            self.rows.push(RowKind::Header { pinned: true, label: format!("{p_mark} 常用白板") });
            if !self.pinned_collapsed {
                for (choice, label) in pinned_items {
                    let selected = &choice == current;
                    self.rows.push(RowKind::Item { choice, label, selected });
                }
            }

            // 2) 全部白板分组（按层级缩进，过滤空标题）
            let a_mark = if self.all_collapsed { "▸" } else { "▾" };
            self.rows.push(RowKind::Header { pinned: false, label: format!("{a_mark} 全部白板（{}）", entries.len()) });
            if !self.all_collapsed {
                for e in &entries {
                    let choice = Choice::Board { id: e.id, name: e.name.clone() };
                    let selected = &choice == current;
                    let indent = "  ".repeat(e.depth.min(4));
                    let prefix = if e.is_demo { "✦ " } else { "" };
                    let label = format!("{indent}{prefix}{}", e.name);
                    self.rows.push(RowKind::Item { choice, label, selected });
                }
            }
        }

        let (list_st, find_st, row_h) = (
            theme.ui_style("chat_target_list", &[]),
            theme.ui_style("chat_target_find", &[]),
            ui.size("list_item")[1],
        );
        let pad = list_st.padding * d;
        let find_h = find_st.size[1] * d;
        let max_w = (bounds[2] - bounds[0] - pad * 2.0).max(200.0 * d);
        let w = (300.0 * d).min(max_w);
        let max_h = ((bounds[3] - bounds[1]) * 0.65).min(380.0 * d).max(160.0 * d);
        let content_h = (self.rows.len().max(1) as f32) * row_h;
        let list_h = content_h.min((max_h - pad * 2.0 - find_h - pad / 2.0).max(row_h * 2.0));
        let h = pad * 2.0 + find_h + pad / 2.0 + list_h;

        let x0 = anchor[0].clamp(bounds[0] + pad / 2.0, (bounds[2] - w - pad / 2.0).max(bounds[0] + pad / 2.0));
        let below_y = anchor[3] + list_st.band * d;
        let y0 = if below_y + h <= bounds[3] - pad / 2.0 {
            below_y
        } else {
            (anchor[1] - list_st.band * d - h).max(bounds[1] + pad / 2.0)
        };
        let panel: Rect = [x0, y0, x0 + w, y0 + h];
        ui.pop(id(self.tag, "pop"), None, |ui| {
            ui.surface(id(self.tag, "panel"), panel, "chat_target_list");

            // 顶部搜索行
            let line: Rect = [panel[0] + pad, panel[1] + pad, panel[2] - pad, panel[1] + pad + find_h];
            let ico = ui.size("icon")[0];
            ui.icon([line[0], line[1], line[0] + ico, line[3]], Icon::Search, "chat_target_find");
            let text_r: Rect = [line[0] + ico + find_st.padding * d, line[1], line[2], line[3]];
            if self.query.is_empty() {
                ui.label(text_r, "搜索白板…", "input_hint");
            }
            self.field = Some(text_r);

            // 可滚动列表区
            let list_r: Rect = [panel[0] + pad / 2.0, line[3] + pad / 2.0, panel[2] - pad / 2.0, panel[3] - pad];
            if self.rows.is_empty() {
                ui.label([list_r[0] + pad / 2.0, list_r[1], list_r[2], list_r[1] + row_h], "没有匹配的白板", "input_hint");
            } else {
                let rows = &self.rows;
                let tag = self.tag;
                ui.scroll(id(tag, "scroll"), list_r, content_h, |ui, top| {
                    for (i, row) in rows.iter().enumerate() {
                        let ry = list_r[1] + i as f32 * row_h - top;
                        if ry + row_h < list_r[1] || ry > list_r[3] {
                            continue;
                        }
                        let rr: Rect = [list_r[0], ry, list_r[2], ry + row_h];
                        match row {
                            RowKind::Header { label, .. } => {
                                ui.button_as(id(tag, "row").child(i), rr, None, label, "search_group", Flags::default());
                            }
                            RowKind::Item { label, selected, .. } => {
                                ui.button_as(id(tag, "row").child(i), rr, None, label, "list_item", Flags { selected: *selected, disabled: false });
                            }
                        }
                    }
                });
            }

            ui.claim(panel);
            ui.away(id(self.tag, "away"), &[anchor, panel]);
    panel
        });
        self.panel = Some(panel);
    }

    /// 处理点击：点分组头折叠/展开，点条目返回选中项并收起，点外面收起。
    pub fn handle(&mut self, events: &[Event]) -> Option<Choice> {
        if !self.open {
            return None;
        }
        for e in events {
            if matches!(e, Event::Picked(i, 0) if *i == id(self.tag, "away").part("away")) {
                self.close();
                return None;
            }
            if let Event::Clicked(i) = *e {
                for (idx, row) in self.rows.iter().enumerate() {
                    if i == id(self.tag, "row").child(idx) {
                        match row {
                            RowKind::Header { pinned, .. } => {
                                if *pinned {
                                    self.pinned_collapsed = !self.pinned_collapsed;
                                } else {
                                    self.all_collapsed = !self.all_collapsed;
                                }
                                return None;
                            }
                            RowKind::Item { choice, .. } => {
                                let out = choice.clone();
                                if let Choice::Board { id, .. } = &out {
                                    self.remember(*id);
                                }
                                self.close();
                                return Some(out);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        if !self.open {
            return;
        }
        let Some(rect) = self.field else { return };
        let resp = line_field(ctx, self.tag, rect, theme, dpr, "chat_target_find", |ui, size| {
            ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.query)))
        });
        if std::mem::take(&mut self.focus) {
            crate::egui_layer::grab(&resp);
        }
    }
}

struct BoardEntry {
    id: Id,
    name: String,
    path: String,
    depth: usize,
    is_demo: bool,
}

/// 按父子层级收集全部非空标题的白板（过滤空标题与重复项），适合上百个白板浏览与搜索。
fn hierarchy_boards(snap: &Snapshot, book_title: Option<&str>) -> Vec<BoardEntry> {
    let parents: HashSet<Id> = snap.instances.iter().filter_map(|i| i.parent).collect();
    let mut children_of: HashMap<Option<Id>, Vec<Id>> = HashMap::new();
    let mut name_of: HashMap<Id, (String, bool)> = HashMap::new();

    // 1) 根空间区域（排除 main 与当前书专属白板，它们已在置顶区）
    let mut regions: Vec<(Id, String)> = snap
        .regions
        .values()
        .filter(|r| r.page.is_none() && r.name != "main" && book_title != Some(r.name.as_str()))
        .filter(|r| !r.name.trim().is_empty())
        .map(|r| (r.id, r.name.clone()))
        .collect();
    regions.sort_by(|a, b| a.1.cmp(&b.1));

    // 2) 子白板框实例（含演示板框），过滤空标题
    for i in &snap.instances {
        let Some(node) = snap.nodes.get(&i.node) else { continue };
        if !(parents.contains(&i.id) || board::is_board(node)) {
            continue;
        }
        let title = node.title.trim();
        if title.is_empty() {
            continue;
        }
        let is_demo = demo::is_demo(node);
        name_of.insert(i.id, (title.to_string(), is_demo));
        children_of.entry(i.parent).or_default().push(i.id);
    }
    for list in children_of.values_mut() {
        list.sort_by(|a, b| name_of[a].0.cmp(&name_of[b].0));
    }

    let mut out = Vec::new();
    for (rid, rname) in regions {
        out.push(BoardEntry { id: rid, name: rname.clone(), path: rname, depth: 0, is_demo: false });
    }

    fn walk(
        parent: Option<Id>,
        prefix: &str,
        depth: usize,
        children_of: &HashMap<Option<Id>, Vec<Id>>,
        name_of: &HashMap<Id, (String, bool)>,
        out: &mut Vec<BoardEntry>,
        visited: &mut HashSet<Id>,
    ) {
        let Some(kids) = children_of.get(&parent) else { return };
        for &cid in kids {
            if !visited.insert(cid) {
                continue;
            }
            let (name, is_demo) = &name_of[&cid];
            let path = if prefix.is_empty() { name.clone() } else { format!("{prefix} / {name}") };
            out.push(BoardEntry { id: cid, name: name.clone(), path: path.clone(), depth, is_demo: *is_demo });
            walk(Some(cid), &path, depth + 1, children_of, name_of, out, visited);
        }
    }

    let mut visited = HashSet::new();
    walk(None, "", 0, &children_of, &name_of, &mut out, &mut visited);
    out
}
