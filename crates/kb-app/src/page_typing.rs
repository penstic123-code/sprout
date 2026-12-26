//! 编辑页上打字的接线（design/editor.md「所见即所得的编辑」）：点字（大标题也能点）、拖选、双击选词交给 page_edit.rs 的 Session，
//! 停手 `[ui.page_edit] save_idle` 写回，换笔记 / 关页 / 点到页外 / 关窗口先写回再收掉（组到一半的字先拿掉）；`[[` 补全的小菜单；egui 那一趟的键盘交给 page_keys.rs。
//! 正文在别处改得对不上时也不丢改动：把没写回的照样发出去（落点规则在 kb_domain::rewrite），再收掉这次编辑。
//! 字在屏幕哪儿只读上一帧画出来的 slots（kb-scene page::Drawn），这里不排版面。补全菜单放哪只有 `menu_rect` 一处（版面以后要重做）。

use kb_ui::geom::contains;
use std::{collections::BTreeSet, sync::{Arc, Weak}, time::Duration};

use kb_domain::{Id, Snapshot, media::Media};
use kb_scene::{draw::Rect, page::{Doc, Overlay, PageHit, Slot}};
use kb_theme::Theme;
use kb_ui::{Event, Input, Ui, id::Id as UiId};

use crate::{
    interact::{DOUBLE_CLICK, DOUBLE_SLOP},
    ops::Request,
    page_edit::{Session, editable},
    page_keys::{self, End},
    page_text::PageText,
};

/// 键盘刚动过光标时，视口该如何滚随光标。
#[derive(Clone, Copy, Debug)]
pub enum Follow {
    /// 光标在可见块内：直接对齐该屏幕矩形。
    Rect(Rect),
    /// 光标滚出视口上方：向上翻页找回光标。
    Up,
    /// 光标滚出视口下方：向下翻页找回光标。
    Down,
}

#[derive(Default)]
pub struct Typing {
    /// 排版器（后台建好的）：页上正文折行和打字共用。
    text: PageText,
    session: Option<Session>,
    /// 窗口有没有焦点（没焦点光标常亮、不闪；board_page 每帧画之前交）。
    focused: bool,
    /// 上一帧每块正文那段字的排法和位置、大标题那段字的、折叠/待办方框/删图/音视频的点击热区。
    slots: Vec<Slot>,
    head: Option<Slot>,
    spots: Vec<(Rect, PageHit)>,
    scrub: Option<(Rect, Arc<str>)>,
    pending_media: Vec<(Arc<str>, Media)>,
    pending_seeks: Vec<(Arc<str>, f32)>,
    /// 折叠起来的列表项下标（盖上编辑之后的顺序）；换笔记时清空。
    folded: BTreeSet<usize>,
    /// 折叠块的身份签名（旧下标、块类型标记、纯文字），在撤销/粘贴/AI 改块数或顺序后重新对齐。
    folded_sigs: Vec<(usize, u8, String)>,
    /// 上次对齐 `folded` 时的文档指针与块数（文档未换时 O(1) 跳过）。
    folded_doc: Option<Weak<Doc>>,
    folded_len: usize,
    /// 等着发给命令线程的写回。
    out: Vec<Request>,
    /// 发出去、还没收到回复的写回（先发的在前）；回复说没写进去而编辑已收掉时，靠它留住字。
    inflight: Vec<Request>,
    /// 没写进去又没有编辑可重写的：到 `retry_at` 后重发（笔记还在才发）。
    retry: Vec<Request>,
    retry_at: f64,
    /// 双击卡片打开的：页取回来就从第一块能打字的块开头打字。
    armed: bool,
    drag: bool,
    /// 上一次按下的时刻和位置（认双击选词）。
    click: Option<(f64, [f32; 2])>,
    /// `[[` 补全此刻列出的卡名，和它是按哪个查询词、哪个快照版本算的（没变就不重算）。
    hits: Vec<String>,
    asked: Option<(String, u64)>,
    /// 全部笔记标题（小写、原样），按快照版本存一份：每打一个字只比较，不再把一万个标题各转一遍小写。
    titles: Option<(u64, Vec<(String, String)>)>,
    /// 上一帧光标的屏幕矩形（输入法候选框跟着它）、滚出视口时的贴边兜底锚点、补全菜单的矩形（点在菜单上不算点字）。
    caret: Option<Rect>,
    last_caret: Option<Rect>,
    menu: Option<Rect>,
    now: f64,
    /// 光标最后一次被挪动（打字、按键、点字）的时刻：闪烁从这里起算，之前常亮。
    still: f64,
    /// 按下 Ctrl+V 时剪贴板里有图片 / 文件：这一趟 egui 键盘丢掉文字那份贴入（图片走 Request::Paste）。
    skip_paste: bool,
    /// 键盘动过光标或字（打字、回车、方向键）：页画完这一帧看光标还在不在看得见的地方（page_view.rs / float_window 滑过去）。鼠标不算。
    follow: bool,
}

fn id() -> UiId {
    UiId::new("page").part("complete")
}

/// 屏幕点 p 上第一个 pick 认得的热区。几种热区重叠时谁先由调用的顺序定（删图 > 进度条 > 播放 > 待办 > 折叠），不看存放顺序。
fn spot<T>(spots: &[(Rect, PageHit)], p: [f32; 2], pick: impl Fn(&PageHit) -> Option<T>) -> Option<T> {
    spots.iter().filter(|(r, _)| contains(*r, p)).find_map(|(_, h)| pick(h))
}

/// p 上的音频进度条（矩形，路径）。
fn seek(spots: &[(Rect, PageHit)], p: [f32; 2]) -> Option<(Rect, Arc<str>)> {
    spots.iter().filter(|(r, _)| contains(*r, p)).find_map(|(r, h)| if let PageHit::Seek(src) = h { Some((*r, src.clone())) } else { None })
}

/// 屏幕上的点 → 这段字里的排版坐标。
fn local(s: &Slot, p: [f32; 2]) -> [f32; 2] {
    [(p[0] - s.text.origin[0]) / s.text.scale, (p[1] - s.text.origin[1]) / s.text.scale]
}

impl Typing {
    /// 页一取回来就开始打字（双击卡片打开时）。
    pub fn arm(&mut self) {
        self.armed = true;
    }

