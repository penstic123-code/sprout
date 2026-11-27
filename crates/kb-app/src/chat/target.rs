//! 目标白板（星芒钮，design/ai-demo.md「目标白板」）：输入框上方那一排最前面的星芒片，点开小菜单
//! 新演示白板 · 这块白板 · 主白板 · 全部白板（⋯：可搜索的全部白板和子白板列表）。选了以后片点亮、写短名、带 ×，
//! 一直亮着跨消息，直到用户换或清（状态是 `ChatPane::target`，这里只管菜单和列表）。没选时片安静地写「演示白板」= 会话自己的演示板。
//! 菜单用 pop_menu.rs；列表是菜单上方一块浮起的纸：搜索行（egui 打字）+ 一列白板（kb-ui list）。哪些算白板只在 kb-domain `board.rs`。

use kb_ai::Target;
use kb_domain::{board, Id, Snapshot};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Icon, Ui};

use crate::{
    egui_layer::{bare, line_field},
    pop_menu::{PopMenu, Row, column},
};

use super::view::id;

/// 菜单里的一项。
#[derive(Clone, Copy)]
enum Pick {
    New,
    Here(Id),
    Main,
    More,
}

pub struct Picker {
    menu: PopMenu<Pick, ()>,
    /// 全部白板列表开着：搜索词（截图直接写它，窗口里由 egui 打字）。
    pub(crate) search: Option<String>,
    /// 下一帧把键盘焦点放进搜索行（列表刚打开）。
    focus: bool,
    /// 这一帧画出来的：星芒片、列表那张纸、搜索行打字的地方、列表里每行对应的目标（按屏上顺序）。
    chip: Option<Rect>,
    panel: Option<Rect>,
    field: Option<Rect>,
    rows: Vec<(Target, String)>,
}

impl Default for Picker {
    fn default() -> Self {
        Self { menu: PopMenu::new("chat_target_menu"), search: None, focus: false, chip: None, panel: None, field: None, rows: Vec::new() }
    }
}

/// 星芒片上写什么、亮不亮：没选（或选的板已经没了）安静地写「演示白板」；选了写短名。
pub fn label(target: Target, snap: &Snapshot) -> (String, bool) {
    match target {
        Target::Session => ("演示白板".into(), false),
        Target::NewDemo => ("新演示白板".into(), true),
        Target::Main => ("主白板".into(), true),
        Target::Board(b) => board::space(snap, b).map_or(("演示白板".into(), false), |(_, name)| (name, true)),
    }
}

impl Picker {
    /// 这一帧画出来的星芒片和菜单（截图按它们的位置点）。
    pub fn drawn(&self) -> (Option<Rect>, Option<Rect>) {
        (self.chip, self.menu.rect())
    }

    /// 菜单或列表开着（Esc、点外面要先收它们）。
    pub fn open(&self) -> bool {
        self.search.is_some() || self.menu.is_open()
    }

    /// 画星芒片（rect 物理像素，宽由 `kb_ui::star_chip_width` 量）。
    pub fn chip(&mut self, ui: &mut Ui, rect: Rect, target: Target, snap: &Snapshot) {
        let (text, lit) = label(target, snap);
        ui.star_chip(id("target"), rect, &text, lit);
        self.chip = Some(rect);
    }

