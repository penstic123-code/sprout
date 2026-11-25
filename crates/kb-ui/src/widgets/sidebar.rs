//! 侧栏：贴在窗口一边的整条面板（聊天栏）。收起 / 展开时宽度走 kb-motion；内容按展开时的位置摆，
//! 跟着边缘一起滑出去，裁在此刻的侧栏里。收起与否由调用方持有。外观取部件 chat（靠里的那道竖线也是它的 stroke）。

use kb_scene::draw::Rect;

use crate::{Id, geom, ui::Ui};

impl Ui<'_> {
    /// rect 是展开时占的矩形（左边贴窗口）。body 收到展开时的矩形，已经按滑出的距离平移好。返回此刻实际占的矩形。
    pub fn sidebar(&mut self, id: Id, rect: Rect, folded: bool, body: impl FnOnce(&mut Ui<'_>, Rect)) -> Rect {
        let full = geom::width(rect);
        let w = self.glide(id.part("w"), if folded { 0.0 } else { full });
        let shell = [rect[0], rect[1], rect[0] + w, rect[3]];
        if w <= 0.0 {
            return shell;
        }
        // 贴着白板的那道竖线是部件 chat 自己的边（主题 stroke 的 sides = "right"），不另画。
        self.surface(id, shell, "chat");
        let slid = [rect[0] - (full - w), rect[1], rect[2] - (full - w), rect[3]];
        self.clipped(shell, 0.0, |ui| body(ui, slid));
        shell
    }
}
