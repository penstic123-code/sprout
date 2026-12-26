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

style!(ShadowStyle / ShadowPatch {
    blur: f32,
    dy: f32,
    /// 影子矩形先往外扩多少（尺寸单位，负数收进去）再模糊：环境影收进去，读作纸贴着桌面而不是浮着。
    spread: f32,
    color: Rgba,
});

style!(
    /// 棱（restyle-v3.md 1.2）：面里面顶上一道亮、底下一道暗，各 width 宽。凸起的面都有，读作有厚度的纸。
    BevelStyle / BevelPatch { top: Rgba, bottom: Rgba, width: f32 }
);

style!(
    /// 凹槽：槽里上沿一道内影（shadow），底沿一道 width 宽的亮线（bottom）。分段槽、拨钮槽。
    /// 浅槽（区域、坐标面，restyle-v3.md 1.12）多两样：第二层内影 shadow2（一层散开、一层贴着上沿），
    /// 槽**外**底下一线亮 lip（bottom 是槽里的底线，两者各管各的）。
    WellStyle / WellPatch { shadow: ShadowStyle, shadow2: ShadowStyle, bottom: Rgba, lip: Rgba, width: f32 }
);

style!(
    /// 一档成对的高度（主题 [elev.<名>]）：一个面的棱、两层落影、凹槽四项一起换。
    /// 样式里写 `elev = "card"` 就整组盖上（Theme::resolve），屏里不单独引 `$sh_e*`（check-look V12）。
    Elev / ElevPatch { bevel: BevelStyle, shadow: ShadowStyle, shadow2: ShadowStyle, well: WellStyle }
);

style!(
    /// 卡标题的装饰（ui-redesign.md「白板编辑规矩」标题装饰；主题 [heading.<名>] 四种各写一份）：荧光笔 mark（每行字的行框里
    /// 从 band[0] 到 band[1] 一条色带、左右各伸出 pad，透明 = 没有）、下划线 line（宽，在行框的 band[0] 处，0 = 没有）、
    /// 页签 tab（[宽, 露出的高]，卡顶探出一枚，离卡左边 tab_x；任一为 0 = 没有）。下划线和页签取 color。
    /// 尺寸单位同卡（跟着白板缩放）。画在 kb-scene slots.rs（荧光笔、下划线）和 node.rs（页签）。
    HeadingStyle / HeadingPatch { mark: Rgba, band: [f32; 2], pad: f32, line: f32, tab: [f32; 2], tab_x: f32, color: Rgba }
);

style!(
    /// 面的材质纹样（框皮肤 [frame.look.*] 和卡面 [face.*] 共用这一份；kb-scene surface.rs 一个函数画）：白板、黑板、软木、方格纸、横线纸、点阵、卡片纸。
    /// 全是"写了就画、0 / 透明就没有"。长度（grid、lines、dots、top、head、margin、tray、rim）的单位由宿主定，这样一个规矩管两处：
    /// 框是样式单位（跟着白板缩放）；卡是这张卡一行正文的行高（[node.card] body 的字号 × 行高，字号档一换线跟着走），从内容区左上角（内边距）量起。
    /// 方格 grid、点阵 dots、横线 lines 用 ink（横线从 top 那一行往下画，方格和点阵的相位也对着 top：卡上 top 写到正文第一行的底，线就压在每行字下面）；一条横的抬头线 head 和一条竖的页边线 margin（离左边）用 accent。
    /// 线宽 width 是屏幕逻辑像素（远近一样细）；格子、横线、点在屏上的间距小于 legible 像素就淡掉（远看一片灰只是噪点），到两倍全显。
    /// 颗粒 grain（0–1，软木、牛皮纸、黑板的粉笔灰）铺 grain_ink（缓存的平铺图）；底边一条托盘 tray 铺 tray_fill、上沿一线 tray_lip（白板的笔槽）；
    /// 一圈边 rim 铺 rim_fill（黑板、软木的木框）。chalk 是这块面上"墨"的颜色：深色面上没挑颜色的笔迹、连线和自由文字用它（透明 = 照常用墨色）。
    SurfaceStyle / SurfacePatch {
        grid: f32,
        lines: f32,
        dots: f32,
        top: f32,
        head: f32,
        margin: f32,
        ink: Rgba,
        accent: Rgba,
        width: f32,
        legible: f32,
        grain: f32,
        grain_ink: Rgba,
        tray: f32,
        tray_fill: Rgba,
        tray_lip: Rgba,
        rim: f32,
        rim_fill: Rgba,
        chalk: Rgba,
    }
);

