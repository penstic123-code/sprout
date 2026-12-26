//! 聊天消息列表：用户的话是靠右的气泡，AI 的文字直接排（Markdown：段落、列表、粗体、行内代码），
//! 工具调用和状态是一行淡字，嵌入的白板是一张可点的小预览卡（画面由调用方按尺寸给），
//! 整理留下的"待确认"是一句话加右边一个确认按钮（chat_accept：没点时是空心的"去点"，点过是 selected 的"已办"）。
//! 虚拟化：每条消息排好的行按（第几条、内容、宽度、主题版本）缓存，只为看得见的消息出图元；
//! 流式时只有最后一条在变，只重排它。键里带内容哈希；
//! 调用方给的 epoch 在条目整体换掉（换会话、新对话）时变。滚动位置记"离底部多远"，停在底部时新内容进来自动跟到底。
//!
//! 外观（全在主题里）：chat_text（body 正文、title 的字重给粗体、tag 给行内代码、size[0] 列表缩进、
//! size[1] 消息间距、padding 段落间距、accent 粗体下压的荧光笔）、chat_bubble（size[0] 最大宽度）、
//! chat_tool（body 字样，size[1] 是连着的工具行之间的距离，lead 是串起它们的竖线，padding 是字离竖线的距离）、chat_canvas（size[1] 高度、tag 角标）。
//! 每段字用自己样式里的字体（没写就是全局字体），所以工具行写成手写体只是主题里一个 font。

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    sync::Arc,
};

use kb_scene::draw::{Align, Point, Prim, Rect, Text};
use kb_theme::{NodeStyle, TextStyle};

use crate::{
    Event, Flags, Icon, Id,
    flow::{self, Seg},
    geom,
    markdown::{self, Links, Mark},
    widgets::chips::{self, Chip, ChipLooks, ChipsLayout},
    widgets::demo_strip::{self, Step, StripLayout},
    widgets::suggest_strip::{SuggestRow, suggest_height},
    Measure,
    paint::{fade, font_of},
    ui::Ui,
};

