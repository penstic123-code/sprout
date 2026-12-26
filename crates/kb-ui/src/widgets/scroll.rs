//! 竖着滚的一块：内容比框高时，指针在框里滚轮就上下走，滚到哪记在 UiState（按 id），画出来的裁到框里，
//! 右侧紧贴边缘画一枚细胶囊滚动条（部件 scroll），静止自动淡出，滚动或指针贴近右缘时柔和浮现。

use kb_scene::draw::Rect;

use crate::{Id, geom, state::Rail, ui::Ui};

impl Ui<'_> {
    /// 统一叠加滚动条：贴近 `track` 最右边缘，限制滑块最大长度不抢眼，静止时自动淡出，滚动或指针靠近右缘时平滑浮现。
    pub(crate) fn draw_scrollbar(&mut self, id: Id, track: Rect, content: f32, top: f32) {
        let view = geom::height(track);
        let max = (content - view).max(0.0);
        if max <= 0.0 || view <= 0.0 {
            return;
        }
        let d = self.dpr;
        let thumb = self.look("scroll", 0);
        let mut keep = self.st.rail.get(&id).copied().unwrap_or(Rail { last: top, at: f64::NEG_INFINITY, grab: -1.0 });
        if (top - keep.last).abs() > 0.5 {
            (keep.last, keep.at) = (top, self.now);
        }
        self.st.rail.insert(id, keep);

        let recent = self.now - keep.at < self.theme.transition("rail_hold").secs();
        if recent {
            self.waiting = true;
        }
        let near_edge = self.input.pointer.is_some_and(|p| {
            p[0] >= track[2] - thumb.band * d / 2.0
                && p[0] <= track[2] + thumb.padding * d * 2.0
                && p[1] >= track[1]
                && p[1] <= track[3]
        });
        let target = if recent || near_edge {
            thumb
        } else {
            kb_theme::NodeStyle { opacity: 0.0, ..thumb }
        };
        let shown = self.st.styles.drive(id.part("scroll_fade").0, target, self.theme.transition("rail"), self.now);
        if shown.opacity <= 0.0 {
            return;
        }
        let w = thumb.size[0] * d;
        let inset = thumb.padding * d;
        // 单行附件栏或缩小的菜单可能比滑块最小高度的两倍还矮。
        let max_h = (view / 2.0).min(thumb.band * d * 2.0).max(0.0);
        let min_h = (thumb.band * d / 2.0).clamp(0.0, max_h);
        let h = (view * view / content).clamp(min_h, max_h);
        let travel = (view - h).max(0.0);
        let y = track[1] + travel * (top / max).clamp(0.0, 1.0);
        let x1 = track[2] - inset;
        self.draw_box(id.part("scroll"), [x1 - w, y, x1, y + h], &shown);
    }

    /// 把 id 那块滚到 top（物理像素，下一次 `scroll` 照它夹）：截图翻到指定位置用。
    pub fn set_scroll(&mut self, id: Id, top: f32) {
        self.st.scroll.insert(id, top);
    }

    /// content：内容总高（物理像素）。f 拿到往上挪的量（物理像素，0 = 顶）。
    pub fn scroll<R>(&mut self, id: Id, rect: Rect, content: f32, f: impl FnOnce(&mut Self, f32) -> R) -> R {
        let max = (content - geom::height(rect)).max(0.0);
        let wheel = if self.reaches(rect) { self.input.wheel } else { 0.0 };
        let top = (self.st.scroll.get(&id).copied().unwrap_or(0.0) + wheel).clamp(0.0, max);
        self.st.scroll.insert(id, top);
        let out = self.clipped(rect, 0.0, |ui| f(ui, top));
        self.draw_scrollbar(id, rect, content, top);
        out
    }
}