    /// 已经武装、正等纸飞完或后台文档取回（还没建 Session 时也算准备接管键盘）。
    pub fn armed(&self) -> bool {
        self.armed
    }

    pub fn drop_text_paste(&mut self) {
        self.skip_paste = true;
    }

    /// 正在打字：白板的快捷键这时一律不管。
    pub fn active(&self) -> bool {
        self.session.is_some()
    }

    /// 页上正文的折行（交给 kb_scene::page::paint）。
    pub fn text(&mut self) -> &mut PageText {
        &mut self.text
    }

    /// 写回没写的（组到一半的字先拿掉），收掉这次编辑。
    pub fn end(&mut self) {
        if let Some(s) = self.session.as_mut() {
            s.cancel_compose(self.text.ts());
            self.out.extend(s.commit());
        }
        self.reset();
    }

    /// 编辑状态清零（不写回）。
    fn reset(&mut self) {
        (self.session, self.armed, self.drag, self.caret, self.last_caret, self.menu, self.asked) = (None, false, false, None, None, None, None);
        self.hits.clear();
    }

    /// 切页：没写回的先交出来，编辑页本身和打字状态原样留着（回来接着写）。
    pub fn flush(&mut self) -> Vec<Request> {
        if let Some(s) = self.session.as_mut() {
            s.cancel_compose(self.text.ts());
            self.out.extend(s.commit());
        }
        self.take_requests()
    }

    /// 关窗口前：没写回的全交出来（调用方发给命令线程，命令线程退出前做完）。
    pub fn quit(&mut self) -> Vec<Request> {
        self.end();
        self.take_requests()
    }

    /// 命令线程回了一次写回：没写进去就把这次编辑重新记成没写回，停手后再写；编辑已收掉的，留着那份写回停手后重发（字不丢）。
    pub fn rewrote(&mut self, node: Id, ok: bool) {
        let sent = self.inflight.iter().position(|r| write_node(r) == Some(node)).map(|i| self.inflight.remove(i));
        if ok {
            return;
        }
        if let Some(s) = self.session.as_mut().filter(|s| s.node == node) {
            s.unwritten(self.now);
        } else if let Some(req) = sent {
            self.retry.push(req);
            self.retry_at = self.now;
        }
    }

    /// 换了一篇笔记：没写回的先写回，上一篇的字的位置、热区、待办的播放和跳转全部作废。
    pub fn forget(&mut self) {
        self.end();
        self.clear_page();
    }

    /// 这篇笔记被删了：没写回的不再提交（写不回去），其余同 `forget`。
    pub fn gone(&mut self) {
        self.reset();
        self.clear_page();
    }

    fn clear_page(&mut self) {
        self.slots.clear();
        self.head = None;
        self.spots.clear();
        (self.scrub, self.click) = (None, None);
        self.pending_media.clear();
        self.pending_seeks.clear();
        self.folded.clear();
        self.folded_sigs.clear();
        self.folded_doc = None;
        self.folded_len = 0;
    }

    /// 当前折叠起来的列表项下标（交给 kb_scene::page::Sheet）。
    pub fn folded(&self) -> &BTreeSet<usize> {
        &self.folded
    }

    pub fn take_requests(&mut self) -> Vec<Request> {
        let out = std::mem::take(&mut self.out);
        self.inflight.extend(out.iter().filter_map(dup_write));
        out
    }

    /// 点在音视频附件块上触发的播放请求（由 BoardPage 转交给 Player）。
    pub fn take_media(&mut self) -> Vec<(Arc<str>, Media)> {
        std::mem::take(&mut self.pending_media)
    }

    pub fn take_seeks(&mut self) -> Vec<(Arc<str>, f32)> {
        std::mem::take(&mut self.pending_seeks)
    }

    /// 指针是否悬停在可点击播放的音视频附件块或音频进度条上（且不在右上角删除钮上）。
    pub fn photo_button(&self,p:[f32;2])->bool{
        spot(&self.spots,p,|h|matches!(h, PageHit::PhotoDel(_) | PageHit::Open(_,Media::Image)).then_some(())).is_some()
    }

    pub fn on_media(&self, p: [f32; 2]) -> bool {
        spot(&self.spots, p, |h| matches!(h, PageHit::PhotoDel(_)).then_some(())).is_none()
            && (spot(&self.spots, p, |h| matches!(h, PageHit::Open(..)).then_some(())).is_some() || seek(&self.spots, p).is_some())
    }

    /// 滚动已到边界仍找不到光标时停止滚随，防止在首尾边界空转重绘。
    pub fn stop_follow(&mut self) {
        self.follow = false;
    }

    /// 键盘刚动过光标时，视口如何滚随光标（光标滚出视口外时保持 `follow = true` 直到滚回可见块）。
    pub fn follow(&mut self) -> Option<Follow> {
        if !self.follow {
            return None;
        }
        if let Some(r) = self.caret {
            self.follow = false;
            return Some(Follow::Rect(r));
        }
        let s = self.session.as_ref()?;
        if s.on_title() {
            return Some(Follow::Up);
        }
        let b = s.block();
        if self.slots.first().is_some_and(|x| b < x.block) {
            Some(Follow::Up)
        } else if self.slots.last().is_some_and(|x| b > x.block) {
            Some(Follow::Down)
        } else {
            self.follow = false;
            None
        }
    }

    /// 上一帧每块正文那段字的排法和位置。
    pub fn slots(&self) -> &[Slot] {
        &self.slots
    }

    /// 排版器和上一帧的字的位置一起借出（页上的笔按字定挂点要两样）。
    pub fn layout(&mut self) -> (&mut kb_text::Typesetter, &[Slot]) {
        (self.text.ts(), &self.slots)
    }

    /// 图片插在哪：光标那块（页上的顺序）；没在打字、光标在标题里是 None。
    pub fn block(&self) -> Option<usize> {
        self.session.as_ref().filter(|s| !s.on_title()).map(Session::block)
    }

    /// 光标那段字这一帧的排法：标题或光标那块。
    fn slot_of(&self, s: &Session) -> Option<&Slot> {
        if s.on_title() { self.head.as_ref() } else { self.slots.iter().find(|x| x.block == s.block()) }
    }

