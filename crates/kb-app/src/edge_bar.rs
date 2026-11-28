//! 建议关系线上的悬停按钮（kb-ui 画）：鼠标停在一条建议线上，线的中点出一块小底，里面确认、拒绝两个图标；
//! 这条关系有给人看的理由（`Relation::reason`）时，理由写在按钮左边，最多 `[ui.edge_reason]` 的行数，写不下末尾 …。
//! 只摆控件、把点了什么变成意图；线在哪由白板给（kb-scene edge_hit），写库交给命令线程。
//! 摆在 `layers::LINES` 这一层（和提议框按钮、调色盘同层）。

use kb_domain::{Id, RelationStatus};
use kb_scene::{Board, draw::Rect, edge_hit::EdgeKey};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Layer, Ui, flow::flow, font_of, id::Id as UiId, markdown::Mark};

use crate::{layers::LINES, measure::Measure};

pub enum Intent {
    Confirm(EdgeKey),
    Reject(EdgeKey),
    /// 跳转到这条连线另一端（离视野中心更远）的卡片位置。
    Jump(Id),
    Note(EdgeKey),
    Delete(EdgeKey),
}

#[derive(Clone)]
enum Shown {
    Suggested(EdgeKey, [f32; 2], String),
    Selected(EdgeKey, [f32; 2], Id),
}

#[derive(Default)]
pub struct EdgeBar {
    /// 正在给哪条线出按钮（建议线悬停出确认 / 拒绝；选中的确认线出命名 / 删除）。
    shown: Option<Shown>,
    measure: Measure,
}

fn id(name: &str) -> UiId {
    UiId::new("edge_bar").part(name)
}

/// 理由按字块宽排成行，最多 max_lines 行；放不下时最后一行裁到加得下 …。
fn wrap(m: &mut Measure, theme: &Theme, reason: &str) -> Vec<String> {
    if reason.is_empty() {
        return Vec::new();
    }
    let rs = theme.ui_style("edge_reason", &[]);
    let (t, width, rows) = (&rs.title, rs.size[0], (rs.title.max_lines.round() as usize).max(1));
    let font = font_of(t, &theme.global.font);
    let all = flow(&[(Mark::Plain, reason.to_string())], width, font, &|_| (t.size, t.weight, t.tracking), m);
    let mut lines: Vec<String> = all.lines.iter().map(|l| l.iter().map(|s| s.text.as_str()).collect::<String>().trim_end().to_string()).filter(|l| !l.is_empty()).collect();
    if lines.len() > rows {
        lines.truncate(rows);
        let last = lines.last_mut().expect("至少一行");
        while !last.is_empty() && kb_ui::Measure::width(m, &format!("{last}…"), font, t.size, t.weight, t.tracking) > width {
            last.pop();
        }
        last.push('…');
    }
    lines
}

