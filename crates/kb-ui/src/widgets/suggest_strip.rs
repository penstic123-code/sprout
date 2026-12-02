//! AI 出的待收闪卡：一组小纸条（`chat_ref`），每条左边卡图标 + 问题，右边两枚图标钮（✕ 不要、✓ 收下，悬停出名）；
//! 待收的多于一张时最上面多一条总条，右边一枚"全部收下"。收下的那条没有钮、只留一枚淡勾，不要的 / 已不在的由调用方不放进来。
//! 聊天栏（chat_list.rs）和闪卡页的待收清单用同一份。点钮发 Picked(id.part("yes" | "no"), 第几条)、Picked(id.part("all"), 0)；
//! 状态一概来自调用方给的行（它从快照算），这里不记。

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

/// 总条要不要：待收的多于一张。
fn head(pending: usize) -> bool {
    pending > 1
}

/// 待收的张数（没收下的行）。
pub fn pending_of(rows: &[SuggestRow]) -> usize {
    rows.iter().filter(|r| !r.accepted).count()
}

/// 整组的高（排版单位）：每条 size[1]，条之间 band；没有行是 0。
pub fn suggest_height(card: &NodeStyle, rows: &[SuggestRow]) -> f32 {
    suggest_height_of(card, rows, pending_of(rows))
}

/// 同上，总条的张数由调用方给。
pub fn suggest_height_of(card: &NodeStyle, rows: &[SuggestRow], pending: usize) -> f32 {
    let n = rows.len() + usize::from(head(pending));
    if n == 0 { 0.0 } else { n as f32 * card.size[1] + (n - 1) as f32 * card.band }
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
        let strip = NodeStyle { opacity: c.opacity * fade_by, ..c.clone() };
        let side = self.size("chat_tool_button");
        let ic = self.size("icon")[0];
        let pad = c.padding * d;
        let (h, stride) = (c.size[1] * d, (c.size[1] + c.band) * d);
        let all = head(pending);
        let mut y = origin[1];
        // 一条的外壳：画底，返回条的矩形。
        let shell = |ui: &mut Ui, key: Id, y: f32| -> Rect {
            let r = [origin[0], y, origin[0] + width, y + h];
            ui.draw_box(key, r, &strip);
            r
        };
        // 一枚图标钮压在条上：右缘 right，发 Picked(event, i)，悬停出 tag 名。
        let button = |ui: &mut Ui, bid: Id, r: Rect, right: f32, icon: Icon, tag: &str, event: Id, i: usize, m: &mut dyn Measure| {
            let b = [right - side[0], (r[1] + r[3] - side[1]) / 2.0, right, (r[1] + r[3] + side[1]) / 2.0];
            let (resp, drawn, s) = ui.pressable(bid, b, "chat_tool_button", Flags::default());
            ui.draw_icon(icon, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
            let tag_h = ui.size("toolbar_tag")[1];
            let text = ui.theme.toolbar.tag(tag).to_string();
            ui.hover_tag(bid.part("tag"), b, [(b[0] + b[2]) / 2.0, b[3] + tag_h], &text, "toolbar_tag", m);
            if resp.clicked {
                ui.emit(Event::Picked(event, i));
            }
            b[0]
        };
        let title = |ui: &mut Ui, r: Rect, right: f32, text: &str, icon: bool| {
            let at = r[0] + pad + c.lead.width * d;
            if icon {
                let g = [at, (r[1] + r[3] - ic) / 2.0, at + ic, (r[1] + r[3] + ic) / 2.0];
                ui.draw_icon(Icon::Card, g, fade(c.title.color.0, c.title.opacity * strip.opacity));
            }
            let lead = pad + c.lead.width * d + if icon { ic + pad / 2.0 } else { 0.0 };
            let (shown, f) = ui.theme.shown_title(text);
            let style = kb_theme::TextStyle { opacity: c.title.opacity * fade_by, ..c.title };
            ui.draw_text([r[0] + lead, r[1], right - pad / 2.0, r[3]], 0.0, shown, &style, strip.opacity * f, Align::Start);
        };
        if all {
            let r = shell(self, id.part("head"), y);
            let left = button(self, id.part("all"), r, r[2] - pad / 2.0, Icon::Pick, "accept_all", id.part("all"), 0, m);
            title(self, r, left, &format!("待收 {pending}"), true);
            y += stride;
        }
        for (i, row) in rows.iter().enumerate() {
            let r = shell(self, id.child(i), y);
            let right = if row.accepted {
                let g = [r[2] - pad - ic, (r[1] + r[3] - ic) / 2.0, r[2] - pad, (r[1] + r[3] + ic) / 2.0];
                self.draw_icon(Icon::Check, g, fade(c.tag.color.0, c.tag.opacity * strip.opacity));
                g[0]
            } else {
                let yes = button(self, id.child(i).part("yes"), r, r[2] - pad / 2.0, Icon::Check, "accept_card", id.part("yes"), i, m);
                button(self, id.child(i).part("no"), r, yes, Icon::Close, "reject_card", id.part("no"), i, m)
            };
            title(self, r, right, row.title, true);
            y += stride;
        }
        (y - origin[1] - (c.band * d)).max(0.0)
    }
}