impl SurfaceStyle {
    /// 什么都没写（平纸）：画的时候第一句就回，一张普通的卡一个图元也不多。
    pub fn is_plain(&self) -> bool {
        let none = |v: f32| v <= 0.0;
        none(self.grid) && none(self.lines) && none(self.dots) && none(self.head) && none(self.margin) && none(self.tray) && none(self.rim) && (none(self.grain) || self.grain_ink.0[3] <= 0.0)
    }

    /// 深色面上的墨（粉笔白）；没写是 None。
    pub fn chalk(&self) -> Option<Rgba> {
        (self.chalk.0[3] > 0.0).then_some(self.chalk)
    }
}

style!(
    /// 卡的页脚一行（样张 j：出处 · 链接图标 + 数 …… "⋯"）：钉在纸底、高 row 的一行，左右离纸边 inset（比正文的内边距靠外），
    /// 图标边长 icon、墨线宽 line，相邻两样之间空 gap。尺寸单位同卡（跟着白板缩放）；字和图标的颜色取 tag。画在 kb-scene slots.rs。
    FootStyle / FootPatch { inset: f32, row: f32, icon: f32, line: f32, gap: f32 }
);

// 一个小记号：控件选中时的短横（kb-ui 的色片、图标钮；size = [每笔长, 线宽]，gap = 离边多远）。尺寸单位；size 任一为 0 就是没有。
style!(MarkStyle / MarkPatch { size: [f32; 2], gap: f32, color: Rgba });

style!(
    /// 选中光晕（ui-redesign.md「白板编辑规矩」选中）：纸四周向外 spread 的一圈柔光、模糊 blur，没有线。圆角 = 纸的圆角 + spread。
    /// blur、spread、lock 是屏幕逻辑像素（乘 dpr，不随缩放变）。锁住的卡换 faint 色，右上角外一枚 lock 大、笔画 lock_width 宽的小锁（doodle `lock`）。
    /// 平时全是 0 / 透明，[state.selected] 写上；状态过渡时跟着淡入。画在 kb-scene marks.rs `glow`。
    /// 没有纸（底色透明，自由文字）的选中：用 faint 色，贴着排好的字的外框、外扩 bare_pad、模糊 bare_blur（屏幕逻辑像素），不是整个框。
    GlowStyle / GlowPatch { blur: f32, spread: f32, color: Rgba, faint: Rgba, lock: f32, lock_width: f32, bare_pad: f32, bare_blur: f32 }
);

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
    /// 字形外再用同色描一圈（尺寸单位）：手写标题读作用笔写的、不是细的电脑字。不改排版宽度。
    stroke: f32,
    /// 字距（em）。没写时由 [type] 按字号取档（Theme::resolve，type_rule.rs）；写了就是手写的例外（书页 0、周历事件块 $tr_tight）。
    tracking: f32,
});

impl TextStyle {
    /// 一行字的高（尺寸单位 k 个像素）：字号 × 行高。排版、量高度、留白都用它。
    pub fn line(&self, k: f32) -> f32 {
        self.size * self.line_height * k
    }
}

style!(
    /// 地名：主题和区域的名字，像地图上的地名（design/visual.md「按层级显示和地图文字」）。
    /// 字号、字距是屏幕像素，不随缩放变；颜色可以写 "@line" 之类，取所在区域的色板。
    LabelStyle / LabelPatch {
        size: f32,
        weight: f32,
        color: Rgba,
        opacity: f32,
        font: Font,
    }
);

