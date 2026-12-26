//! 浮条每颗钮对应的一组选项（数据）：一级钮有哪几颗、点开后列哪些选项、每个选项写什么（`PatchEdit`）和胶囊长什么样（一张样卡的样式）。
//! 名单在主题 `[float_bar]`，样子在 `[face.*]` 等表里：加一种卡面 = 主题里加一段、名单里加一个名字，不改这里。
//! 样子只有一条规矩：每个选项的样卡只显示它自己这一项，别的都是中性的（默认卡面、无标题装饰、普通类型、中档字号、默认色），不跟选区别的设置走。

use kb_theme::{Lod, NodePatch, NodeStyle, PatchEdit, Rgba, Skin, Theme};

use super::select::{Mode, Sel, Value};

/// 一级的一颗钮（点开就是一组选项；`More` 点开是操作清单）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Color,
    Face,
    Heading,
    /// 标题荧光笔 / 下划线 / 页签的二级调色板（再点一次进入，不在一级 `groups`）。
    HeadingColor,
    /// 类型：卡片皮肤（普通 / 引用 / 代码 / 完成），不碰标题装饰。
    Type,
    Size,
    Style,
    Cover,
    PortalLook,
    More,
}

impl Group {
    pub fn name(self) -> &'static str {
        match self {
            Group::Color => "color",
            Group::Face => "face",
            Group::Heading => "heading",
            Group::HeadingColor => "heading_color",
            Group::Type => "type",
            Group::Size => "size",
            Group::Style => "style",
            Group::Cover => "cover",
            Group::PortalLook => "portal_look",
            Group::More => "more",
        }
    }
}

/// 一级有哪几颗钮（ui-redesign.md「白板编辑规矩」浮条）。
/// 子白板（Frames）一级是 风格 · 标题（无 / 荧光笔 / 下划线，写 `cover`）· 封面（图片 / 无）· ⋯，去掉一级「颜色」，颜色收进「风格」面板下方（仅可改色样式出现，和卡片「卡面」一致）。
pub fn groups(mode: Mode) -> &'static [Group] {
    match mode {
        Mode::Cards => &[Group::Face, Group::Heading, Group::Type, Group::Size, Group::More],
        Mode::Frames => &[Group::Style, Group::Heading, Group::Cover, Group::More],
        Mode::Mixed => &[Group::Color, Group::More],
        Mode::Portal => &[Group::PortalLook, Group::Cover, Group::More],
    }
}

/// 一个选项：写什么、是不是当前值、胶囊怎么画。
pub struct Opt {
    pub edit: PatchEdit,
    pub on: bool,
    pub look: NodeStyle,
    /// 标题、类型画缩样卡：样卡穿的皮肤（标题装饰带的装饰已合进去）；别的组 None。
    pub skin: Option<Skin>,
    /// 字号相对中档的倍数（只有"字号"这组不是 1）。
    pub scale: f32,
    /// 选项底下的短名字（卡面取 [toolbar] faces，其余取 [float_bar] names）。
    pub name: String,
}

/// 这个选项底下写什么字。
fn name_of(theme: &Theme, edit: &PatchEdit) -> String {
    let b = &theme.float_bar;
    // 名字按名单顺序排：第 k 个选项的名字是 names[组][k]；区域样式最前多一格（不写 = 托盘）。
    let pick = |group: &str, list: &[String], n: &Option<String>, lead: usize| {
        let k = match n {
            Some(n) => list.iter().position(|x| x == n).map(|k| k + lead),
            None => Some(0),
        };
        k.and_then(|k| b.names.get(group)?.get(k)).cloned().unwrap_or_default()
    };
    match edit {
        PatchEdit::Face(n) => n.as_ref().and_then(|n| theme.toolbar.faces.get(n)).cloned().unwrap_or_default(),
        PatchEdit::Heading(n) => pick("heading", &b.headings, n, 0),
        PatchEdit::Cover(n) => pick("heading", &b.frame_headings, n, 0),
        PatchEdit::Skin(n) => pick("type", &b.types, n, 0),
        PatchEdit::Text(n) => pick("size", &b.sizes, n, 0),
        PatchEdit::Frame(n) => pick("style", &b.region_styles, n, 1),
        _ => String::new(),
    }
}

type Make = fn(Option<String>) -> PatchEdit;

/// 这一组的（取当前值、写值、名单）。名单第一格是"不写 = 默认"（None）。
fn spec<'a>(g: Group, theme: &'a Theme, sel: &'a Sel) -> Option<(&'a Value, Make, &'a [String])> {
    let b = &theme.float_bar;
    Some(match g {
        Group::Face => (&sel.face, PatchEdit::Face, &b.faces),
        Group::Heading if sel.mode == Mode::Frames => (&sel.cover, PatchEdit::Cover, &b.frame_headings),
        Group::Heading => (&sel.heading, PatchEdit::Heading, &b.headings),
        Group::Type => (&sel.skin, PatchEdit::Skin, &b.types),
        Group::Size => (&sel.text, PatchEdit::Text, &b.sizes),
        Group::Style => (&sel.frame, PatchEdit::Frame, &b.region_styles),
        Group::Color | Group::HeadingColor | Group::Cover | Group::PortalLook | Group::More => return None,
    })
}