    /// 画开着的菜单 / 列表（在面板之后、聊天这一层里画，压在消息上面）。area：菜单能放的地方（整窗）；width：列表的宽（面板里内容的宽）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, d: f32, area: Rect, width: f32, snap: &Snapshot) {
        self.panel = None;
        self.field = None;
        let Some(chip) = self.chip else { return };
        // 菜单只往片的上面开（片下面紧贴着输入框）。
        self.menu.frame(ui, theme, d, [area[0], area[1], area[2], chip[1]]);
        let mut keep = vec![chip];
        keep.extend(self.menu.rect());
        if let Some(q) = &self.search {
            let q = q.to_lowercase();
            let hit = |name: &str| q.is_empty() || name.to_lowercase().contains(&q);
            self.rows = std::iter::once((Target::Main, "主白板".to_string()))
                .chain(board::all(snap).into_iter().map(|(b, name)| (Target::Board(b), name)))
                .filter(|(_, name)| hit(name))
                .collect();
            let (list, find, row) = (theme.ui_style("chat_target_list", &[]), theme.ui_style("chat_target_find", &[]), ui.size("list_item")[1]);
            let pad = list.padding * d;
            // 列表高按行数，最多 size[1]（逻辑像素）那么高，再多就在里面滚。
            let rows_h = (self.rows.len().max(1) as f32 * row).min(list.size[1] * d) + 2.0 * theme.ui_style("list", &[]).padding * d;
            let h = pad * 2.0 + find.size[1] * d + rows_h;
            let bottom = chip[1] - list.band * d;
            let panel = [chip[0], bottom - h, chip[0] + width, bottom];
            ui.surface(id("target-list"), panel, "chat_target_list");
            let line = [panel[0] + pad, panel[1] + pad, panel[2] - pad, panel[1] + pad + find.size[1] * d];
            let side = ui.size("icon")[0];
            ui.icon([line[0], line[1], line[0] + side, line[3]], Icon::Search, "chat_target_find");
            let text = [line[0] + side + find.padding * d, line[1], line[2], line[3]];
            if self.search.as_deref().is_some_and(str::is_empty) {
                ui.label(text, "找白板…", "input_hint");
            }
            self.field = Some(text);
            let names: Vec<String> = self.rows.iter().map(|(_, n)| n.clone()).collect();
            ui.list(id("target-rows"), [panel[0] + pad, line[3], panel[2] - pad, panel[3] - pad], names.len(), None, &|i| names[i].clone());
            ui.claim(panel);
            keep.push(panel);
            self.panel = Some(panel);
        }
        if self.menu.rect().is_some() || self.panel.is_some() {
            ui.away(id("target"), &keep);
        }
    }

    /// 这一帧的事件：点星芒片开 / 收菜单，点 × 清掉目标，菜单和列表里选了就换目标。here：眼前这块白板（只有白板页给）。
    pub fn handle(&mut self, events: &[Event], here: Option<Id>, target: &mut Target) {
        let is = |e: &Event, name: &str| matches!(e, Event::Clicked(i) if *i == id(name));
        if let Some((pick, ())) = self.menu.handle(events) {
            match pick {
                Pick::New => *target = Target::NewDemo,
                Pick::Here(b) => *target = Target::Board(b),
                Pick::Main => *target = Target::Main,
                Pick::More => {
                    self.search = Some(String::new());
                    self.focus = true;
                }
            }
            return;
        }
        for e in events {
            if is(e, "target") {
                if self.open() {
                    self.close();
                } else if let Some(chip) = self.chip {
                    self.open_menu(chip, here, *target);
                }
            } else if matches!(e, Event::Clicked(i) if *i == id("target").part("x")) {
                *target = Target::Session;
                self.close();
            } else if matches!(e, Event::Picked(i, 0) if *i == id("target").part("away")) {
                self.close();
            } else if let Event::Picked(i, k) = *e
                && i == id("target-rows")
                && let Some((t, _)) = self.rows.get(k)
            {
                *target = *t;
                self.close();
            }
        }
    }

    fn open_menu(&mut self, chip: Rect, here: Option<Id>, current: Target) {
        let row = |act, icon, label: &str, on: bool| Row { act, icon: Some(icon), label: label.into(), selected: on };
        let mut rows = vec![row(Pick::New, Icon::Spark, "新演示白板", current == Target::NewDemo)];
        if let Some(h) = here {
            rows.push(row(Pick::Here(h), Icon::Frame, "这块白板", current == Target::Board(h)));
        }
        rows.push(row(Pick::Main, Icon::Home, "主白板", current == Target::Main));
        rows.push(row(Pick::More, Icon::More, "全部白板", false));
        // 锚在片的左上角：放不下下面（片贴着输入框）就翻到上面。
        self.menu.open([chip[0], chip[1], chip[0], chip[1]], column(rows), None, ());
    }

    pub fn close(&mut self) {
        self.menu.close();
        self.search = None;
        self.panel = None;
    }

    /// egui 那一趟：列表开着时把字打进搜索行。
    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, dpr: f32) {
        let (Some(rect), Some(query)) = (self.field, self.search.as_mut()) else { return };
        let resp = line_field(ctx, "chat-target-find-area", rect, theme, dpr, "chat_target_find", |ui, size| ui.add_sized(size, bare(egui::TextEdit::singleline(query)).id(egui::Id::unique("chat-target-find"))));
        if std::mem::take(&mut self.focus) {
            crate::egui_layer::grab(&resp);
        }
    }
}
