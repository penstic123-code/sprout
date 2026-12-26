//! 编辑页上的一次编辑（design/editor.md「所见即所得的编辑」）：光标模型、改过的块写回、快捷写法、`[[` 补全的数据。
//! 不知道页在屏幕哪儿：点字给的是"第几块 + 相对这段字左上角的排版坐标"，画在哪由 page_view.rs 定。
//!
//! 一次编辑盖住原文里连着的几块（`base`），每块一个 `Piece`：没改过的记着它的原文和它前面那段空白，写回时原样写出，
//! 所以写回整段时只有改过的块的字节变了，别的格式、空行、注释一个字不动。光标走到相邻的块就把那块收进来（不另起一次）。
//! 写回（光标换块、停手 `[ui.page_edit] save_idle`、关页、关窗口）发 `Request::Rewrite`；同一块里接连的几次写回并成一次撤销。
//! 库里的正文换了（自己的写回到了，或别处改了前后的字），按 kb_domain::rewrite::locate 找回这几块；这几块本身在别处被改了才收掉这次编辑。
//! 标题也在这次编辑里（光标可以在标题里，`on_title`）：纯字、一行，回车 / ↓ 进正文第一块，正文最上面按 ↑ 回到标题。
//! 写回发 `Request::Retitle`（命令层 patch），停手、离开标题、收掉编辑时写；接连几次并成一次撤销，和正文一样。清空也写：卡回到灰的"无标题"。
//! 光标那块露出 Markdown 符号（kb_domain::markdown_reveal）：Field 里排的、光标走的是露出符号后的字（`view`），
//! 草稿和这里对外的位置（`focus`、`text`、补全起点）都是去掉符号的草稿位置，两边只经 `View` 换算。光标一动就按新位置重算露出哪几段。

use std::{collections::BTreeSet, ops::Range, sync::Arc};

use kb_domain::{Id, block_edit::{self, Back, Piece}, markdown::{Block, Kind}, markdown_reveal::View, markdown_write::{self, Draft, Inline, Part}, rewrite};
use kb_render::text::{spans, style};
use kb_scene::{draw::Text, page::{self, BlockSel, Caret, Doc, Overlay, Slot}};
use kb_text::{Field, Move, Typesetter};

use crate::ops::Request;

/// 文档里的文字位置：大标题字节偏移，或编辑叠层后的页块序号 + 该块草稿字节偏移。
/// 变体顺序即文档顺序（标题在正文各块之前），可直接比较先后。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Mark {
    Title(usize),
    Block(usize, usize),
}

fn clamp_char(s: &str, i: usize) -> usize {
    let mut p = i.min(s.len());
    while p > 0 && !s.is_char_boundary(p) {
        p -= 1;
    }
    p
}

/// 按给定排版参数算出这段字内 `range` 的选区矩形（用于跨块选区固定端的部分高亮）。
fn rects_for(ts: &mut Typesetter, slot: &Text, range: Range<usize>) -> Vec<[f32; 4]> {
    let a = clamp_char(&slot.text, range.start);
    let b = clamp_char(&slot.text, range.end);
    if a == b {
        return Vec::new();
    }
    let sp = spans(slot);
    let st = style(slot, &sp);
    let mut f = Field::new(ts, &st, b);
    f.select(a..b);
    f.selection()
}

pub struct Session {
    pub node: Id,
    doc: Arc<Doc>,
    /// 盖在 doc.blocks[first..first + count] 上；base 是这几块在 doc.body 里的范围（结尾的空白不算）。
    first: usize,
    count: usize,
    base: Range<usize>,
    /// 发出去、doc 还没跟上的几次写回（先发的在前）：base 这段在库里依次会变成什么。
    written: Vec<String>,
    pieces: Vec<Piece>,
    /// 光标在第几块，它的排版和选区；slot 是这块上一帧怎么排的（字体、字号、折行宽）。
    pub at: usize,
    field: Option<Field>,
    /// 光标那块此刻显示的字（露出了哪些符号）；Field 的位置是它里面的位置。光标在标题里时是 None（标题是纯字，位置就是字里的位置）。
    view: Option<View>,
    slot: Option<Text>,
    /// 有没写回的改动；最后一次改在什么时候（秒）。
    dirty: bool,
    pub edited: f64,
    /// 这一块已经写回过一次：下一次写回并进同一次撤销。
    join: bool,
    /// `[[` 补全开着：`[[` 在光标这块里的字节位置、选中第几个。
    pub complete: Option<usize>,
    pub pick: usize,
    /// 刚拿掉了组到一半的字：下一帧叫系统输入法也收掉（page_keys 交给 egui）。
    pub interrupt: bool,
    /// 标题的字、光标在不在标题里、有没写回的改动、下一次写回并不并进上一次撤销。
    title: String,
    on_title: bool,
    title_dirty: bool,
    title_join: bool,
    /// 发出去、doc 还没跟上的那次标题（跟上之前不拿 doc 的标题盖掉自己的）。
    title_sent: Option<String>,
    /// 跨块选区的固定端（None = 单块内选区或光标）；活动端是当前光标（`on_title`/`at` + `focus()`）。
    span_anchor: Option<Mark>,
    /// 跨块选区固定端所在块（None = 标题，Some(i) = 页块序号）的部分选区矩形；None 表示整块全选。
    span_anchor_rects: Option<(Option<usize>, Vec<[f32; 4]>)>,
}

pub fn editable(k: &Kind) -> bool {
    !matches!(k, Kind::Image { .. } | Kind::Rule)
}

/// 一块在正文里的范围，结尾的空白不算（嵌套列表的父项会带着子项前面的换行和缩进）。空行块本身就是空白，范围整个算。
fn trimmed(body: &str, b: &Block) -> Range<usize> {
    if matches!(b.kind, Kind::Gap { .. }) { b.src.clone() } else { b.src.start..b.src.start + body[b.src.clone()].trim_end().len() }
}

impl Session {
    /// 从 doc 的第 j 块开始编辑；j 是块数（或这块不能打字）时在末尾接一个空段落。光标放在这块开头。
    pub fn new(doc: Arc<Doc>, j: usize) -> Self {
        let mut s = match doc.blocks.get(j).filter(|b| editable(&b.kind)) {
            Some(b) => {
                let base = trimmed(&doc.body, b);
                let piece = Piece { draft: Draft::read(b, &doc.body), orig: Some(doc.body[base.clone()].to_string()), gap: None };
                Session::with(doc.clone(), j, 1, base, piece)
            }
            None => {
                let end = doc.body.trim_end().len();
                let lead = if end > 0 { "\n\n" } else { "" };
                Session::with(doc.clone(), doc.blocks.len(), 0, end..end, Piece { draft: Draft::para(), orig: None, gap: Some(lead.into()) })
            }
        };
        s.dirty = false;
        s
    }

    fn with(doc: Arc<Doc>, first: usize, count: usize, base: Range<usize>, piece: Piece) -> Self {
        let (node, title) = (doc.node, doc.title.clone());
        Self { node, doc, first, count, base, written: Vec::new(), pieces: vec![piece], at: 0, field: None, view: None, slot: None, dirty: false, edited: 0.0, join: false, complete: None, pick: 0, interrupt: false, title, on_title: false, title_dirty: false, title_join: false, title_sent: None, span_anchor: None, span_anchor_rects: None }
    }

    /// 页上第 i 块（盖上编辑之后的顺序）是这次编辑的第几块；不是就是 doc 里的第几块（Err）。
    pub fn source(&self, i: usize) -> Result<usize, usize> {
        if i < self.first {
            Err(i)
        } else if i < self.first + self.pieces.len() {
            Ok(i - self.first)
        } else {
            Err(i - self.pieces.len() + self.count)
        }
    }

