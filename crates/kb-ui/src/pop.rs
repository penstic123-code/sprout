//! 弹层的出现和消失，全程序只有这一份：打开时淡入、从略小放到原大；关掉时调用方什么都不用留，
//! 这里拿最后一帧画出来的图元接着淡出。残影不登记命中，指针直接落到下面。幕布只淡不缩。
//! 时长是 [motion.pop]，起步缩放是 [ui.pop] scale。

use kb_scene::draw::{Color, Point, Prim, Rect};

use crate::{Id, Layer, hits::EVERYWHERE, ui::Ui};

/// 一个弹层最后一次画出来的样子（关掉以后淡出用）。
#[derive(Default)]
pub(crate) struct Pop {
    veil: Option<(Rect, Color)>,
    /// 常规层和弹出层各一份（弹层里的控件可能自己换层）。
    parts: [Vec<Prim>; 2],
    center: Point,
    /// 幕布和纸本来画在哪个层。
    on_top: bool,
    seen: bool,
}

/// 把一段图元按进度 t 放进 out：t = 1 原样。
fn put(out: &mut Vec<Prim>, items: Vec<Prim>, t: f32, scale: f32, c: Point) {
    if items.is_empty() {
        return;
    }
    if t >= 1.0 {
        out.extend(items);
        return;
    }
    let s = scale + (1.0 - scale) * t;
    // 透明层的裁剪框比任何窗口都大，等于不裁。
    let far = f32::from(i16::MAX);
    out.push(Prim::Layer { clip: [-far, -far, far, far], alpha: t, transform: [s, 0.0, 0.0, s, c[0] * (1.0 - s), c[1] * (1.0 - s)] });
    out.extend(items);
    out.push(Prim::Unlayer);
}

fn veil_prim(veil: Option<(Rect, Color)>, t: f32) -> Option<Prim> {
    veil.map(|(rect, c)| Prim::Fill { rect, radius: 0.0, corner: 1.0, color: [c[0], c[1], c[2], c[3] * t] })
}

impl Ui<'_> {
    /// 摆一个弹层。开着的每一帧都调；不调就是关了。veil：(整窗矩形, 幕布部件名)；f 画纸和里面的控件，返回纸的矩形（缩放绕它的中心）。
    pub fn pop(&mut self, id: Id, veil: Option<(Rect, &str)>, f: impl FnOnce(&mut Self) -> Rect) -> Rect {
        let veil = veil.map(|(r, part)| (r, self.theme.ui_style(part, &[]).fill.0));
        let (spec, scale) = (self.theme.transition("pop"), self.theme.ui_style("pop", &[]).scale);
        // 界面的第一帧没有"打开"这回事（离屏截图只画一帧），直接是开好的样子。
        let from = if self.st.framed { 0.0 } else { 1.0 };
        let t = self.st.pop_motion.drive_from(id.0, from, 1.0, spec, self.now);
        let on_top = self.in_popup();
        let marks = [self.items.len(), self.overlay.len()];
        let panel = f(self);
        let center = [(panel[0] + panel[2]) / 2.0, (panel[1] + panel[3]) / 2.0];
        let parts = [self.items.split_off(marks[0]), self.overlay.split_off(marks[1])];
        let kept = parts.clone();
        let shade = veil_prim(veil, t);
        self.sink().extend(shade);
        let [base, top] = parts;
        put(&mut self.items, base, t, scale, center);
        put(&mut self.overlay, top, t, scale, center);
        self.st.pops.insert(id, Pop { veil, parts: kept, center, on_top, seen: true });
        panel
    }

    /// 摆一个弹出层（菜单、模态、选择器）：在 POPUP 层里占满整个平面，下面各层这一帧都拿不到指针，点它外面不会同时点到底下的东西。
    /// 层和占位只在这里定，调用方不用各自记得包。其余同 `pop`。
    pub fn popup(&mut self, id: Id, veil: Option<(Rect, &str)>, f: impl FnOnce(&mut Self) -> Rect) -> Rect {
        self.layer(Layer::POPUP, |ui| {
            ui.pop(id, veil, |ui| {
                ui.claim(EVERYWHERE);
                f(ui)
            })
        })
    }

    /// 一帧结束：这一帧没人摆的弹层接着淡出，淡完忘掉。返回还有没有在走。
    pub(crate) fn fade_pops(&mut self) -> bool {
        let (spec, scale) = (self.theme.transition("pop"), self.theme.ui_style("pop", &[]).scale);
        let mut pops = std::mem::take(&mut self.st.pops);
        pops.retain(|id, p| {
            if std::mem::take(&mut p.seen) {
                return true;
            }
            let t = self.st.pop_motion.drive(id.0, 0.0, spec, self.now);
            if t <= 0.0 {
                return false;
            }
            if let Some(v) = veil_prim(p.veil, t) {
                if p.on_top { &mut self.overlay } else { &mut self.items }.push(v);
            }
            put(&mut self.items, p.parts[0].clone(), t, scale, p.center);
            put(&mut self.overlay, p.parts[1].clone(), t, scale, p.center);
            true
        });
        self.st.pops = pops;
        self.st.framed = true;
        self.st.pop_motion.sweep()
    }
}
