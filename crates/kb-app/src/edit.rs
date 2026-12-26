//! 卡片上的编辑：egui 输入框盖在标题和正文的位置上，跟着平移缩放走。
//! 只管"画输入框、改缓冲区、说编辑完没有"；保存（patch）由调用方做。

use egui::{text::CCursorRange, text_edit::TextEditOutput, Id, Key, Pos2, Rect, TextEdit};
use kb_domain::{Id as Uid, Snapshot};
use kb_scene::{cull::Cull, fit, ui::{EditBox, Slot}};
use kb_theme::Theme;

use crate::{
    edit_press::Held,
    egui_layer::{bare, esc_focused, grab, untitled_hint, Ending},
    ops::Request,
};

/// 结束当前卡内编辑后要不要接着在旁边新建下一张卡（连接子卡 / 同级卡）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainKind {
    Connected,
    Sibling,
}

pub struct Edit {
    pub inst: Uid,
    pub node: Uid,
    pub title: String,
    pub body: String,
    /// 开始编辑时的标题和正文：保存只发和它不同的字段，别人在这期间改的不会被旧值盖回去。
    pub start: (String, String),
    /// 自由文字（功能 text）：只编正文，标题保存时取正文第一行（canvas.rs save_card）。
    pub free: bool,
    /// 要把光标放回去：刚进入编辑，或框画不出来之后又回来了（egui 不画的框这一趟就丢焦点）。放回 `in_body` 记的那个框。
    fresh: bool,
    /// 光标上次在正文里（自由文字只有正文）。
    in_body: bool,
    /// 刚新建的卡（Created 回来时进的编辑）：结束时还是空的就删掉（canvas.rs save_card）。
    pub created: bool,
    /// 开始编辑时的快照版本：白板画的快照赶上它以后这张卡还不在，就是卡没了（`gone`）。
    rev: u64,
    /// 正按在这张卡里的那一下（edit_press.rs）：按住不动够久就交给拖动。
    pub(crate) held: Option<Held>,
    /// 边改边长：上次排的（字的指纹，卡面，尺寸），字没变不重排。
    grown: Option<(u64, kb_scene::content::Content, [f64; 2])>,
    /// 已收起编辑（board_page.rs `leaving`）：卡面按平时样子排（没有空正文行），尺寸和保存后白板量的同一个。
    pub leaving: bool,
    /// 宽随字的卡（没拉过宽的纯文字卡，fit.rs `grown_width`）：输入框按封顶宽折行（`field`）。
    auto: bool,
    /// 编辑提交时顺手在右侧或下方接着建下一张卡（Alt+Enter 同级）。
    pub chain: Option<ChainKind>,
}

impl Edit {
    pub fn new(inst: Uid, node: Uid, title: String, body: String, free: bool, rev: u64) -> Self {
        Self { inst, node, start: (title.clone(), body.clone()), title, body, free, fresh: true, in_body: free, created: false, rev, held: None, grown: None, leaving: false, auto: false, chain: None }
    }

    /// 卡没了（撤销、AI、别处删掉，或白板换走了它所在的那块）：白板画的快照已经赶上开始编辑时那份，它的空间里却没有这张卡。
    /// 新卡刚建好时快照还在路上（画的那份比开始时旧），不算。
    pub fn gone(&self, drawn: Option<&Cull>) -> bool {
        drawn.is_some_and(|c| c.snap.rev >= self.rev && !c.spaces.at.contains_key(&self.inst))
    }

    /// 边改边长（design/canvas-objects.md「卡多高」「卡多宽」）：输入框里的字排成的卡面和它多大（kb-scene fit.rs，和重建时同一条规则），
    /// 白板按它画这张卡（`Ui::typed`、`Ui::size`）。只排这一张、字没变不重排，打字不重排整个白板。
    /// 第三项是中心挪多少（局部单位，`Ui::shift`）：往右、往下长，左边和顶边不动，和保存时命令层挪的（kb-command grow.rs）是同一个半差。
    pub fn grown(&mut self, theme: &Theme, board: &kb_scene::Board) -> Option<(Uid, [f64; 2], [f64; 2])> {
        let key = kb_domain::fnv64_parts(&[self.title.as_bytes(), self.body.as_bytes(), &[u8::from(self.leaving)]]);
        if self.grown.as_ref().is_none_or(|(k, ..)| *k != key) {
            let c = board.drawn()?;
            let i = c.snap.instance(self.inst)?;
            let node = c.snap.nodes.get(&i.node)?;
            let title = if self.free { kb_domain::free_title::of(&self.body) } else { self.title.clone() };
            let (mut typed, mut size) = fit::typing(theme, &c.basis, i, node, &title, &self.body);
            if self.leaving {
                typed.editing = false;
                size = fit::of(theme, &c.basis, i, node, &typed, None);
            }
            self.auto = i.size.is_none() && typed.grows();
            self.grown = Some((key, typed, size));
        }
        let drawn = board.drawn().and_then(|c| c.spaces.at.get(&self.inst).map(|&k| c.spaces.items[k].size));
        self.grown.as_ref().map(|(_, _, z)| (self.inst, *z, drawn.map_or([0.0, 0.0], |d| [0, 1].map(|a| (z[a] - d[a]) / 2.0))))
    }

