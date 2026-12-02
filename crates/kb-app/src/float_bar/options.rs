//! 浮条每颗钮对应的一组选项（数据）：一级钮有哪几颗、点开后列哪些选项、每个选项写什么（`PatchEdit`）和胶囊长什么样（一张样卡的样式）。
//! 名单在主题 `[float_bar]`，样子在 `[face.*]` 等表里：加一种卡面 = 主题里加一段、名单里加一个名字，不改这里。

use kb_theme::{Decor, Lod, NodePatch, NodeStyle, PatchEdit, Rgba, Theme};

use super::select::{Mode, Sel, Value};

/// 一级的一颗钮（点开就是一组选项；`More` 点开是操作清单）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Color,
    Face,
    Heading,
    /// 标题荧光笔 / 装饰的二级调色板（再点一次荧光笔进入，不在一级 `groups`）。
    HeadingColor,
    Decor,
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
            Group::Decor => "decor",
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
        Mode::Cards => &[Group::Face, Group::Heading, Group::Decor, Group::Size, Group::More],
        Mode::Frames => &[Group::Style, Group::Heading, Group::Cover, Group::More],
        Mode::Mixed => &[Group::Color, Group::More],
        Mode::Portal => &[Group::PortalLook, Group::Cover, Group::More],
    }
}

/// 一个选项：写什么、是不是当前值、胶囊（或装饰样卡）怎么画。
pub struct Opt {
    pub edit: PatchEdit,
    pub on: bool,
    pub look: NodeStyle,
    /// 装饰组对应的皮肤装饰（None = 无装饰）。
    pub decor: Option<Decor>,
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
        PatchEdit::Skin(n) => pick("decor", &b.decors, n, 0),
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
        Group::Decor => (&sel.skin, PatchEdit::Skin, &b.decors),
        Group::Size => (&sel.text, PatchEdit::Text, &b.sizes),
        Group::Style => (&sel.frame, PatchEdit::Frame, &b.region_styles),
        Group::Color | Group::HeadingColor | Group::Cover | Group::PortalLook | Group::More => return None,
    })
}

/// 一张样卡按这一份覆盖合出来的样式（颜色用选区现在的色，胶囊才读作"这个卡面"）。
/// skin 是选区此刻的装饰（色带、引号……）：样卡带着它，标题装饰、字号的小样才和真卡一样压在同一条装饰上。同时返回这张样卡的装饰（真装饰在 kb-scene skins）。
fn card_look(theme: &Theme, tint: Option<&str>, hl_tint: Option<&str>, skin: Option<&str>, edit: Option<&PatchEdit>) -> (NodeStyle, Option<Decor>) {
    let text = PatchEdit::Tint(tint.map(String::from)).apply(None).ok().flatten();
    let text = if let Some(h) = hl_tint { PatchEdit::HlTint(Some(h.into())).apply(text.as_deref()).ok().flatten().or(text) } else { text };
    let text = if let Some(k) = skin { PatchEdit::Skin(Some(k.into())).apply(text.as_deref()).ok().flatten().or(text) } else { text };
    let text = edit.and_then(|e| e.apply(text.as_deref()).ok().flatten()).or(text);
    let patch = text.and_then(|t| theme.parse_patch(&t).ok()).unwrap_or_default();
    let look = theme.look(Lod::Card, "note", &[], Some(&patch), None, &[]);
    let decor = look.skin.decor.first().copied().or_else(|| look.skin.mark.as_ref().map(|_| Decor::Numeral));
    (look.style, decor)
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
    Some(option(g, theme, sel, make(name), true))
}

/// 这一组的全部选项。
pub fn options(g: Group, theme: &Theme, sel: &Sel) -> Vec<Opt> {
    let Some((value, make, names)) = spec(g, theme, sel) else { return Vec::new() };
    let first = (g != Group::Face && g != Group::Heading && g != Group::Decor && g != Group::Size).then_some(None);
    // 卡面 / 边框 / 标题装饰 / 装饰 / 字号：名单本身就是全部；区域样式第一格是"默认"。
    let all = first.into_iter().chain(names.iter().map(|n| Some(n.clone())));
    all.map(|n| {
        let on = value.as_ref().is_some_and(|v| *v == n || (g == Group::Decor && v.is_none() && n.as_deref() == Some("card")));
        option(g, theme, sel, make(n), on)
    })
    .collect()
}

fn option(g: Group, theme: &Theme, sel: &Sel, edit: PatchEdit, on: bool) -> Opt {
    let tint = sel.tint.clone().flatten();
    let tint = tint.as_deref();
    let hl_tint = sel.hl_tint.clone().flatten();
    let hl_tint = hl_tint.as_deref();
    let skin = sel.skin.clone().flatten();
    // 标题、字号这些小样画在选区此刻的装饰上；装饰组的小样是它自己（edit 里的皮肤盖过选区的）。
    let card = |edit: &PatchEdit| card_look(theme, tint, hl_tint, skin.as_deref(), Some(edit));
    let (look, decor, scale) = match (&edit, g) {
        (PatchEdit::Frame(n), _) => (frame_look(theme, tint, n.as_deref()), None, 1.0),
        (PatchEdit::Text(_), _) => {
            let (look, decor) = card(&edit);
            let mid = card(&PatchEdit::Text(Some("m".into()))).0.title.size;
            let scale = look.title.size / mid;
            (look, decor, scale)
        }
        // 区域的"标题"钮写的是 cover，样子按对应的标题装饰画（text = 无装饰）；区域没有卡的装饰。
        (PatchEdit::Cover(c), Group::Heading) => {
            let heading = match c.as_deref() {
                Some(h @ ("mark" | "line")) => h,
                _ => "none",
            };
            (card_look(theme, tint, hl_tint, None, Some(&PatchEdit::Heading(Some(heading.into())))).0, None, 1.0)
        }
        (PatchEdit::Cover(_), _) => (NodeStyle::default(), None, 1.0),
        _ => {
            let (look, decor) = card(&edit);
            (look, decor, 1.0)
        }
    };
    let name = name_of(theme, &edit);
    Opt { edit, on, look, decor, scale, name }
}