    /// 这一帧盖在页上的东西。
    pub fn overlay(&self) -> Overlay {
        let shown = |k: usize| self.view.as_ref().filter(|_| k == self.at && !self.on_title);
        let blocks = self.pieces.iter().enumerate().map(|(k, p)| shown(k).map_or_else(|| p.draft.block(), |v| v.block(&p.draft))).collect();
        let faint = shown(self.at).map_or_else(Vec::new, View::faint);
        let cross = self.span_anchor.is_some();
        let caret = match &self.field {
            Some(f) => Caret { caret: f.caret(0.0), lit: !cross, selection: f.selection(), compose: f.composing(), faint },
            None => Caret { caret: [0.0; 4], lit: false, selection: Vec::new(), compose: Vec::new(), faint },
        };
        let (title_sel, block_sels) = self.cross_sels();
        Overlay { first: self.first, count: self.count, blocks, title: self.title.clone(), at: (!self.on_title).then_some(self.at), caret, title_sel, block_sels }
    }

    fn clear_span(&mut self) {
        self.span_anchor = None;
        self.span_anchor_rects = None;
    }

    fn focus_mark(&self) -> Mark {
        if self.on_title { Mark::Title(self.focus()) } else { Mark::Block(self.block(), self.focus()) }
    }

    fn anchor_mark(&self) -> Mark {
        if let Some(m) = self.span_anchor {
            return m;
        }
        let a = self.sel().start;
        if self.on_title { Mark::Title(a) } else { Mark::Block(self.block(), a) }
    }

    fn span_bounds(&self) -> Option<(Mark, Mark)> {
        let anc = self.span_anchor?;
        let foc = self.focus_mark();
        Some(if anc <= foc { (anc, foc) } else { (foc, anc) })
    }

    fn block_text(&self, i: usize) -> Option<String> {
        match self.source(i) {
            Ok(k) => self.pieces.get(k).filter(|p| editable(&p.draft.kind)).map(|p| p.draft.text.clone()),
            Err(j) => self.doc.blocks.get(j).filter(|b| editable(&b.kind)).map(|b| Draft::read(b, &self.doc.body).text),
        }
    }

    fn cross_sels(&self) -> (Option<BlockSel>, Vec<(usize, BlockSel)>) {
        let Some((lo, hi)) = self.span_bounds() else { return (None, Vec::new()) };
        let title_sel = if !self.on_title && matches!(lo, Mark::Title(_)) && !self.title.is_empty() {
            match &self.span_anchor_rects {
                Some((None, rects)) => Some(BlockSel::Rects(rects.clone())),
                _ => Some(BlockSel::Full),
            }
        } else {
            None
        };
        let mut block_sels = Vec::new();
        if let Mark::Block(hi_b, _) = hi {
            let lo_b = match lo {
                Mark::Title(_) => 0,
                Mark::Block(b, _) => b,
            };
            let total = self.total();
            for i in lo_b..=hi_b.min(total.saturating_sub(1)) {
                if !self.on_title && i == self.block() {
                    continue;
                }
                if !self.editable_at(i) {
                    continue;
                }
                let sel = match &self.span_anchor_rects {
                    Some((Some(b), rects)) if *b == i => BlockSel::Rects(rects.clone()),
                    _ => BlockSel::Full,
                };
                block_sels.push((i, sel));
            }
        }
        (title_sel, block_sels)
    }

    /// 光标在标题里。
    pub fn on_title(&self) -> bool {
        self.on_title
    }

    /// 页画完一帧：换上新的 doc（库里的正文变了）、按这块这一帧的排法重排光标那块（head：标题那段字）。返回 false = 这几块在别处被改了，这次编辑该收掉（调用方先把没写回的发出去）。
    pub fn sync(&mut self, ts: &mut Typesetter, doc: &Arc<Doc>, slots: &[Slot], head: Option<&Slot>) -> bool {
        if !Arc::ptr_eq(doc, &self.doc) {
            self.retitle(doc);
            if !self.anchor(doc) {
                return false;
            }
        }
        let slot = if self.on_title { head } else { slots.iter().find(|s| s.block == self.first + self.at) };
        let Some(slot) = slot else { return true };
        let same = self.slot.as_ref().is_some_and(|t| t.font == slot.text.font && t.size == slot.text.size && t.max_width == slot.text.max_width && t.weight == slot.text.weight);
        if !same || self.field.is_none() {
            let range = self.sel();
            self.slot = Some(slot.text.clone());
            self.relayout(ts, range);
        }
        true
    }

    /// 新的 doc 的标题：自己发的那次到了就不再等；没有没写回、没在等的，就跟上库里的（别处改了标题）。
    fn retitle(&mut self, doc: &Doc) {
        if self.title_sent.as_deref() == Some(doc.title.as_str()) {
            self.title_sent = None;
        }
        if !self.title_dirty && self.title_sent.is_none() && self.title != doc.title {
            self.title = doc.title.clone();
            if self.on_title {
                // 字换了：光标按新字重排（放到开头）。
                self.field = None;
            }
        }
    }

    /// 新的 doc：base 这段在库里现在是发出去的某次写回（到了），或还是原来那段（没写回过 / 写回还没进这份快照）。
    /// 前后的字变了就跟着平移（kb_domain::rewrite::locate），找不到返回 false。
    fn anchor(&mut self, doc: &Arc<Doc>) -> bool {
        let was = self.doc.body[self.base.clone()].to_string();
        let cands: Vec<&str> = self.written.iter().rev().map(String::as_str).chain([was.as_str()]).collect();
        let Some((k, at)) = rewrite::locate(&self.doc.body, self.base.clone(), &cands, &doc.body) else { return false };
        let end = at + cands[k].len();
        let landed = k < self.written.len();
        let inside: Vec<usize> = (0..doc.blocks.len()).filter(|&j| doc.blocks[j].src.start >= at && doc.blocks[j].src.start < end.max(at + 1)).collect();
        let old_first = self.first;
        self.first = inside.first().copied().unwrap_or_else(|| doc.blocks.iter().position(|b| b.src.start >= end).unwrap_or(doc.blocks.len()));
        self.count = inside.len();
        self.base = at..end;
        if let Some(Mark::Block(b, off)) = self.span_anchor {
            let shifted = b as isize + (self.first as isize - old_first as isize);
            if shifted >= 0 {
                self.span_anchor = Some(Mark::Block(shifted as usize, off));
                if let Some((Some(rb), _)) = self.span_anchor_rects.as_mut() {
                    *rb = shifted as usize;
                }
            } else {
                self.clear_span();
            }
        }
        if landed {
            // 这一次和比它早发的都已经在库里了。
            let n = self.written.len() - k;
            self.written.drain(..n);
        }
        self.doc = doc.clone();
        true
    }

    /// 光标这块的排版参数（上一帧的）配上它此刻的字。range：选区（anchor..focus），草稿里的位置；按它重算露出哪几段符号。
    fn relayout(&mut self, ts: &mut Typesetter, range: Range<usize>) {
        self.view = (!self.on_title).then(|| {
            let d = &self.pieces[self.at].draft;
            View::of(d, range.start.min(range.end)..range.start.max(range.end))
        });
        let at = |p: usize| self.view.as_ref().map_or(p, |v| v.to_view(p));
        let shown = at(range.start)..at(range.end);
        self.lay(ts, shown);
    }

    /// 按此刻的 view（或标题）重排 Field，选区放在 shown（显示里的位置）。
    fn lay(&mut self, ts: &mut Typesetter, shown: Range<usize>) {
        let Some(slot) = &self.slot else { return };
        let (text, sp) = match &self.view {
            Some(v) => page::styled(&v.block(&self.pieces[self.at].draft).runs),
            None => (self.title.clone(), Vec::new()),
        };
        let t = Text { text, spans: sp, ..slot.clone() };
        let sp = spans(&t);
        let st = style(&t, &sp);
        let compose = self.field.as_ref().and_then(|f| f.compose.clone());
        match &mut self.field {
            Some(f) => f.relayout(ts, &st, shown),
            None => {
                let mut f = Field::new(ts, &st, shown.end);
                f.select(shown);
                self.field = Some(f);
            }
        }
        if let Some(f) = &mut self.field {
            f.compose = compose;
        }
    }

