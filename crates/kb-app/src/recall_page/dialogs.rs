//! 闪卡页的两个原生弹窗：
//! - `Prompt`：新建卡包 / 重命名卡包（kb-ui 面板 + egui 单行输入，回车确认、Esc 取消）。
//! - `Picker`：从已有白板卡片 / 笔记里搜索并点选加入当前卡包（复用搜索浮层的样式和行控件）。

use kb_domain::{Id, Snapshot, deck::{self, Decks, Mark}};
use kb_scene::draw::Rect;
use kb_theme::Theme;
use kb_ui::{Event, Flags, Found, Icon, Input, Ui, geom::contains};

use crate::{
    egui_layer::{bare, focus_once, line_field},
    search::marks,
};

use super::{DeckKey, id};

/// 卡包起名 / 改名弹窗的意图。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    CreateDeck,
    CreateSubDeck(Id),
    RenameDeck(Id),
}

pub struct Prompt {
    pub kind: PromptKind,
    pub text: String,
    fresh: bool,
    input_rect: Rect,
    pub submit: bool,
    pub cancel: bool,
}

impl Prompt {
    pub fn create_deck() -> Self {
        Self { kind: PromptKind::CreateDeck, text: String::new(), fresh: true, input_rect: [0.0; 4], submit: false, cancel: false }
    }

    pub fn create_sub_deck(parent: Id) -> Self {
        Self { kind: PromptKind::CreateSubDeck(parent), ..Self::create_deck() }
    }

    pub fn rename_deck(deck: Id, title: String) -> Self {
        Self { kind: PromptKind::RenameDeck(deck), text: title, fresh: true, input_rect: [0.0; 4], submit: false, cancel: false }
    }

    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, win: [f32; 2], input: &Input, pointer: Option<[f32; 2]>, d: f32) {
        let (panel, inp, group, btn) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("button", &[]));
        let veil = [0.0, 0.0, win[0], win[1]];
        ui.pop(id("prompt_pop"), Some((veil, "search_veil")), |ui| {
            ui.claim(veil);

            let w = (panel.size[0] * d).min(win[0] - 2.0 * panel.padding * d);
            let pad = inp.padding * d;
            let gh = group.size[1] * d;
            let ih = inp.size[1] * d;
            let bh = btn.size[1] * d;
            let total_h = gh + ih + pad + bh + pad;
            let left = (win[0] - w) / 2.0;
            let top = win[1] * theme.ui.search_at.top;
            let box_r = [left, top, left + w, top + total_h];

            ui.surface(id("prompt_panel"), box_r, "search");
            let heading = match self.kind {
                PromptKind::CreateDeck => "新建卡包",
                PromptKind::CreateSubDeck(_) => "新建子卡包",
                PromptKind::RenameDeck(_) => "重命名卡包",
            };
            ui.label([left + pad, top, left + w - pad, top + gh], heading, "search_group");
            let in_r = [left, top + gh, left + w, top + gh + ih];
            ui.surface(id("prompt_in"), in_r, "search_input");
            self.input_rect = [in_r[0] + pad, in_r[1], in_r[2] - pad, in_r[3]];

            let bw = btn.size[0] * d;
            let by = in_r[3] + pad;
            let ok_r = [left + w - pad - bw, by, left + w - pad, by + bh];
            let cancel_r = [ok_r[0] - pad / 2.0 - bw, by, ok_r[0] - pad / 2.0, by + bh];
            ui.button_as(id("prompt_cancel"), cancel_r, None, "取消", "button", Flags::default());
            ui.button_as(id("prompt_ok"), ok_r, None, "确定", "recall_start", Flags { disabled: self.text.trim().is_empty(), ..Flags::default() });

            if input.pressed && pointer.is_some_and(|q| !contains(box_r, q)) {
                ui.emit(Event::Clicked(id("prompt_cancel")));
            }
            box_r
        });
    }

    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("prompt_ok") => self.submit = true,
                Event::Clicked(i) if i == id("prompt_cancel") => self.cancel = true,
                _ => {}
            }
        }
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, d: f32) {
        if self.input_rect[2] <= self.input_rect[0] {
            return;
        }
        let hint = "输入卡包名称，回车确认...";
        let resp = line_field(ctx, "recall_prompt", self.input_rect, theme, d, "search_input", |ui, size| {
            ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.text).hint_text(hint)))
        });
        focus_once(&resp, &mut self.fresh);
        let active = resp.has_focus() || resp.lost_focus();
        if active && ctx.input(|i| i.key_pressed(egui::Key::Enter)) && !self.text.trim().is_empty() {
            self.submit = true;
        } else if active && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cancel = true;
        }
    }
}

