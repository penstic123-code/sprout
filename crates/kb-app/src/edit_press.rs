//! 白板上的一下按下归谁（ui-redesign.md「白板编辑规矩」编辑中的点按）：按下那一刻定，到松手不变。
//! 正开着就地编辑时，按在它占的那块里（卡片编辑是整张卡）归编辑——光标由编辑器放（edit.rs），白板不起手势、不算进双击；
//! 按住不动够 `[edit] hold` 才把这一下交给拖动这张卡。按在别处（工具条、聊天、导航、白板）先结束编辑：只此一处、只在按下时。
//! egui 的失焦不结束编辑（egui_layer.rs `focus_rules`），两边各按各的时刻收口会打架（双击建卡的松手把新卡收掉）。

use std::time::{Duration, Instant};

use kb_theme::Theme;
use kb_ui::Layer;

use crate::{board_page::BoardPage, edit::Editing, page::Cx, press::Press, window::Live};

/// 正编辑的卡上按着的那一下：按下处、按下时刻、交给拖动了没有。
#[derive(Clone, Copy)]
pub struct Held {
    press: Press,
    since: Instant,
    carried: bool,
}

/// 一下按下归谁。
#[derive(PartialEq)]
pub(crate) enum Owner {
    Editor,
    Ui,
    Canvas,
}

fn hold(theme: &Theme) -> Duration {
    Duration::from_secs_f64(theme.edit.hold / 1000.0)
}

impl BoardPage {
    /// 就地编辑此刻占的那块（egui 的点，上一帧画的位置）；没在编辑、或上一帧没画出来就是 None。
    pub(crate) fn edit_area(&self) -> Option<egui::Rect> {
        self.editing.as_ref().and(self.edit_at)
    }

    /// 指针在不在就地编辑占的那块里。卡片编辑占的是白板上的整张卡，盖在卡上的 kb-ui 层（聊天栏、工具条）先拿这一下；
    /// 批注、格子、区域名占的就是自己的输入框，egui 画在最上面（主页里的表格格子也是），不看底下是哪一层。
    pub(crate) fn in_editor(&self, l: &Live) -> bool {
        let Some(p) = l.cursor.map(|p| p.map(|v| v as f32)) else { return false };
        let dpr = l.stage.view.dpr as f32;
        let covered = matches!(self.editing, Some(Editing::Card(_))) && self.ui.top(p) != Layer::BASE;
        !covered && self.edit_area().is_some_and(|r| r.contains(egui::pos2(p[0] / dpr, p[1] / dpr)))
    }

    /// 左右键按下：定归属。不归编辑就先结束编辑（还空着的新卡这时删掉）。over：落在 kb-ui 的层或别的 egui 输入框上。
    pub(crate) fn claim(&mut self, cx: &mut Cx, over: bool) -> Owner {
        if cx.live.as_deref().is_some_and(|l| self.in_editor(l)) {
            return Owner::Editor;
        }
        self.finish_edit(cx);
        if over { Owner::Ui } else { Owner::Canvas }
    }

    /// 左键按下（鼠标和触笔共用）。
    pub(crate) fn press_left(&mut self, cx: &mut Cx, over: bool) {
        match self.claim(cx, over) {
            Owner::Editor => {
                let at = cx.live.as_deref().and_then(|l| l.cursor);
                if let (Some(Editing::Card(e)), Some(p)) = (self.editing.as_mut(), at) {
                    e.held = Some(Held { press: Press::at(p.map(|v| v as f32)), since: Instant::now(), carried: false });
                }
            }
            Owner::Canvas => self.press(cx),
            Owner::Ui => {}
        }
    }

    /// 指针移动：还没交给拖动就挪过了 slop——是在选字，不再等长按。
    pub(crate) fn hold_moved(&mut self, p: [f64; 2], theme: &Theme, dpr: f32) {
        if let Some(Editing::Card(e)) = self.editing.as_mut()
            && e.held.as_mut().is_some_and(|h| !h.carried && h.press.track(p.map(|v| v as f32), theme, dpr))
        {
            e.held = None;
        }
    }

    /// 左键松开：长按结束；交给了拖动的，拖动照常在 `release` 里落下。
    pub(crate) fn release_left(&mut self, cx: &mut Cx) {
        if let Some(Editing::Card(e)) = self.editing.as_mut() {
            e.held = None;
        }
        self.release(cx);
    }

    /// 每帧：按住够久了就交给拖动这张卡（不算点击、不进双击计数）。
    pub(crate) fn hand_over(&mut self, cx: &mut Cx) {
        let hold = hold(cx.theme);
        let Some(Editing::Card(e)) = self.editing.as_mut() else { return };
        let Some(h) = e.held.as_mut().filter(|h| !h.carried && h.since.elapsed() >= hold) else { return };
        h.carried = true;
        let inst = e.inst;
        let Some(l) = cx.live.as_deref_mut() else { return };
        let Some(p) = l.cursor else { return };
        // 没有知识库可写（`--fake`）就和锁住的卡一样拖不动（同 canvas.rs `press`）。
        let (snap, readonly) = (cx.snap, cx.out.ops.is_none());
        self.gesture.carry(inst, p, &l.stage.board, &l.stage.view, &cx.theme.edit, &|i| readonly || crate::canvas::locked(snap, i));
        l.window.request_redraw();
    }

    /// 还在等长按时，多久后该醒来看一眼（不动鼠标也要按时交给拖动）。
    pub(crate) fn hold_wake(&self, theme: &Theme) -> Option<Duration> {
        let Some(Editing::Card(e)) = &self.editing else { return None };
        let h = e.held.filter(|h| !h.carried)?;
        Some(hold(theme).saturating_sub(h.since.elapsed()))
    }

    /// 正编辑的卡已交给拖动：指针换成握拳（之前在卡里都是 I 形，board_scene.rs `board_cursor`）。
    pub(crate) fn carried(&self) -> bool {
        matches!(&self.editing, Some(Editing::Card(e)) if e.held.is_some_and(|h| h.carried))
    }
}