#[derive(Clone, Copy, Debug)]
pub enum ChatItem<'a> {
    User(&'a str),
    Ai(&'a str),
    /// 工具调用、结束状态这类一行淡字。
    Faint(&'a str),
    /// 嵌入的白板；stale = 嵌入的不是最新版（角上多一个"看最新"按钮，悬停出名）；latest = 现在画的是最新版（按钮亮着）。
    Canvas { stale: bool, latest: bool },
    /// 嵌入的组件卡（ComponentRef）：画面由 art 给，样子在主题 [component.<kind>]；height 是那里的 size 的高（排版单位）。
    Component { height: f32 },
    /// 待确认的改动：一句话 + 确认按钮；done = 已确认（按钮亮着、不能再点）。
    Proposal { text: &'a str, done: bool },
    /// AI 建的卡：一条小纸条（卡名、区域名、左边区域色竖条；color = None 用主题里的默认色）。
    Card { title: &'a str, region: &'a str, color: Option<[f32; 4]> },
    /// 每日整理的结果小卡：一条小纸条（一句话，右边一枚撤销图标；done = 已撤销，图标灰着不能点）；点条展开（open），
    /// 下面一张一张列出动过的卡（同 Card 的小条）。点条发 Picked(id, i)，点撤销发 Picked(id.part("undo"), i)，点某一行发 Picked(id.child(i).part("row"), 第几行)。
    Result { text: &'a str, rows: &'a [CardRow<'a>], open: bool, done: bool },
    /// AI 出的待收闪卡（`propose_card`）：一组小纸条，每条两枚图标钮；一律只放还在的卡。点钮发的事件见 suggest_strip.rs，id 是 id.child(条目序号)。
    Suggest(&'a [SuggestRow<'a>]),
    /// 日期分隔：居中一行淡字。
    Day(&'a str),
    /// 用户那句话附着的选中（小片一排，靠右，没有 ×）；排在那句话后面，离它近一点（`chat_chips` size[1]）。
    Picks(&'a [Chip<'a>]),
    /// 一轮里一块板的演示条（demo_strip.rs）：板名 + 一步一片。
    Demo { name: &'a str, steps: &'a [Step<'a>] },
    /// 不显示（收起的工具日志）：不占高度也不占间距，但条目序号照旧对得上。
    Hidden,
}

/// 结果小卡展开后的一行：卡名、所在区域名、区域色（同 `ChatItem::Card`）。
#[derive(Clone, Copy, Debug)]
pub struct CardRow<'a> {
    /// 它是结果小卡的第几张卡（跳过已不在的卡之后行号和卡号对不上，点行发这个）。
    pub at: usize,
    pub title: &'a str,
    pub region: &'a str,
    pub color: Option<[f32; 4]>,
}

/// 一条消息排好的样子，排版单位，相对消息左上角。
#[derive(Debug, Default)]
pub struct Laid {
    h: f32,
    /// 气泡的宽度（只有用户消息用）。
    w: f32,
    /// （行的 y，行首 x，这一行的几段）
    lines: Vec<(f32, f32, Vec<Seg>)>,
    /// 小片一排（Picks 用）。
    chips: ChipsLayout,
    /// 演示条的片（Demo 用）。
    strip: StripLayout,
}

/// 每帧读一次的几份样式。
struct Looks {
    text: NodeStyle,
    bubble: NodeStyle,
    tool: NodeStyle,
    canvas: NodeStyle,
    button: NodeStyle,
    /// AI 建的卡的小条、日期分隔。
    card: NodeStyle,
    day: NodeStyle,
    /// 标题自动链接：body.color 着色，stroke 是下划线。
    link: NodeStyle,
    chips: ChipLooks,
    /// 演示条和它的步骤片。
    demo: NodeStyle,
    step: NodeStyle,
}

impl Looks {
    fn face(&self, mark: Mark) -> (f32, f32, f32) {
        let b = &self.text.body;
        match mark {
            Mark::Plain | Mark::Link(_) => (b.size, b.weight, b.tracking),
            Mark::Bold => (b.size, self.text.title.weight, b.tracking),
            Mark::Code => (self.text.tag.size, self.text.tag.weight, self.text.tag.tracking),
        }
    }

    /// 某种记号画出来的文字样式。行高统一成正文的，代码字小一号也和正文落在同一行上。
    fn ink(&self, mark: Mark, body: &TextStyle) -> TextStyle {
        let line = body.size * body.line_height;
        match mark {
            Mark::Plain => *body,
            Mark::Link(_) => TextStyle { color: self.link.body.color, opacity: self.link.body.opacity, ..*body },
            Mark::Bold => TextStyle { weight: self.text.title.weight, ..*body },
            Mark::Code => {
                let t = self.text.tag;
                TextStyle { line_height: line / t.size.max(f32::EPSILON), ..t }
            }
        }
    }
}

impl Ui<'_> {
    /// art(i, 尺寸)：第 i 条（白板）在这个物理像素尺寸下的画面，按原点 (0, 0) 画好；只对看得见的白板调用。
    /// 还没有画面（在取）返回 None：先显示卡片的底，画面到了再淡入。
    /// 点白板发 Picked(id, i)；点角上的"当前"发 Picked(id.part("now"), i)；点待确认的确认按钮发 Picked(id.part("accept"), i)。
    /// 点标题链接发 Picked(id.part("link"), 卡片序号)，链接的位置在 `UiState::link_at`。epoch 见文件头。
    /// edge：外面那块面板的右缘（物理像素）：消息排在面板内边距里面，滚动条贴着这条边。
    /// pick：选取模式（每条在不在选中的轮里）。开着时内容往右让出一列，每句用户的话前一个圈（chat_pick，选中 = selected），
    /// 没选中的条目按 chat_unpicked 的透明度淡下去；点任何一条发 Picked(id.part("pick"), i)（它属于哪一轮由调用方认），别的点击都不发。
    #[allow(clippy::too_many_arguments)]
    pub fn chat_list(&mut self, id: Id, rect: Rect, edge: f32, items: &[ChatItem], pick: Option<&[bool]>, epoch: u64, links: &Links, m: &mut dyn Measure, art: &mut dyn FnMut(usize, [f32; 2]) -> Option<Arc<Vec<Prim>>>) {
        let looks = Looks {
            text: self.look("chat_text", 0),
            bubble: self.look("chat_bubble", 0),
            tool: self.look("chat_tool", 0),
            canvas: self.look("chat_canvas", 0),
            button: self.look("chat_accept", 0),
            card: self.look("chat_ref", 0),
            day: self.look("chat_day", 0),
            link: self.look("title_link", 0),
            chips: self.chip_looks(),
            demo: self.look("chat_demo", 0),
            step: self.look("chat_step", 0),
        };
        let d = self.dpr;
        let full = rect;
        let mark = self.look("chat_pick", 0);
        let dim = self.look("chat_unpicked", 0).opacity;
        let rect = if pick.is_some() { [rect[0] + (mark.size[0] + mark.padding) * d, rect[1], rect[2], rect[3]] } else { rect };
        // 右边始终让出滑块宽再加同样宽的空：气泡、预览卡不和滑块叠在一起，出现滚动条时也不用重排。
        let thumb = self.look("scroll", 0);
        let width = (geom::width(rect) / d - 2.0 * thumb.size[0]).max(1.0);
        let right = rect[0] + width * d;
        let laid: Vec<Arc<Laid>> = items.iter().enumerate().map(|(i, it)| self.laid(i, it, epoch, width, &looks, links, m)).collect();
        // 两条之间的距离按类型分：连着的工具行靠得近（chat_tool.size[1]），其余是消息间距（chat_text.size[1]）。
        // 收起的条目（Hidden）不占间距：间距按它前面最近一条看得见的和后面那条算。
        let gap = |a: &ChatItem, b: &ChatItem| match (a, b) {
            (ChatItem::Faint(_), ChatItem::Faint(_)) => looks.tool.size[1],
            (ChatItem::Card { .. }, ChatItem::Card { .. }) => looks.card.band,
            (ChatItem::User(_), ChatItem::Picks(_)) => looks.chips.gap(),
            _ => looks.text.size[1],
        };
        let mut spans = Vec::with_capacity(items.len());
        let mut y = 0.0;
        let mut seen: Option<&ChatItem> = None;
        for (i, l) in laid.iter().enumerate() {
            let hidden = matches!(items[i], ChatItem::Hidden);
            if !hidden {
                y += seen.map_or(0.0, |prev| gap(prev, &items[i]));
                seen = Some(&items[i]);
            }
            spans.push((y, y + l.h));
            y += l.h;
        }
        let total = spans.last().map_or(0.0, |s| s.1);
        let view = geom::height(rect) / d;
        let max = (total - view).max(0.0);
        let hover = self.reaches(full);
        let wheel = if hover { self.input.wheel / d } else { 0.0 };
        let from_bottom = (self.st.scroll.get(&id).copied().unwrap_or(0.0) - wheel).clamp(0.0, max);
        self.st.scroll.insert(id, from_bottom);
        let top = max - from_bottom;

        self.clipped(full, 0.0, |ui| {
            // 连着的工具行收成一块：左边一条竖线（chat_tool.lead）串起来。
            let mut i = 0;
            while i < items.len() {
                let run = items[i..].iter().take_while(|it| matches!(it, ChatItem::Faint(_))).count();
                if run > 0 {
                    let (a, b) = (spans[i].0 - top, spans[i + run - 1].1 - top);
                    ui.draw_box(id.child(i).part("rule"), [rect[0], rect[1] + a * d, right, rect[1] + b * d], &looks.tool);
                }
                i += run.max(1);
            }
            for (i, (item, l)) in items.iter().zip(&laid).enumerate() {
                let (y0, y1) = (spans[i].0 - top, spans[i].1 - top);
                if y1 < 0.0 || y0 > view {
                    continue;
                }
                let at = |x: f32, yy: f32| [rect[0] + x * d, rect[1] + yy * d];
                // 选取模式：整行先登记命中（压在预览卡、按钮前面，点哪都是选这一轮）；没选中的淡下去。
                let fade_by = match pick {
                    Some(p) => {
                        let row = [full[0], rect[1] + y0 * d, full[2], rect[1] + y1 * d];
                        if ui.interact(id.child(i).part("pick"), row, true).clicked {
                            ui.emit(Event::Picked(id.part("pick"), i));
                        }
                        if p.get(i).copied().unwrap_or(false) { 1.0 } else { dim }
                    }
                    None => 1.0,
                };
                let faded = |t: &TextStyle| TextStyle { opacity: t.opacity * fade_by, ..*t };
                match *item {
                    ChatItem::User(_) => {
                        let x0 = width - l.w;
                        let [bx, by] = at(x0, y0);
                        let bubble = NodeStyle { opacity: looks.bubble.opacity * fade_by, ..looks.bubble };
                        ui.draw_box(id.child(i), [bx, by, right, by + l.h * d], &bubble);
                        ui.lines(id, i, l, at(x0, y0), &looks, &faded(&looks.bubble.body));
                        if let Some(p) = pick {
                            // 一轮一个圈，挂在这一轮开头那句话的第一行上。
                            let on = p.get(i).copied().unwrap_or(false);
                            let s = ui.look("chat_pick", if on { 1 << 2 } else { 0 });
                            let (w, h) = (s.size[0] * d, s.size[1] * d);
                            let top = by + looks.bubble.padding * d + (looks.bubble.body.size * looks.bubble.body.line_height * d - h) / 2.0;
                            let circle = [full[0], top, full[0] + w, top + h];
                            ui.draw_box(id.child(i).part("ring"), circle, &s);
                            if on {
                                ui.draw_icon_as(Icon::Check, circle, fade(s.title.color.0, s.title.opacity * s.opacity), "check_mark");
                            }
                        }
                    }
                    ChatItem::Ai(txt) => {
                        let msg_r = [rect[0], rect[1] + y0 * d, right, rect[1] + y1 * d];
                        let kid = id.child(i).part("keep");
                        let sz = ui.size("chat_keep");
                        let max_y = l.lines.last().map_or(0.0, |(y, _, _)| *y);
                        let last_end = l
                            .lines
                            .iter()
                            .rev()
                            .take_while(|(y, _, _)| *y == max_y)
                            .map(|(_, x0, segs)| segs.last().map_or(*x0, |s| *x0 + s.x + s.w))
                            .fold(0.0_f32, f32::max);
                        let btn_r = if last_end + sz[0] / d + looks.card.padding <= width {
                            [right - sz[0], msg_r[3] - sz[1], right, msg_r[3]]
                        } else {
                            let by = (msg_r[3] + 2.0 * d).min(full[3] - sz[1]);
                            [right - sz[0], by, right, by + sz[1]]
                        };
                        let btn_hover = [btn_r[0], msg_r[3].min(btn_r[1]), btn_r[2], btn_r[3]];
                        let keep = (pick.is_none() && !txt.trim().is_empty() && (ui.reaches(msg_r) || ui.reaches(btn_hover))).then(|| (btn_r, ui.interact(kid, btn_r, true)));
                        if keep.is_none() && ui.st.tag.is_some_and(|h| h.id == kid.part("tag")) {
                            ui.st.tag = None;
                        }
                        ui.lines(id, i, l, at(0.0, y0), &looks, &faded(&looks.text.body));
                        if let Some((r, resp)) = keep {
                            let st = ui.style(kid, "chat_keep", &resp, Flags::default());
                            let b = ui.draw_box(kid, r, &st);
                            ui.draw_icon(Icon::Board, b, fade(st.title.color.0, st.title.opacity * st.opacity));
                            let tag_text = ui.theme.toolbar.tag("chat_keep");
                            let tag_s = ui.look("toolbar_tag", 0);
                            let tag_w = crate::fit(m, &ui.theme.global.font, &tag_s.title, tag_text, d) + tag_s.padding * d * 2.0;
                            let tag_cx = ((r[0] + r[2]) / 2.0).min(edge - tag_w / 2.0 - looks.text.padding * d);
                            ui.hover_tag(kid.part("tag"), r, [tag_cx, r[3] + tag_s.size[1] * d], tag_text, "toolbar_tag", m);
                            if ui.input().pressed && resp.pressed {
                                ui.emit(Event::Picked(id.part("lift_answer"), i));
                            }
                            if resp.clicked {
                                ui.emit(Event::Picked(id.part("keep"), i));
                            }
                        }
                    }
                    ChatItem::Faint(_) => ui.lines(id, i, l, at(0.0, y0), &looks, &faded(&looks.tool.body)),
                    ChatItem::Canvas { stale, latest } => {
                        let [x, yy] = at(0.0, y0);
                        let card = [x, yy, right, yy + l.h * d];
                        // 角上的按钮先登记命中：它压在卡片上，按下时该归它，不归卡片。
                        let now = id.child(i).part("now");
                        let btn = stale.then(|| {
                            let (sz, pad) = (ui.size("chat_canvas_now"), looks.canvas.padding * d);
                            let r = [card[2] - pad - sz[0], card[1] + pad, card[2] - pad, card[1] + pad + sz[1]];
                            (r, ui.interact(now, r, true))
                        });
                        let (r, drawn, s) = ui.pressable(id.child(i), card, "chat_canvas", Flags::default());
                        let pic = art(i, [geom::width(drawn), geom::height(drawn)]);
                        // 淡入：画面到了才从 0 推到 1；一开始就有（缓存里）就直接是 1。
                        let seen = ui.st.floats.drive(id.child(i).part("reveal").0, if pic.is_some() { 1.0 } else { 0.0 }, ui.theme.transition("reveal"), ui.now);
                        let origin = [drawn[0], drawn[1]];
                        ui.clipped(drawn, s.radius * d, |ui| {
                            for p in pic.iter().flat_map(|p| p.iter()) {
                                let moved = geom::offset(p, origin);
                                ui.sink().push(moved);
                            }
                            // 画面上盖一层卡片底色，随淡入变透明（没有整层透明度的图元，盖一层最省）。
                            if pic.is_some() && seen < 1.0 {
                                ui.sink().push(Prim::Fill { rect: drawn, radius: s.radius * d, corner: 1.0, color: fade(s.fill.0, (1.0 - seen) * s.opacity) });
                            }
                        });
                        if let Some((r, resp)) = btn {
                            let st = ui.style(now, "chat_canvas_now", &resp, Flags { selected: latest, disabled: false });
                            let b = ui.draw_box(now, r, &st);
                            ui.draw_icon(Icon::Reset, b, fade(st.title.color.0, st.title.opacity * st.opacity));
                            let tag = ui.size("toolbar_tag")[1];
                            ui.hover_tag(now.part("tag"), r, [(r[0] + r[2]) / 2.0, r[3] + tag], ui.theme.toolbar.tag("chat_now"), "toolbar_tag", m);
                            if resp.clicked {
                                ui.emit(Event::Picked(id.part("now"), i));
                            }
                        }
                        if r.clicked {
                            ui.emit(Event::Picked(id, i));
                        }
                    }
                    ChatItem::Component { .. } => {
                        let [x, yy] = at(0.0, y0);
                        let card = [x, yy, right, yy + l.h * d];
                        if let Some(pic) = art(i, [geom::width(card), geom::height(card)]) {
                            for p in pic.iter() {
                                ui.sink().push(geom::offset(p, [card[0], card[1]]));
                            }
                        }
                    }
                    ChatItem::Hidden => {}
                    ChatItem::Picks(chips) => ui.draw_chips(id.child(i), at(0.0, y0), &l.chips, &looks.chips, chips, false, fade_by),
                    ChatItem::Demo { name, steps } => {
                        let [x, yy] = at(0.0, y0);
                        ui.draw_demo_strip(id, i, [x, yy, right, yy + l.h * d], name, &l.strip, steps, fade_by);
                    }
                    ChatItem::Day(text) => {
                        let [x, yy] = at(0.0, y0);
                        ui.draw_text([x, yy, right, yy + l.h * d], 0.0, text, &faded(&looks.day.title), looks.day.opacity, Align::Center);
                    }
                    ChatItem::Card { title, region, color } => {
                        let [x, yy] = at(0.0, y0);
                        ui.card_strip(id.child(i), [x, yy, right, yy + l.h * d], title, region, color, fade_by, m);
                    }
                    ChatItem::Suggest(rows) => {
                        let [x, yy] = at(0.0, y0);
                        ui.suggest_strip(id.child(i), [x, yy], right - x, rows, fade_by, m);
                    }
                    ChatItem::Result { text, rows, open, done } => {
                        let [x, yy] = at(0.0, y0);
                        let c = &looks.card;
                        let head = [x, yy, right, yy + c.size[1] * d];
                        // 撤销钮压在条上：先登记命中，按下时归它，不归整条。
                        let side = ui.size("chat_tool_button");
                        let pad = c.padding * d;
                        let undo = [head[2] - pad / 2.0 - side[0], (head[1] + head[3] - side[1]) / 2.0, head[2] - pad / 2.0, (head[1] + head[3] + side[1]) / 2.0];
                        let bid = id.child(i).part("undo");
                        let (ur, udrawn, us) = ui.pressable(bid, undo, "chat_tool_button", Flags { selected: false, disabled: done });
                        let strip = NodeStyle { opacity: c.opacity * fade_by, ..c.clone() };
                        let bar = ui.interact(id.child(i), head, true);
                        ui.draw_box(id.child(i), head, &strip);
                        ui.draw_text([head[0], head[1], undo[0], head[3]], pad + c.lead.width * d, text, &faded(&c.title), strip.opacity, Align::Start);
                        ui.draw_icon(Icon::Undo, udrawn, fade(us.title.color.0, us.title.opacity * us.opacity));
                        if !done {
                            let tag = ui.size("toolbar_tag")[1];
                            ui.hover_tag(bid.part("tag"), undo, [(undo[0] + undo[2]) / 2.0, undo[3] + tag], ui.theme.toolbar.tag("undo"), "toolbar_tag", m);
                        }
                        if ur.clicked {
                            ui.emit(Event::Picked(id.part("undo"), i));
                        } else if bar.clicked {
                            ui.emit(Event::Picked(id, i));
                        }
                        if open {
                            for (k, row) in rows.iter().enumerate() {
                                let top = head[3] + (c.band + k as f32 * (c.band + c.size[1])) * d;
                                let r = [x, top, right, top + c.size[1] * d];
                                let rid = id.child(i).part("row").child(k);
                                if ui.interact(rid, r, true).clicked {
                                    ui.emit(Event::Picked(id.child(i).part("row"), row.at));
                                }
                                ui.card_strip(rid, r, row.title, row.region, row.color, fade_by, m);
                            }
                        }
                    }
                    ChatItem::Proposal { done, .. } => {
                        ui.lines(id, i, l, at(0.0, y0), &looks, &looks.text.body);
                        let [bw, bh] = looks.button.size;
                        let [_, yy] = at(0.0, y0);
                        let r = [right - bw * d, yy, right, yy + bh * d];
                        let bid = id.child(i).part("accept");
                        let (resp, drawn, s) = ui.pressable(bid, r, "chat_accept", Flags { selected: done, disabled: done });
                        ui.draw_icon(Icon::Check, drawn, fade(s.title.color.0, s.title.opacity * s.opacity));
                        if resp.clicked {
                            ui.emit(Event::Picked(id.part("accept"), i));
                        }
                    }
                }
            }
        });
        if max > 0.0 {
            // 对话列表的滚动条贴到聊天面板最右外缘，静止自动淡出。
            self.draw_scrollbar(id, [rect[0], rect[1], edge, rect[3]], total, top);
        }
    }

    /// 一张小纸条：左边区域色竖条、卡图标 + 卡名，右边白板图标 + 区域名（`chat_ref`）。AI 建的卡和整理结果小卡展开的行都画它。
    #[allow(clippy::too_many_arguments)]
    fn card_strip(&mut self, id: Id, r: Rect, title: &str, region: &str, color: Option<[f32; 4]>, fade_by: f32, m: &mut dyn Measure) {
        let d = self.dpr;
        let c = self.look("chat_ref", 0);
        let faded = |t: &TextStyle| TextStyle { opacity: t.opacity * fade_by, ..*t };
        let strip = NodeStyle { opacity: c.opacity * fade_by, lead: kb_theme::StrokeStyle { color: color.map_or(c.lead.color, kb_theme::Rgba), ..c.lead }, ..c.clone() };
        self.draw_box(id, r, &strip);
        let pad = c.padding * d;
        let font = font_of(&c.tag, &self.theme.global.font).to_string();
        let name_w = m.width(region, &font, c.tag.size, c.tag.weight, c.tag.tracking) * d;
        let name_x = r[2] - pad - name_w;
        // 卡和它所在的白板各一枚小图标，一眼分得出哪个是卡、哪个是白板。
        let ic = self.size("icon")[0];
        let icon_at = |x: f32| [x, (r[1] + r[3] - ic) / 2.0, x + ic, (r[1] + r[3] + ic) / 2.0];
        let (card_x, board_x) = (r[0] + pad + c.lead.width * d, name_x - pad / 2.0 - ic);
        self.draw_icon(Icon::Card, icon_at(card_x), fade(c.title.color.0, c.title.opacity * strip.opacity));
        if !region.is_empty() {
            self.draw_icon(Icon::Board, icon_at(board_x), fade(c.tag.color.0, c.tag.opacity * strip.opacity));
        }
        self.draw_text([name_x, r[1], r[2], r[3]], 0.0, region, &faded(&c.tag), strip.opacity, Align::Start);
        let (title, fade) = self.theme.shown_title(title);
        self.draw_text([r[0], r[1], board_x - pad, r[3]], pad + c.lead.width * d + ic + pad / 2.0, title, &faded(&c.title), strip.opacity * fade, Align::Start);
    }

    /// 第 i 条排好的行；内容、宽度、主题都没变就用上一帧的。
    #[allow(clippy::too_many_arguments)]
    fn laid(&mut self, i: usize, item: &ChatItem, epoch: u64, width: f32, looks: &Looks, links: &Links, m: &mut dyn Measure) -> Arc<Laid> {
        let mut h = DefaultHasher::new();
        (epoch, i).hash(&mut h);
        std::mem::discriminant(item).hash(&mut h);
        match item {
            // 内容整段算进去：同长改写（压缩、替换）也要重排；一帧几十条，哈希可以忽略。
            ChatItem::User(t) | ChatItem::Ai(t) | ChatItem::Faint(t) => t.hash(&mut h),
            ChatItem::Component { height } => height.to_bits().hash(&mut h),
            ChatItem::Proposal { text, done } => (text, done).hash(&mut h),
            ChatItem::Card { title, region, .. } => (title, region).hash(&mut h),
            ChatItem::Result { text, rows, open, done } => (text, rows.len(), open, done).hash(&mut h),
            ChatItem::Suggest(rows) => rows.iter().for_each(|r| (r.title, r.accepted).hash(&mut h)),
            ChatItem::Day(t) => t.hash(&mut h),
            ChatItem::Picks(cs) => cs.iter().for_each(|c| (c.title, c.frame).hash(&mut h)),
            ChatItem::Demo { name, steps } => demo_strip::hash_steps(name, steps, &mut h),
            ChatItem::Hidden | ChatItem::Canvas { .. } => {}
        }
        (width.to_bits(), self.theme.version, links.rev).hash(&mut h);
        let key = h.finish();
        if let Some((l, used)) = self.st.laid.get_mut(&key) {
            *used = true;
            return l.clone();
        }
        let l = Arc::new(lay(item, width, looks, links, self.theme, m));
        self.st.laid.insert(key, (l.clone(), true));
        l
    }

    /// 画第 item 条排好的行；origin 是消息左上角（物理像素）。链接段多画一条下划线，并且可点（Id 带消息序号，各条之间不重）。
    fn lines(&mut self, list: Id, item: usize, l: &Laid, origin: Point, looks: &Looks, body: &TextStyle) {
        let d = self.dpr;
        let global = self.theme.global.font.clone();
        let lh = body.size * body.line_height * d;
        let mut nth = 0;
        for (y, x0, segs) in &l.lines {
            for seg in segs {
                let t = looks.ink(seg.mark, body);
                let color = fade(t.color.0, t.opacity);
                let at = [origin[0] + (x0 + seg.x) * d, origin[1] + y * d];
                // 粗体下压一笔荧光笔（chat_text.accent，透明就没有），和卡片标题的马克笔同一支笔。
                if seg.mark == Mark::Bold && looks.text.accent.0[3] > 0.01 {
                    let line = [at[0], at[1], at[0] + seg.w * d, at[1] + lh];
                    self.with_painter(list.0 ^ nth_seed(*y, seg.x), 1.0, |p| {
                        let band = p.pencil.marker;
                        kb_scene::highlight::stroke(p, line, looks.text.accent, d, band)
                    });
                }
                if let Mark::Link(card) = seg.mark {
                    let rect = [at[0], at[1], at[0] + seg.w * d, at[1] + lh];
                    let lid = list.child(item).part("link").child(nth);
                    nth += 1;
                    let r = self.interact(lid, rect, true);
                    let s = &looks.link.stroke;
                    let line = rect[3] - (lh - t.size * d) / 2.0 + s.width * d;
                    let under = fade(s.color.0, looks.link.opacity);
                    self.sink().push(Prim::Line { points: vec![[rect[0], line], [rect[2], line]], color: under, width: s.width * d });
                    if r.clicked {
                        self.st.link_at = rect;
                        self.emit(Event::Picked(list.part("link"), card as usize));
                    }
                }
                self.sink().push(Prim::Text(Text {
                    text: seg.text.clone(),
                    font: font_of(&t, &global).to_string(),
                    origin: at,
                    size: t.size,
                    weight: t.weight,
                    line_height: t.line_height,
                    max_width: f32::INFINITY,
                    max_lines: 1,
                    align: Align::Start,
                    color,
                    scale: d,
                    stroke: t.stroke,
                    tracking: t.tracking,
                    spans: Vec::new(),
                }));
            }
        }
    }
}

/// 排一条消息（排版单位）。
fn lay(item: &ChatItem, width: f32, looks: &Looks, links: &Links, theme: &kb_theme::Theme, m: &mut dyn Measure) -> Laid {
    let global = theme.global.font.as_str();
    let line_of = |t: &TextStyle| t.size * t.line_height;
    match *item {
        ChatItem::User(text) => {
            let b = &looks.bubble;
            let pad = b.padding;
            let avail = (width.min(b.size[0]) - 2.0 * pad).max(1.0);
            let lh = line_of(&b.body);
            let bface = |_: Mark| (b.body.size, b.body.weight, b.body.tracking);
            let font = font_of(&b.body, global);
            let mut out = Laid::default();
            let mut y = pad;
            let mut widest: f32 = 0.0;
            for para in text.lines() {
                let f = flow::flow(&markdown::linkify(vec![(Mark::Plain, para.to_string())], links), avail, font, &bface, m);
                widest = widest.max(f.width);
                for segs in f.lines {
                    out.lines.push((y, pad, segs));
                    y += lh;
                }
            }
            out.h = y + pad;
            out.w = widest + 2.0 * pad;
            out
        }
        ChatItem::Ai(text) => {
            let t = &looks.text;
            let font = font_of(&t.body, global);
            let lh = line_of(&t.body);
            let face = |mark: Mark| looks.face(mark);
            let mut out = Laid::default();
            let mut y = 0.0;
            for (k, para) in markdown::parse(text).into_iter().enumerate() {
                if k > 0 {
                    y += t.padding;
                }
                let indent = if para.bullet.is_some() { t.size[0] } else { 0.0 };
                let f = flow::flow(&markdown::linkify(para.runs, links), (width - indent).max(1.0), font, &face, m);
                if let Some(b) = para.bullet {
                    out.lines.push((y, 0.0, vec![Seg { x: 0.0, text: b, mark: Mark::Plain, w: 0.0 }]));
                }
                for segs in f.lines {
                    out.lines.push((y, indent, segs));
                    y += lh;
                }
            }
            out.h = y;
            out
        }
        // 字离左边的竖线空一个 padding（[ui.chat_tool]）。
        ChatItem::Faint(text) => {
            let t = &looks.tool;
            let b = &t.body;
            let indent = t.padding;
            let tface = |_: Mark| (b.size, b.weight, b.tracking);
            let f = flow::flow(&[(Mark::Plain, text.to_string())], (width - indent).max(1.0), font_of(b, global), &tface, m);
            let lh = line_of(b);
            let lines: Vec<_> = f.lines.into_iter().enumerate().map(|(k, s)| (k as f32 * lh, indent, s)).collect();
            Laid { h: lines.len() as f32 * lh, w: f.width, lines, ..Laid::default() }
        }
        ChatItem::Canvas { .. } => Laid { h: looks.canvas.size[1], ..Laid::default() },
        ChatItem::Card { .. } => Laid { h: looks.card.size[1], ..Laid::default() },
        ChatItem::Result { rows, open, .. } => {
            let c = &looks.card;
            let n = if open { rows.len() as f32 } else { 0.0 };
            Laid { h: c.size[1] + n * (c.band + c.size[1]), ..Laid::default() }
        }
        ChatItem::Suggest(rows) => Laid { h: suggest_height(&looks.card, rows), ..Laid::default() },
        ChatItem::Day(_) => Laid { h: looks.day.size[1], ..Laid::default() },
        ChatItem::Picks(chips) => {
            let c = chips::chips_layout(&looks.chips, theme, width, chips, false, true, 0.0, m);
            Laid { h: c.h, chips: c, ..Laid::default() }
        }
        ChatItem::Demo { steps, .. } => {
            let s = demo_strip::demo_layout(&looks.demo, &looks.step, theme, width, steps, m);
            Laid { h: s.h, strip: s, ..Laid::default() }
        }
        ChatItem::Hidden => Laid::default(),
        ChatItem::Component { height } => Laid { h: height, ..Laid::default() },
        // 字排在按钮左边，留一个段落间距；至少和按钮一样高。
        ChatItem::Proposal { text, .. } => {
            let b = &looks.text.body;
            let tface = |_: Mark| (b.size, b.weight, b.tracking);
            let avail = (width - looks.button.size[0] - looks.text.padding).max(1.0);
            let f = flow::flow(&[(Mark::Plain, text.to_string())], avail, font_of(b, global), &tface, m);
            let lh = line_of(b);
            let lines: Vec<_> = f.lines.into_iter().enumerate().map(|(k, s)| (k as f32 * lh, 0.0, s)).collect();
            Laid { h: (lines.len() as f32 * lh).max(looks.button.size[1]), w: f.width, lines, ..Laid::default() }
        }
    }
}

/// 一段粗体荧光笔的种子：按它在消息里的位置定，滚动、重画时歪法不变。
fn nth_seed(y: f32, x: f32) -> u64 {
    ((y.to_bits() as u64) << 32) ^ x.to_bits() as u64
}
