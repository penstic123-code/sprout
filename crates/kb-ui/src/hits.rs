//! 命中表：一帧里各层登记自己盖住的矩形（画出来的面、摆的控件经 `Ui::hold` 自动登记，没有面的整块用 `Ui::claim`）；指针落在哪里，就归登记了那一点的最上面一层（`top`），只有那一层的控件响应指针。
//! 调用方（kb-app）也按它分：`top` 是最底层的地方才归白板。这样"鼠标在哪个控件上"只有这一份，不再每层各记一份名单。
//! 判断用上一帧登记的表：立即模式里后摆的层这一帧还没登记，用上一帧的才不分摆放先后；
//! 弹出层关掉的那一帧，上一帧的表里它还在，这一下照样被它挡住，不点穿到下面（#21）。

use kb_scene::draw::{Point, Rect};

use crate::geom;

/// 一层：数大的在上。`BASE` 在最底下，没人登记的地方都归它（kb-app 里是白板）；`POPUP` 在最上面（菜单、链接预览）。
/// 中间各层的序号由调用方定（kb-app layers.rs）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Layer(pub u8);

impl Layer {
    pub const BASE: Layer = Layer(0);
    pub const POPUP: Layer = Layer(u8::MAX);
}

/// 整个平面：开着的菜单登记它，点哪里都先归菜单（点外面只是收起，不点到别处）。
pub(crate) const EVERYWHERE: Rect = [f32::NEG_INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::INFINITY];

#[derive(Default)]
pub(crate) struct Hits {
    /// 上一帧登记完的表：这一帧按它判断。
    last: Vec<(Layer, Rect)>,
    /// 这一帧正在登记的。
    now: Vec<(Layer, Rect)>,
}

impl Hits {
    /// p 归哪一层。
    pub fn top(&self, p: Point) -> Layer {
        self.last.iter().filter(|(_, r)| geom::contains(*r, p)).map(|(l, _)| *l).max().unwrap_or(Layer::BASE)
    }

    pub fn claim(&mut self, layer: Layer, rect: Rect) {
        self.now.push((layer, rect));
    }

    /// rect 有没有被比 layer 高的常驻层压着。弹出层不算：它是临时的，排版不躲它。
    pub fn covered(&self, layer: Layer, rect: Rect) -> bool {
        self.last.iter().any(|(l, r)| *l > layer && *l < Layer::POPUP && geom::overlaps(*r, rect, 0.0))
    }

    /// 一帧收尾：这一帧登记的成为下一帧判断用的表。
    pub fn flip(&mut self) {
        std::mem::swap(&mut self.last, &mut self.now);
        self.now.clear();
    }
}