    /// 停手写回的时刻还有多久（没有要写的是 None）。
    /// 下一次要醒的时刻：到点写回，或光标下一次亮灭切换（只在切换时重画一帧，不每帧画）。
    pub fn set_focused(&mut self, focused: bool) {
        self.focused = focused;
    }

    pub fn wake(&self, theme: &Theme, now: f64) -> Option<Duration> {
        let again = (!self.retry.is_empty()).then(|| (self.retry_at + idle(theme) - now).max(0.0));
        let Some(s) = self.session.as_ref() else { return again.map(Duration::from_secs_f64) };
        let save = (s.dirty() && !s.composing()).then(|| (s.edited + idle(theme) - now).max(0.0));
        let flip = s.caret().and(blink(theme, now - self.still, self.focused).1);
        [save, flip, again].into_iter().flatten().reduce(f64::min).map(Duration::from_secs_f64)
    }

    /// 画这一帧之前：跟上新的 doc、到点写回、算补全列表。
    pub fn before(&mut self, doc: &Arc<Doc>, snap: &Snapshot, theme: &Theme, now: f64) {
        self.now = now;
        if !self.retry.is_empty() && now - self.retry_at >= idle(theme) {
            self.out.extend(std::mem::take(&mut self.retry).into_iter().filter(|r| write_node(r).is_some_and(|n| snap.nodes.contains_key(&n))));
        }
        self.reconcile_folds(doc);
        // 新的空白纸也一样：光标在正文（直接写），标题点一下或按 ↑ 进去。
        if std::mem::take(&mut self.armed) && self.session.is_none() {
            self.session = Some(Session::new(doc.clone(), first(doc)));
            self.still = now;
        }
        let Some(s) = self.session.as_mut() else { return };
        if !s.sync(self.text.ts(), doc, &self.slots, self.head.as_ref()) {
            // 正文里这几块在别处被改了：没写回的照样发出去（命令线程找不到原处就接在末尾，两边的字都留着），再收掉这次编辑。
            return self.end();
        }
        if s.dirty() && !s.composing() && now - s.edited >= idle(theme) {
            self.out.extend(s.commit());
        }
        let key = s.query().map(|q| (q.to_lowercase(), snap.rev));
        if key != self.asked {
            let rows = theme.ui.page_edit.complete_rows as usize;
            if self.titles.as_ref().is_none_or(|(rev, _)| *rev != snap.rev) {
                self.titles = Some((snap.rev, snap.nodes.values().filter(|n| !n.title.is_empty()).map(|n| (n.title.to_lowercase(), n.title.clone())).collect()));
            }
            let titles = self.titles.iter().flat_map(|(_, t)| t);
            self.hits = key.as_ref().map_or_else(Vec::new, |(q, _)| complete(titles, q, rows));
            self.asked = key;
        }
    }

    /// 这一帧盖在页上的编辑；光标亮不亮按闪烁算（`blink`）。
    pub fn overlay(&self, theme: &Theme) -> Option<Overlay> {
        let mut o = self.session.as_ref().map(Session::overlay)?;
        o.caret.lit &= blink(theme, self.now - self.still, self.focused).0;
        Some(o)
    }