    /// 编辑中的卡面（`grown` 排好的）：白板按它画这张卡、排编辑框。
    pub fn typed(&self) -> Option<&kb_scene::content::Content> {
        self.grown.as_ref().map(|(_, c, _)| c)
    }

    /// 唯一的保存规则（普通收口、切页、退出窗口共用，避免两份规则分叉）：
    /// 只发真的变了的字段；正文只发改动那几行的 `Rewrite`（编辑期间 AI 改了同一张卡的别处，写回后两边都在，规则见 kb_domain::rewrite）；
    /// 标题并进正文那次撤销；自由文字标题取正文第一行（kb_domain::free_title）；新建空卡追加 `Discard`。
    pub fn into_requests(&self) -> Vec<Request> {
        let mut out = Vec::new();
        let rewrite = kb_domain::rewrite::changed(&self.start.1, &self.body).map(|(range, old, new)| Request::Rewrite { node: self.node, range, old, new, join: false });
        let join = rewrite.is_some();
        out.extend(rewrite);
        if self.free {
            if join {
                // 高跟着字（kb-scene fit.rs 每次重建现量），不写尺寸。
                let title = kb_domain::free_title::of(&self.body);
                if !title.is_empty() && title != self.start.0 {
                    out.push(Request::FreeTitle { node: self.node, title });
                }
            }
        } else if self.title.trim() != self.start.0.trim() {
            out.push(Request::Retitle { node: self.node, title: self.title.clone(), join });
        }
        if self.created {
            out.push(Request::Discard(self.node));
        }
        out
    }
}

/// 正在编辑的东西：一张卡、一条线的批注，或表格的一个格子（同一时刻只有一个，点外面只结束它）。
pub enum Editing {
    Card(Edit),
    Note(crate::note_edit::NoteEdit),
    Sheet(crate::sheet_edit::SheetEdit),
    Name(crate::name_edit::NameEdit),
}

impl Editing {
    /// 正编辑的是不是 inst 这张卡。
    pub fn is_card(&self, inst: Uid) -> bool {
        matches!(self, Editing::Card(e) if e.inst == inst)
    }

    /// 唯一的保存收口（普通结束编辑、切页、退出窗口共用）；连线批注先核对快照里该线仍存活，绝不把刚删掉的线连回来。
    pub fn into_requests(&self, snap: &Snapshot) -> Vec<Request> {
        match self {
            Editing::Card(e) => e.into_requests(),
            Editing::Note(e) => {
                if !snap.relations.iter().any(|r| r.live() && e.key.is(r)) {
                    return Vec::new();
                }
                e.changed().into_iter().map(|note| Request::Connect { from: e.key.from, to: e.key.to, ty: Some(e.key.ty.clone()), note: Some(note), remove: false }).collect()
            }
            Editing::Sheet(e) => e.save().into_iter().collect(),
            Editing::Name(e) => e.changed().into_iter().map(|title| Request::Retitle { node: e.node, title, join: false }).collect(),
        }
    }
}