    /// 选区（anchor..focus）在草稿里的位置。
    fn sel(&self) -> Range<usize> {
        let to = |p: usize| self.view.as_ref().map_or(p, |v| v.to_draft(p));
        self.field.as_ref().map_or(0..0, |f| to(f.anchor())..to(f.focus()))
    }

    /// 选区从小到大（草稿里的位置）。
    fn range(&self) -> Range<usize> {
        let r = self.sel();
        r.start.min(r.end)..r.start.max(r.end)
    }

    /// 光标在显示的字里动过（方向键、点字、拖选）：按新位置重算露出哪几段，变了就重排、光标换算到新的字里。
    fn reveal(&mut self, ts: &mut Typesetter) {
        let Some(v) = &self.view else { return };
        let r = self.range();
        let next = View::of(&self.pieces[self.at].draft, r);
        if next.text != v.text {
            self.relayout(ts, self.sel());
        }
    }

    pub fn composing(&self) -> bool {
        self.field.as_ref().is_some_and(|f| f.compose.is_some())
    }

    /// 结束组字：组到一半的字（拼音）拿掉、不进正文，并叫系统输入法也收掉。点字、收掉编辑之前都先调它。
    pub fn cancel_compose(&mut self, ts: &mut Typesetter) {
        let Some(r) = self.field.as_ref().and_then(|f| f.compose.clone()) else { return };
        if let Some(f) = &mut self.field {
            f.compose = None;
        }
        self.edit(ts, r, "");
        self.interrupt = true;
    }

    /// 命令线程说一次写回（正文或标题）没写进去：草稿还在，重新记成没写回，停手后按 doc 里的原样再写（和库里一样的不发）。
    pub fn unwritten(&mut self, now: f64) {
        self.written.clear();
        self.title_sent = None;
        (self.dirty, self.title_dirty, self.edited, self.join, self.title_join) = (true, true, now, false, false);
    }

    /// 光标这块的字（补全的查询词从这里取）；光标在标题里就是标题。
    pub fn text(&self) -> &str {
        if self.on_title { &self.title } else { &self.pieces[self.at].draft.text }
    }

    /// 光标这块（标题或正文）显示里的 r 换成 s，记成改过，重排、光标放到 s 后面。正文经 `View::edit`：碰到露出的符号就按原文重读。
    fn edit(&mut self, ts: &mut Typesetter, r: Range<usize>, s: &str) {
        let Some(v) = self.view.take() else {
            self.title.replace_range(r.clone(), s);
            self.title_dirty = true;
            let at = r.start + s.len();
            return self.lay(ts, at..at);
        };
        let p = &mut self.pieces[self.at];
        let c = v.edit(&mut p.draft, r.clone(), s);
        p.orig = None;
        self.dirty = true;
        // 在空行块里打了字：那一行成段落（块拆开、光标跟着进去）；只是换行数变了就只改行数。
        let (at, c) = block_edit::settle_gap(&mut self.pieces, self.at, c);
        self.at = at;
        self.relayout(ts, c..c);
        // 光标就留在打字的地方（`**粗|**` 里打字不跳到结尾符号外面）；那里不是草稿的 c 才按 c 换算。
        let want = r.start + s.len();
        if let (Some(v), Some(f)) = (&self.view, &mut self.field)
            && want <= v.text.len()
            && v.to_draft(want) == c
        {
            f.select(want..want);
        }
    }

    /// 光标在草稿里的位置。
    pub fn focus(&self) -> usize {
        self.sel().end
    }

    /// 光标那块在页上是第几块（盖上编辑之后的顺序，和 Slot::block 同一种数法）。
    pub fn block(&self) -> usize {
        self.first + self.at
    }

    /// 页上一共几块（盖上编辑之后）。
    pub fn total(&self) -> usize {
        self.doc.blocks.len() + self.pieces.len() - self.count
    }

    /// 有没写回的改动（停手 save_idle 后写回看它）。
    pub fn dirty(&self) -> bool {
        self.dirty || self.title_dirty
    }

    /// `[[` 补全此刻的查询词（`[[` 后面到光标）。
    pub fn query(&self) -> Option<&str> {
        let start = self.complete?;
        self.text().get(start + 2..self.focus())
    }

    /// 光标在这一块里的屏幕矩形要的：排版坐标的光标矩形。
    pub fn caret(&self) -> Option<[f32; 4]> {
        self.field.as_ref().map(|f| f.caret(0.0))
    }

    /// 光标换到这次编辑的第 k 块（不在这次编辑里的块先 reach 进来）。换块、从标题下来时，有改动就写回。
    fn focus_piece(&mut self, k: usize, out: &mut Vec<Request>) {
        if k != self.at || self.on_title {
            out.extend(self.commit());
            (self.at, self.on_title, self.field, self.view, self.join, self.complete) = (k, false, None, None, false, None);
        }
    }

    /// 光标进标题：正文有改动先写回。
    fn focus_title(&mut self, out: &mut Vec<Request>) {
        if !self.on_title {
            out.extend(self.commit());
            (self.on_title, self.field, self.view, self.title_join, self.complete) = (true, None, None, false, None);
        }
    }

    /// 点在标题这段字里的 (x, y)（排版单位）；head 是标题这一帧的排法。extend：按住拖。
    pub fn point_title(&mut self, ts: &mut Typesetter, head: &Slot, xy: [f32; 2], extend: bool, word: bool, out: &mut Vec<Request>) {
        self.cancel_compose(ts);
        if extend && !self.on_title {
            return;
        }
        if !extend {
            self.clear_span();
        }
        self.focus_title(out);
        if self.field.is_none() {
            self.slot = Some(head.text.clone());
            self.relayout(ts, 0..0);
        }
        if let Some(f) = &mut self.field {
            if word { f.word(xy[0], xy[1]) } else { f.point(xy[0], xy[1], extend) }
        }
    }

    /// 跨块拖选 / Shift+点击落到标题里的 (x, y)。
    pub fn drag_title(&mut self, ts: &mut Typesetter, head: &Slot, xy: [f32; 2], slots: &[Slot], out: &mut Vec<Request>) {
        self.cancel_compose(ts);
        let anc = self.anchor_mark();
        let off = {
            let sp = spans(&head.text);
            let st = style(&head.text, &sp);
            let mut f = Field::new(ts, &st, 0);
            f.point(xy[0], xy[1], false);
            clamp_char(&self.title, f.focus())
        };
        self.extend_to(ts, anc, Mark::Title(off), slots, Some(head), out);
    }

    /// 跨块拖选 / Shift+点击落到第 i 块里的 (x, y)。
    pub fn drag(&mut self, ts: &mut Typesetter, i: usize, xy: [f32; 2], slots: &[Slot], head: Option<&Slot>, out: &mut Vec<Request>) {
        self.cancel_compose(ts);
        if !self.editable_at(i) {
            return;
        }
        let anc = self.anchor_mark();
        let off = if !self.on_title && i == self.block() {
            let raw = if let Some(f) = &mut self.field {
                let saved = f.anchor()..f.focus();
                f.point(xy[0], xy[1], false);
                let p = f.focus();
                f.select(saved);
                Some(p)
            } else {
                None
            };
            raw.map_or(0, |p| self.view.as_ref().map_or(p, |v| v.to_draft(p)))
        } else if let Some(slot) = slots.iter().find(|s| s.block == i) {
            let sp = spans(&slot.text);
            let st = style(&slot.text, &sp);
            let mut f = Field::new(ts, &st, 0);
            f.point(xy[0], xy[1], false);
            let text_len = self.block_text(i).map_or(0, |t| t.len());
            f.focus().min(text_len)
        } else {
            self.block_text(i).map_or(0, |t| t.len())
        };
        self.extend_to(ts, anc, Mark::Block(i, off), slots, head, out);
    }

