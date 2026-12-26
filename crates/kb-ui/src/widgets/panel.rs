//! 贴在窗口左边、可以收起的浮动面板（聊天栏）：收起 / 展开时宽度走 kb-motion，内容按展开时的位置摆，
//! 跟着边缘一起滑出去，裁在此刻的面板里。收起与否由调用方持有，外观由调用方给部件名。

use kb_scene::draw::Rect;

use crate::{Id, geom, ui::Ui};

impl Ui<'_> {
    /// rect 是展开时占的矩形。body 收到展开时的矩形，已经按滑出的距离平移好。返回此刻实际占的矩形（收起时宽 0）。
    pub fn panel(&mut self, id: Id, rect: Rect, part: &str, folded: bool, body: impl FnOnce(&mut Ui<'_>, Rect)) -> Rect {
        let full = geom::width(rect);
        // 收起 / 展开按"露出几成"过渡，不按宽：拖宽时面板的宽就是手给的宽，不慢一拍。
        let w = full * self.st.floats.drive(id.part("w").0, if folded { 0.0 } else { 1.0 }, self.theme.transition("panel"), self.now);
        let shell = [rect[0], rect[1], rect[0] + w, rect[3]];
        if w <= 0.0 {
            return shell;
        }
        let s = self.look(part, 0);
        self.draw_box(id, shell, &s);
        let slid = [rect[0] - (full - w), rect[1], rect[2] - (full - w), rect[3]];
        self.clipped(shell, s.radius * self.dpr, |ui| body(ui, slid));
        shell
    }
}