impl EdgeBar {
    /// cursor：鼠标位置（拖动中是 None）。建议线悬停出确认 / 拒绝；选中的已确认线（未在写批注时）在线中点上方出跳转箭头 / 命名 / 删除。
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, ui: &mut Ui, theme: &Theme, board: &Board, area: Rect, cursor: Option<[f32; 2]>, selected: Option<&EdgeKey>, editing_note: bool, d: f32) {
        let top = cursor.map(|p| ui.top(p));
        let keep_suggested = top == Some(LINES) && matches!(self.shown, Some(Shown::Suggested(..)));
        if !keep_suggested {
            let on_board = cursor.filter(|_| top == Some(Layer::BASE));
            let suggested = on_board
                .filter(|p| board.index().top(*p).is_none())
                .and_then(|p| board.hits().edges.near(p))
                .filter(|l| board.hits().edges.relation(l).status == RelationStatus::Suggested)
                .map(|l| {
                    let r = board.hits().edges.relation(l);
                    Shown::Suggested(EdgeKey::of(r), l.mid(), r.reason().unwrap_or_default().to_string())
                });
            self.shown = suggested.or_else(|| {
                let key = selected.filter(|_| !editing_note)?;
                let line = board.hits().edges.lines.iter().find(|l| key.is(board.hits().edges.relation(l)))?;
                let c = [(area[0] + area[2]) / 2.0, (area[1] + area[3]) / 2.0];
                let d0 = (line.ends[0][0] - c[0]).hypot(line.ends[0][1] - c[1]);
                let d1 = (line.ends[1][0] - c[0]).hypot(line.ends[1][1] - c[1]);
                let target = if d0 > d1 { key.from } else { key.to };
                Some(Shown::Selected(key.clone(), line.mid(), target))
            });
        }
        let Some(shown) = &self.shown else { return };
        let btn = ui.size("edge_button").map(|v| v * d);
        let pad = theme.ui_style("edge_actions", &[]).padding * d;
        match shown {
            Shown::Suggested(_, m, reason) => {
                let m = *m;
                let lines = wrap(&mut self.measure, theme, reason);
                let rs = theme.ui_style("edge_reason", &[]);
                let line_h = rs.title.line(d);
                let text = if lines.is_empty() { [0.0, 0.0] } else { [rs.size[0] * d, line_h * lines.len() as f32] };
                // 字块左边留 edge_reason 的 padding，和按钮之间也隔这么多。
                let gap = if lines.is_empty() { 0.0 } else { rs.padding * d };
                let (w, h) = (gap + text[0] + gap + btn[0] * 2.0 + pad * 3.0, btn[1].max(text[1]) + pad * 2.0);
                let back = [m[0] - w / 2.0, m[1] - h / 2.0, m[0] + w / 2.0, m[1] + h / 2.0];
                ui.surface(id("back"), back, "edge_actions");
                for (i, line) in lines.iter().enumerate() {
                    let top = back[1] + (h - text[1]) / 2.0 + line_h * i as f32;
                    // label 自己在左右各留 padding（= gap），所以格子连两边的空隙一起给。
                    ui.label([back[0], top, back[0] + gap + text[0] + gap, top + line_h], line, "edge_reason");
                }
                let ok_x = back[0] + gap + text[0] + gap + pad;
                let ok_y = m[1] - btn[1] / 2.0;
                let ok = [ok_x, ok_y, ok_x + btn[0], ok_y + btn[1]];
                let no = [ok[2] + pad, ok[1], ok[2] + pad + btn[0], ok[3]];
                ui.icon_button_as(id("confirm"), ok, Icon::Check, "edge_button", Flags::default());
                ui.icon_button_as(id("reject"), no, Icon::Close, "edge_button", Flags::default());
                ui.claim(back);
            }
            Shown::Selected(_, m, _) => {
                let m = *m;
                let (w, h) = (btn[0] * 3.0 + pad * 4.0, btn[1] + pad * 2.0);
                // 浮在线中点上方，不挡住线上的批注和弯线把手。
                let cy = m[1] - h / 2.0 - pad * 3.0;
                let back = [m[0] - w / 2.0, cy - h / 2.0, m[0] + w / 2.0, cy + h / 2.0];
                ui.surface(id("back"), back, "edge_actions");
                let jump = [back[0] + pad, back[1] + pad, back[0] + pad + btn[0], back[1] + pad + btn[1]];
                let note = [jump[2] + pad, jump[1], jump[2] + pad + btn[0], jump[3]];
                let del = [note[2] + pad, note[1], note[2] + pad + btn[0], note[3]];
                ui.icon_button_as(id("jump"), jump, Icon::Enter, "edge_button", Flags::default());
                ui.icon_button_as(id("note"), note, Icon::Text, "edge_button", Flags::default());
                ui.icon_button_as(id("delete"), del, Icon::Trash, "edge_button", Flags::default());
                ui.claim(back);
            }
        }
    }

    /// 这一帧的控件事件 → 意图。点过的线不再出按钮（等快照更新后生效）。
    pub fn handle(&mut self, events: &[Event]) -> Option<Intent> {
        let shown = self.shown.clone()?;
        let it = match shown {
            Shown::Suggested(s, ..) => events.iter().find_map(|e| match *e {
                Event::Clicked(i) if i == id("confirm") => Some(Intent::Confirm(s.clone())),
                Event::Clicked(i) if i == id("reject") => Some(Intent::Reject(s.clone())),
                _ => None,
            }),
            Shown::Selected(s, _, target) => events.iter().find_map(|e| match *e {
                Event::Clicked(i) if i == id("jump") => Some(Intent::Jump(target)),
                Event::Clicked(i) if i == id("note") => Some(Intent::Note(s.clone())),
                Event::Clicked(i) if i == id("delete") => Some(Intent::Delete(s.clone())),
                _ => None,
            }),
        };
        if it.is_some() {
            self.shown = None;
        }
        it
    }
}