    /// 把选区从固定端 `anc` 拉到活动端 `target`（同块则自动退回单块选区，跨块则点亮全部中间块与两端）。
    fn extend_to(&mut self, ts: &mut Typesetter, anc: Mark, target: Mark, slots: &[Slot], head: Option<&Slot>, out: &mut Vec<Request>) {
        self.complete = None;
        match (anc, target) {
            (Mark::Title(a), Mark::Title(b)) => {
                self.clear_span();
                self.focus_title(out);
                if let Some(h) = head {
                    self.slot = Some(h.text.clone());
                }
                let (a, b) = (clamp_char(&self.title, a), clamp_char(&self.title, b));
                self.relayout(ts, a..b);
                return;
            }
            (Mark::Block(bi, a), Mark::Block(bj, b)) if bi == bj => {
                self.clear_span();
                let k = match self.source(bi) {
                    Ok(k) => k,
                    Err(j) if self.doc.blocks.get(j).is_some_and(|blk| editable(&blk.kind)) => self.reach(j),
                    Err(_) => return,
                };
                self.focus_piece(k, out);
                if self.slot.is_none() {
                    self.slot = slots.iter().find(|s| s.block == bi).map(|s| s.text.clone());
                }
                let text = &self.pieces[self.at].draft.text;
                let (a, b) = (clamp_char(text, a), clamp_char(text, b));
                self.relayout(ts, a..b);
                return;
            }
            _ => {}
        }

        // 真正跨块（或跨标题与正文）：先聚焦活动端并按方向拉满该端选区，再记下固定端位置与部分选区矩形。
        let forward = anc <= target;
        match target {
            Mark::Title(off) => {
                self.focus_title(out);
                if let Some(h) = head {
                    self.slot = Some(h.text.clone());
                }
                let off = clamp_char(&self.title, off);
                let end = self.title.len();
                let r = if forward { 0..off } else { end..off };
                self.relayout(ts, r);
            }
            Mark::Block(bi, off) => {
                let k = match self.source(bi) {
                    Ok(k) => k,
                    Err(j) if self.doc.blocks.get(j).is_some_and(|blk| editable(&blk.kind)) => self.reach(j),
                    Err(_) => return,
                };
                self.focus_piece(k, out);
                if let Some(sl) = slots.iter().find(|s| s.block == bi) {
                    self.slot = Some(sl.text.clone());
                }
                let end = self.pieces[self.at].draft.text.len();
                let off = clamp_char(&self.pieces[self.at].draft.text, off);
                let r = if forward { 0..off } else { end..off };
                self.relayout(ts, r);
            }
        }
        self.span_anchor = Some(anc);
        self.span_anchor_rects = match anc {
            Mark::Title(a) => {
                let end = self.title.len();
                let a = clamp_char(&self.title, a);
                let r = if forward { a..end } else { 0..a };
                if r.start == 0 && r.end >= end {
                    None
                } else if r.is_empty() {
                    Some((None, Vec::new()))
                } else {
                    head.map(|h| (None, rects_for(ts, &h.text, r)))
                }
            }
            Mark::Block(bi, a) => {
                let text = self.block_text(bi).unwrap_or_default();
                let end = text.len();
                let a = clamp_char(&text, a);
                let r = if forward { a..end } else { 0..a };
                if r.start == 0 && r.end >= end {
                    None
                } else if r.is_empty() {
                    Some((Some(bi), Vec::new()))
                } else {
                    slots.iter().find(|s| s.block == bi).map(|sl| (Some(bi), rects_for(ts, &sl.text, r)))
                }
            }
        };
    }

    /// 从标题下到正文第一块能打字的块开头（回车、↓）。
    pub fn to_body(&mut self, ts: &mut Typesetter, slots: &[Slot], out: &mut Vec<Request>) {
        if let Some(i) = (0..self.total()).find(|&i| self.editable_at(i)) {
            self.point(ts, i, [0.0, 0.0], false, false, slots, out);
        }
    }

    /// 把 doc 的第 j 块（这次编辑前后的）连同中间的块收进这次编辑，返回它是第几块。
    fn reach(&mut self, j: usize) -> usize {
        let body = &self.doc.body;
        let read = |i: usize| {
            let b = &self.doc.blocks[i];
            Piece { draft: Draft::read(b, body), orig: Some(body[trimmed(body, b)].to_string()), gap: None }
        };
        let gap = |a: usize, b: usize| body[trimmed(body, &self.doc.blocks[a]).end..self.doc.blocks[b].src.start].to_string();
        if j < self.first {
            let mut front: Vec<Piece> = (j..self.first).map(read).collect();
            for (n, i) in (j..self.first).enumerate().skip(1) {
                front[n].gap = Some(gap(i - 1, i));
            }
            let start = self.doc.blocks[j].src.start;
            let lead = &body[start..self.base.start];
            if let Some(first) = self.pieces.first_mut().filter(|_| self.count > 0) {
                first.gap = Some(gap(self.first - 1, self.first));
            }
            for w in &mut self.written {
                w.insert_str(0, lead);
            }
            self.base.start = start;
            let n = front.len();
            front.extend(self.pieces.drain(..));
            self.pieces = front;
            self.at += n;
            self.count += n;
            self.first = j;
            0
        } else {
            let tail = self.first + self.count;
            let mut back: Vec<Piece> = (tail..=j).map(read).collect();
            for (n, i) in (tail..=j).enumerate() {
                back[n].gap = (i > 0 && (i > tail || self.count > 0)).then(|| gap(i - 1, i));
            }
            let end = trimmed(body, &self.doc.blocks[j]).end;
            let more = &body[self.base.end..end];
            for w in &mut self.written {
                w.push_str(more);
            }
            self.base.end = end;
            self.count += back.len();
            self.pieces.extend(back);
            self.pieces.len() - 1
        }
    }

    /// 点在页上第 i 块、这段字里的 (x, y)（排版单位）。extend：按住拖。
    pub fn point(&mut self, ts: &mut Typesetter, i: usize, xy: [f32; 2], extend: bool, word: bool, slots: &[Slot], out: &mut Vec<Request>) {
        if extend {
            return self.drag(ts, i, xy, slots, None, out);
        }
        self.cancel_compose(ts);
        self.clear_span();
        let k = match self.source(i) {
            Ok(k) => k,
            Err(j) if self.doc.blocks.get(j).is_some_and(|b| editable(&b.kind)) => self.reach(j),
            Err(_) => return,
        };
        self.focus_piece(k, out);
        // 点到别处：`[[` 补全的起点作废（不然之后回车、打 `]]` 会把起点到光标的一大段换成双链）。
        self.complete = None;
        if self.field.is_none() {
            self.slot = slots.iter().find(|s| s.block == i).map(|s| s.text.clone());
            self.relayout(ts, 0..0);
        }
        if let Some(f) = &mut self.field {
            if word { f.word(xy[0], xy[1]) } else { f.point(xy[0], xy[1], false) }
        }
        self.reveal(ts);
    }

