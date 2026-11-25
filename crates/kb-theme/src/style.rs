//! 节点样式的字段表。加一个外观字段只改这里（design/visual.md 5.6）：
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

style!(StrokeStyle / StrokePatch {
    color: Rgba,
    width: f32,
    /// 虚线 [实, 空]，尺寸单位；空数组是实线。
    dash: Dash,
    /// 线色淡掉多少：0 原样，1 看不见。合并样式时乘进 color 的透明度（Theme::resolve），
    /// 所以不论下层的线色是 "@line" 还是墨色，草稿框都能按同一个比例变轻、色相不变。
    fade: f32,
    /// 线画在哪几边：整圈，或只有底边（输入框）。只有 kb-ui 的 draw_box 读它，纸卡的边另有画法。
    sides: Sides,
});

style!(ShadowStyle / ShadowPatch { blur: f32, dy: f32, color: Rgba });

// 胶带：半透明的一截（两端撕口），横跨上边中间，略斜；颜色透明就是没有。纸卡不贴，只有界面上的框用（kb-scene tape.rs）。
style!(TapeStyle / TapePatch {
    size: [f32; 2],
    color: Rgba,
    /// 和纸胶带的斜纹颜色（写 "@line" 取色板的线色）；透明 = 素胶带。
    stripe: Rgba,
});

// 一个小记号：选中时纸卡四角外的裁切线（size = [每笔长, 线宽]，gap = 离纸角多远），
// 底部元信息行前的类别色点（size = [直径, 直径]，gap = 点到字的距离）。尺寸单位；size 任一为 0 就是没有。
style!(MarkStyle / MarkPatch { size: [f32; 2], gap: f32, color: Rgba });

style!(TextStyle / TextPatch {
    size: f32,
    weight: f32,
    color: Rgba,
    opacity: f32,
    line_height: f32,
    /// 最多几行（插值时是小数，画的时候取整）。
    max_lines: f32,
    /// 字体（CSS 写法的字体列表），一般写 "$font_body" 之类的 token。
    font: Font,
});

style!(
    /// 地名：主题和区域的名字，像地图上的地名（design/visual.md「按层级显示和地图文字」）。
    /// 字号、字距是屏幕像素，不随缩放变；颜色可以写 "@line" 之类，取所在区域的色板。
    LabelStyle / LabelPatch {
        size: f32,
        weight: f32,
        color: Rgba,
        opacity: f32,
        /// 字距：相邻两个字之间多空出的屏幕像素。
        tracking: f32,
        font: Font,
    }
);

style!(
    /// 一个节点在某一级（点 / 标签 / 卡片）的样子。三级是同一个圆角矩形的三组参数（design/visual.md 5.3）。
    NodeStyle / NodePatch {
        /// 色板名，写在区域或实例的覆盖里；"@bg" 之类按它取色。
        tint: Name,
        /// 皮肤名（design/visual.md 5.2a），区域或实例可以换。
        skin: Name,
        /// 1 = 尺寸固定在屏幕上（点、标签），0 = 跟着白板缩放（卡片）。可以取中间值，所以也能插值。
        fixed: f32,
        size: [f32; 2],
        radius: f32,
        padding: f32,
        /// 皮肤特征尺寸：色带高、标签页高、丝带长、存根宽……每种装饰自己解释；0 就是没有。
        band: f32,
        fill: Rgba,
        /// 第二填充色：色带、背卡、照片窗、内圈。
        fill2: Rgba,
        /// 点缀色：丝带、大引号、页眉线、勾选。
        accent: Rgba,
        /// 同一个颜色的铺法。
        fill_mode: FillMode,
        /// 纸纹：底色上再铺一层极淡的纸纤维和明暗不匀（这个颜色 × 纹理浓度）；透明 = 平涂。
        grain: Rgba,
        /// 纸纹放大的上限：一个纹理像素最大占多少屏幕像素。纸纹跟着纸缩放到这个值就不再放大（近看仍是纤维粒度，不糊成灰斑）；1 = 一个纹理像素一个设备像素。
        grain_max: f32,
        stroke: StrokeStyle,
        /// 左边一条竖线（贴着框的左沿，全高）：选中的列表项、菜单项，工具行的串线。宽为 0 就是没有。
        lead: StrokeStyle,
        /// 纸边：一圈极细的墨色（透明度很低），读作纸的边缘，不是描边；和选中线、草稿虚线（stroke）分开。宽为 0 就是没有。
        edge: StrokeStyle,
        /// 两层贴面影：shadow 是紧贴下边的接触影，shadow2 是很淡、很近的环境影（透明 = 只有一层）。
        shadow: ShadowStyle,
        shadow2: ShadowStyle,
        title: TextStyle,
        body: TextStyle,
        /// 卡片底部的类型标签。
        tag: TextStyle,
        /// 元信息行前的类别色点（颜色写 "@line"，取色板的颜料墨色）。
        tag_dot: MarkStyle,
        /// 清单里做完的那项划掉的一笔（几何线）。
        strike: StrokeStyle,
        tape: TapeStyle,
        /// 界面部件的线描图标（kb-ui），名字查 [doodle.*]；空 = 没有。纸卡不画图标。
        doodle: Sym,
        doodle_size: f32,
        /// 整张卡最多歪几度：画的时候按卡片 id 散在 ±tilt 之间。
        tilt: f32,
        /// 选中的四角裁切线（平时长为 0）。
        mark: MarkStyle,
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

/// 填充方式：同一个颜色，不同的铺法，几何不变。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillMode {
    #[default]
    Solid,
    /// 水彩晕染：中间淡、边缘深。
    Wash,
    /// 斜线排线。
    Hatch,
    /// 网点。
    Dots,
    /// 颗粒。
    Grain,
    /// 不填。
    None,
}

impl Field for FillMode {
    type Patch = FillMode;
    fn apply(&mut self, p: &FillMode, _: &Cx) {
        *self = *p;
    }
}

/// 线画在哪几边。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sides {
    #[default]
    All,
    Bottom,
}

