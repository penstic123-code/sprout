//! 节点样式的字段表。加一个外观字段只改这里（plan.md 5.6）：
//! 宏同时生成"最终样式"（每个字段都有值，可以插值）和"覆盖层"（每个字段都可以不填）。

use serde::Deserialize;

use crate::{Blend, Cx, Field, Rgba};

macro_rules! style {
    ($(#[$m:meta])* $name:ident / $patch:ident { $($(#[$fm:meta])* $f:ident : $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq)]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }

        #[derive(Clone, Debug, Default, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $patch { $(pub $f: Option<<$t as Field>::Patch>),* }

        impl Field for $name {
            type Patch = $patch;
            fn apply(&mut self, p: &$patch, cx: &Cx) {
                $(if let Some(v) = &p.$f { self.$f.apply(v, cx); })*
            }
        }

        impl Blend for $name {
            fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
                Self { $($f: self.$f.blend(&to.$f, f)),* }
            }
        }
    };
}

style!(StrokeStyle / StrokePatch { color: Rgba, width: f32 });

style!(ShadowStyle / ShadowPatch { blur: f32, dy: f32, color: Rgba });

// 便签顶部的胶带：一条半透明的小矩形，横跨上边中间。颜色透明就是没有。
style!(TapeStyle / TapePatch { size: [f32; 2], color: Rgba });

style!(TextStyle / TextPatch {
    size: f32,
    weight: f32,
    color: Rgba,
    opacity: f32,
    line_height: f32,
    /// 最多几行（插值时是小数，画的时候取整）。
    max_lines: f32,
});

style!(
    /// 一个节点在某一级（点 / 标签 / 卡片）的样子。三级是同一个圆角矩形的三组参数（plan.md 5.3）。
    NodeStyle / NodePatch {
        /// 色板名，写在区域或实例的覆盖里；"@bg" 之类按它取色。
        tint: Name,
        /// 皮肤名（plan.md 5.2a），区域或实例可以换。
        skin: Name,
        /// 1 = 尺寸固定在屏幕上（点、标签），0 = 跟着白板缩放（卡片）。可以取中间值，所以也能插值。
        fixed: f32,
        size: [f32; 2],
        radius: f32,
        padding: f32,
        fill: Rgba,
        stroke: StrokeStyle,
        shadow: ShadowStyle,
        title: TextStyle,
        body: TextStyle,
        /// 卡片底部的类型标签。
        tag: TextStyle,
        tape: TapeStyle,
        /// 状态字段：上浮（屏幕像素）、缩放、整体透明度。
        lift: f32,
        scale: f32,
        opacity: f32,
    }
);

/// 只出现在覆盖层里的"选哪一个"（色板、皮肤）：合并前由 Theme::resolve 先读出来，
/// 最终样式里不留值，插值时也没有东西可变。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Name;

impl Field for Name {
    type Patch = String;
    fn apply(&mut self, _: &String, _: &Cx) {}
}

impl Blend for Name {
    fn blend(&self, _: &Self, _: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        Name
    }
}
