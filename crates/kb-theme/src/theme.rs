//! 主题的结构和"算出最终样式"（design/visual.md）。

use std::{borrow::Cow, collections::HashMap};

use serde::Deserialize;

use crate::{ColorRef, Cx, Elev, Family, Field, NodePatch, NodeStyle, Rgba, TextStyle, TypeRule, style::TextPatch};
mod edge;
mod frame;
mod motion;
mod pencil;
mod rules;
mod skin;
mod ui;

pub use edge::*;
pub use frame::*;
pub use motion::*;
pub use pencil::*;
pub use rules::*;
pub use skin::*;
pub use ui::*;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Theme {
    /// 每次重新加载加一；下游按它丢缓存。不写在文件里。
    #[serde(skip)]
    pub version: u64,
    /// [tokens] 表，留着给区域、实例的覆盖换 "$名字"。
    #[serde(skip)]
    pub tokens: toml::Table,
    pub global: Global,
    pub view: View,
    pub lod: LodRule,
    pub pencil: Pencil,
    pub motion: MotionSet,
    pub state: HashMap<String, NodePatch>,
    pub node: Levels<NodePatch>,
    #[serde(default)]
    pub kind: HashMap<String, Kind>,
    pub skin: HashMap<String, Skin>,
    /// 旧皮肤名 → 现在的皮肤（退役的皮肤，旧库里还写着旧名字）。
    #[serde(default)]
    pub skin_alias: HashMap<String, String>,
    /// 每个色板（含 [palette_alias] 的旧名）算好的一家区域色。主题里只写源色和 [region] 配方，由 load.rs 推出来（region.rs）。
    #[serde(skip)]
    pub palette: HashMap<String, Family>,
    /// [elev.<名>]：成对的高度（棱 + 两层影 + 凹槽），样式里 `elev = "名"` 选一档（restyle-v3.md 1.2）。
    #[serde(default, deserialize_with = "elevs")]
    pub elev: HashMap<String, Elev>,
    /// [face.<名>] [heading.<名>]：卡面、标题装饰（ui-redesign.md「白板编辑规矩」）。
    /// 每份是一层普通覆盖；样式里 `face = "sticky"` 选一份（Theme::resolve 在那一层先盖上），实例覆盖就靠这两个名字换样子。
    #[serde(default)]
    pub face: HashMap<String, NodePatch>,
    #[serde(default)]
    pub heading: HashMap<String, NodePatch>,
    /// 每套皮肤穿上带装饰的标题装饰以后的样子（皮肤名 → 标题装饰名 → 皮肤 + [heading.<名>] decor，加载时合好，load.rs）：
    /// 色带、大标题是标题装饰（标题怎么装饰只由 heading 定），画它们的却是皮肤装饰；`look` 按最后的标题装饰挑这一份。
    #[serde(skip)]
    pub dressed: HashMap<String, HashMap<String, Skin>>,
    /// [text.<名>]：字号三档（浮条的"字号"钮，标题 15 / 19 / 23、正文 12 / 14 / 16）。同 face，样式里 `text = "s"` 选一份；没写 = 中档（卡片本来的字号）。
    #[serde(default)]
    pub text: HashMap<String, NodePatch>,
    /// [type]：字距按字号取档（type_rule.rs）。
    #[serde(rename = "type", default)]
    pub type_rule: TypeRule,
    pub layout: LayoutRule,
    pub tree: TreeRule,
    pub edge: Edges,
    /// 按节点状态（draft、merged、superseded……）盖的外观，盖在实例覆盖之后、交互状态之前（design/visual.md 5.2）。
    #[serde(default)]
    pub status: HashMap<String, NodePatch>,
    pub ui: UiTheme,
    /// [recall.*]：闪卡复习页的版面和动作的数（recall.rs）。
    pub recall: crate::RecallRule,
    /// [component.<名>]：组件的样子（卡片底、字；进度条的槽是 fill2、条是 accent、高是 band）；
    /// [component.<名>_<状态>] 盖在上面（例如进度的 progress_verified）。
    #[serde(default)]
    pub component: HashMap<String, NodePatch>,
    pub stroke: crate::Strokes,
    pub photo: Photo,
    /// [brush.<名>]：画笔配方（design/ink.md）。
    pub brush: HashMap<String, crate::Brush>,
    /// [deco.<名>]：贴纸配方。
    #[serde(default)]
    pub deco: HashMap<String, crate::Deco>,
    /// [doodle.<名>]：线描图标（界面图标），加载时已压平。
    #[serde(default)]
    pub doodle: crate::Doodles,
    /// [frame]：枢纽展开的框和收起的卡。
    pub frame: Frame,
    /// [edit]：白板编辑手势的数（吸附、手柄、最小尺寸、框选框、对齐线、尺寸小签；ui-redesign.md「白板编辑规矩」）。
    pub edit: crate::EditRule,
    /// [week]：周历的时段、吸附、版面数（kb-scene components/view/calendar.rs）。
    pub week: crate::WeekRule,
    /// [matrix]：四象限轴头的字和字号（kb-scene components/view/matrix.rs）。
    pub matrix: crate::MatrixRule,
    /// [ai_demo]：演示板画面上的数（ai_demo.rs）。
    pub ai_demo: crate::AiDemoLook,
    /// [frame.look.<名>]：框的皮肤，加载时已和 [frame] 合好（load.rs）；实例覆盖的 `frame` 选哪一套（Theme::frame_for）。
    #[serde(skip)]
    pub frame_looks: HashMap<String, Frame>,
    /// [camera]：相机飞到框时的取景。
    pub camera: CameraRule,
    /// [map]：一张大地图的位置栏。
    pub map: MapRule,
    /// [float_bar]：浮条每颗钮展开后列哪些选项（名字，顺序就是屏上的顺序）。
    pub float_bar: FloatBar,
    /// [toolbar]：白板底部工具条悬停小签上的名字、"卡片"钮样式菜单里各卡面的名字（kb-app toolbar.rs）。
    pub toolbar: ToolbarNames,
    /// [region] 的配方：自选色（"#rrggbb"）现推一家区域色用（`Theme::family`）。
    #[serde(skip)]
    pub recipes: Vec<(String, crate::region::Recipe)>,
    /// [wave]：录音卡的波形（kb-scene skins/wave.rs）和探测时压成几个峰值（kb-app media_probe.rs）。
    pub wave: WaveRule,
}