style!(
    /// 一个节点在某一级（点 / 标签 / 卡片）的样子。三级是同一个圆角矩形的三组参数（design/visual.md 5.3）。
    NodeStyle / NodePatch {
        /// 色板名，写在区域或实例的覆盖里；"@soft" 之类按它取色。
        tint: Name,
        /// 皮肤名（design/visual.md 5.2a），区域或实例可以换。
        skin: Name,
        /// 卡面、标题装饰（主题 [face.<名>] [heading.<名>]，ui-redesign.md「白板编辑规矩」）：同 elev，
        /// 只在覆盖层里"选哪一份"，Theme::resolve 在这一层先盖上那一份。浮条（B4b）只写这两个名字，不写颜色、线宽。
        face: Name,
        /// 旧库里存过的边框名（保留反序列化兼容，不再渲染：卡不描边）。
        border: Name,
        heading: Name,
        /// 字号三档（主题 [text.<名>]）：同 face，只在覆盖层里"选哪一份"；没写 = 中档。
        text: Name,
        /// 地图档封面上的旧线图键（保留反序列化兼容旧库，不再渲染）。
        glyph: Name,
        /// 白板封面模式：不写 = 板内首图，"text" = 仅文字大标题，其余 = 知识库内图片路径（如 "files/xxx.png"）。
        cover: Name,
        /// 框的皮肤名（主题 [frame.look.<名>]）：只在枢纽卡的实例覆盖里有用，由 Theme::frame_for 读（design/canvas-objects.md）。
        frame: Name,
        /// 1 = 尺寸固定在屏幕上（点、标签），0 = 跟着白板缩放（卡片）。可以取中间值，所以也能插值。
        fixed: f32,
        size: [f32; 2],
        radius: f32,
        /// 角形（restyle-v3.md 2.10）：超椭圆的 k，1 = 圆弧，2 ≈ 苹果式连续曲率角。没写的取 [global] corner（Theme::resolve）；
        /// 胶囊和圆（圆角到了短边一半）画的时候总是圆弧（kb-scene sheet::corner）。
        corner: f32,
        padding: f32,
        /// 行卡（view_card）的内部间距（样式单位）：细条离左边和字离细条、两行之间、细条离上下边。0 = 贴着。
        inset: f32,
        gap: f32,
        lead_pad: f32,
        /// 皮肤特征尺寸：色带高、标签页高、丝带长、存根宽……每种装饰自己解释；0 就是没有。
        band: f32,
        fill: Rgba,
        /// 第二填充色：色带、背卡、照片窗、内圈。
        fill2: Rgba,
        /// 点缀色：丝带、大引号、页眉线、勾选。
        accent: Rgba,
        /// 同一个颜色的铺法。
        fill_mode: FillMode,
        stroke: StrokeStyle,
        /// 左边一条竖线（贴着框的左沿，全高）：选中的列表项、菜单项，工具行的串线。宽为 0 就是没有。
        lead: StrokeStyle,
        /// 纸边：一圈极细的墨色（透明度很低），读作纸的边缘，不是描边；和选中线、草稿虚线（stroke）分开。宽为 0 就是没有。
        edge: StrokeStyle,
        /// 两层贴面影：shadow 是紧贴下边的接触影，shadow2 是很淡、往下偏的环境影（透明 = 只有一层）。
        shadow: ShadowStyle,
        shadow2: ShadowStyle,
        /// 棱、凹槽：和 shadow / shadow2 一起就是一个面的全部（restyle-v3.md 1.2）。
        bevel: BevelStyle,
        well: WellStyle,
        /// 选哪一档成对的高度（[elev.<名>]）：像 tint / skin 一样只在覆盖层里，Theme::resolve 先把那一档的
        /// bevel、shadow、shadow2、well 盖上，再盖这一层自己写的字段。
        elev: Name,
        /// 键盘焦点圈：离边 ring_gap 的一圈线（宽为 0 就没有）。
        ring: StrokeStyle,
        ring_gap: f32,
        title: TextStyle,
        body: TextStyle,
        /// 页脚那一行的字（出处、数、照片的名字和日期）。
        tag: TextStyle,
        /// 页脚那一行怎么排（皮肤的 foot 写排哪几样）。
        foot: FootStyle,
        /// 第二档的字（字号 t_lead）：待办的进度分母、引文的译句；清单方框的边长也取它的字号。
        minor: TextStyle,
        /// 细分隔线（几何线）：清单行间（visual-language.md「纸卡片」）。
        sep: StrokeStyle,
        /// 清单里做完的那项划掉的一笔（几何线）。
        strike: StrokeStyle,
        /// 粗墨横线（几何线）：标题下、页脚上那一道，版面的骨架（visual-language.md「纸卡片」）。
        rule: StrokeStyle,
        /// 控件选中时的短横（kb-ui 用；白板的卡不画它，选中看 glow）。
        mark: MarkStyle,
        /// 选中光晕（平时透明）。
        glow: GlowStyle,
        /// 标题装饰（[heading.<名>] 写它）。
        hl: HeadingStyle,
        /// 标题装饰单独挑的色板（荧光笔 / 下划线 / 页签改色，不改卡片底色）。
        hl_tint: Name,
        /// 纸面纹样：方格纸、横线纸、点阵、卡片纸这类卡面（[face.*] 写它；kb-scene sheet.rs 画在纸面上、字下面）。
        surface: SurfaceStyle,
        /// 窄卡：卡宽（样式单位）小于 narrow[0] 时标题字号换成 narrow[1]（两行标题末尾不挂一个字）；narrow[0] 为 0 = 不换。
        narrow: [f32; 2],
        /// 状态字段：上浮（屏幕像素）、缩放、整体透明度。
        lift: f32,
        /// 卡面摆成编辑样子多少：0 平时（纯标题卡放大标题），1 编辑中（普通标题、空正文行）。白板按"在不在编辑"给目标，kb-motion 缓过去（slots.rs layout）。
        typing: f32,
        scale: f32,
        opacity: f32,
    }
);