/// boxes 是白板这一帧给的位置（单位物理像素），除以 dpr 就是 egui 的点。at 记下整张卡此刻在哪（egui 的点）：按在里面归编辑（edit_press.rs）。
/// 编辑只在这里因 Esc 结束；按到卡外面、卡没了由白板收口（edit_press.rs、`gone`），egui 的失焦不算结束。
pub fn show(ctx: &egui::Context, theme: &kb_theme::Theme, e: &mut Edit, boxes: Option<&EditBox>, dpr: f32, at: &mut Option<Rect>) -> Ending {
    // 框画不出来（缩到看不清、拖出画面、新卡的快照还在路上）：编辑留着，框回来时把光标放回去。
    let Some(b) = boxes else {
        e.fresh = true;
        return Ending::Keep;
    };
    let card = points(b.card, dpr);
    *at = Some(card);
    // 标题里回车、Tab：跳到正文（标题框是多行的，好折行；回车先吃掉，不进标题）。
    // Ctrl+Enter 提交结束编辑；Alt+Enter 提交并在下方接着建同级卡（须先于 TextEdit 消费键，免得插进换行）。
    let title_focused = ctx.memory(|m| m.has_focus(Id::unique("edit-title")));
    let any_focused = title_focused || ctx.memory(|m| m.has_focus(Id::unique("edit-body")));
    let commit_key = any_focused && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Enter) || i.consume_key(egui::Modifiers::CTRL, Key::Enter));
    let alt_enter = any_focused && !commit_key && ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, Key::Enter));
    let jump = title_focused && !commit_key && !alt_enter && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter) || i.consume_key(egui::Modifiers::NONE, Key::Tab));
    // 宽随字的卡：框按封顶的字栏宽折行（[edit] grow 个标题字号；封顶后槽宽比它略宽，取大的）。卡宽总是"最长一行，封顶"，
    // 比它窄的行在封顶宽下也不折，所以和按卡宽折结果一样；而卡宽要到下一帧才跟上新字，按槽宽折会先折一下再展开（字闪）。
    let cap = b.title.as_ref().filter(|_| e.auto).map(|t| theme.edit.grow * t.size / dpr);
    let title = b.title.as_ref().filter(|_| !e.free).map(|s| field(ctx, "edit-title", s, dpr, cap, &mut e.title, untitled_hint(theme, s.color)));
    let body = b.body.as_ref().map(|s| field(ctx, "edit-body", s, dpr, cap, &mut e.body, hint(theme, s.color)));
    let fields = [title.as_ref(), body.as_ref()];
    // 按在卡里、两个输入框外面（内边距、框间空隙）：光标进最近的那个框、落在离按处最近的字上。按在框上的由 egui 自己放光标。
    let pressed = ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.press_origin()).flatten()).filter(|p| card.contains(*p) && !fields.iter().flatten().any(|f| f.response.rect.contains(*p)));
    if let Some(p) = pressed
        && let Some(near) = fields.iter().flatten().min_by(|a, b| a.response.rect.distance_to_pos(p).total_cmp(&b.response.rect.distance_to_pos(p)))
    {
        caret_at(ctx, near, p);
        e.fresh = false;
    } else if std::mem::take(&mut e.fresh) {
        let first = if e.in_body { body.as_ref().or(title.as_ref()) } else { title.as_ref().or(body.as_ref()) };
        first.inspect(|f| grab(&f.response));
    } else if jump && let Some(b) = &body {
        grab(&b.response);
    }
    let has = |o: Option<&TextEditOutput>| o.is_some_and(|o| o.response.has_focus());
    if has(body.as_ref()) || has(title.as_ref()) {
        e.in_body = has(body.as_ref());
    }
    let focused = fields.iter().flatten().any(|f| f.response.has_focus() || f.response.lost_focus());
    if commit_key {
        return Ending::Commit;
    }
    if alt_enter {
        e.chain = Some(ChainKind::Sibling);
        return Ending::Commit;
    }
    if esc_focused(ctx, focused) {
        return Ending::Commit;
    }
    Ending::Keep
}

/// 物理像素的矩形 → egui 的点。
fn points(r: kb_scene::draw::Rect, dpr: f32) -> Rect {
    Rect::from_min_max(egui::pos2(r[0] / dpr, r[1] / dpr), egui::pos2(r[2] / dpr, r[3] / dpr))
}

/// 光标放进输入框 f、落在离 p 最近的字上（p 先收进框里），并给它焦点。
fn caret_at(ctx: &egui::Context, f: &TextEditOutput, p: Pos2) {
    let at = f.galley.cursor_from_pos(f.response.rect.clamp(p) - f.galley_pos);
    let mut st = f.state.clone();
    st.cursor.set_char_range(Some(CCursorRange::one(at)));
    st.store(ctx, f.response.id);
    grab(&f.response);
}

/// 正文空着时那一行的淡提示字（主题 [edit] hint，字色乘"无标题"的透明度）。
fn hint(theme: &Theme, ink: [f32; 4]) -> egui::RichText {
    let fade = theme.global.untitled.opacity;
    egui::RichText::new(&theme.edit.hint).color(crate::egui_layer::color32([ink[0], ink[1], ink[2], ink[3] * fade]))
}

