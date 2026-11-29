//! 页的滚动位置条（编辑页、聚焦看）：纸右沿里一条细槽，槽上一块滑块（定长的位置记号，位置 = 滚动量），
//! 每个标题（h1–h3）在槽上一道小刻度。拖滑块走、点槽跳到那儿、点刻度去那个标题，悬停刻度出标题名（hover_tag）。
//! 不自己管滚动量：调用方持有滚动，这里每帧返回"用户要它去哪"（物理像素）。内容不比框高就不画。
//! 平时淡，滚动后一小会儿（[motion] rail_hold）和指针靠近、拖着时清楚（部件 page_scroll_on），淡入淡出走 [motion] rail。
//! 刻度和滑块用同一条映射（滑块顶对着刻度 = 滚到了那个标题），所以滑块在行程两头时不受最短长度影响。

use kb_scene::draw::Rect;

use crate::{Cursor, Id, Measure, geom, paint::font_of, state::Rail, ui::Ui};

impl Ui<'_> {
    /// 槽（含两侧的抓取余量）占的屏幕矩形；内容不比 rect 高时是 None。rect：纸上看得见的那块。
    /// 调用方用它让这一条不再算"点纸上的字"。
    pub fn rail_zone(&mut self, rect: Rect, content: f32) -> Option<Rect> {
        let t = self.look("page_scroll", 0);
        let d = self.dpr;
        let (inset, margin) = (t.padding * d, t.size[1] * d);
        let (y0, y1) = (rect[1] + margin, rect[3] - margin);
        (content > geom::height(rect) && y1 > y0).then(|| [rect[2] - inset * 2.0 - t.size[0] * d, y0, rect[2], y1])
    }

    /// heads：（标题离内容顶多远，标题字），物理像素。top：现在滚了多少。返回用户拖、点出来的新滚动量。
    pub fn rail(&mut self, id: Id, rect: Rect, content: f32, top: f32, heads: &[(f32, String)], m: &mut dyn Measure) -> Option<f32> {
        let zone = self.rail_zone(rect, content)?;
        let base = self.look("page_scroll", 0);
        let (thumb, tick) = (self.look("page_scroll_thumb", 0), self.look("page_scroll_tick", 0));
        let d = self.dpr;
        let inset = base.padding * d;
        let (x0, y0, y1) = (zone[0] + inset, zone[1], zone[3]);
        let max = (content - geom::height(rect)).max(1.0);
        // 滑块是一枚定长的位置记号（`[ui.page_scroll_thumb] size`），不按看得见的比例变长：内容只比纸高一点时比例滑块占满半条，太抢眼（主人 2026-11-27）。
        let len = (thumb.size[1] * d).min(y1 - y0);
        let travel = (y1 - y0 - len).max(1.0);
        // 滚动量 → 滑块顶 / 刻度的屏幕 y（同一条映射）。
        let at = |off: f32| y0 + travel * off.clamp(0.0, max) / max;

        let r = self.interact_as(id, zone, true, Cursor::Grab);
        let mine = self.st.active == Some(id);
        let drag = mine && self.input.down;
        if drag {
            self.cursor_hold(Cursor::Grabbing);
        }
        let slop = tick.padding * d;
        let pick = |py: f32| heads.iter().enumerate().map(|(i, h)| (i, (at(h.0) - py).abs())).filter(|&(_, e)| e <= slop).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
        let mut keep = self.st.rail.get(&id).copied().unwrap_or(Rail { last: top, at: f64::NEG_INFINITY, grab: -1.0 });
        let mut out = None;
        if let Some(p) = self.input.pointer.filter(|_| mine) {
            if self.input.pressed {
                // 按在刻度上 = 去那个标题（不接着拖）；按在滑块上抓住按的那一点；按在槽上让滑块中心来到指针下，再接着拖。
                keep.grab = match pick(p[1]) {
                    Some(i) => {
                        out = Some(heads[i].0.clamp(0.0, max));
                        -1.0
                    }
                    None if p[1] >= at(top) && p[1] <= at(top) + len => p[1] - at(top),
                    None => len / 2.0,
                };
            }
            if drag && keep.grab >= 0.0 {
                out = Some(((p[1] - keep.grab - y0) / travel * max).clamp(0.0, max));
            }
        }
        let shown = out.unwrap_or(top);
        if (shown - keep.last).abs() > 0.5 {
            (keep.last, keep.at) = (shown, self.now);
        }
        self.st.rail.insert(id, keep);

        // 淡入淡出：滚过不久、指针在条上、拖着时清楚；到点的那一帧由 waiting 叫来。
        let recent = self.now - keep.at < self.theme.transition("rail_hold").secs();
        if recent {
            self.waiting = true;
        }
        let clear = recent || r.hover || drag;
        let g = self.look(if clear { "page_scroll_on" } else { "page_scroll" }, 0);
        let g = self.st.styles.drive(id.part("fade").0, g, self.theme.transition("rail"), self.now);
        let faded = |s: &kb_theme::NodeStyle| kb_theme::NodeStyle { opacity: s.opacity * g.opacity, ..*s };

        let (w, x1) = (base.size[0] * d, x0 + base.size[0] * d);
        self.draw_box(id.part("track"), [x0, y0, x1, y1], &g);
        let th = tick.size[1] * d;
        let tick = faded(&tick);
        for (i, h) in heads.iter().enumerate() {
            let y = at(h.0);
            self.draw_box(id.part("tick").child(i), [x1 - tick_len(&tick, d, w), y - th / 2.0, x1, y + th / 2.0], &tick);
        }
        let ty = at(shown);
        self.draw_box(id.part("thumb"), [x0, ty, x1, ty + len], &faded(&thumb));

        // 悬停刻度出标题：签的右边贴在刻度左边、竖着对齐刻度。
        if let Some(i) = self.input.pointer.filter(|_| r.hover && !drag).and_then(|p| pick(p[1])) {
            let s = self.look("toolbar_tag", 0);
            let text = heads[i].1.as_str();
            let tw = (m.width(text, font_of(&s.title, &self.theme.global.font), s.title.size, s.title.weight, s.title.tracking) * d).ceil() + s.padding * d * 2.0;
            let y = at(heads[i].0);
            let hot = [zone[0], y - slop, zone[2], y + slop];
            self.hover_tag(id.part("tag").child(i), hot, [x1 - tick_len(&tick, d, w) - inset - tw / 2.0, y + s.size[1] * d / 2.0], text, "toolbar_tag", m);
        }
        out
    }
}

/// 刻度伸出多长（物理像素）：size[0]，至少盖住槽。
fn tick_len(tick: &kb_theme::NodeStyle, d: f32, track: f32) -> f32 {
    (tick.size[0] * d).max(track)
}
