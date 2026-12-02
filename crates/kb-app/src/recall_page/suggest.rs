//! 闪卡页的待收卡入口（design/recall.md「AI 出的卡」）：顶行「今日复习」左边一枚小钮（星芒 + 待收张数，悬停出名），
//! 点开一列和聊天栏同一份小纸条（kb-ui `suggest_strip`）：每张两枚图标钮收下 / 不要，多于一张时最上有"全部收下"。
//! 数来自卡包清单（`decks` 回答里每包的 suggested），列表的行来自当前快照；收下、不要都走命令（一次 batch、可撤销），不另记状态。

use kb_domain::{Id, deck::{self, Mark}};
use kb_scene::draw::Rect;
use kb_ui::{Event, Flags, Icon, SuggestRow, Ui, geom::contains};
use serde_json::json;

use super::{Recall, grid, id};
use crate::{ops::Request, overlays::{Effect, PageIn}};

/// 待收清单的控件 id（条的钮发 Picked(这个.part("yes" | "no" | "all"), 第几条)）。
fn list_id() -> kb_ui::Id {
    id("pending_list")
}

impl Recall {
    /// 顶行里的小钮：放在 `left`（今日复习钮的矩形）左边，没有待收的卡就不出。
    pub(super) fn suggest_chip(&mut self, ui: &mut Ui, f: &PageIn, left: Rect) {
        let n = self.decks.suggested_total();
        self.suggest_chip = None;
        if n == 0 {
            self.suggest_open = false;
            return;
        }
        let (theme, d) = (f.theme, f.dpr);
        let label = n.to_string();
        let style = theme.ui_style("recall_filter", &[]);
        let (w, h) = (grid::button_width(ui, theme, &mut self.measure, "recall_filter", &label, d), style.size[1] * d);
        let mid = (left[1] + left[3]) / 2.0;
        let r = [left[0] - style.size[0] * d - w, mid - h / 2.0, left[0] - style.size[0] * d, mid + h / 2.0];
        ui.button_as(id("pending"), r, Some(Icon::Spark), &label, "recall_filter", Flags { selected: self.suggest_open, ..Flags::default() });
        let tag = ui.size("toolbar_tag")[1];
        ui.hover_tag(id("pending").part("tag"), r, [(r[0] + r[2]) / 2.0, r[3] + tag], theme.toolbar.tag("cards_suggested"), "toolbar_tag", &mut self.measure);
        self.suggest_chip = Some(r);
    }

    /// 开着时画清单（最顶层，和菜单同一层）；点清单外面收起。
    pub(super) fn suggest_list(&mut self, ui: &mut Ui, f: &PageIn) {
        let Some(chip) = self.suggest_chip.filter(|_| self.suggest_open) else { return };
        let (theme, d) = (f.theme, f.dpr);
        if self.suggest_cache.as_ref().is_none_or(|(rev, _)| *rev != f.snap.rev) {
            let pending = deck::cards(f.snap).into_iter().filter(|(_, m)| *m == Mark::Suggested).filter_map(|(n, _)| Some((n, f.snap.nodes.get(&n)?.title.clone()))).collect();
            self.suggest_cache = Some((f.snap.rev, pending));
        }
        let pending = &self.suggest_cache.as_ref().expect("上面刚填").1;
        self.suggest_nodes = pending.iter().map(|(n, _)| *n).collect();
        let rows: Vec<SuggestRow> = pending.iter().map(|(_, t)| SuggestRow { title: t, accepted: false }).collect();
        let total = rows.len();
        let card = theme.ui_style("chat_ref", &[]);
        let width = theme.ui_style("recall_side", &[]).size[0] * d;
        let x = (chip[2] - width).max(f.area[0]);
        let top = chip[3] + card.band * d;
        // 放得下几行（总条也占一行）；总条数全部待收的，「全部收下」收全部。
        let fit = (((f.area[3] - top) / d + card.band) / (card.size[1] + card.band)).floor().max(1.0) as usize;
        let shown = total.min(fit.saturating_sub(usize::from(total > 1)).max(1));
        let rows = &rows[..shown];
        let h = kb_ui::suggest_height_of(&card, rows, total) * d;
        if f.input.pressed && let Some(q) = f.pointer && !contains(chip, q) && !contains([x, top, x + width, top + h], q) {
            self.suggest_open = false;
            return;
        }
        ui.claim([x, top, x + width, top + h]);
        ui.suggest_strip_of(list_id(), [x, top], width, rows, total, 1.0, &mut self.measure);
    }

    /// 点了清单的钮或小钮。
    pub(super) fn suggest_event(&mut self, e: &Event) {
        let nodes = &self.suggest_nodes;
        let (verdict, picked): (bool, Vec<Id>) = match *e {
            Event::Clicked(i) if i == id("pending") => {
                self.suggest_open = !self.suggest_open;
                return;
            }
            Event::Picked(i, k) if i == list_id().part("yes") => (true, nodes.get(k).copied().into_iter().collect()),
            Event::Picked(i, k) if i == list_id().part("no") => (false, nodes.get(k).copied().into_iter().collect()),
            Event::Picked(i, _) if i == list_id().part("all") => (true, nodes.clone()),
            _ => return,
        };
        if picked.is_empty() {
            return;
        }
        let name = if verdict { "accept_card" } else { "reject_card" };
        let commands: Vec<_> = picked.iter().map(|n| json!({ "name": name, "args": { "node": n } })).collect();
        self.send(Request::Act("batch", json!({ "commands": commands })));
        self.effects.push(Effect::Notice(if verdict { "已收下" } else { "已删除" }.into()));
    }
}
