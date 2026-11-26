//! 子白板进出的交叉淡化（ui-redesign.md「白板编辑规矩」子白板）：相机换了一层（camera.rs `Switch`）那一刻，
//! 换层前最后一帧的白板（stage.rs 每帧收回来的那份图元，不另画）留在下面，进去时放大、退回时缩小着淡出；新的白板盖在上面淡入，
//! 进去时从缩小 push 倍长到原大、退回时从放大 push 倍落回原大。两块各套一层 `Prim::Layer`，只在这 [motion] subboard_fade 的几百毫秒里出现。
//! 旧白板的图元整份挪进来、新白板的接在后面，交出去画完再收回来截掉新的那段：过渡途中不复制图元、不每帧分配。

use kb_motion::Motion;
use kb_scene::draw::{Point, Prim};
use kb_theme::Theme;

use crate::camera::Switch;

pub struct CrossFade {
    /// [旧那层的 Layer, 旧白板的图元……, Unlayer]；画的时候新白板接在后面。
    items: Vec<Prim>,
    /// 旧那段多长（收回来时截到这里）。
    old: usize,
    /// 绕哪一点缩放（露出来的白板中心，屏幕像素）。
    center: Point,
    /// [新的透明度, 新的缩放, 旧的透明度, 旧的缩放]：从起点走到 [1, 1, 0, push 或 1/push]。
    from: [f32; 4],
    to: [f32; 4],
    motion: Motion<[f32; 4]>,
}

/// 两层都不裁（白板本来就铺满它露出来的那块）。
const CLIP: [f32; 4] = [-1e5, -1e5, 1e5, 1e5];

/// 绕 c 缩放 k 倍的仿射（kurbo 六个系数）。
fn scale_about(c: Point, k: f32) -> [f32; 6] {
    [k, 0.0, 0.0, k, c[0] * (1.0 - k), c[1] * (1.0 - k)]
}

impl CrossFade {
    /// last：换层前最后一帧的白板图元（整份收下）。
    pub fn new(mut last: Vec<Prim>, dir: Switch, center: Point, push: f32) -> Self {
        let (start, end) = match dir {
            Switch::In => (1.0 / push, push),
            Switch::Out => (push, 1.0 / push),
        };
        // 头一项是旧那层的 Layer，每帧按这一刻的透明度、缩放重写。
        last.insert(0, Prim::Layer { clip: CLIP, alpha: 1.0, transform: scale_about(center, 1.0) });
        last.push(Prim::Unlayer);
        let old = last.len();
        CrossFade { items: last, old, center, from: [0.0, start, 1.0, 1.0], to: [1.0, 1.0, 0.0, end], motion: Motion::default() }
    }

    /// 这一帧：旧的在下、新白板（board，整份挪进来）在上，各套一层。返回要画的整份；画完交回 `restore`。
    pub fn wrap(&mut self, board: &mut Vec<Prim>, now: f64, reduced: bool, theme: &Theme) -> Vec<Prim> {
        self.motion.reduced = reduced;
        let [a_new, k_new, a_old, k_old] = self.motion.drive_from(0, self.from, self.to, theme.transition("subboard_fade"), now);
        let clip = CLIP;
        let mut out = std::mem::take(&mut self.items);
        out[0] = Prim::Layer { clip, alpha: a_old, transform: scale_about(self.center, k_old) };
        out.push(Prim::Layer { clip, alpha: a_new, transform: scale_about(self.center, k_new) });
        out.append(board);
        out.push(Prim::Unlayer);
        out
    }

    /// 画完收回：截掉新白板那段，留着旧的下一帧再用。返回还在不在淡（淡完调用方丢掉它）。
    pub fn restore(&mut self, mut items: Vec<Prim>) -> bool {
        items.truncate(self.old);
        self.items = items;
        self.motion.sweep()
    }
}