    /// 鼠标：at 是落在纸上能点字的地方的指针（调用方已经去掉工具条、关系名字）。按下放光标、按住拖选、双击选词；
    /// 点在标题上（或标题和第一块之间、离标题更近）光标进标题；点在最后一块下面：没在编辑就在末尾接一个空段落，在编辑就把光标放到最后一块末尾。
    pub fn pointer(&mut self, doc: &Arc<Doc>, input: &Input, at: Option<[f32; 2]>) {
        if !input.down {
            self.drag = false;
            self.scrub = None;
        }
        let Some(p) = at.filter(|&p| !self.menu.is_some_and(|m| contains(m, p))) else { return };
        // 正在横向拖动卡片内音频进度条：持续跳转进度，不触发正文拖选。
        if let Some((r, src)) = self.scrub.clone()
            && input.down
            && !input.pressed
        {
            let frac = ((p[0] - r[0]) / (r[2] - r[0]).max(1.0)).clamp(0.0, 1.0);
            self.pending_seeks.push((src, frac));
            return;
        }
        if input.pressed || self.drag {
            self.still = self.now;
        }
        let ts = self.text.ts();
        // Shift+点击 / 按住拖动：从锚点拉选到当前指针落点，支持跨多行/多块与跨标题连续选字。
        let extend = (input.pressed && input.shift) || (self.drag && input.down && !input.pressed);
        if extend {
            self.drag = true;
            if let Some(s) = self.session.as_mut() {
                let title = self.head.as_ref().filter(|h| p[1] <= h.rows[1] || self.slots.first().is_some_and(|sl| p[1] < sl.rows[0] && gap(h, p) < gap(sl, p)));
                if let Some(h) = title {
                    s.drag_title(ts, h, local(h, p), &self.slots, &mut self.out);
                } else {
                    let total = s.total();
                    let below = self.slots.last().is_some_and(|l| p[1] > l.rows[1] && l.block + 1 == total);
                    if below && let Some(last) = self.slots.last() {
                        s.drag(ts, last.block, [f32::MAX, f32::MAX], &self.slots, self.head.as_ref(), &mut self.out);
                    } else if let Some(slot) = self.slots.iter().min_by(|a, b| gap(a, p).total_cmp(&gap(b, p))) {
                        s.drag(ts, slot.block, local(slot, p), &self.slots, self.head.as_ref(), &mut self.out);
                    }
                }
            }
            return;
        }
        if !input.pressed {
            return;
        }
        // 点在图片 / 音视频右上角删除钮上：删除该块并立刻写回。
        if let Some(block) = spot(&self.spots, p, |h| if let PageHit::PhotoDel(b) = h { Some(*b) } else { None }) {
            match self.session.as_mut() {
                Some(s) => {
                    let before = s.total();
                    if s.delete_block(ts, block, self.now, &mut self.out) {
                        shift_folded(&mut self.folded, &mut self.folded_sigs, block, before, s.total());
                    }
                }
                None => {
                    let before = doc.blocks.len();
                    if let Some(req) = Session::delete_unfocused(doc, block) {
                        self.out.push(req);
                        shift_folded(&mut self.folded, &mut self.folded_sigs, block, before, before.saturating_sub(1));
                    }
                }
            }
            return;
        }
        // 点在音频进度条上：立即跳转到对应位置并进入拖动快进态。
        if let Some((r, src)) = seek(&self.spots, p) {
            let frac = ((p[0] - r[0]) / (r[2] - r[0]).max(1.0)).clamp(0.0, 1.0);
            self.pending_seeks.push((src.clone(), frac));
            self.scrub = Some((r, src));
            return;
        }
        // 图片的复制钮、音频 / 视频的播放区都从媒体命中区域取文件。
        if let Some((src, kind)) = spot(&self.spots, p, |h| if let PageHit::Open(src, kind) = h { Some((src.clone(), *kind)) } else { None }) {
            if kind == Media::Image {
                self.out.push(Request::CopyPhoto(src.to_string(), Default::default(), crate::paste::ImageIntent::begin()));
            } else {
                self.pending_media.push((src, kind));
            }
            return;
        }
        // 点在待办方框上：直接切换完成态并写回，不进入文字编辑。
        if let Some(block) = spot(&self.spots, p, |h| if let PageHit::Check(b) = h { Some(*b) } else { None }) {
            match self.session.as_mut() {
                Some(s) => s.toggle_task(ts, block, self.now, &mut self.out),
                None => {
                    let mut s = Session::new(doc.clone(), block);
                    s.toggle_task(ts, block, self.now, &mut self.out);
                }
            }
            return;
        }
        // 点在可折叠列表项的折角或圆点上：切换折叠状态，不进入选字。
        if let Some(block) = spot(&self.spots, p, |h| if let PageHit::Fold(b) = h { Some(*b) } else { None }) {
            if !self.folded.remove(&block) {
                self.folded.insert(block);
                if let Some(s) = self.session.as_mut()
                    && !s.on_title()
                    && s.is_hidden(s.block(), &self.folded)
                {
                    s.point(ts, block, [0.0, 0.0], false, false, &self.slots, &mut self.out);
                }
            }
            self.record_folds(doc);
            return;
        }
        let word = self.click.take().is_some_and(|(t, q)| self.now - t <= DOUBLE_CLICK.as_secs_f64() && (p[0] - q[0]).hypot(p[1] - q[1]) <= DOUBLE_SLOP as f32);
        if !word {
            self.click = Some((self.now, p));
        }
        self.drag = true;
        let title = self.head.as_ref().filter(|h| p[1] <= h.rows[1] || self.slots.first().is_some_and(|s| p[1] < s.rows[0] && gap(h, p) < gap(s, p)));
        if let Some(h) = title {
            let s = self.session.get_or_insert_with(|| Session::new(doc.clone(), first(doc)));
            s.point_title(ts, h, local(h, p), false, word, &mut self.out);
            return;
        }
        let total = self.session.as_ref().map_or(doc.blocks.len(), Session::total);
        let below = self.slots.last().is_none_or(|l| p[1] > l.rows[1] && l.block + 1 == total);
        // 离指针最近的那块（块和块之间的空归近的那块）。
        let near = self.slots.iter().min_by(|a, b| gap(a, p).total_cmp(&gap(b, p)));
        match (self.session.as_mut(), near) {
            (None, _) if below => self.session = Some(Session::new(doc.clone(), doc.blocks.len())),
            (Some(s), Some(last)) if below => s.point(ts, last.block, [f32::MAX, f32::MAX], false, false, &self.slots, &mut self.out),
            (Some(s), Some(slot)) => s.point(ts, slot.block, local(slot, p), false, word, &self.slots, &mut self.out),
            (None, Some(slot)) if doc.blocks.get(slot.block).is_some_and(|b| editable(&b.kind)) => {
                let mut s = Session::new(doc.clone(), slot.block);
                s.point(ts, slot.block, local(slot, p), false, word, &self.slots, &mut self.out);
                self.session = Some(s);
            }
            _ => {}
        }
    }

    /// 页画完：记下这一帧的字在哪（正文各块、大标题）、可折叠/待办/删图/音视频热区、光标在哪，补全开着就在光标下面摆菜单。
    #[allow(clippy::too_many_arguments)]
    pub fn after(
        &mut self,
        ui: &mut Ui,
        theme: &Theme,
        slots: Vec<Slot>,
        head: Option<Slot>,
        spots: Vec<(Rect, PageHit)>,
        win: Rect,
        d: f32,
    ) {
        (self.slots, self.head, self.spots) = (slots, head, spots);
        self.caret = self.session.as_ref().and_then(|s| {
            let slot = self.slot_of(s)?;
            let (c, o, k) = (s.caret()?, slot.text.origin, slot.text.scale);
            Some([o[0] + c[0] * k, o[1] + c[1] * k, o[0] + c[2] * k, o[1] + c[3] * k])
        });
        if let Some(c) = self.caret {
            self.last_caret = Some(c);
        } else if let Some(s) = self.session.as_ref() {
            // 光标滚出视口时记住贴边兜底锚点，防止系统 IME 被静默关闭。
            let x = self.last_caret.map_or(win[0] + (win[2] - win[0]) * 0.5, |c| c[0].clamp(win[0], win[2]));
            let above = s.on_title() || self.slots.first().is_some_and(|x| s.block() < x.block);
            let y = if above { win[1] } else { (win[3] - 20.0 * d).max(win[1]) };
            self.last_caret = Some([x, y, x + 2.0 * d, y + 18.0 * d]);
        }
        self.menu = None;
        let (Some(s), Some(caret)) = (self.session.as_ref(), self.caret) else { return };
        if self.hits.is_empty() {
            return;
        }
        let r = menu_rect(ui, theme, caret, self.hits.len(), win, d);
        let pad = theme.ui_style("menu", &[]).padding * d;
        ui.surface(id().part("bg"), r, "menu");
        let hits = &self.hits;
        ui.list(id(), [r[0] + pad, r[1] + pad, r[2] - pad, r[3] - pad], hits.len(), Some(s.pick.min(hits.len() - 1)), &|i| hits[i].clone());
        self.menu = Some(r);
    }