/// [elev.<名>] 每段是一份覆盖（四项都可以不写，不写的是没有），读的时候就算成完整的一档。
pub(super) fn elevs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HashMap<String, Elev>, D::Error> {
    let raw = HashMap::<String, crate::style::ElevPatch>::deserialize(d)?;
    Ok(raw.into_iter().map(|(k, p)| (k, crate::style::full(&p))).collect())
}

/// 合并连线（design/space.md 规则 4）：一个空间里两个子项之间的关系合成一条细的钢笔墨线（[pencil.brush] 的笔性），不写数字。
/// 粗细不随条数变（变粗就成了管子）；条数多只是墨深一点。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    /// 一条时的墨色（深墨，几乎不透明）。
    pub color: Rgba,
    /// 线宽（屏幕像素），和关系线同一档细。
    pub width: f32,
    /// 条数每翻一倍，墨的透明度加多少（到 1 为止）。
    pub deepen: f32,
    /// 连线预算里的排序权重（同关系线的 `weight`）。
    pub weight: f32,
}

impl Theme {
    /// 某一级上节点的样子。皮肤：功能的默认 → 区域 → 实例，后者盖前者（design/visual.md）。
    /// 样式层的顺序（design/visual.md）：全局 [node.<lod>] → 皮肤 [skin.<名>.<lod>] → 功能 [kind.<名>.<lod>]
    /// → base（区域覆盖、树的配色）→ 实例覆盖 → 节点状态 [status.<名>] → 各个交互状态（hover……）。
    /// status 是节点状态名（draft……），按 [status.<名>] 盖在实例覆盖之后。
    pub fn look(&self, lod: Lod, kind: &str, base: &[&NodePatch], instance: Option<&NodePatch>, status: Option<&str>, states: &[&str]) -> Look<'_> {
        let chosen = base.iter().copied().chain(instance).filter_map(|p| p.skin.as_deref()).last();
        let default = self.kind.get(kind).map(|k| k.skin.as_str());
        // 写错的皮肤名不报错（退役的旧名先按 skin_alias 换），退回功能的默认皮肤，再退回 card（load 时已保证 card 存在）。
        let (skin_name, skin) = [chosen, default, Some("card")]
            .into_iter()
            .flatten()
            .find_map(|n| self.skin.get_key_value(self.skin_alias.get(n).map_or(n, String::as_str)))
            .expect("主题里有 card 皮肤");
        let skin_layer = levels(lod, &skin.label, &skin.card);
        let kind_layer = self.kind.get(kind).and_then(|k| levels(lod, &k.label, &k.card));
        let status = status.and_then(|s| self.status.get(s));
        // 最底下垫一层 [global] tint：不在区域里的卡（没有一层写色板）的便利贴、荧光笔仍有一个区域色可取。只给白板的节点，控件不垫。
        let fallback = NodePatch { tint: self.global.tint.clone(), ..NodePatch::default() };
        let layers = [Some(&fallback), Some(self.node.get(lod)), skin_layer, kind_layer]
            .into_iter()
            .flatten()
            .chain(base.iter().copied())
            .chain([instance, status].into_iter().flatten())
            .chain(states.iter().filter_map(|s| self.state.get(*s)));
        // 标题装饰：各层最后写的那个（实例显式挑的盖过功能、全局的默认）；带装饰的（色带、大标题）换成穿好它的那套皮肤。
        let heading = layers.clone().filter_map(|l| l.heading.as_deref()).last().and_then(|h| self.heading.get_key_value(h)).map(|(h, _)| h.as_str());
        let skin = heading.and_then(|h| self.dressed.get(skin_name)?.get(h)).unwrap_or(skin);
        let mut style = self.resolve(layers);
        // 卡片显式选了纸色（instance.tint）：
        // 1) 普通卡面与纸纹卡面（plain / grid / lined / index / dots）直接把纸底色染成淡彩 @tint；
        // 2) 若未单独设 hl_tint，标题荧光笔 / 下划线 / 页签仍跟区域/默认色走，不随纸色乱变。
        if let Some(inst_tint) = instance.and_then(|i| i.tint.as_deref()) {
            let face = base.iter().copied().chain(instance).filter_map(|p| p.face.as_deref()).last().unwrap_or("plain");
            if matches!(face, "plain" | "grid" | "lined" | "index" | "dots")
                && let Some(c) = self.family(inst_tint).and_then(|f| f.get("tint"))
            {
                style.fill = c;
            }
            let has_hl_tint = base.iter().copied().chain(instance).any(|p| p.hl_tint.is_some());
            if !has_hl_tint {
                let base_tint = [Some(&fallback)]
                    .into_iter()
                    .flatten()
                    .chain(base.iter().copied())
                    .filter_map(|p| p.tint.as_deref())
                    .last();
                if let Some(t) = base_tint {
                    self.tint_heading(&mut style.hl, t);
                }
            }
        }
        Look { style, skin, heading }
    }

    /// 同一个合并函数，后者盖前者。先找出最终的色板（任何一层都可能写 tint），再逐层盖。
    pub fn resolve<'a>(&self, layers: impl Iterator<Item = &'a NodePatch> + Clone) -> NodeStyle {
        let tint = layers.clone().filter_map(|l| l.tint.as_deref()).last();
        let family = tint.and_then(|t| self.family(t));
        let cx = Cx { palette: family.as_deref() };
        // 没写不透明度、缩放的部件就是原样画出来：缺省是 1，不是 0（0 会整块消失）。
        let mut style = NodeStyle { corner: self.global.corner, opacity: 1.0, scale: 1.0, ..NodeStyle::default() };
        for layer in layers.clone() {
            self.layer(&mut style, layer, &cx);
        }
        // 标题装饰单独挑了色（hl_tint）：只改荧光笔 / 下划线 / 页签的颜色，不影响卡面颜色。
        if let Some(t) = layers.clone().filter_map(|l| l.hl_tint.as_deref()).last() {
            self.tint_heading(&mut style.hl, t);
        }
        // 字距：哪一层都没写的，按最终字号取 [type] 的档。
        let written = |pick: fn(&NodePatch) -> &Option<TextPatch>| layers.clone().any(|l| pick(l).as_ref().is_some_and(|t| t.tracking.is_some()));
        let by_rule = |t: &mut TextStyle, written: bool| {
            if !written {
                t.tracking = self.type_rule.tracking(t.size);
            }
        };
        by_rule(&mut style.title, written(|l| &l.title));
        by_rule(&mut style.body, written(|l| &l.body));
        by_rule(&mut style.tag, written(|l| &l.tag));
        by_rule(&mut style.minor, written(|l| &l.minor));
        // 画的地方只读 color：淡掉的比例在这里乘进去一次，不用每种皮肤各乘一遍。
        style.stroke.color.0[3] *= 1.0 - style.stroke.fade;
        style
    }

    /// 盖一层：先盖它选的那一档高度、那一份卡面 / 边框 / 标题装饰 / 字号（同层卡面在前、标题装饰在后：显式指定的标题装饰永远拥有最终优先权；跨层时实例 `face = "sticky"` 仍盖掉基础 `node.card` 的默认荧光笔），再盖这一层自己写的字段。
    fn layer(&self, style: &mut NodeStyle, layer: &NodePatch, cx: &Cx) {
        if let Some(e) = layer.elev.as_deref().and_then(|n| self.elev.get(n)) {
            (style.bevel, style.shadow, style.shadow2, style.well) = (e.bevel, e.shadow, e.shadow2, e.well);
        }
        let picked = [(&layer.face, &self.face), (&layer.heading, &self.heading), (&layer.text, &self.text)];
        for p in picked.into_iter().filter_map(|(name, map)| map.get(name.as_deref()?)) {
            self.layer(style, p, cx);
        }
        style.apply(layer, cx);
    }

    /// 某个控件部件在若干状态下的样子。层的顺序：部件 → 通用状态 → 这个部件自己的状态 [ui.<部件>_<s>]；
    /// states 里靠后的状态盖前面的。
    ///
    /// 通用状态按部件自己写的高度（elev）挑一份：有 [ui.state.<s>_<高度>] 就用它，没有用 [ui.state.<s>]。
    /// 所以凸起的小件（elev = "ctl"）悬停抬一档、按下贴回，墨色钮（"ink"）按下只剩棱，平放的行照旧只垫一层，
    /// 每种只在主题里写一次，部件不用各写一遍（restyle-v3.md 1.7）。
    pub fn ui_style(&self, part: &str, states: &[&str]) -> NodeStyle {
        let base = self.ui.parts.get(part);
        debug_assert!(base.is_some(), "主题没有部件 [ui.{part}]（部件名写错了？登记在 kb-ui parts.rs）");
        let family = base.and_then(|p| p.elev.as_deref());
        let common = |s: &str| family.and_then(|f| self.ui.state.get(&format!("{s}_{f}"))).or_else(|| self.ui.state.get(s));
        let own: Vec<String> = states.iter().map(|s| format!("{part}_{s}")).collect();
        let layers = base
            .into_iter()
            .chain(states.iter().filter_map(|s| common(s)))
            .chain(own.iter().filter_map(|k| self.ui.parts.get(k)));
        self.resolve(layers)
    }

    /// 一种组件在某个状态下的样子：[component.<kind>] → [component.<kind>_<state>]。
    pub fn component_style(&self, kind: &str, state: &str) -> NodeStyle {
        let own = format!("{kind}_{state}");
        self.resolve(self.component.get(kind).into_iter().chain(self.component.get(&own)))
    }

    /// 主题里的一格颜色：写死的直接用；"@soft" 之类按色板名 tint 取，没有色板是透明。
    pub fn color(&self, c: &ColorRef, tint: Option<&str>) -> Rgba {
        let mut v = Rgba::default();
        v.apply(c, &Cx { palette: tint.and_then(|t| self.family(t)).as_deref() });
        v
    }

    /// 标题装饰按色板 name 改色（唯一一处）：荧光笔取这一家的 mark，下划线 / 页签取 solid；没有这种装饰的不动。
    pub fn tint_heading(&self, hl: &mut crate::HeadingStyle, name: &str) {
        let Some(fam) = self.family(name) else { return };
        if hl.mark.0[3] > 0.0
            && let Some(c) = fam.get("mark")
        {
            hl.mark = c;
        }
        if (hl.line > 0.0 || hl.tab[0] > 0.0)
            && let Some(c) = fam.get("solid")
        {
            hl.color = c;
        }
    }

    /// 色板名 → 一家区域色。"#rrggbb" 是用户在浮条调色板里自选的色：按同一份 [region] 配方现推一家（唯一的推导函数，region.rs）。
    pub fn family(&self, name: &str) -> Option<Cow<'_, Family>> {
        match self.palette.get(name) {
            Some(f) => Some(Cow::Borrowed(f)),
            None => Rgba::parse(name).filter(|_| name.starts_with('#')).map(|c| Cow::Owned(crate::region::derive(c, &self.recipes))),
        }
    }

    pub fn transition(&self, name: &str) -> Transition {
        self.motion.transitions.get(name).or_else(|| self.motion.transitions.get("default")).copied().unwrap_or(Transition { ms: 0.0, ease: Ease::Linear })
    }

    /// 枢纽卡的框此刻的样子：[frame] → 框皮肤 [frame.look.<名>]（加载时已合好）→ 实例覆盖里的背景（fill、tint）。
    /// 写错的皮肤名退回 [frame]。覆盖写了色板就在这里按它取好色；没写色板的 "@soft" 仍按所在分支的色板（画的时候）。
    /// 结果由调用方缓存（kb-scene looks.rs，同节点样式一起清）。
    pub fn frame_for(&self, own: Option<&NodePatch>) -> Frame {
        let mut f = own.and_then(|p| p.frame.as_deref()).and_then(|n| self.frame_looks.get(n)).unwrap_or(&self.frame).clone();
        let Some(p) = own else { return f };
        f.cover_mode.clone_from(&p.cover);
        if let Some(c) = &p.fill {
            f.fill = match &p.tint {
                Some(t) => ColorRef::Rgba(self.color(c, Some(t))),
                None => *c,
            };
        }
        f
    }

    /// 框里"墨"换成什么颜色（深色材质的粉笔白，SurfaceStyle.chalk）：只看实例覆盖选的框皮肤，不合整份框样子，
    /// 所以样式缓存（kb-scene looks.rs）每帧问也不费；没选皮肤、皮肤没写 chalk 是 None。
    pub fn chalk(&self, own: Option<&NodePatch>) -> Option<Rgba> {
        own?.frame.as_deref().and_then(|n| self.frame_looks.get(n))?.surface.chalk()
    }

    pub fn kind_name<'a>(&'a self, kind: &'a str) -> &'a str {
        self.kind.get(kind).and_then(|k| k.name.as_deref()).unwrap_or(kind)
    }
}

/// 皮肤、功能里按级别写的覆盖，取这一级的那份。
pub(super) fn levels<'a>(lod: Lod, label: &'a Option<NodePatch>, card: &'a Option<NodePatch>) -> Option<&'a NodePatch> {
    match lod {
        Lod::Label => label.as_ref(),
        Lod::Card => card.as_ref(),
    }
}