    /// 改光标这块的字：选区（或组字的那段）换成 s，光标放到 s 后面；跨块选区会先删掉跨块内容再插入。
    fn put(&mut self, ts: &mut Typesetter, s: &str, now: f64) {
        if self.span_anchor.is_some() {
            self.replace_span(ts, s, now);
            return;
        }
        let Some(f) = &self.field else { return };
        let r = f.compose.clone().unwrap_or_else(|| f.range());
        // 空范围换成空字什么也没改（块尾按 Delete、没选中就剪切）：不动字、不标脏、不重序列化这一块。
        if r.is_empty() && s.is_empty() {
            return;
        }
        // 标题只有一行：粘贴进来的换行换成空格。
        let s = if self.on_title { s.replace('\n', " ") } else { s.to_string() };
        self.edit(ts, r, &s);
        self.edited = now;
    }

    /// 删除或替换跨块选区：保留首块前缀与尾块后缀并合并成一块（选到标题时同步裁掉标题与选中的正文）。
    fn replace_span(&mut self, ts: &mut Typesetter, s: &str, now: f64) {
        let Some((lo, hi)) = self.span_bounds() else { return };
        self.clear_span();
        self.complete = None;
        match (lo, hi) {
            (Mark::Title(t_off), Mark::Title(t_end)) => {
                let (a, b) = (clamp_char(&self.title, t_off), clamp_char(&self.title, t_end));
                let rep = s.replace('\n', " ");
                self.title.replace_range(a..b, &rep);
                (self.on_title, self.title_dirty, self.edited, self.title_join) = (true, true, now, false);
                let caret = a + rep.len();
                self.relayout(ts, caret..caret);
            }
            (Mark::Title(t_off), Mark::Block(hi_b, hi_off)) => {
                let t_off = clamp_char(&self.title, t_off);
                let rep = s.replace('\n', " ");
                self.title.replace_range(t_off.., &rep);
                self.title_dirty = true;
                self.title_join = false;
                // 选中的正文块全部收进来裁掉（0..=hi_b）。
                if let Err(j) = self.source(0)
                    && j < self.doc.blocks.len()
                {
                    self.reach(j);
                }
                if let Err(j) = self.source(hi_b)
                    && j < self.doc.blocks.len()
                {
                    self.reach(j);
                }
                if let (Ok(lo_k), Ok(hi_k)) = (self.source(0), self.source(hi_b)) {
                    let mut tail = self.pieces[hi_k].draft.clone();
                    let cut = clamp_char(&tail.text, hi_off);
                    tail.replace(0..cut, "");
                    if tail.text.is_empty() && lo_k == 0 && hi_k + 1 == self.pieces.len() {
                        tail = Draft::para();
                    }
                    self.pieces[lo_k].draft = tail;
                    self.pieces[lo_k].orig = None;
                    if hi_k > lo_k {
                        self.pieces.drain(lo_k + 1..=hi_k);
                    }
                    self.at = lo_k;
                    self.dirty = true;
                    self.join = false;
                }
                (self.on_title, self.edited, self.field, self.view) = (true, now, None, None);
                let caret = t_off + rep.len();
                self.relayout(ts, caret..caret);
            }
            (Mark::Block(lo_b, lo_off), Mark::Block(hi_b, hi_off)) => {
                if let Err(j) = self.source(lo_b)
                    && j < self.doc.blocks.len()
                {
                    self.reach(j);
                }
                if let Err(j) = self.source(hi_b)
                    && j < self.doc.blocks.len()
                {
                    self.reach(j);
                }
                let (Ok(lo_k), Ok(hi_k)) = (self.source(lo_b), self.source(hi_b)) else { return };
                let lo_off = clamp_char(&self.pieces[lo_k].draft.text, lo_off);
                let hi_end = self.pieces[hi_k].draft.text.len();
                let hi_off = clamp_char(&self.pieces[hi_k].draft.text, hi_off);
                let mut tail = self.pieces[hi_k].draft.clone();
                tail.replace(0..hi_off, "");
                let wiped_all = lo_off == 0 && hi_off >= hi_end && lo_k < hi_k;
                let head = &mut self.pieces[lo_k];
                let head_end = head.draft.text.len();
                head.draft.replace(lo_off..head_end, s);
                if wiped_all {
                    head.draft.kind = Kind::Para;
                    head.draft.indent = 0;
                }
                let caret = lo_off + s.len();
                if lo_k < hi_k {
                    let seam = head.draft.text.len();
                    head.draft.replace(seam..seam, &tail.text);
                    for sp in tail.spans {
                        head.draft.paint(sp.range.start + seam..sp.range.end + seam, Some(sp.mark));
                    }
                    self.pieces[lo_k].orig = None;
                    self.pieces.drain(lo_k + 1..=hi_k);
                } else {
                    self.pieces[lo_k].orig = None;
                }
                self.at = lo_k;
                (self.on_title, self.dirty, self.edited, self.join, self.field, self.view) = (false, true, now, false, None, None);
                self.relayout(ts, caret..caret);
            }
            (Mark::Block(..), Mark::Title(_)) => {}
        }
    }

    /// 打字、粘贴、输入法提交。打完看行首快捷写法和 `[[` 补全。
    pub fn insert(&mut self, ts: &mut Typesetter, s: &str, now: f64) {
        self.put(ts, s, now);
        if let Some(f) = &mut self.field {
            f.compose = None;
        }
        // 标题是纯字：没有行首快捷写法、没有 `[[` 补全。
        if self.on_title {
            return;
        }
        let at = self.focus();
        let d = &mut self.pieces[self.at].draft;
        let before = d.clone();
        match d.shortcut() {
            Some(cut) if cut == at => {
                if d.kind == Kind::Rule {
                    // 分隔线没有字：后面接一个空段落，光标进去。
                    self.pieces.insert(self.at + 1, Piece { draft: Draft::para(), orig: None, gap: None });
                    self.at += 1;
                    (self.field, self.view, self.slot) = (None, None, None);
                } else {
                    self.relayout(ts, 0..0);
                }
            }
            Some(_) => *d = before,
            None => {}
        }
        // 快捷写法拿掉了行首符号，光标跟着挪了：重新取。
        let at = self.focus();
        let text = &self.pieces[self.at].draft.text;
        if let Some(start) = self.complete {
            if text.get(start..start + 2) != Some("[[") {
                self.complete = None;
            } else if text[..at.min(text.len())].ends_with("]]") && at >= start + 4 {
                // 自己打完了 `]]`：中间的字就是目标。
                let target = text[start + 2..at - 2].to_string();
                self.choose(ts, &target, now);
            }
        } else if text[..at.min(text.len())].ends_with("[[") {
            (self.complete, self.pick) = (Some(at - 2), 0);
        }
    }

    /// 输入法组字中：组的字先插进去（画下划线），提交时整段换掉。
    pub fn preedit(&mut self, ts: &mut Typesetter, s: &str, now: f64) {
        let Some(f) = &self.field else { return };
        let start = f.compose.clone().unwrap_or_else(|| f.range()).start;
        self.put(ts, s, now);
        if let Some(f) = &mut self.field {
            f.compose = (!s.is_empty()).then(|| start..start + s.len());
        }
    }

    /// 补全选中一张卡：`[[查询词` 换成卡名，写成双链。
    pub fn choose(&mut self, ts: &mut Typesetter, title: &str, now: f64) {
        let Some(start) = self.complete.take() else { return };
        let end = self.focus();
        if end < start + 2 || self.text().get(start..start + 2) != Some("[[") {
            return;
        }
        let p = &mut self.pieces[self.at];
        p.draft.replace_plain(start..end, title);
        p.draft.paint(start..start + title.len(), Some(Inline::Wiki(title.to_string())));
        p.orig = None;
        (self.dirty, self.edited) = (true, now);
        let at = start + title.len();
        self.relayout(ts, at..at);
    }