    /// 补全菜单点了哪张卡。
    pub fn handle(&mut self, events: &[Event]) {
        for e in events {
            if let Event::Picked(i, n) = *e
                && i == id()
                && let (Some(s), Some(title)) = (self.session.as_mut(), self.hits.get(n))
            {
                s.choose(self.text.ts(), title, self.now);
            }
        }
    }

    /// egui 那一趟：这一帧的键盘、输入法交给 Session。返回有没有事件（要重画）和让编辑结束的那个键；结束时已经写回。
    pub fn keys(&mut self, ctx: &egui::Context, dpr: f32) -> (bool, Option<End>) {
        if std::mem::take(&mut self.skip_paste) {
            ctx.input_mut(|i| i.events.retain(|e| !matches!(e, egui::Event::Paste(_))));
        }
        let Some(s) = self.session.as_mut() else { return (false, None) };
        let ts = self.text.ts();
        // 系统 IME 生命周期绑定到 `session.is_some()` 而非视口可见性：光标滚出视口时仍上报贴边锚点，避免中断中文输入法。
        let rect = self.caret.or(self.last_caret).unwrap_or([0.0, 0.0, 2.0 * dpr, 18.0 * dpr]);
        let caret = Some(egui::Rect::from_min_max(egui::pos2(rect[0] / dpr, rect[1] / dpr), egui::pos2(rect[2] / dpr, rect[3] / dpr)));
        let any = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Ime(_) | egui::Event::Key { .. })
            })
        });
        if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_) | egui::Event::Key { pressed: true, .. }))) {
            self.still = self.now;
        }
        self.follow |= ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Cut | egui::Event::Ime(_) | egui::Event::Key { pressed: true, .. })));
        let before_total = s.total();
        let before_block = s.block();
        let end = page_keys::keys(ctx, s, ts, &self.slots, self.head.as_ref(), &self.folded, &self.hits, caret, self.now, &mut self.out);
        let after_total = s.total();
        if after_total != before_total {
            shift_folded(&mut self.folded, &mut self.folded_sigs, before_block, before_total, after_total);
        }
        if end.is_some() {
            self.end();
        }
        (any, end)
    }

    /// 记录当前 `folded` 在 `doc` 中各块的身份签名（用于撤销、粘贴、AI 改块序后重新对齐）。
    fn record_folds(&mut self, doc: &Arc<Doc>) {
        self.folded_sigs = self
            .folded
            .iter()
            .filter_map(|&i| doc.blocks.get(i).map(|b| (i, kind_tag(&b.kind), b.plain())))
            .collect();
        self.folded_doc = Some(Arc::downgrade(doc));
        self.folded_len = doc.blocks.len();
    }

    /// `doc` 变化后（撤销、粘贴、AI 重写等），按块类型 + 内容签名把折叠状态对齐回真正对应的块。
    fn reconcile_folds(&mut self, doc: &Arc<Doc>) {
        if self.folded_doc.as_ref().is_some_and(|w| std::ptr::eq(w.as_ptr(), Arc::as_ptr(doc))) {
            return;
        }
        if !self.folded.is_empty() && !self.folded_sigs.is_empty() {
            let mut next = BTreeSet::new();
            let mut sigs = Vec::with_capacity(self.folded_sigs.len());
            for &(old_idx, tag, ref text) in &self.folded_sigs {
                let matched = doc
                    .blocks
                    .iter()
                    .enumerate()
                    .filter(|&(i, b)| !next.contains(&i) && kind_tag(&b.kind) == tag && b.plain() == *text)
                    .min_by_key(|&(i, _)| i.abs_diff(old_idx))
                    .map(|(i, _)| i)
                    .or_else(|| {
                        // 块总数没变且同位置块类型一致：用户原地改了折叠标题本身的文字，保留它的折叠态。
                        (doc.blocks.len() == self.folded_len)
                            .then(|| doc.blocks.get(old_idx))
                            .flatten()
                            .filter(|b| !next.contains(&old_idx) && kind_tag(&b.kind) == tag)
                            .map(|_| old_idx)
                    });
                if let Some(i) = matched {
                    next.insert(i);
                    sigs.push((i, tag, doc.blocks[i].plain()));
                }
            }
            self.folded = next;
            self.folded_sigs = sigs;
        } else if !self.folded.is_empty() {
            self.folded.retain(|&i| i < doc.blocks.len());
            self.record_folds(doc);
            return;
        }
        self.folded_doc = Some(Arc::downgrade(doc));
        self.folded_len = doc.blocks.len();
    }
}

/// 编辑页写回（正文或标题）写的是哪篇笔记。
fn write_node(r: &Request) -> Option<Id> {
    match r {
        Request::Rewrite { node, .. } | Request::Retitle { node, .. } => Some(*node),
        _ => None,
    }
}

/// 写回的一份拷贝（Request 不能 clone：别的请求带不可复制的东西）。
fn dup_write(r: &Request) -> Option<Request> {
    match r {
        Request::Rewrite { node, range, old, new, join } => Some(Request::Rewrite { node: *node, range: range.clone(), old: old.clone(), new: new.clone(), join: *join }),
        Request::Retitle { node, title, join } => Some(Request::Retitle { node: *node, title: title.clone(), join: *join }),
        _ => None,
    }
}

fn kind_tag(k: &kb_domain::markdown::Kind) -> u8 {
    use kb_domain::markdown::Kind;
    match *k {
        Kind::Heading(lvl) => lvl,
        Kind::Item { .. } => 10,
        Kind::Para => 11,
        Kind::Quote => 12,
        Kind::Code { .. } => 13,
        Kind::Table => 14,
        Kind::Image { .. } => 15,
        Kind::Rule => 16,
        Kind::Gap { .. } => 17,
    }
}

/// 增删块后同步折叠集合与签名的块下标（在折叠父项上回车切块时先把它展开，免得新块和隐藏子项脱节）。
fn shift_folded(folded: &mut BTreeSet<usize>, sigs: &mut Vec<(usize, u8, String)>, at: usize, before: usize, after: usize) {
    if folded.is_empty() {
        return;
    }
    let remap = |i: usize| -> Option<usize> {
        if after > before {
            let diff = after - before;
            if i == at { None } else { Some(if i > at { i + diff } else { i }) }
        } else {
            let diff = before - after;
            if i < at { Some(i) } else if i >= at + diff { Some(i - diff) } else { None }
        }
    };
    let old = std::mem::take(folded);
    for i in old {
        if let Some(n) = remap(i) {
            folded.insert(n);
        }
    }
    let old_sigs = std::mem::take(sigs);
    for (i, tag, text) in old_sigs {
        if let Some(n) = remap(i) {
            sigs.push((n, tag, text));
        }
    }
}

