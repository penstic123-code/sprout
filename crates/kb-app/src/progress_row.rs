//! 导入、导出的进度行（ui-redesign.md「导入导出规矩」）：顶行下面一行。清点中、跑着（"导入 n / 总数"、细进度条、×）、
//! 等确认（来源里按种类有多少、导入 / 取消）、做完的结果（新增、跳过、失败、查看、×）、出错（一句原因、×）。
//! 收集盒、书架和设置页导出一节跑着的那一态共用这一个画法；这一行上的点击也只在这里认（`clicks`）。
//! 数在主题 `[ui.import_row]` `[ui.import_track]` `[ui.import_bar]` `[ui.import_go]`。

use kb_import::Counts;
use kb_scene::draw::{Prim, Rect};
use kb_theme::Theme;
use kb_ui::{Event, Flags, Icon, Id, Ui};

use crate::{
    ops::Request,
    overlays::Effect,
    transfer::{Kind, Outcome, Phase},
};

pub struct In<'a> {
    pub theme: &'a Theme,
    pub d: f32,
    pub phase: &'a Phase,
    /// 动词："导入" / "导出"。
    pub verb: &'a str,
    /// 这一行主要那颗钮（确认的"开始导入"、结果的"查看"）和关掉那颗（取消、×）的 id。
    pub go: Id,
    pub stop: Id,
    /// 靠右排（设置页的值在右边）还是靠左排（收集盒）。
    pub right: bool,
}

/// 确认那一行的字：来源里有的种类才写。
fn contents(c: &Counts) -> String {
    let kinds = [(c.notes, "笔记 {}"), (c.chats, "{} 段对话（草稿）"), (c.attachments, "附件 {}"), (c.unknown, "认不出 {}（跳过）")];
    let mut parts: Vec<String> = kinds.iter().filter(|(n, _)| *n > 0).map(|(n, words)| words.replace("{}", &n.to_string())).collect();
    if !c.any() {
        parts.insert(0, "没有能导入的".into());
    }
    parts.join(" · ")
}

fn result(o: &Outcome) -> String {
    let line = format!("新增 {} · 跳过重复 {} · 失败 {}", o.added, o.skipped, o.failures.len());
    // 失败的写出头一个是哪个、为什么（一句话）；不止一个的后面标"等"。
    match o.failures.first() {
        Some(f) => format!("{line}：{} {}{}", f.path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()), f.why, if o.failures.len() > 1 { " 等" } else { "" }),
        None => line,
    }
}

