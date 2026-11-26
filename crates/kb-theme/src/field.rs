//! 样式字段的两个通用操作，所有样式结构都靠它们，字段只在 style.rs 里列一次：
//! - Field::apply：把一层覆盖（每个字段都可以不填）盖到样式上，后者盖前者（plan.md 5.2）。
//! - Blend::blend：逐个数字字段组合两份样式。kb-motion 用它做插值，插值公式只在 kb-motion 里。

use crate::{ColorRef, Palette, Rgba, Slot};

/// 盖覆盖层时的上下文：节点最终用哪个色板（"@bg" 之类靠它解析）。
pub struct Cx<'a> {
    pub palette: Option<&'a Palette>,
}

pub trait Field {
    type Patch;
    fn apply(&mut self, patch: &Self::Patch, cx: &Cx);
}

pub trait Blend: Sized {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self;
}

impl Field for f32 {
    type Patch = f32;
    fn apply(&mut self, p: &f32, _: &Cx) {
        *self = *p;
    }
}

impl Blend for f32 {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        f(*self, *to)
    }
}

impl Field for [f32; 2] {
    type Patch = [f32; 2];
    fn apply(&mut self, p: &[f32; 2], _: &Cx) {
        *self = *p;
    }
}

impl Blend for [f32; 2] {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        [f(self[0], to[0]), f(self[1], to[1])]
    }
}

/// 矩形 [x0, y0, x1, y1]：编辑页的纸从卡片的位置长成整页（kb-app page_view.rs）。
impl Blend for [f32; 4] {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        [f(self[0], to[0]), f(self[1], to[1]), f(self[2], to[2]), f(self[3], to[3])]
    }
}

impl Field for Rgba {
    type Patch = ColorRef;
    fn apply(&mut self, p: &ColorRef, cx: &Cx) {
        match (p, cx.palette) {
            (ColorRef::Rgba(c), _) => *self = *c,
            (ColorRef::Slot(s), Some(pal)) => {
                *self = match s {
                    Slot::Bg => pal.bg,
                    Slot::Line => pal.line,
                    Slot::Mid => pal.mid,
                }
            }
            // 没有色板时 "@bg" 不生效，保持下层的颜色。
            (ColorRef::Slot(_), None) => {}
        }
    }
}

impl Blend for Rgba {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        let (a, b) = (self.0, to.0);
        Rgba([f(a[0], b[0]), f(a[1], b[1]), f(a[2], b[2]), f(a[3], b[3])])
    }
}