    /// 方向键：出了这块的上 / 下边就走到相邻能打字、且没被折叠藏住的块（光标放到那块的开头 / 结尾）；正文最上面再往上是标题（head 那段字），标题往下是正文。
    /// 按着 Shift（`extend`）时支持跨块、跨标题连续拉选区。
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, ts: &mut Typesetter, m: Move, extend: bool, slots: &[Slot], head: Option<&Slot>, folded: &BTreeSet<usize>, out: &mut Vec<Request>) {
        // 跨块选区下按不带 Shift 的方向键：收拢到选区的头或尾。
        if !extend && let Some((lo, hi)) = self.span_bounds() {
            let to = match m {
                Move::Left | Move::WordLeft | Move::Up | Move::LineStart => lo,
                Move::Right | Move::WordRight | Move::Down | Move::LineEnd => hi,
            };
            self.extend_to(ts, to, to, slots, head, out);
            return;
        }
        let anc = extend.then(|| self.anchor_mark());
        let at_start = self.focus() == 0;
        let at_end = self.focus() >= self.text().len();
        let cross_prev = extend && matches!(m, Move::Left | Move::WordLeft) && at_start;
        let cross_next = extend && matches!(m, Move::Right | Move::WordRight) && at_end;
        let Some(f) = &mut self.field else { return };
        if !cross_prev && !cross_next && f.step(m, extend) {
            if let Some(anc) = anc {
                if self.span_anchor.is_some() {
                    let foc = self.focus_mark();
                    self.extend_to(ts, anc, foc, slots, head, out);
                } else {
                    self.reveal(ts);
                }
            } else {
                self.reveal(ts);
                let at = self.focus();
                self.complete = self.complete.filter(|&s| at >= s + 2);
            }
            return;
        }
        let going_up = matches!(m, Move::Up | Move::Left | Move::WordLeft);
        if self.on_title {
            if !going_up {
                let states = self.fold_states(folded);
                let can = |i: usize| self.editable_at(i) && states.get(i).is_none_or(|s| *s != kb_scene::page::FoldState::Hidden);
                if let Some(i) = (0..self.total()).find(|&i| can(i)) {
                    if let Some(anc) = anc {
                        self.extend_to(ts, anc, Mark::Block(i, 0), slots, head, out);
                    } else {
                        self.point(ts, i, [0.0, 0.0], false, false, slots, out);
                    }
                }
            }
            return;
        }
        let me = self.first + self.at;
        let total = self.total();
        let states = self.fold_states(folded);
        let can = |i: usize| self.editable_at(i) && states.get(i).is_none_or(|s| *s != kb_scene::page::FoldState::Hidden);
        let next = if going_up { (0..me).rev().find(|&i| can(i)) } else { (me + 1..total).find(|&i| can(i)) };
        let Some(i) = next else {
            if going_up && let Some(h) = head {
                if let Some(anc) = anc {
                    self.extend_to(ts, anc, Mark::Title(self.title.len()), slots, Some(h), out);
                } else {
                    self.point_title(ts, h, [f32::MAX, f32::MAX], false, false, out);
                }
            }
            return;
        };
        if let Some(anc) = anc {
            let off = if going_up { self.block_text(i).map_or(0, |t| t.len()) } else { 0 };
            self.extend_to(ts, anc, Mark::Block(i, off), slots, head, out);
            return;
        }
        self.point(ts, i, [0.0, 0.0], false, false, slots, out);
        if going_up {
            let end = self.text().len();
            self.relayout(ts, end..end);
        }
    }

    fn kind_at(&self, i: usize) -> Option<&Kind> {
        match self.source(i) {
            Ok(k) => self.pieces.get(k).map(|p| &p.draft.kind),
            Err(j) => self.doc.blocks.get(j).map(|b| &b.kind),
        }
    }

    fn indent_at(&self, i: usize) -> u8 {
        match self.source(i) {
            Ok(k) => self.pieces.get(k).map_or(0, |p| p.draft.indent),
            Err(j) => self.doc.blocks.get(j).map_or(0, |b| b.indent),
        }
    }

    fn editable_at(&self, i: usize) -> bool {
        self.kind_at(i).is_some_and(editable)
    }

    /// 一次 O(n) 算出全部块的折叠隐藏态（直接复用 kb-scene `page::fold_states`，唯一规则来源）。
    fn fold_states(&self, folded: &BTreeSet<usize>) -> Vec<kb_scene::page::FoldState> {
        if folded.is_empty() {
            return Vec::new();
        }
        let total = self.total();
        let mut blocks = Vec::with_capacity(total);
        for i in 0..total {
            if let Some(kind) = self.kind_at(i) {
                blocks.push((kind, self.indent_at(i)));
            }
        }
        kb_scene::page::fold_states(&blocks, Some(folded))
    }

    /// 第 target 块是否被上面某个折叠起来的标题、列表项或段落藏住（复用 kb-scene `page::fold_states`）。
    pub fn is_hidden(&self, target: usize, folded: &BTreeSet<usize>) -> bool {
        if folded.is_empty() {
            return false;
        }
        self.fold_states(folded).get(target).is_some_and(|s| *s == kb_scene::page::FoldState::Hidden)
    }

    /// 退格：有选区删选区；在块开头时，列表项 / 标题 / 引文先变回段落，段落就接到前一块后面。
    pub fn backspace(&mut self, ts: &mut Typesetter, now: f64) {
        if self.span_anchor.is_some() {
            self.replace_span(ts, "", now);
            return;
        }
        let Some(f) = &mut self.field else { return };
        if f.range().is_empty() {
            if f.focus() == 0 {
                // 标题开头退格不接到别处。
                if self.on_title {
                    return;
                }
                return self.join_back(ts, now);
            }
            f.step(Move::Left, true);
        }
        self.put(ts, "", now);
        self.complete = self.complete.filter(|&s| self.focus() >= s + 2);
    }

    /// 删除键：有选区删选区，否则删光标后面一个字（块尾不动）。
    pub fn delete(&mut self, ts: &mut Typesetter, now: f64) {
        if self.span_anchor.is_some() {
            self.replace_span(ts, "", now);
            return;
        }
        let Some(f) = &mut self.field else { return };
        if f.range().is_empty() {
            f.step(Move::Right, true);
        }
        self.put(ts, "", now);
    }

    /// Tab / Shift+Tab：列表项缩进 / 退回一层（连同它下面的子项一起挪，保持 CommonMark 层级合法）；
    /// 代码块里插/去两个空格；段落、引文、标题里用全角空格缩进 / 退回（不触发 CommonMark 代码块解析）。
    pub fn indent(&mut self, ts: &mut Typesetter, deeper: bool, now: f64) {
        if self.on_title || self.field.is_none() {
            return;
        }
        match self.pieces[self.at].draft.kind {
            Kind::Code { .. } => {
                if deeper {
                    self.insert(ts, "  ", now);
                } else {
                    self.outdent_line(ts, &["  ", "\t", " "], now);
                }
            }
            Kind::Para => {
                // 前面紧邻普通段落：先收进来，缩进不超过它 + 1，父子层级才连续、可折叠。
                if deeper && self.at == 0 && self.first > 0 && self.doc.blocks[self.first - 1].kind == Kind::Para {
                    self.reach(self.first - 1);
                }
                self.shift(ts, deeper, now);
            }
            Kind::Quote | Kind::Heading(_) => {
                if deeper {
                    self.insert(ts, "\u{3000}\u{3000}", now);
                } else {
                    self.outdent_line(ts, &["\u{3000}\u{3000}", "\u{3000}", "  ", "\t"], now);
                }
            }
            Kind::Item { .. } => {
                // 先把上面连续的列表项收进这次编辑，让 markdown_write::join 的 Indents 知道每一层祖先的真实缩进。
                let mut top = self.first;
                while top > 0 && matches!(self.doc.blocks[top - 1].kind, Kind::Item { .. }) {
                    top -= 1;
                }
                if top < self.first {
                    self.reach(top);
                }
                self.shift(ts, deeper, now);
            }
            _ => {}
        }
    }

    /// 段落 / 列表项连同子块缩进或退回一层（规则在 kb_domain::block_edit）；子块还在 doc 里没收进来的先收进来。
    fn shift(&mut self, ts: &mut Typesetter, deeper: bool, now: f64) {
        if !block_edit::may_shift(&self.pieces, self.at, deeper) {
            return;
        }
        if block_edit::subtree_end(&self.pieces, self.at) == self.pieces.len() {
            let d = &self.pieces[self.at].draft;
            let tail = self.first + self.count;
            let more = self.doc.blocks[tail.min(self.doc.blocks.len())..].iter().take_while(|b| block_edit::is_child(&d.kind, d.indent, &b.kind, b.indent)).count();
            if more > 0 {
                self.reach(tail + more - 1);
            }
        }
        let end = block_edit::subtree_end(&self.pieces, self.at);
        let keep = self.sel();
        block_edit::shift(&mut self.pieces, self.at, end, deeper);
        (self.dirty, self.edited, self.join) = (true, now, false);
        self.relayout(ts, keep);
    }

    /// 退回当前行行首的一个缩进前缀，保持光标位置相对不变。
    fn outdent_line(&mut self, ts: &mut Typesetter, prefixes: &[&str], now: f64) {
        let sel = self.sel();
        let line_start = self.text()[..sel.start].rfind('\n').map_or(0, |i| i + 1);
        let rest = &self.text()[line_start..];
        let Some(len) = prefixes.iter().find(|&&p| rest.starts_with(p)).map(|p| p.len()) else { return };
        let p = &mut self.pieces[self.at];
        p.draft.replace(line_start..line_start + len, "");
        p.orig = None;
        let shift = |pos: usize| if pos <= line_start { pos } else { pos.saturating_sub(len).max(line_start) };
        (self.dirty, self.edited) = (true, now);
        self.relayout(ts, shift(sel.start)..shift(sel.end));
    }

    /// 块开头退格（规则在 kb_domain::block_edit::back）：缩进先退、别的块先变回段落，普通段落接到前一块后面。
    fn join_back(&mut self, ts: &mut Typesetter, now: f64) {
        match block_edit::back(&mut self.pieces, self.at) {
            Back::Outdent => return self.indent(ts, false, now),
            Back::ToPara => {
                (self.dirty, self.edited) = (true, now);
                return self.relayout(ts, 0..0);
            }
            Back::Stay => return,
            Back::Shrunk => {
                (self.dirty, self.edited) = (true, now);
                return self.relayout(ts, 0..0);
            }
            Back::Merge => {}
        }
        // 前一块还在 doc 里（没收进这次编辑）：紧挨着且能打字才接。
        if self.at == 0 && self.first > 0 {
            match (0..self.first).rev().find(|&j| self.doc.blocks.get(j).is_some_and(|b| editable(&b.kind))) {
                Some(j) if j + 1 == self.first => _ = self.reach(j),
                _ => return,
            }
        }
        let Some(at) = block_edit::merge_prev(&mut self.pieces, self.at) else { return };
        self.at -= 1;
        // 段落接进了上面的空行块：它那一行成段落，空行少一行（规则同打字）。
        let (k, at) = block_edit::settle_gap(&mut self.pieces, self.at, at);
        self.at = k;
        (self.dirty, self.edited, self.field, self.view, self.join) = (true, now, None, None, false);
        // 这一帧还没有新光标块的排法：先按旧块的排（下一帧 sync 按真排法再排一次）。
        self.relayout(ts, at..at);
    }

    /// 回车：代码块和表格里换行（表格末尾空行再按回车退出表格）；空的列表项变回段落；
    /// 段落里输完 `| --- | --- |` 且上一块是 `| 列1 | 列2 |` 时自动合并成表格块；否则从光标处切成两块。
    pub fn enter(&mut self, ts: &mut Typesetter, soft: bool, now: f64) {
        if self.span_anchor.is_some() {
            self.replace_span(ts, "", now);
            if self.on_title {
                return;
            }
        }
        if self.field.is_none() {
            return;
        }
        let kind = self.pieces[self.at].draft.kind.clone();
        if kind == Kind::Table && !soft {
            if self.text().ends_with('\n') && self.focus() == self.text().len() {
                block_edit::leave_table(&mut self.pieces, self.at);
                self.at += 1;
                (self.dirty, self.edited, self.join, self.complete) = (true, now, false, None);
                return self.relayout(ts, 0..0);
            }
            return self.insert(ts, "\n", now);
        }
        // 空行块里回车就是多一行（光标在哪一行都一样）。
        if soft || matches!(kind, Kind::Code { .. } | Kind::Gap { .. }) {
            return self.insert(ts, "\n", now);
        }
        // 在 `| 列1 | 列2 |` 下面新打一行 `| --- | --- |` 再回车：自动合成 Markdown 表格块并补一行空数据行。
        if kind == Kind::Para && kb_domain::markdown::is_table_sep(self.text()) {
            if self.at == 0 && self.first > 0 {
                let prev = self.first - 1;
                if self.doc.blocks.get(prev).is_some_and(|b| b.kind == Kind::Para && b.plain().contains('|')) {
                    self.reach(prev);
                }
            }
            if let Some(caret) = block_edit::merge_table(&mut self.pieces, self.at) {
                self.at -= 1;
                (self.dirty, self.edited, self.join, self.complete) = (true, now, false, None);
                return self.relayout(ts, caret..caret);
            }
        }
        if (matches!(kind, Kind::Item { .. }) || (kind == Kind::Para && self.pieces[self.at].draft.indent > 0)) && self.text().is_empty() {
            return self.join_back(ts, now);
        }
        // 段落末尾回车要给下面的空行块加一行：它还在 doc 里（没收进这次编辑）就先收进来。
        let next = self.first + self.count;
        if kind == Kind::Para && self.at + 1 == self.pieces.len() && self.doc.blocks.get(next).is_some_and(|b| matches!(b.kind, Kind::Gap { .. })) {
            self.reach(next);
        }
        let r = self.range();
        block_edit::split(&mut self.pieces, self.at, r);
        self.at += 1;
        (self.dirty, self.edited, self.join, self.complete) = (true, now, false, None);
        self.relayout(ts, 0..0);
    }

    /// 点待办方框：切换该项完成态并立刻写回（一次独立撤销，光标落在该块时顺手重排）。
    pub fn toggle_task(&mut self, ts: &mut Typesetter, i: usize, now: f64, out: &mut Vec<Request>) {
        self.cancel_compose(ts);
        let k = match self.source(i) {
            Ok(k) => k,
            Err(j) if self.doc.blocks.get(j).is_some_and(|b| matches!(b.kind, Kind::Item { task: Some(_), .. })) => self.reach(j),
            Err(_) => return,
        };
        if !block_edit::toggle_task(&mut self.pieces[k]) {
            return;
        }
        (self.dirty, self.edited, self.join) = (true, now, false);
        if k == self.at && !self.on_title {
            let keep = self.sel();
            self.relayout(ts, keep);
        }
        out.extend(self.commit());
    }

    /// 非编辑态直接删除第 i 块（如媒体块右上角 ×）：精准移除目标块及其多余分隔空行，绝不在文档末尾追加空行。
    pub fn delete_unfocused(doc: &Doc, i: usize) -> Option<Request> {
        let b = doc.blocks.get(i)?;
        let n = doc.blocks.len();
        let range = if n == 1 {
            0..doc.body.len()
        } else if let Some(next) = doc.blocks.get(i + 1) {
            b.src.start..next.src.start
        } else {
            let prev = doc.blocks.get(i.checked_sub(1)?)?;
            trimmed(&doc.body, prev).end..trimmed(&doc.body, b).end
        };
        let old = doc.body[range.clone()].to_string();
        Some(Request::Rewrite { node: doc.node, range, old, new: String::new(), join: false })
    }

    /// 删除指定块（如图片/音视频右上角 ×）：连同多余空行一并清干净，立刻写回（一次独立撤销）。
    pub fn delete_block(&mut self, ts: &mut Typesetter, i: usize, now: f64, out: &mut Vec<Request>) -> bool {
        self.cancel_compose(ts);
        let mut k = match self.source(i) {
            Ok(k) => k,
            Err(j) if j < self.doc.blocks.len() => self.reach(j),
            Err(_) => return false,
        };
        if self.pieces.len() == 1 {
            if self.first + self.count < self.doc.blocks.len() {
                self.reach(self.first + self.count);
            } else if self.first > 0 {
                self.reach(self.first - 1);
                k += 1;
            }
        }
        block_edit::remove(&mut self.pieces, k);
        let reset = !self.on_title && k == self.at;
        if self.at >= self.pieces.len() {
            self.at = self.pieces.len() - 1;
        } else if k < self.at {
            self.at -= 1;
        }
        if reset {
            (self.field, self.view, self.slot) = (None, None, None);
        }
        (self.dirty, self.edited, self.join) = (true, now, false);
        out.extend(self.commit());
        if !self.on_title && self.field.is_none() && self.slot.is_some() {
            self.relayout(ts, 0..0);
        }
        true
    }

    /// Ctrl+B / Ctrl+I（标题是纯字，不管）。
    pub fn toggle(&mut self, ts: &mut Typesetter, mark: Inline, now: f64) {
        if self.field.is_none() || self.on_title {
            return;
        }
        let (r, keep) = (self.range(), self.sel());
        let p = &mut self.pieces[self.at];
        p.draft.toggle(r, mark);
        p.orig = None;
        (self.dirty, self.edited) = (true, now);
        self.relayout(ts, keep);
    }

    /// Ctrl+A 全选：正文里首次全选整篇正文（跨全部行/块），再次按则把大标题一并选进；标题里首次全选标题，再次按选进全部正文。
    pub fn select_all(&mut self, ts: &mut Typesetter, slots: &[Slot], head: Option<&Slot>, out: &mut Vec<Request>) {
        self.cancel_compose(ts);
        let total = self.total();
        let first_edit = (0..total).find(|&i| self.editable_at(i));
        let last_edit = (0..total).rev().find(|&i| self.editable_at(i));
        let Some((first, last)) = first_edit.zip(last_edit) else {
            // 没有可编辑正文块时全选标题。
            let n = self.title.len();
            if let Some(f) = &mut self.field {
                f.select(0..n);
            }
            return;
        };
        let last_end = self.block_text(last).map_or(0, |t| t.len());
        let all_body_selected = if first == last {
            self.span_anchor.is_none() && !self.on_title && self.block() == first && self.range() == (0..last_end)
        } else {
            self.span_bounds() == Some((Mark::Block(first, 0), Mark::Block(last, last_end)))
        };
        if self.on_title {
            let title_full = self.span_anchor.is_none() && self.range() == (0..self.title.len());
            if !self.title.is_empty() && !title_full {
                let n = self.title.len();
                if let Some(f) = &mut self.field {
                    f.select(0..n);
                }
                return;
            }
            self.extend_to(ts, Mark::Title(0), Mark::Block(last, last_end), slots, head, out);
            return;
        }
        if all_body_selected && !self.title.is_empty() {
            self.extend_to(ts, Mark::Title(0), Mark::Block(last, last_end), slots, head, out);
            return;
        }
        if first == last {
            // 单块正文：保持露出块头也一并选中（打字可替换块头）。
            self.clear_span();
            let n = self.view.as_ref().map_or(self.text().len(), |v| v.text.len());
            if let Some(f) = &mut self.field {
                f.select(0..n);
            }
        } else {
            self.extend_to(ts, Mark::Block(first, 0), Mark::Block(last, last_end), slots, head, out);
        }
    }

    /// 选中的字（复制、剪切）：支持跨块与跨标题完整提取。
    pub fn selected(&self) -> String {
        let Some((lo, hi)) = self.span_bounds() else {
            return self.text()[self.range()].to_string();
        };
        let mut parts = Vec::new();
        if let Mark::Title(ts) = lo {
            let ts = clamp_char(&self.title, ts);
            if let Mark::Title(te) = hi {
                let te = clamp_char(&self.title, te);
                return self.title[ts..te.max(ts)].to_string();
            }
            parts.push(self.title[ts..].to_string());
        }
        if let Mark::Block(hi_b, hi_off) = hi {
            let lo_b = match lo {
                Mark::Title(_) => 0,
                Mark::Block(b, _) => b,
            };
            let total = self.total();
            for i in lo_b..=hi_b.min(total.saturating_sub(1)) {
                let Some(text) = self.block_text(i) else { continue };
                let start = match lo {
                    Mark::Block(b, off) if b == i => clamp_char(&text, off),
                    _ => 0,
                };
                let end = if i == hi_b { clamp_char(&text, hi_off) } else { text.len() };
                parts.push(text[start..end.max(start)].to_string());
            }
        }
        parts.join("\n")
    }

    pub fn cut(&mut self, ts: &mut Typesetter, now: f64) {
        self.put(ts, "", now);
    }

    /// 有没写回的改动就写回：标题和正文，各自只发和库里不同的。
    pub fn commit(&mut self) -> Vec<Request> {
        self.commit_title().into_iter().chain(self.commit_body()).collect()
    }

    /// 标题有改动就写回（patch 的 title；全是空白就写空串 = 清掉，命令层存的也是空串）。组字中不写。
    fn commit_title(&mut self) -> Option<Request> {
        if !self.title_dirty || (self.on_title && self.composing()) {
            return None;
        }
        self.title_dirty = false;
        let title = if self.title.trim().is_empty() { String::new() } else { self.title.clone() };
        if title == self.title_sent.as_deref().unwrap_or(&self.doc.title) {
            return None;
        }
        self.title_sent = Some(title.clone());
        let join = std::mem::replace(&mut self.title_join, true);
        Some(Request::Retitle { node: self.node, title, join })
    }

    /// 正文整段按块写出（没改过的块写原文），只发和库里不同的。组字中不写（组的字还没定）。
    fn commit_body(&mut self) -> Option<Request> {
        if !self.dirty || (!self.on_title && self.composing()) {
            return None;
        }
        self.dirty = false;
        // 第一块所在行行首原有的缩进（嵌套列表项）；后面每块的缩进按它自己的层级（markdown_write::join）。
        let indent = {
            let line = self.doc.body[..self.base.start].rfind('\n').map_or(0, |i| i + 1);
            let pre = &self.doc.body[line..self.base.start];
            if pre.trim().is_empty() { pre.to_string() } else { String::new() }
        };
        let parts: Vec<Part> = self.pieces.iter().map(|p| Part { draft: &p.draft, orig: p.orig.as_deref(), gap: p.gap.as_deref() }).collect();
        let written = markdown_write::join(&parts, &indent);
        let mut new = String::new();
        for (p, (gap, text)) in self.pieces.iter_mut().zip(written) {
            new.push_str(&gap);
            new.push_str(&text);
            // 写下去之后这就是库里的原文了。
            (p.orig, p.gap) = (Some(text), Some(gap));
        }
        let old = self.written.last().cloned().unwrap_or_else(|| self.doc.body[self.base.clone()].to_string());
        if new == old {
            return None;
        }
        let range = self.base.start..self.base.start + old.len();
        self.written.push(new.clone());
        let join = std::mem::replace(&mut self.join, true);
        Some(Request::Rewrite { node: self.node, range, old, new, join })
    }
}