impl Field for Sides {
    type Patch = Sides;
    fn apply(&mut self, p: &Sides, _: &Cx) {
        *self = *p;
    }
}

impl Blend for Sides {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        halfway(*self, *to, f)
    }
}

/// 不能插值的字段（铺法、字体）在过渡走到一半时换成目标值。f(0, 1) 就是过渡走到的比例。
fn halfway<T: Copy>(from: T, to: T, f: &mut dyn FnMut(f32, f32) -> f32) -> T {
    if f(0.0, 1.0) >= 0.5 { to } else { from }
}

impl Blend for FillMode {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        halfway(*self, *to, f)
    }
}

/// 虚线 [实, 空]；全 0 是实线。主题里写数组，空数组 = 实线。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dash(pub [f32; 2]);

impl Dash {
    pub fn is_solid(&self) -> bool {
        self.0[0] + self.0[1] <= 0.0
    }
}

impl Field for Dash {
    type Patch = Vec<f32>;
    fn apply(&mut self, p: &Vec<f32>, _: &Cx) {
        self.0 = match p.as_slice() {
            [] => [0.0, 0.0],
            [a] => [*a, *a],
            [a, b, ..] => [*a, *b],
        };
    }
}

impl Blend for Dash {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        Dash(self.0.blend(&to.0, f))
    }
}

/// 字体、小图标名这类文字：样式要能复制、插值，所以驻留成 'static 字符串。主题里出现的只有几十种，驻留表不会长。
fn intern(name: &str) -> &'static str {
    use std::{collections::HashSet, sync::Mutex};
    static TABLE: Mutex<Option<HashSet<&'static str>>> = Mutex::new(None);
    let mut table = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let set = table.get_or_insert_with(HashSet::new);
    match set.get(name) {
        Some(s) => s,
        None => {
            let s: &'static str = Box::leak(name.to_owned().into_boxed_str());
            set.insert(s);
            s
        }
    }
}

/// 字体（CSS 写法的字体列表）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Font(pub &'static str);

impl Font {
    pub fn intern(name: &str) -> Self {
        Font(intern(name))
    }
}

/// 一个名字（线描图标）；和字体一样不能插值，过渡走到一半时换。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sym(pub &'static str);

/// 主题里直接写名字的地方：读的时候就驻留，画的时候不再查表。
impl<'de> Deserialize<'de> for Sym {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(|s| Sym(intern(&s)))
    }
}

/// 主题里写一整段字样式的地方（[frame] 的 label、count）：读的时候就算成 TextStyle，字段要写全。
pub fn text_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<TextStyle, D::Error> {
    let patch = TextPatch::deserialize(d)?;
    let mut t = TextStyle::default();
    t.apply(&patch, &Cx { palette: None });
    Ok(t)
}

/// 覆盖层里的名字在读的时候就驻留好（见 Deserialize），盖样式时不再查表。
impl Field for Sym {
    type Patch = Sym;
    fn apply(&mut self, p: &Sym, _: &Cx) {
        *self = *p;
    }
}

impl Blend for Sym {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        halfway(*self, *to, f)
    }
}

impl<'de> Deserialize<'de> for Font {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(|s| Font::intern(&s))
    }
}

impl Field for Font {
    type Patch = Font;
    fn apply(&mut self, p: &Font, _: &Cx) {
        *self = *p;
    }
}

impl Blend for Font {
    fn blend(&self, to: &Self, f: &mut dyn FnMut(f32, f32) -> f32) -> Self {
        halfway(*self, *to, f)
    }
}
