//! Esc：一次按键只有一个消费者，顺序固定（design/ui-redesign.md「Esc 与返回」）：
//! 文字框（打字时键根本不进 kb-ui，`UiInput` 已挡掉）→ kb-ui 部件（`Output::escape` 已被用掉就不再往下）→ 弹层栈（`close_menu`；切页、点白板空处是同一张清单全收：`close_popups`）→ 页内一级 → 回上一页。
//! "有没有弹层开着"只在这里答（`picker_open` / `close_menu` 两个函数，同一份清单）：滚轮、egui 输入框、Esc 都问它。

use crate::{board_page::BoardPage, overlays::Overlay, page::{Cx, Opens}};

/// 回上一页的来源栈最多记几层（来回切页不无限涨）。
const FROM_LIMIT: usize = 8;

impl BoardPage {
    /// 选白板的几个弹层开着：滚轮只归它们，egui 里只有它们的搜索框打字。
    pub(crate) fn picker_open(&self) -> bool {
        self.float_windows.picker_open() || self.read_board_picker.is_open() || self.portal_picker.is_open() || self.target_picker.is_open()
    }

    /// 地图下拉或选白板弹层开着：滚轮只归它（白板不跟着缩放）。
    pub(crate) fn popup_open(&self) -> bool {
        self.crumbs.menu_open() || self.picker_open()
    }

    fn close_pickers(&mut self) -> bool {
        if self.float_windows.close_picker() {
            return true;
        }
        for picker in [&mut self.portal_picker, &mut self.read_board_picker, &mut self.target_picker] {
            if picker.is_open() {
                picker.close();
                return true;
            }
        }
        false
    }

    /// 弹层栈（菜单、选白板弹层、托盘……）：收起最上面开着的那一个，收了返回 true。所有弹层都在这一张清单里。
    fn close_menu(&mut self) -> bool {
        if self.crumbs.close_menu() || self.close_pickers() {
            return true;
        }
        if self.toolbar.has_popup() {
            self.toolbar.dismiss();
            return true;
        }
        self.tray.close() || self.edge_tags.close() || self.menu.close()
    }

    /// 弹层栈全收起（切页、点白板空处）：和 Esc 同一张清单，一层一层收到没有。
    pub(crate) fn close_popups(&mut self) {
        while self.close_menu() {}
    }

    /// Esc 收一层：弹层，再是浮条退一级。
    fn close_popup(&mut self) -> bool {
        self.close_menu() || self.float.back()
    }

    /// 白板页内退一级，退了返回 true：播放 → 聚焦 → 放下工具 → 清选中 → 关掉单独打开的板。
    fn step_board(&mut self, cx: &mut Cx) -> bool {
        if self.play_view.escape() {
            return true;
        }
        if self.spot.active() {
            let h = Self::here(cx);
            self.spot.back(cx.snap, cx.theme, h);
            return true;
        }
        if self.sketch.tool != kb_scene::ui::InkTool::Select {
            // 拿着画笔 / 橡皮擦 / 套索 / 贴纸 / 卡片 / 文字 / 白板 / 传送门工具：放下，回到选取。
            self.select_tool();
            return true;
        }
        if !self.gesture.sel.is_empty() {
            self.gesture.sel.clear();
            return true;
        }
        // 开着的是主地图就没有"上一层"；是独立地图就留着（地图靠位置栏切，不靠 Esc 关）。
        let on_map = cx.live.as_deref().and_then(|l| l.stage.camera.here()).is_some_and(|h| cx.snap.instance(h).is_some_and(|i| kb_domain::board::map_of(cx.snap, i) == Some(h)));
        !on_map && self.close_sheet(cx)
    }

    /// Esc 的唯一入口（壳层在 kb-ui 没用掉 Esc 时调）。
    /// 顺序：搜索 → 播放（含播放上的卡片浮窗）→ 模态选板弹层 → 可见浮窗（先收画笔/工具，再关最顶层浮窗）→ 弹层与浮条 → 盖层页退步 → 白板退步 → 退出盖层页。
    pub fn escape(&mut self, cx: &mut Cx) {
        if self.search.open {
            self.search.close();
        } else if self.play_view.shown() {
            if !self.float_windows.esc() {
                self.play_view.escape();
            }
        } else if self.close_pickers() || self.float_windows.esc() || self.close_popup() {
            // 模态选白板弹层和最顶层可见浮窗先于底层托盘与浮条。
        } else if let Some(o) = self.overlays.top() {
            if !o.back() {
                self.back_page(cx);
            }
        } else {
            self.step_board(cx);
        }
        if let Some(l) = cx.live.as_deref() {
            l.window.request_redraw();
        }
    }

    /// 盖层页没得再退：回到进来的那页（来源栈记着，没有就回白板）。
    pub(crate) fn back_page(&mut self, cx: &mut Cx) {
        self.skip_from = true;
        cx.open = Some(self.came_from.pop().unwrap_or(Opens::Page(crate::page::BOARD)));
    }

    /// 现在开着的盖层页对应的去处（切走前记作来源）。
    fn place_now(&self) -> Option<Opens> {
        let o = &self.overlays;
        [(o.recall.is_open(), Opens::Cards), (o.settings.is_open(), Opens::Settings), (o.plan.is_open(), Opens::Plan), (o.inbox.is_open(), Opens::Inbox), (o.read.is_open(), Opens::Read), (o.list.is_open(), Opens::List(None))]
            .into_iter()
            .find_map(|(open, at)| open.then_some(at))
    }

    /// 去一个新地方之前调：从别的盖层页"打开"的记下来源；回上一页、导航条并列切页不记；落到白板上就清栈。
    pub(crate) fn note_from(&mut self, to: Opens) {
        if std::mem::take(&mut self.skip_from) {
            return;
        }
        if let Some(from) = self.place_now().filter(|from| std::mem::discriminant(from) != std::mem::discriminant(&to)) {
            if self.came_from.len() >= FROM_LIMIT {
                self.came_from.remove(0);
            }
            self.came_from.push(from);
        }
    }
}
