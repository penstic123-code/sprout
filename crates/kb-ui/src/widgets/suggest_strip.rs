//! 聊天里的 AI 闪卡草稿，同一轮放在一张纸上。点击题目预览，右侧加入或删除。
//! 操作事件带行号，状态从调用方传入的最新快照取得。

use kb_theme::NodeStyle;

use crate::{
    Event, Flags, Icon, Id, Measure, Ui,
    paint::fade,
};
use kb_scene::draw::{Align, Rect};

/// 一条：问题标题；accepted = 已收下（不再有钮）。
#[derive(Clone, Copy, Debug)]
pub struct SuggestRow<'a> {
    pub title: &'a str,
    pub accepted: bool,
}

/// 最多放两行题目，命中区与排版高度共用此值。
fn row_height(card: &NodeStyle) -> f32 {
    card.size[1].max(card.title.line(1.0) * 2.0)
}

/// 待收的张数（没收下的行）。
pub fn pending_of(rows: &[SuggestRow]) -> usize {
    rows.iter().filter(|r| !r.accepted).count()
}

/// 整组的高（排版单位）。没有草稿或已加入的卡片时不占位置。
pub fn suggest_height(card: &NodeStyle, rows: &[SuggestRow]) -> f32 {
    suggest_height_of(card, rows, pending_of(rows))
}

/// 同上，总条的张数由调用方给。
pub fn suggest_height_of(card: &NodeStyle, rows: &[SuggestRow], pending: usize) -> f32 {
    if rows.is_empty() { return 0.0; }
    let header = if pending > 1 { card.size[1] + card.band } else { 0.0 };
    header + (row_height(card) + card.band) * rows.len() as f32
}

impl Ui<'_> {
    /// 在 origin（左上，物理像素）画这一组，宽 width（物理像素）；返回占的高（物理像素）。
    pub fn suggest_strip(&mut self, id: Id, origin: [f32; 2], width: f32, rows: &[SuggestRow], fade_by: f32, m: &mut dyn Measure) -> f32 {
        self.suggest_strip_of(id, origin, width, rows, pending_of(rows), fade_by, m)
    }

    /// 同上，总条的张数由调用方给（列表放不下被截短时，总条仍数全部待收的）。
    #[allow(clippy::too_many_arguments)]
    pub fn suggest_strip_of(&mut self, id: Id, origin: [f32; 2], width: f32, rows: &[SuggestRow], pending: usize, fade_by: f32, m: &mut dyn Measure) -> f32 {
        let d = self.dpr;
        let c = self.look("chat_ref", 0);
        let total = suggest_height_of(&c, rows, pending) * d;
        if total <= 0.0 || width <= 0.0 { return 0.0; }
        let mut strip = NodeStyle { opacity: c.opacity * fade_by, ..c.clone() };
        strip.lead.width = 0.0;
        let side = self.size("chat_tool_button");
        let ic = self.size("icon")[0];
        let pad = c.padding * d;
        let gap = c.band * d;
        let h = row_height(&c) * d;
        let end = origin[0] + width;
        let mut y = origin[1];
        // 一枚图标钮压在条上：右缘 right，发 Picked(event, i)，悬停出 tag 名。
        let button = |ui: &mut Ui, bid: Id, r: Rect, right: f32, icon: Icon, tag: &str, event: Id, i: usize, m: &mut dyn Measure| {
            let b = [right - side[0], (r[1] + r[3] - side[1]) / 2.0, right, (r[1] + r[3] + side[1]) / 2.0];
            let (resp, drawn, s) = ui.pressable(bid, b, "chat_tool_button", Flags::default());
            ui.draw_icon(icon, drawn, fade(s.title.color.0, s.title.opacity * s.opacity * fade_by));
            let tag_h = ui.size("toolbar_tag")[1];
            let text = ui.theme.toolbar.tag(tag).to_string();
            ui.hover_tag(bid.part("tag"), b, [(b[0] + b[2]) / 2.0, b[3] + tag_h], &text, "toolbar_tag", m);
            if resp.clicked {
                ui.emit(Event::Picked(event, i));
            }
            b[0]
        };
        // 批量操作和题目分开。没有多张草稿就省去标题栏。
        if pending > 1 {
            let bh = c.size[1] * d;
            let w = self.labelled_width("chat_tool_button", "全部");
            let b = [end - w, y + (bh - side[1]) / 2.0, end, y + (bh + side[1]) / 2.0];
            let key = id.part("all");
            let (resp, r, s) = self.pressable(key, b, "chat_tool_button", Flags::default());
            let left = r[0] + s.padding * d;
            let alpha = s.opacity * fade_by;
            self.draw_icon(Icon::Plus, [left, r[1], left + ic, r[3]], fade(s.title.color.0, s.title.opacity * alpha));
            self.draw_text([left + ic + s.padding * d / 2.0, r[1], r[2], r[3]], 0.0, "全部", &s.title, alpha, Align::Start);
            let label = self.theme.toolbar.tag("accept_all").to_string();
            self.hover_tag(key.part("tag"), b, [(b[0] + b[2]) / 2.0, b[3] + self.size("toolbar_tag")[1]], &label, "toolbar_tag", m);
            if resp.clicked { self.emit(Event::Picked(key, 0)); }
            self.draw_text([origin[0], y, b[0], y + bh], 0.0, &format!("AI 草稿 {pending}"), &s.title, alpha, Align::Start);
            y += bh + gap;
        }
        self.draw_box(id.part("paper"), [origin[0], y, end, origin[1] + total], &strip);
        y += gap / 2.0;
        for (i, row) in rows.iter().enumerate() {
            let r = [origin[0], y, end, y + h];
            let right = if row.accepted {
                let g = [r[2] - pad - ic, (r[1] + r[3] - ic) / 2.0, r[2] - pad, (r[1] + r[3] + ic) / 2.0];
                self.draw_icon(Icon::Check, g, fade(c.tag.color.0, c.tag.opacity * strip.opacity));
                g[0]
            } else {
                let yes = button(self, id.child(i).part("yes"), r, r[2] - pad / 2.0, Icon::Check, "accept_card", id.part("yes"), i, m);
                button(self, id.child(i).part("no"), r, yes, Icon::Close, "reject_card", id.part("no"), i, m)
            };
            let area = [r[0], r[1], right, r[3]];
            if self.interact(id.child(i).part("open"), area, true).clicked {
                self.emit(Event::Picked(id.part("open"), i));
            }
            let (shown, opacity) = self.theme.shown_title(row.title);
            let mut t = c.title.clone();
            let mut text_box = [r[0] + pad, r[1], right - pad / 2.0, r[3]];
            if crate::fit(m, &self.theme.global.font, &t, shown, d) > text_box[2] - text_box[0] {
                t.max_lines = 2.0;
                text_box[1] += (h - 2.0 * t.line(d)) / 2.0;
            }
            if row.accepted { t.color = c.tag.color; }
            self.draw_text(text_box, 0.0, shown, &t, strip.opacity * opacity, Align::Start);
            y += h + gap;
        }
        total
    }
}
