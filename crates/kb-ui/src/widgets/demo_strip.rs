//! 聊天里的演示条（design/ai-demo.md「步骤片」）：一轮里一块板一条。上一行星芒 + 板名（点它 = 重新打开这块板），
//! 下面一步一片，自动换行：做完的实底、正在讲的墨色、还没讲到的空心（只有号，没有标题，点不了）。点一片 = 飞到那一步的卡并重放出场。
//! 排版（`demo_layout`，排版单位，随消息缓存）和画（`Ui::draw_demo_strip`）分开，同小片（chips.rs）。样子在 `[ui.chat_demo]`、`[ui.chat_step*]`。

use kb_scene::draw::{Align, Rect};
use kb_theme::NodeStyle;

use crate::{Event, Flags, Icon, Id, measure::Measure, paint::font_of, ui::Ui};

/// 一步讲到哪了。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StepMark {
    Done,
    Now,
    Ahead,
}

#[derive(Clone, Copy, Debug)]
pub struct Step<'a> {
    pub title: &'a str,
    pub mark: StepMark,
}

/// 排好的一条（排版单位，原点是条的左上角）：每一片的矩形和片上写的字，条的总高。
#[derive(Clone, Debug, Default)]
pub struct StripLayout {
    pub pills: Vec<(Rect, String)>,
    pub h: f32,
}

/// 片上写什么：第几步，讲到了的后面跟标题。
fn pill_text(k: usize, s: &Step) -> String {
    if s.mark == StepMark::Ahead { format!("{}", k + 1) } else { format!("{}  {}", k + 1, s.title) }
}

/// 排一条：width 是可用宽（排版单位）。片从板名那一行下面起，左边让出竖条和内边距。
pub fn demo_layout(strip: &NodeStyle, step: &NodeStyle, theme: &kb_theme::Theme, width: f32, steps: &[Step], m: &mut dyn Measure) -> StripLayout {
    let (pad, gap, h) = (strip.padding, strip.band, step.size[1]);
    let left = pad + strip.lead.width;
    let font = font_of(&step.title, &theme.global.font);
    let (mut x, mut y) = (left, strip.size[1]);
    let mut pills = Vec::with_capacity(steps.len());
    for (k, s) in steps.iter().enumerate() {
        let text = pill_text(k, s);
        let w = (m.width(&text, font, step.title.size, step.title.weight, step.title.tracking).ceil() + 1.0 + 2.0 * step.padding).min(step.size[0]).max(h);
        if x > left && x + w > width - pad {
            x = left;
            y += h + gap;
        }
        pills.push(([x, y, x + w, y + h], text));
        x += w + gap;
    }
    let bottom = if steps.is_empty() { y } else { y + h };
    StripLayout { pills, h: bottom + pad }
}

impl Ui<'_> {
    /// 画一条：rect 是整条（物理像素）。点条上片以外的地方发 `Picked(list, i)`（重新打开这块板）；点第 k 片发 `Picked(list.child(i).part("step"), k)`。
    /// fade：选取模式里没选中的淡下去（只淡字）。
    #[allow(clippy::too_many_arguments)]
    pub fn draw_demo_strip(&mut self, list: Id, i: usize, rect: Rect, name: &str, lay: &StripLayout, steps: &[Step], fade: f32) {
        let d = self.dpr;
        let id = list.child(i);
        // 片先登记命中：它们压在条上，按下时该归片，不归整条。
        let pills: Vec<(Id, Rect, Flags, crate::ui::Response)> = lay
            .pills
            .iter()
            .zip(steps)
            .enumerate()
            .map(|(k, ((p, _), step))| {
                let pid = id.part("step").child(k);
                let pr = [rect[0] + p[0] * d, rect[1] + p[1] * d, rect[0] + p[2] * d, rect[1] + p[3] * d];
                let flags = Flags { selected: step.mark == StepMark::Now, disabled: step.mark == StepMark::Ahead };
                (pid, pr, flags, self.interact(pid, pr, !flags.disabled))
            })
            .collect();
        let (r, _, s) = self.pressable(id, rect, "chat_demo", Flags::default());
        let (pad, side, head_h) = (s.padding * d, self.size("icon")[0], s.size[1] * d);
        let x = rect[0] + pad + s.lead.width * d;
        let head = [x, rect[1], rect[2] - pad, rect[1] + head_h];
        self.draw_icon(Icon::Spark, [x, head[1], x + side, head[3]], s.lead.color.alpha(s.opacity * fade));
        let (title, dim) = self.theme.shown_title(name);
        self.draw_text([x + side + pad / 2.0, head[1], head[2], head[3]], 0.0, title, &s.title, s.opacity * dim * fade, Align::Start);
        if r.clicked {
            self.emit(Event::Picked(list, i));
        }
        for (k, ((pid, pr, flags, resp), (_, text))) in pills.into_iter().zip(&lay.pills).enumerate() {
            let st = self.style(pid, "chat_step", &resp, flags);
            let drawn = self.draw_box(pid, pr, &st);
            self.draw_text(drawn, st.padding * d, text, &st.title, st.opacity * fade, Align::Center);
            if resp.clicked {
                self.emit(Event::Picked(id.part("step"), k));
            }
        }
    }
}

/// 一条的排版缓存键要的内容（板名、每片的字和状态）。
pub fn hash_steps<H: std::hash::Hasher>(name: &str, steps: &[Step], h: &mut H) {
    use std::hash::Hash;
    name.hash(h);
    for s in steps {
        (s.title, s.mark).hash(h);
    }
}
