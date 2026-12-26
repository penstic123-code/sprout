//! AI 生成的闪卡在加入复习前是草稿。默认只在未分类的右侧显示一个轻入口。
//! 展开后就在右栏核对问题与答案，左栏、复习入口均可继续使用。
use kb_domain::deck::{self, Mark};
use kb_scene::draw::{Align, Rect};
use kb_ui::{Cursor, Event, Flags, Icon, Ui};

use super::{Recall, id};
use crate::{float_window::Peek, ops::Request, overlays::{Effect, PageIn}, paint};

impl Recall {
    /// 占用右栏标题末尾的宽度，没有草稿不占位。
    pub(super) fn suggest_chip(&mut self, ui: &mut Ui, f: &PageIn, head: Rect) -> f32 {
        let n = self.decks.suggested_total();
        if n == 0 { return 0.0; }
        let label = format!("AI 草稿 {n}");
        let w = ui.labelled_width("chat_tool_button", &label);
        let h = ui.size("chat_tool_button")[1];
        let y = (head[1] + head[3] - h) / 2.0;
        let r = [head[2] - w, y, head[2], y + h];
        ui.button_as(id("pending"), r, Some(Icon::Spark), &label, "chat_tool_button", Flags::default());
        crate::page_head::tag_below(ui, f.theme, id("pending").part("tag"), r, "查看 AI 生成的闪卡", &mut self.measure);
        self.suggest_chip = Some(r);
        w
    }

    /// 右栏内的单张纸。按可见范围画行，标题与答案共用一个编辑入口。
    pub(super) fn suggest_list(&mut self, ui: &mut Ui, f: &PageIn, side: Rect) -> bool {
        if self.suggest_cache.as_ref().is_none_or(|(rev, _)| *rev != f.snap.rev) {
            let pending = deck::cards(f.snap).into_iter()
                .filter(|(_, m)| *m == Mark::Suggested)
                .map(|(node, _)| (node, id("draft_row").part(&node.to_string()))).collect();
            self.suggest_cache = Some((f.snap.rev, pending));
        }
        let rows = &self.suggest_cache.as_ref().unwrap().1;
        if rows.is_empty() {
            self.suggest_open = false;
            return false;
        }
        let (theme, d) = (f.theme, f.dpr);
        let band = theme.ui_style("recall_side", &[]).band * d;
        let paper = theme.ui_style("chat_ref", &[]);
        let pad = paper.padding * d;
        let gap = paper.band * d;
        let btn = ui.size("chat_tool_button");
        let y = side[1] + (band - btn[1]) / 2.0;
        let back = [side[0], y, side[0] + btn[0], y + btn[1]];
        let heading = format!("AI 草稿 {}", rows.len());
        let all_w = ui.labelled_width("chat_tool_button", "全部");
        let all = [side[2] - all_w, y, side[2], y + btn[1]];
        let row_h = pad * 2.0 + paper.title.line(d) + gap + paper.tag.line(d);
        let top = side[1] + band;
        let content = rows.len() as f32 * row_h;
        let height = content.min((side[3] - top - pad * 2.0).max(0.0));
        let rect = [side[0], top, side[2], top + height + pad];
        let list = [rect[0] + pad, top + pad / 2.0, rect[2] - pad, top + pad / 2.0 + height];
        let add_w = ui.text_width("chat_tool_button", "加入") + pad * 2.0;
        let measure = &mut self.measure;
        ui.pop(id("draft_pane"), None, |ui| {
            ui.icon_button_as(id("draft_back"), back, Icon::ChevronLeft, "chat_tool_button", Flags::default());
            ui.label([back[2] + gap, side[1], all[0], top], &heading, "recall_side");
            if rows.len() > 1 {
                ui.button_as(id("draft_all"), all, Some(Icon::Plus), "全部", "chat_tool_button", Flags::default());
                crate::page_head::tag_below(ui, theme, id("draft_all").part("tag"), all, "全部加入复习", measure);
            }
            ui.surface(id("draft_paper"), rect, "search");
            ui.scroll(id("draft_scroll"), list, content, |ui, dy| {
                let start = (dy / row_h).floor() as usize;
                for (i, &(node, key)) in rows.iter().enumerate().skip(start) {
                    let y = list[1] + i as f32 * row_h - dy;
                    if y >= list[3] { break; }
                    let Some(note) = f.snap.nodes.get(&node) else { continue };
                    let mid = y + row_h / 2.0;
                    let add = [list[2] - add_w, mid - btn[1] / 2.0, list[2], mid + btn[1] / 2.0];
                    let del = [add[0] - btn[0], add[1], add[0], add[3]];
                    let area = [list[0], y, del[0] - gap, y + row_h];
                    ui.hit(key, area, "hit_row", Flags::default(), Cursor::Hand);
                    let mut text = Vec::new();
                    let x = area[0] + gap;
                    let width = (area[2] - x).max(0.0);
                    paint::text(&mut text, theme, [x, y + pad], width, &note.title, &paper.title, d, Align::Start);
                    let preview = note.body.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or("");
                    paint::text(&mut text, theme, [x, y + pad + paper.title.line(d) + gap], width, preview, &paper.tag, d, Align::Start);
                    ui.prims(text);
                    ui.icon_button_as(key.part("delete"), del, Icon::Close, "chat_tool_button", Flags::default());
                    ui.button_as(key.part("add"), add, None, "加入", "chat_tool_button", Flags::default());
                    crate::page_head::tag_below(ui, theme, key.part("del_tag"), del, "删除草稿", measure);
                    crate::page_head::tag_below(ui, theme, key.part("add_tag"), add, "加入复习", measure);
                }
            });
            [side[0], side[1], side[2], rect[3]]
        });
        true
    }

    pub(super) fn suggest_event(&mut self, e: &Event) {
        let Event::Clicked(i) = *e else { return };
        if i == id("pending") {
            self.clear_selection();
            self.suggest_open = true;
            return;
        }
        if !self.suggest_open { return; }
        if i == id("draft_back") {
            self.suggest_open = false;
            self.preview = None;
            return;
        }
        let Some((_, rows)) = &self.suggest_cache else { return };
        let (nodes, accept) = if i == id("draft_all") {
            (rows.iter().map(|r| r.0).collect(), true)
        } else if let Some(&(node, key)) = rows.iter().find(|(_, k)| i == *k || i == k.part("add") || i == k.part("delete")) {
            if i == key {
                self.effects.push(Effect::Peek(Peek::Card(node)));
                return;
            }
            (vec![node], i == key.part("add"))
        } else {
            return;
        };
        self.send(Request::DecideCards { nodes, accept });
    }
}