/// 在 r（整行，物理像素）里画；闲着和导出做完的态不画。
pub fn frame(ui: &mut Ui, r: Rect, p: &In) {
    let (row, track, bar) = (p.theme.ui_style("import_row", &[]), p.theme.ui_style("import_track", &[]), p.theme.ui_style("import_bar", &[]));
    let d = p.d;
    let (pad, cy) = (row.padding * d, (r[1] + r[3]) / 2.0);
    let (btn, wide) = (ui.size("icon_button"), ui.size("button"));
    let stop = |x1: f32| [x1 - btn[0], cy - btn[1] / 2.0, x1, cy + btn[1] / 2.0];
    let word = |x1: f32| [x1 - wide[0], cy - wide[1] / 2.0, x1, cy + wide[1] / 2.0];
    // 左边一段字，右边让出 end 往右的钮。
    let text = |ui: &mut Ui, end: f32, words: &str| ui.label([r[0] - pad, r[1], end - pad, r[3]], words, "import_row");
    match p.phase {
        Phase::Running { done, total } => {
            let (lw, bw) = (row.size[0] * d, track.size[0] * d);
            let width = lw + pad + bw + pad + btn[0];
            let x0 = if p.right { r[2] - width } else { r[0] };
            let label = [x0 - pad, r[1], x0 + lw, r[3]];
            ui.label(label, &format!("{} {done} / {total}", p.verb), "import_row");
            let h = track.size[1] * d;
            let bx = x0 + lw + pad;
            let t = [bx, cy - h / 2.0, bx + bw, cy + h / 2.0];
            let done_w = (bw * p.phase.fraction()).max(h).min(bw);
            let corner = p.theme.global.corner;
            let fill = |rect: Rect, color| Prim::Fill { rect, radius: h / 2.0, corner, color };
            ui.prims([fill(t, track.fill.0), fill([t[0], t[1], t[0] + done_w, t[3]], bar.fill.0)]);
            ui.icon_button(p.stop, stop(t[2] + pad + btn[0]), Icon::Close, Flags::default());
        }
        Phase::Scanning => {
            let close = stop(r[2]);
            text(ui, close[0], "正在清点");
            ui.icon_button(p.stop, close, Icon::Close, Flags::default());
        }
        Phase::Confirm(asked) => {
            let cancel = word(r[2]);
            let (x1, own) = (cancel[0] - pad, ui.size("import_go"));
            let go = [x1 - own[0], cy - own[1] / 2.0, x1, cy + own[1] / 2.0];
            text(ui, go[0], &contents(&asked.counts));
            ui.button_as(p.go, go, Some(Icon::Check), "开始导入", "button", Flags { selected: false, disabled: !asked.counts.any() });
            ui.button_as(p.stop, cancel, None, "取消", "button", Flags::default());
        }
        Phase::Imported(outcome) => {
            let close = stop(r[2]);
            let go = word(close[0] - pad);
            let see = !outcome.cards.is_empty();
            let mut end = if see { go[0] } else { close[0] };
            // 有失败的：一颗"重试"，再导一遍那几个（已进库的会按重复跳过）。
            if !outcome.failures.is_empty() {
                let retry = word(end - pad);
                ui.button_as(p.go.part("retry"), retry, Some(Icon::Reset), "重试", "button", Flags::default());
                end = retry[0];
            }
            text(ui, end, &result(outcome));
            if see {
                ui.button_as(p.go, go, Some(Icon::Enter), "查看", "button", Flags::default());
            }
            ui.icon_button(p.stop, close, Icon::Close, Flags::default());
        }
        Phase::Failed(why) => {
            let b = stop(r[2]);
            ui.label([r[0] - pad, r[1], b[0] - pad, r[3]], why, "import_row");
            ui.icon_button(p.stop, b, Icon::Close, Flags::default());
        }
        Phase::Idle | Phase::Exported(_) => {}
    }
}

/// 导入那一行上的点击要做的事（收集盒、书架共用）。
pub fn clicks(events: &[Event], phase: &Phase, go: Id, stop: Id) -> Vec<Effect> {
    let mut out = Vec::new();
    for e in events {
        let Event::Clicked(i) = *e else { continue };
        if i == go {
            match phase {
                Phase::Confirm(asked) => out.push(Effect::Send(Request::Import(asked.sources.clone()))),
                // 看过了，结果行收掉。
                Phase::Imported(o) => out.extend([Effect::ClearImport, Effect::ShowImported(o.cards.clone())]),
                _ => {}
            }
        } else if i == go.part("retry") {
            if let Phase::Imported(o) = phase {
                out.push(Effect::Send(Request::Import(o.failures.iter().map(|f| f.path.clone()).collect())));
            }
        } else if i == stop {
            // 在导：停在当前批之后，已建的卡留下，结果行照出。清点中、等确认、结果、出错：这一行收掉。
            if phase.busy() {
                out.push(Effect::Send(Request::Stop(Kind::Import)));
            }
            if !phase.running() {
                out.push(Effect::ClearImport);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confirm_line_names_only_what_is_there() {
        let c = Counts { notes: 12, chats: 3, attachments: 0, unknown: 2 };
        assert_eq!(contents(&c), "笔记 12 · 3 段对话（草稿） · 认不出 2（跳过）");
        assert_eq!(contents(&Counts { unknown: 1, ..Counts::default() }), "没有能导入的 · 认不出 1（跳过）");
    }
}