/// 打开就打字时光标放在哪块：第一块能打字的（没有就在末尾接一个空段落）。
fn first(doc: &Doc) -> usize {
    doc.blocks.iter().position(|b| editable(&b.kind)).unwrap_or(doc.blocks.len())
}

/// 光标闪烁：停手 t 秒时亮不亮、再过多久切换（秒）。灭的时长写 0、没焦点、停手超过 blink_idle 都是常亮、不用醒。
fn blink(theme: &Theme, t: f64, focused: bool) -> (bool, Option<f64>) {
    let [on, off] = theme.ui.page_edit.blink.map(|ms| ms as f64 / 1000.0);
    // 没焦点、或停手太久：常亮、不用醒（空闲的窗口不该一直自己重画）。
    if off <= 0.0 || !focused || t >= f64::from(theme.ui.page_edit.blink_idle) / 1000.0 {
        return (true, None);
    }
    let phase = t.max(0.0) % (on + off);
    if phase < on { (true, Some(on - phase)) } else { (false, Some(on + off - phase)) }
}

fn idle(theme: &Theme) -> f64 {
    theme.ui.page_edit.save_idle as f64 / 1000.0
}

/// `[[` 补全列哪些卡：标题里有查询词的，以它开头的在前、短的在前、再按字排（顺序稳定，不随快照里的存放顺序跳）。
fn complete<'a>(titles: impl Iterator<Item = &'a (String, String)>, q: &str, rows: usize) -> Vec<String> {
    let mut hits: Vec<(bool, usize, &str)> = titles.filter(|(low, _)| low.contains(q)).map(|(low, t)| (!low.starts_with(q), t.chars().count(), t.as_str())).collect();
    hits.sort_unstable();
    hits.dedup_by_key(|h| h.2);
    hits.into_iter().take(rows).map(|h| h.2.to_string()).collect()
}

/// 点到一块的竖直距离（在块里是 0）。
fn gap(s: &Slot, p: [f32; 2]) -> f32 {
    (s.rows[0] - p[1]).max(p[1] - s.rows[1]).max(0.0)
}