/// 选卡弹层一行摘要取正文开头这么多字（一行放不下的由控件截）。
const SNIPPET_CHARS: usize = 60;

/// 从已有笔记 / 白板卡片中挑选加入卡包的弹窗。
pub struct Picker {
    pub deck: DeckKey,
    pub title: String,
    pub query: String,
    fresh: bool,
    input_rect: Rect,
    /// 当前显示的候选列表（每项：节点 id、是否已属于本包、是否属于其他卡包）。
    hits: Vec<(Id, bool, bool)>,
    /// 后台搜索线程：按（快照版本、搜索词、目标卡包、最大行数）异步筛选，打字不阻塞界面线程。
    work: crate::background::Keyed<(u64, String, DeckKey, usize), (Vec<(Id, bool, bool)>, usize)>,
    cache_key: Option<(u64, String, DeckKey, usize)>,
    asked_key: Option<(u64, String, DeckKey, usize)>,
    total: usize,
    pub close: bool,
}

impl Picker {
    pub fn open(deck: DeckKey, title: String) -> Self {
        Self { deck, title, query: String::new(), fresh: true, input_rect: [0.0; 4], hits: Vec::new(), work: Default::default(), cache_key: None, asked_key: None, total: 0, close: false }
    }

    /// 画选卡弹窗；返回后台是否仍在筛选（为真时调用方继续请求重画，算好即刷新）。
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, snap: &std::sync::Arc<Snapshot>, win: [f32; 2], input: &Input, pointer: Option<[f32; 2]>, d: f32) -> bool {
        let (panel, inp, group, row, btn) = (theme.ui_style("search", &[]), theme.ui_style("search_input", &[]), theme.ui_style("search_group", &[]), theme.ui_style("search_row", &[]), theme.ui_style("button", &[]));
        let veil = [0.0, 0.0, win[0], win[1]];
        ui.pop(id("pick_pop"), Some((veil, "search_veil")), |ui| {
            ui.claim(veil);

            let pad = inp.padding * d;
            let inset = pad - row.padding * d;
            let (gh, rh) = (group.size[1] * d, row.size[1] * d);
            let room = panel.size[1] - inp.size[1] - group.size[1] - (inp.padding - row.padding);
            let max_rows = (room / row.size[1]).floor().max(1.0) as usize;

            let want = (snap.rev, self.query.trim().to_lowercase(), self.deck, max_rows);
            if self.cache_key.as_ref() != Some(&want) && self.asked_key.as_ref() != Some(&want) {
                let (s, q, deck) = (snap.clone(), want.1.clone(), self.deck);
                self.asked_key = Some(want.clone());
                self.work.submit(want.clone(), move || {
                    let decks = Decks::read(&s);
                    let mut cands: Vec<(u32, Id, bool, bool)> = s
                        .nodes
                        .values()
                        .filter(|n| n.kind != deck::KIND && !n.status.retired())
                        .filter_map(|n| {
                            let score = crate::search::fuzzy_score(&n.title, &n.body, &q)?;
                            let is_card = deck::mark(&s, n) == Some(Mark::Card);
                            let home = decks.home(&s, n.id);
                            let in_here = is_card && home == deck;
                            let in_other = is_card && home != deck;
                            Some((score, n.id, in_here, in_other))
                        })
                        .collect();
                    cands.sort_by_key(|&(score, nid, in_here, _)| (in_here, std::cmp::Reverse(score), std::cmp::Reverse(nid)));
                    let total = cands.len();
                    cands.truncate(max_rows);
                    (cands.into_iter().map(|(_, nid, in_here, in_other)| (nid, in_here, in_other)).collect(), total)
                });
            }
            if let Some((hits, total)) = self.work.take(&want) {
                self.hits = hits;
                self.total = total;
                self.cache_key = Some(want);
                self.asked_key = None;
            }
            let total = self.total;

            let w = (panel.size[0] * d).min(win[0] - 2.0 * panel.padding * d);
            let left = (win[0] - w) / 2.0;
            let top = win[1] * theme.ui.search_at.top;
            let in_r = [left, top, left + w, top + inp.size[1] * d];
            let icon = theme.ui_style("icon", &[]).size[0] * d;
            self.input_rect = [in_r[0] + pad + icon + pad / 2.0, in_r[1], in_r[2] - pad - btn.size[0] * d, in_r[3]];
            let group_r = [left + inset, in_r[3], left + w - inset, in_r[3] + gh];
            let rows_bottom = group_r[3] + self.hits.len().max(1) as f32 * rh;
            let panel_r = [left, top, left + w, rows_bottom + inset];

            ui.surface(id("pick_panel"), panel_r, "search");
            ui.surface(id("pick_in"), in_r, "search_input");
            ui.icon([in_r[0] + pad, in_r[1], in_r[0] + pad + icon, in_r[3]], Icon::Search, "search_group");
            let bh = btn.size[1] * d;
            let bw = btn.size[0] * d;
            let by = (in_r[1] + in_r[3] - bh) / 2.0;
            ui.button_as(id("pick_done"), [in_r[2] - pad - bw, by, in_r[2] - pad, by + bh], None, "完成", "button", Flags::default());

            let label = format!("点击卡片加入「{}」 · 共 {} 张", self.title, total);
            ui.label(group_r, &label, "search_group");

            if self.hits.is_empty() {
                ui.label([left + pad, group_r[3], left + w - pad, group_r[3] + rh], "没有找到匹配的笔记或白板卡片", "search_group");
            } else {
                for (i, &(nid, in_here, in_other)) in self.hits.iter().enumerate() {
                    let Some(n) = snap.nodes.get(&nid) else { continue };
                    let r = [left + inset, group_r[3] + i as f32 * rh, left + w - inset, group_r[3] + (i + 1) as f32 * rh];
                    let (title, fade) = theme.shown_title(&n.title);
                    let (text, file) = kb_command::card_face(&n.body, SNIPPET_CHARS);
                    let snippet = if !text.is_empty() { text } else { file.unwrap_or_default() };
                    let snippet = snippet.as_str();
                    let (tm, sm) = (marks(title, &self.query), marks(snippet, &self.query));
                    let tag = if in_here { "已在本包" } else if in_other { "已在其他包" } else { "" };
                    let ic = if in_here { Icon::Check } else { Icon::Doc };
                    ui.search_row(id("pick_row").child(i), r, ic, &Found { title, title_fade: fade, snippet, title_marks: &tm, snippet_marks: &sm, tag, tag_color: None }, in_here);
                }
            }

            if input.pressed && pointer.is_some_and(|q| !contains(panel_r, q)) {
                ui.emit(Event::Clicked(id("pick_done")));
            }
            panel_r
        });
        self.work.busy()
    }

    /// 返回用户点了哪张要加入的卡片（已在本包的忽略，可连点多张）。
    pub fn handle(&mut self, events: &[Event]) -> Vec<Id> {
        let mut added = Vec::new();
        for e in events {
            match *e {
                Event::Clicked(i) if i == id("pick_done") => self.close = true,
                Event::Clicked(i) => {
                    if let Some(&(nid, in_here, _)) = (0..self.hits.len()).find(|&k| i == id("pick_row").child(k)).and_then(|k| self.hits.get(k))
                        && !in_here
                    {
                        added.push(nid);
                    }
                }
                _ => {}
            }
        }
        added
    }

    pub fn field(&mut self, ctx: &egui::Context, theme: &Theme, d: f32) {
        if self.input_rect[2] <= self.input_rect[0] {
            return;
        }
        let resp = line_field(ctx, "recall_picker", self.input_rect, theme, d, "search_input", |ui, size| {
            ui.add_sized(size, bare(egui::TextEdit::singleline(&mut self.query).hint_text("搜索白板卡片或笔记，点击加入...")))
        });
        focus_once(&resp, &mut self.fresh);
        let active = resp.has_focus() || resp.lost_focus();
        if active && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close = true;
        }
    }
}