/// 在 slot 的位置放一个无框输入框；字号、字重、颜色、行高、字距跟着卡片上同一段文字（egui_layer::field），折行宽就是槽宽：
/// 框里折出来的行和卡面量出来的一样多，卡的高装得下框里的字。
/// name 是输入框的 id（它的区域叫 name-area）。
fn field(ctx: &egui::Context, name: &str, slot: &Slot, dpr: f32, cap: Option<f32>, text: &mut String, hint: egui::RichText) -> TextEditOutput {
    let r = slot.rect.map(|v| v / dpr);
    let size = egui::vec2((r[2] - r[0]).max(1.0), (r[3] - r[1]).max(1.0));
    let (line, gap) = (slot.line / dpr, slot.tracking * slot.size / dpr);
    let mut layouter = move |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
        let font = ui.style().override_font_id.clone().unwrap_or_default();
        let color = ui.visuals().override_text_color.unwrap_or_default();
        let wrap = cap.map_or(wrap, |c| c.max(wrap));
        let mut job = egui::text::LayoutJob::simple(text.as_str().to_owned(), font, color, wrap);
        for s in &mut job.sections {
            (s.format.line_height, s.format.extra_letter_spacing) = (Some(line), gap);
        }
        ui.fonts_mut(|f| f.layout_job(job))
    };
    let edit = bare(TextEdit::multiline(text)).hint_text(hint).id(Id::unique(name)).desired_rows(1).layouter(&mut layouter);
    // 同 `Ui::add_sized`：框占满 size，只是要 `show` 的输出（排好的字、它在哪），按在空处时好把光标放到最近的字上。
    crate::egui_layer::field(ctx, &format!("{name}-area"), [r[0], r[1]], slot.color, slot.size / dpr, slot.weight, |ui| {
        let layout = egui::Layout::top_down_justified(egui::Align::Min);
        ui.allocate_ui_with_layout(size, layout, |ui| edit.show(ui)).inner
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P0-1 & B23：切页或退出时 `Editing::into_requests()` 与普通结束编辑共用同一套保存规则：
    /// 普通卡打包 Retitle、已删连线的批注不把线连回来。
    #[test]
    fn edit_into_requests_flushes_title_and_body_changes() {
        let snap = Snapshot::default();
        let unchanged = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false, 0);
        assert!(unchanged.into_requests().is_empty(), "未改动不应产生多余写入");

        let mut edited = Edit::new(Uid(1), Uid(2), "原标题".into(), "原正文".into(), false, 0);
        edited.title = "新标题".into();
        edited.body = "新正文".into();
        let reqs = edited.into_requests();
        assert_eq!(reqs.len(), 2, "标题和正文同时修改：一次正文 Rewrite + 并进同一次撤销的 Retitle");
        assert!(matches!(&reqs[1], Request::Retitle { title, join: true, .. } if title == "新标题"));
        match &reqs[0] {
            Request::Rewrite { node, old, new, .. } => assert_eq!((*node, old.as_str(), new.as_str()), (Uid(2), "原正文", "新正文")),
            _ => panic!("应产出 Request::Rewrite"),
        }

        // 线在快照里已被删掉时，退出收口不应补发 Connect 把线重新连回来。
        let key = kb_scene::edge_hit::EdgeKey { from: Uid(1), to: Uid(2), ty: "supports".into() };
        let mut note_edit = crate::note_edit::NoteEdit::new(key, None);
        note_edit.line.text = "补充说明".into();
        assert!(Editing::Note(note_edit).into_requests(&snap).is_empty(), "已删连线不应被退出收口重建");
    }

    /// T8：新建的空卡一收口就删；所以按在这张卡自己身上不能收口（`is_card`），别的卡才收口。
    #[test]
    fn pressing_the_card_being_edited_keeps_the_edit_open() {
        let mut e = Edit::new(Uid(1), Uid(2), String::new(), String::new(), false, 0);
        e.created = true;
        let editing = Editing::Card(e);
        assert!(editing.is_card(Uid(1)) && !editing.is_card(Uid(3)));
        let reqs = editing.into_requests(&Snapshot::default());
        assert!(matches!(reqs.as_slice(), [Request::Discard(n)] if *n == Uid(2)), "空的新卡收口 = 删除，所以拖它之前不能收口");
    }

    /// 按下、松开分在两帧（真窗口里就是这样）：双击建卡时第二下的松手、按在卡的内边距上，egui 都不放焦点、编辑都不收口，
    /// 按在空处时光标进最近的输入框；只有 Esc 在这里收口（按到卡外面由白板收口，edit_press.rs）。
    #[test]
    fn press_and_release_in_separate_frames_keep_the_edit() {
        let theme = kb_theme::load(&[]).unwrap();
        let ctx = egui::Context::default();
        crate::egui_layer::focus_rules(&ctx);
        let slot = |rect| Some(Slot { rect, size: 16.0, line: 20.0, tracking: 0.0, weight: 400.0, color: [0.0, 0.0, 0.0, 1.0] });
        let b = EditBox { card: [0.0, 0.0, 200.0, 100.0], title: slot([20.0, 20.0, 180.0, 40.0]), body: slot([20.0, 40.0, 180.0, 80.0]) };
        let mut e = Edit::new(Uid(1), Uid(2), String::new(), String::new(), false, 0);
        e.created = true;
        let mut at = None;
        let mut frame = |events: Vec<egui::Event>, e: &mut Edit| {
            let raw = egui::RawInput { events, ..Default::default() };
            let mut end = Ending::Keep;
            let mut out = ctx.run_pass(raw, |c| {
                crate::egui_layer::press_blur(c, at);
                end = show(c, &theme, e, Some(&b), 1.0, &mut at);
            });
            out.textures_delta.clear();
            end
        };
        let button = |x: f32, y: f32, pressed: bool| {
            let pos = egui::pos2(x, y);
            vec![egui::Event::PointerMoved(pos), egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]
        };
        let focused = |name: &str| ctx.memory(|m| m.has_focus(Id::unique(name)));
        for _ in 0..3 {
            frame(vec![], &mut e);
        }
        assert!(focused("edit-title"), "刚进编辑光标在标题");
        assert!(frame(button(5.0, 5.0, false), &mut e) == Ending::Keep, "双击建卡第二下的松手落在输入框外：不收口");
        assert!(focused("edit-title"));
        assert!(frame(button(100.0, 95.0, true), &mut e) == Ending::Keep, "按在卡的下边距上不收口");
        assert!(frame(button(100.0, 95.0, false), &mut e) == Ending::Keep);
        frame(vec![], &mut e);
        assert!(focused("edit-body"), "光标进离按处最近的正文");
        let esc = vec![egui::Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }];
        assert!(frame(esc, &mut e) == Ending::Commit, "Esc 收口");
    }

    #[test]
    fn ctrl_enter_commits_and_alt_enter_chains_sibling_without_newline() {
        let theme = kb_theme::load(&[]).unwrap();
        let ctx = egui::Context::default();
        crate::egui_layer::focus_rules(&ctx);
        let slot = |rect| Some(Slot { rect, size: 16.0, line: 20.0, tracking: 0.0, weight: 400.0, color: [0.0, 0.0, 0.0, 1.0] });
        let b = EditBox { card: [0.0, 0.0, 200.0, 100.0], title: slot([20.0, 20.0, 180.0, 40.0]), body: slot([20.0, 40.0, 180.0, 80.0]) };
        let mut at = None;
        let mut run = |events: Vec<egui::Event>, e: &mut Edit| {
            let mut end = Ending::Keep;
            let mut out = ctx.run_pass(egui::RawInput { events, ..Default::default() }, |c| {
                crate::egui_layer::press_blur(c, at);
                end = show(c, &theme, e, Some(&b), 1.0, &mut at);
            });
            out.textures_delta.clear();
            end
        };

        let mut e1 = Edit::new(Uid(1), Uid(2), "标题".into(), String::new(), false, 0);
        for _ in 0..2 {
            run(vec![], &mut e1);
        }
        let ctrl_enter = vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::CTRL }];
        assert!(run(ctrl_enter, &mut e1) == Ending::Commit);
        assert_eq!(e1.title, "标题");
        assert_eq!(e1.chain, None);

        let mut e2 = Edit::new(Uid(3), Uid(4), "标题二".into(), String::new(), false, 0);
        for _ in 0..2 {
            run(vec![], &mut e2);
        }
        let alt_enter = vec![egui::Event::Key { key: Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::ALT }];
        assert!(run(alt_enter, &mut e2) == Ending::Commit);
        assert_eq!(e2.title, "标题二");
        assert_eq!(e2.chain, Some(ChainKind::Sibling));
    }
}