/// 补全菜单：光标正下方（隔一圈内边距），宽是菜单的宽，高按行数；放法同别的菜单（kb_ui::geom::place：放不下翻到光标上方 / 左边）。
fn menu_rect(ui: &Ui, theme: &Theme, caret: Rect, n: usize, win: Rect, d: f32) -> Rect {
    let pad = (theme.ui_style("menu", &[]).padding + theme.ui_style("list", &[]).padding) * d;
    let h = n as f32 * ui.size("list_item")[1] + pad * 2.0;
    kb_ui::geom::place([caret[0], caret[1], caret[2], caret[3] + pad], [ui.size("menu")[0], h], win)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use kb_domain::{Id, Node, Snapshot, node::Status};
    use kb_scene::{draw::{Align, Text}, page::{Doc, Slot}};

    use super::*;

    fn doc(body: &str) -> Arc<Doc> {
        let node = Node { id: Id::default(), kind: "note".into(), status: Status::Draft, title: "题".into(), body: body.into(), aliases: Vec::new() };
        let snap = Snapshot { nodes: [(node.id, node)].into(), ..Snapshot::default() };
        let theme = kb_theme::load(&[]).unwrap();
        Arc::new(Doc::build(&snap, &theme, &kb_domain::Mentions::default(), Id::default(), None, Vec::new(), &mut |_| None).unwrap())
    }

    /// 每块正文那段字的排法（点字要它；字由 Session 自己填）。
    fn slots(doc: &Doc) -> Vec<Slot> {
        let text = Text { text: String::new(), font: "PB Serif".into(), origin: [0.0; 2], size: 16.0, weight: 400.0, line_height: 1.5, max_width: 600.0, max_lines: u32::MAX, align: Align::Start, color: [0.0; 4], scale: 1.0, stroke: 0.0, tracking: 0.0, spans: Vec::new() };
        (0..doc.blocks.len()).map(|block| Slot { block, rows: [0.0; 2], text: text.clone() }).collect()
    }

    fn rewrite(r: Option<Request>) -> (std::ops::Range<usize>, String, String) {
        match r {
            Some(Request::Rewrite { range, old, new, .. }) => (range, old, new),
            _ => panic!("该有一次写回"),
        }
    }

    /// 打了字、还没到停手写回、又正在组字时关窗口：写回照样交出来，组到一半的拼音不进正文。
    #[test]
    fn quit_flushes_unsaved_typing() {
        let d = doc("第一段\n\n第二段\n");
        let mut t = Typing { slots: slots(&d), ..Typing::default() };
        let mut s = Session::new(d.clone(), 1);
        s.point(t.text.ts(), 1, [f32::MAX, f32::MAX], false, false, &t.slots, &mut t.out);
        s.insert(t.text.ts(), "了", 1.0);
        s.preedit(t.text.ts(), "ni", 1.1);
        t.session = Some(s);
        let mut out = t.quit().into_iter();
        let (range, old, new) = rewrite(out.next());
        assert_eq!((&d.body[range], old.as_str(), new.as_str()), ("第二段", "第二段", "第二段了"));
        assert!(out.next().is_none() && t.session.is_none());
    }

    /// 空行画涂鸦：段尾连按三次回车再写回，多出来的空行一行不少，重新解析是一块 `Gap { lines: 3 }`（页上留 3 行高的空）。
    #[test]
    fn enter_blank_lines_survive_writeback_as_gap() {
        let mut text = PageText::default();
        let d = doc("第一段\n\n第二段\n");
        let mut s = Session::new(d.clone(), 1);
        s.point(text.ts(), 0, [f32::MAX, f32::MAX], false, false, &slots(&d), &mut Vec::new());
        for k in 0..3 {
            s.enter(text.ts(), false, 1.0 + k as f64);
        }
        let (range, _, new) = rewrite(s.commit().pop());
        let body = format!("{}{}{}", &d.body[..range.start], new, &d.body[range.end..]);
        assert_eq!(body, "第一段\n\n\n\n\n第二段\n");
        let blocks = kb_domain::markdown::parse(&body);
        assert_eq!(blocks.iter().map(|b| b.kind.clone()).collect::<Vec<_>>(), [kb_domain::markdown::Kind::Para, kb_domain::markdown::Kind::Gap { lines: 3 }, kb_domain::markdown::Kind::Para]);
    }

    /// 编辑中前面的正文变了（AI 在前面加了一段）：这次编辑跟着平移，写回的范围对得上新正文；
    /// 写回到了、前面又变了，也认得出库里那份是自己写的。
    #[test]
    fn edit_follows_when_text_before_changes() {
        let mut text = PageText::default();
        let d = doc("第一段\n\n第二段\n");
        let mut s = Session::new(d.clone(), 1);
        s.point(text.ts(), 1, [f32::MAX, f32::MAX], false, false, &slots(&d), &mut Vec::new());
        s.insert(text.ts(), "了", 1.0);
        let d2 = doc("新加的\n\n第一段\n\n第二段\n");
        assert!(s.sync(text.ts(), &d2, &slots(&d2), None));
        let (range, old, new) = rewrite(s.commit().pop());
        assert_eq!((&d2.body[range], old.as_str(), new.as_str()), ("第二段", "第二段", "第二段了"));
        let d3 = doc("又一段\n\n新加的\n\n第一段\n\n第二段了\n");
        assert!(s.sync(text.ts(), &d3, &slots(&d3), None));
        s.insert(text.ts(), "吗", 2.0);
        let (range, old, new) = rewrite(s.commit().pop());
        assert_eq!((&d3.body[range], old.as_str(), new.as_str()), ("第二段了", "第二段了", "第二段了吗"));
        // 这一块本身在别处被改了：对不上，调用方收掉编辑前会把没写回的发出去（落点规则在 kb_domain::rewrite）。
        assert!(!s.sync(text.ts(), &doc("又一段\n\n新加的\n\n第一段\n\n整理过的\n"), &[], None));
    }

    /// Tab / Shift+Tab 缩进与退回：连同子项一起挪，写回的 Markdown 层级正确；折叠后隐藏子项、上下键跳过。
    #[test]
    fn tab_indent_outdent_and_fold_skip() {
        let mut text = PageText::default();
        let d = doc("- 一\n- 二\n  - 二子\n- 三\n");
        let sl = slots(&d);
        let mut s = Session::new(d.clone(), 1);
        s.point(text.ts(), 1, [0.0, 0.0], false, false, &sl, &mut Vec::new());
        // Tab："- 二" 连同 "- 二子" 一起缩进一层。
        s.indent(text.ts(), true, 1.0);
        let (_, _, new) = rewrite(s.commit().pop());
        assert_eq!(new, "- 一\n  - 二\n    - 二子");
        // Shift+Tab：退回原层级。
        s.indent(text.ts(), false, 2.0);
        let (_, _, back) = rewrite(s.commit().pop());
        assert_eq!(back, "- 一\n- 二\n  - 二子");
        // 折叠第 1 块（"- 二"）：第 2 块（"- 二子"）被隐藏，第 3 块（"- 三"）仍可见；从第 1 块按 ↓ 直接跳到第 3 块。
        let folded: BTreeSet<usize> = [1].into_iter().collect();
        assert!(s.is_hidden(2, &folded));
        assert!(!s.is_hidden(3, &folded));
        s.step(text.ts(), kb_text::Move::Down, false, &sl, None, &folded, &mut Vec::new());
        assert_eq!(s.block(), 3);
    }

    /// 不同级别标题的折叠与展开，以及段落 / 代码块的 Tab 与 Shift+Tab 缩进。
    #[test]
    fn heading_fold_and_para_tab_indent() {
        let mut text = PageText::default();
        let d = doc("# 一级\n\n正文一\n\n## 二级\n\n正文二\n\n# 另一一级\n");
        let s = Session::new(d.clone(), 0);
        // 折叠 0（# 一级）：隐藏 1（正文一）、2（## 二级）、3（正文二），不隐藏 4（# 另一一级）。
        let fold_h1: BTreeSet<usize> = [0].into_iter().collect();
        assert!(s.is_hidden(1, &fold_h1));
        assert!(s.is_hidden(2, &fold_h1));
        assert!(s.is_hidden(3, &fold_h1));
        assert!(!s.is_hidden(4, &fold_h1));
        // 折叠 2（## 二级）：只隐藏 3（正文二），不隐藏 4（# 另一一级）。
        let fold_h2: BTreeSet<usize> = [2].into_iter().collect();
        assert!(!s.is_hidden(1, &fold_h2));
        assert!(s.is_hidden(3, &fold_h2));
        assert!(!s.is_hidden(4, &fold_h2));

        // 段落大纲缩进（整段右移并可被上一段折叠）/ Shift+Tab 退回。
        let d2 = doc("父段\n\n子段\n\n同级段\n");
        let sl2 = slots(&d2);
        let mut s2 = Session::new(d2.clone(), 1);
        s2.point(text.ts(), 1, [0.0, 0.0], false, false, &sl2, &mut Vec::new());
        s2.indent(text.ts(), true, 1.0);
        let fold_p: BTreeSet<usize> = [0].into_iter().collect();
        assert!(s2.is_hidden(1, &fold_p), "缩进后的子段应随父段折叠隐藏");
        assert!(!s2.is_hidden(2, &fold_p), "后面的同级段不应被隐藏");
        let (_, _, indented) = rewrite(s2.commit().pop());
        assert_eq!(indented, "父段\n\n\u{3000}子段");
        s2.indent(text.ts(), false, 2.0);
        assert!(!s2.is_hidden(1, &fold_p), "退回同级后不再被父段隐藏");
        let (_, _, outdented) = rewrite(s2.commit().pop());
        assert_eq!(outdented, "父段\n\n子段");
    }

    #[test]
    fn image_copy_button_does_not_edit_or_play_media() {
        let d = doc("![图](../files/a.png)\n");
        let mut typing = Typing::default();
        typing.spots.push(([0., 0., 30., 30.], PageHit::Open("files/a.png".into(), Media::Image)));
        typing.pointer(&d, &Input { pressed: true, down: true, ..Default::default() }, Some([12., 12.]));
        assert!(matches!(typing.out.as_slice(), [Request::CopyPhoto(src, _, _)] if src == "files/a.png"));
        assert!(typing.pending_media.is_empty() && typing.session.is_none());
    }

    /// P1-14：非聚焦态删除媒体块（图片/音频/视频）精确删除对应源码范围，不留下多余尾部空行。
    #[test]
    fn unfocused_media_block_delete_leaves_no_trailing_blank() {
        let d = doc("前一段\n\n![图](files/a.png)\n\n后一段\n");
        let req = Session::delete_unfocused(&d, 1).expect("应生成一次精确删块写回");
        let (range, _, new) = rewrite(Some(req));
        let mut body = d.body.clone();
        body.replace_range(range, &new);
        assert_eq!(body, "前一段\n\n后一段\n", "删除中间媒体块后段落间恰好保持一个空行");
    }

    /// P0-2：光标滚出视口外时返回正确翻页方向（Follow::Up / Follow::Down），且触及边界后 stop_follow 可终止空转。
    #[test]
    fn offscreen_caret_follow_direction_and_stop_follow() {
        let d = doc("段0\n\n段1\n\n段2\n\n段3\n");
        let mid: Vec<Slot> = slots(&d).into_iter().skip(1).take(2).collect();
        let mut t = Typing { slots: mid, ..Typing::default() };
        t.session = Some(Session::new(d.clone(), 0));
        t.follow = true;
        assert!(matches!(t.follow(), Some(Follow::Up)), "光标在可见块上方应返回 Follow::Up");
        t.stop_follow();
        assert!(t.follow().is_none(), "触界停止后不应继续请求滚随");

        t.session = Some(Session::new(d.clone(), 3));
        t.follow = true;
        assert!(matches!(t.follow(), Some(Follow::Down)), "光标在可见块下方应返回 Follow::Down");
        t.stop_follow();
        assert!(t.follow().is_none());
    }

    #[test]
    fn folded_tracks_blocks_across_undo_paste_and_ai_edits() {
        let d1 = doc("- 一\n- 二\n  - 二子\n- 三\n");
        let snap = Snapshot::default();
        let theme = kb_theme::load(&[]).unwrap();
        let mut t = Typing::default();
        t.folded.insert(1);
        t.record_folds(&d1);

        // AI / 粘贴在前面插入两块：原第 1 块「二」移到第 3 块，折叠应精准跟过去而不是折到别的项。
        let d2 = doc("- 新一\n- 新二\n- 一\n- 二\n  - 二子\n- 三\n");
        t.before(&d2, &snap, &theme, 1.0);
        assert_eq!(t.folded.iter().copied().collect::<Vec<_>>(), vec![3]);

        // 撤销或重排把「二」挪回第 0 块：折叠仍锁在「二」上。
        let d3 = doc("- 二\n  - 二子\n- 一\n- 三\n");
        t.before(&d3, &snap, &theme, 2.0);
        assert_eq!(t.folded.iter().copied().collect::<Vec<_>>(), vec![0]);

        // 原地删掉「二」：折叠清除，不误折到新占第 0 位的「一」。
        let d4 = doc("- 一\n- 三\n");
        t.before(&d4, &snap, &theme, 3.0);
        assert!(t.folded.is_empty());
    }

    /// 跨块选区与 Ctrl+A 全选：支持跨多行拖选、Shift+方向键跨行拉选、一次 Ctrl+A 全选整篇正文、二次 Ctrl+A 含标题，且复制/删除/替换均正确。
    #[test]
    fn cross_block_select_all_drag_copy_and_replace() {
        let mut text = PageText::default();
        let d = doc("第一行\n\n第二行\n\n第三行\n");
        let mut sl = slots(&d);
        for (idx, s) in sl.iter_mut().enumerate() {
            s.text.text = d.blocks[idx].plain();
        }
        let head = Slot { block: usize::MAX, rows: [0.0; 2], text: Text { text: d.title.clone(), ..sl[0].text.clone() } };

        let mut s = Session::new(d.clone(), 0);
        let mut out = Vec::new();
        s.point(text.ts(), 0, [0.0, 0.0], false, false, &sl, &mut out);

        // 首次 Ctrl+A：全选全部正文行（跨 3 个块）。
        s.select_all(text.ts(), &sl, Some(&head), &mut out);
        assert_eq!(s.selected(), "第一行\n第二行\n第三行");
        let ov = s.overlay();
        assert!(ov.title_sel.is_none());
        assert_eq!(ov.block_sels.len(), 2, "前两块走跨块选区高亮，第三块由 caret.selection 高亮");

        // 再次 Ctrl+A：连同大标题一起全选。
        s.select_all(text.ts(), &sl, Some(&head), &mut out);
        assert_eq!(s.selected(), "题\n第一行\n第二行\n第三行");
        assert!(s.overlay().title_sel.is_some());

        // 从第 0 块末尾拖选到第 2 块，再打字替换：中间块被干净合并。
        s.point(text.ts(), 0, [0.0, 0.0], false, false, &sl, &mut out);
        s.drag(text.ts(), 2, [f32::MAX, f32::MAX], &sl, Some(&head), &mut out);
        assert_eq!(s.selected(), "第一行\n第二行\n第三行");
        s.insert(text.ts(), "全新内容", 1.0);
        assert_eq!(s.selected(), "");
        let (_, _, written) = rewrite(s.commit().pop());
        assert_eq!(written, "全新内容");

        // Shift+Down 从第 0 块一路向下跨块选到第 2 块。
        let mut s2 = Session::new(d.clone(), 0);
        let folded = BTreeSet::new();
        s2.point(text.ts(), 0, [0.0, 0.0], false, false, &sl, &mut out);
        s2.step(text.ts(), kb_text::Move::Down, true, &sl, Some(&head), &folded, &mut out);
        s2.step(text.ts(), kb_text::Move::Down, true, &sl, Some(&head), &folded, &mut out);
        assert_eq!(s2.block(), 2);
        assert!(s2.selected().contains("第一行") && s2.selected().contains("第二行"));
    }
}