/// 只出现在覆盖层里的"选哪一个"（色板、皮肤、框的皮肤）：合并前由 Theme::resolve 先读出来，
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
    /// 不填。
    None,
}

impl Field for FillMode {
    type Patch = FillMode;
    fn apply(&mut self, p: &FillMode, _: &Cx) {
        *self = *p;
    }
}

/// 线画在哪几边：一圈，或只一边（输入框的底线、聊天栏贴着白板的那道竖线）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sides {
    #[default]
    All,
    Bottom,
    Right,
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
pub(crate) fn intern(name: &str) -> &'static str {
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

/// 框皮肤里的材质纹样（[frame.look.*] surface）：读的时候就算成 SurfaceStyle，没写的字段是 0 / 透明。
pub fn surface_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<SurfaceStyle, D::Error> {
    Ok(full(&SurfacePatch::deserialize(d)?))
}

/// 主题里写一整段字样式的地方（[frame] 的 label、count）：读的时候就算成 TextStyle，字段要写全。
pub fn text_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<TextStyle, D::Error> {
    let patch = TextPatch::deserialize(d)?;
    let mut t = TextStyle::default();
    t.apply(&patch, &Cx { palette: None });
    Ok(t)
}

/// 一整份样式从覆盖层算出来（没写的字段取默认值）：[elev.*] 在加载时这样转成 Elev。
pub fn full<T: Field + Default>(p: &T::Patch) -> T {
    let mut t = T::default();
    t.apply(p, &Cx { palette: None });
    t
}

/// 主题里写一整组影子的地方（[ui.page] half_shadow、[ui.page_print] 的两层）：读的时候就算成 ShadowStyle，字段要写全。
pub fn shadow_style<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ShadowStyle, D::Error> {
    let patch = ShadowPatch::deserialize(d)?;
    let mut s = ShadowStyle::default();
    s.apply(&patch, &Cx { palette: None });
    Ok(s)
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