/// 一张中性样卡只改这一项（edit）合出来的样子和它穿的皮肤：中性 = 笔记卡的默认，标题不装饰（标题组自己的 edit 盖掉这一句）。
/// mini = 标题、类型的缩样卡：像摆在一块 `[float_bar] tint` 色的区域里（纸不染色，荧光笔、色带、页签取这一家的色，小样上才看得清）；
/// 卡面、字号不垫这一层：卡面的颜色就是它自己这一项（便签是便签黄）。
fn card_look(theme: &Theme, edit: &PatchEdit, mini: bool) -> (NodeStyle, Skin) {
    let plain = PatchEdit::Heading(Some("none".into())).apply(None).ok().flatten();
    let text = edit.apply(plain.as_deref()).ok().flatten();
    let patch = text.and_then(|t| theme.parse_patch(&t).ok()).unwrap_or_default();
    let region = NodePatch { tint: Some(theme.float_bar.tint.clone()), ..NodePatch::default() };
    let base: &[&NodePatch] = if mini { &[&region] } else { &[] };
    let look = theme.look(Lod::Card, "note", base, Some(&patch), None, &[]);
    (look.style, look.skin.clone())
}

/// 这种标题装饰有没有自己的颜色可挑（荧光笔、下划线、页签有；无、色带、大标题没有）：当前那枚再点一次才开标题笔色。
pub fn heading_tintable(theme: &Theme, name: &str) -> bool {
    let hl = card_look(theme, &PatchEdit::Heading(Some(name.into())), true).0.hl;
    hl.mark.0[3] > 0.0 || hl.line > 0.0 || hl.tab[0] > 0.0
}

/// 区域样式的样子：底和边线（取这一档的 [frame.look.*]，颜色走 Frame::resolve_fill / resolve_stroke，与白板实画一致）。
pub fn frame_look(theme: &Theme, tint: Option<&str>, name: Option<&str>) -> NodeStyle {
    let patch = NodePatch { tint: tint.map(String::from), frame: name.map(String::from), ..NodePatch::default() };
    let f = theme.frame_for(Some(&patch));
    let mut fill = f.resolve_fill(tint, theme);
    if fill.0[3] <= 0.0 {
        fill = Rgba::default();
    }
    let mut s = NodeStyle::default();
    s.fill = fill;
    s.stroke.color = f.resolve_stroke(tint, theme);
    s.stroke.width = f.stroke.width;
    // 材质纹样（方格、横线、木框、托盘……）跟着进胶囊：白板、方格纸、横线纸靠纹样分得出。
    s.surface = f.surface;
    // 样字是写在这块面上的墨：深色面（黑板）上用粉笔白，同框里的字。
    s.title.color = f.surface.chalk().unwrap_or(theme.ui_style("float_cap", &[]).title.color);
    s
}

/// 钮的当前值那一枚（一级钮上画的）；选中的几张不一样就是 None 值（画默认样子）。
pub fn current(g: Group, theme: &Theme, sel: &Sel) -> Option<Opt> {
    let (value, make, _) = spec(g, theme, sel)?;
    let name = value.clone().flatten();
    Some(option(g, theme, make(name), true))
}

/// 这一组的全部选项。
pub fn options(g: Group, theme: &Theme, sel: &Sel) -> Vec<Opt> {
    let Some((value, make, names)) = spec(g, theme, sel) else { return Vec::new() };
    let first = (g == Group::Style).then_some(None);
    // 卡面 / 标题 / 类型 / 字号：名单本身就是全部；区域样式第一格是"默认"。
    let all = first.into_iter().chain(names.iter().map(|n| Some(n.clone())));
    all.map(|n| {
        let on = value.as_ref().is_some_and(|v| *v == n || (g == Group::Type && v.is_none() && n.as_deref() == Some("card")));
        option(g, theme, make(n), on)
    })
    .collect()
}

fn option(g: Group, theme: &Theme, edit: PatchEdit, on: bool) -> Opt {
    let (look, skin, scale) = match (&edit, g) {
        (PatchEdit::Frame(n), _) => (frame_look(theme, None, n.as_deref()), None, 1.0),
        (PatchEdit::Text(_), _) => {
            let look = card_look(theme, &edit, false).0;
            let mid = card_look(theme, &PatchEdit::Text(Some("m".into())), false).0.title.size;
            let scale = look.title.size / mid;
            (look, None, scale)
        }
        // 区域的"标题"钮写的是 cover，样子按对应的标题装饰画缩样卡（text = 无装饰）。
        (PatchEdit::Cover(c), Group::Heading) => {
            let heading = match c.as_deref() {
                Some(h @ ("mark" | "line")) => h,
                _ => "none",
            };
            let (look, skin) = card_look(theme, &PatchEdit::Heading(Some(heading.into())), true);
            (look, Some(skin), 1.0)
        }
        (PatchEdit::Cover(_), _) => (NodeStyle::default(), None, 1.0),
        (_, Group::Heading | Group::Type) => {
            let (look, skin) = card_look(theme, &edit, true);
            (look, Some(skin), 1.0)
        }
        _ => (card_look(theme, &edit, false).0, None, 1.0),
    };
    let name = name_of(theme, &edit);
    Opt { edit, on, look, skin, scale, name }
}
