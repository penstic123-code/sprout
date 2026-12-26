//! 两种小签：悬停名字签（不可点；指针停在一颗钮上一会儿，钮上方出它的名字；按下就收）和角上的数字签（一枚小胶囊，可点）。
//! 白板工具条的钮只有图标，名字就靠悬停签（design/ink.md「工具条」）。等多久是主题 `[motion] tag_delay`，样子是调用方给的部件。
//! 悬停签画进弹出层（盖在所有东西上面），不登记命中：它不挡指针，指针移到签上也就离开了钮。

use kb_scene::draw::Rect;

use crate::{Cursor, Flags, Id, Layer, Measure, fit, ui::Ui};

/// 正在悬停的那颗钮：哪一颗、从什么时候起、这次悬停里按过没有（按过就不再出，移开再回来才重新计时）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Hover {
    pub id: Id,
    pub since: f64,
    pub hushed: bool,
}

impl Ui<'_> {
    /// 指针停在 hot 里够久（且这次悬停没按过）时，在 at（签的底边中点）上方出一枚写着 text 的小签；
    /// 签高是部件 part 的 size[1]，宽 = 字宽 + 左右 padding。还没到时间时让这一帧报"还在动"，到点才有下一帧来画。
    pub fn hover_tag(&mut self, id: Id, hot: Rect, at: [f32; 2], text: &str, part: &str, m: &mut dyn Measure) {
        self.hover_tag_rect(id, hot, at, text, part, m);
    }

    /// 返回这一帧真正显示的悬停签范围，供独立的输入层避让。
    pub fn hover_tag_rect(&mut self, id: Id, hot: Rect, at: [f32; 2], text: &str, part: &str, m: &mut dyn Measure) -> Option<Rect> {
        self.st.tag_seen = true;
        if text.is_empty() || !self.reaches(hot) {
            if self.st.tag.is_some_and(|h| h.id == id) {
                self.st.tag = None;
            }
            return None;
        }
        let now = self.now;
        let h = match self.st.tag {
            Some(h) if h.id == id => h,
            _ => Hover { id, since: now, hushed: false },
        };
        let h = Hover { hushed: h.hushed || self.input.pressed || self.input.down, ..h };
        self.st.tag = Some(h);
        if h.hushed {
            return None;
        }
        let delay = self.theme.transition("tag_delay").secs();
        if now - h.since < delay {
            self.waiting = true;
            return None;
        }
        let s = self.look(part, 0);
        let d = self.dpr;
        let w = fit(m, &self.theme.global.font, &s.title, text, d) + s.padding * d * 2.0;
        let rect = [at[0] - w / 2.0, at[1] - s.size[1] * d, at[0] + w / 2.0, at[1]];
        self.layer(Layer::POPUP, |ui| {
            ui.through(|ui| {
                ui.surface(id.part("tag"), rect, part);
                ui.label(rect, text, part);
            })
        });
        Some(rect)
    }

    /// 角上的数字签：一枚胶囊，中心落在 corner（钮的右上角）往里收部件 padding 处，宽 = 字宽 + 左右 padding，至少 size[0]。
    /// 签自己可点（轻点发 `Clicked(id)`，指针变手）；返回它占的矩形。
    pub fn badge(&mut self, id: Id, corner: [f32; 2], text: &str, part: &str, m: &mut dyn Measure) -> Rect {
        let s = self.look(part, 0);
        let d = self.dpr;
        let pad = s.padding * d;
        let tw = fit(m, &self.theme.global.font, &s.title, text, d);
        let (w, h) = ((tw + pad * 2.0).max(s.size[0] * d), s.size[1] * d);
        let [cx, cy] = [corner[0] - pad, corner[1] + pad];
        let rect = [cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0];
        // 签小，点得到的范围往外多留一份 padding。
        self.hit(id, [rect[0] - pad, rect[1] - pad, rect[2] + pad, rect[3] + pad], part, Flags::default(), Cursor::Hand);
        self.surface(id.part("badge"), rect, part);
        // label 的字左边留 padding：框宽 = 字宽 + 两份时字居中；框比字宽出更多时再往里挪一半。
        let slack = (w - tw - pad * 2.0) / 2.0;
        self.label([rect[0] + slack, rect[1], rect[2], rect[3]], text, part);
        rect
    }
}
