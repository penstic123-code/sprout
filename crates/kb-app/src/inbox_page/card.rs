//! 收集盒里一张卡的版面和画法（ui-redesign.md「收集盒规矩」卡、角注行、去处色签、语音 / 照片 / 附件、便签、白板几行）。
//! 版面只有一个函数 `layout`：卡高和卡里每一块的矩形一起算，摆放（place.rs 排列要卡高）和画（`draw`）都用它，量的和画的不会对不上。
//! 也放这一页的画法小件：按部件 + 色板合样式（`style`）、画一块面（`sheet`）、画一段字（`text`）——recall_page 的 look.rs 是私有的，
//! 这几行在这里自己写（两页各管各的，不互相引）。

use kb_domain::Id;
use kb_scene::{
    draw::{Align, Prim, Rect, Text},
    sheet,
};
use kb_theme::{NodePatch, NodeStyle, TextStyle, Theme};
use kb_ui::Icon;

use super::data::{Board, Item};
use crate::measure::Measure;

/// 部件 parts 依次叠起来（后者盖前者）、再按色板 tint 取 "@solid" "@line" 之类的颜色合出来的样子。
/// 不走 `Theme::ui_style` 的通用状态：卡悬停只换高度，不垫 [ui.state.hover] 的半层纸色。
pub fn style(theme: &Theme, parts: &[&str], tint: Option<&str>) -> NodeStyle {
    let tint = NodePatch { tint: tint.map(str::to_string), ..NodePatch::default() };
    theme.resolve(parts.iter().filter_map(|p| theme.ui.parts.get(*p)).chain(std::iter::once(&tint)))
}

/// 一块面：两层影在下，面和棱在上（kb-scene sheet.rs，和白板的卡、控件同一种材质）。lift：往上浮多少（物理像素）。
pub fn sheet(out: &mut Vec<Prim>, r: Rect, s: &NodeStyle, d: f32) {
    let r = [r[0], r[1] - s.lift * d, r[2], r[3] - s.lift * d];
    let radius = (s.radius * d).min((r[2] - r[0]).min(r[3] - r[1]) / 2.0);
    for sh in [&s.shadow2, &s.shadow] {
        sheet::under(out, r, radius, sh, d, sh.color.0);
    }
    sheet::face(out, r, [radius, sheet::corner(s.corner, radius, r, 0.0)], s.fill, &s.bevel, &s.well, d, 1.0);
}

#[allow(clippy::too_many_arguments)]
/// 一段字，左上角在 at，最多宽 w（物理像素）；行数取样式的 max_lines。
pub fn text(out: &mut Vec<Prim>, theme: &Theme, at: [f32; 2], w: f32, s: &str, t: &TextStyle, d: f32, align: Align) {
    if s.is_empty() {
        return;
    }
    out.push(Prim::Text(Text {
        text: s.to_string(),
        font: kb_ui::font_of(t, &theme.global.font).to_string(),
        origin: at,
        size: t.size,
        weight: t.weight,
        line_height: t.line_height,
        max_width: (w / d).max(0.0),
        max_lines: (t.max_lines as u32).max(1),
        align,
        color: [t.color.0[0], t.color.0[1], t.color.0[2], t.color.0[3] * t.opacity],
        scale: d,
        stroke: t.stroke,
        tracking: t.tracking,
        spans: Vec::new(),
    }));
}

/// 一圈细边：样式 s 的 stroke（色、宽）和圆角，走白板卡和控件共用的那支笔（kb-scene `Pen::border`，边框只有这一个入口）。
pub fn outline(out: &mut Vec<Prim>, theme: &Theme, r: Rect, s: &NodeStyle, d: f32) {
    let pen = kb_scene::pencil::Pen { pencil: &theme.pencil, color: s.stroke.color.0, width: s.stroke.width * d, dpr: d, seed: 0 };
    pen.border(out, r, s.radius * d, d, false, [0.0, 0.0]);
}

/// 一行字的高（物理像素）。
pub fn line(t: &TextStyle, d: f32) -> f32 {
    t.size * t.line_height * d
}

/// 一行字不断行的宽（物理像素）。
pub fn width(m: &mut Measure, theme: &Theme, s: &str, t: &TextStyle, d: f32) -> f32 {
    kb_ui::Measure::width(m, s, kb_ui::font_of(t, &theme.global.font), t.size, t.weight, t.tracking) * d
}

/// 一段字在宽 w 里大约占几行（不超过 max_lines，空串 0 行）：整段宽除以行宽向上取整。
/// 中文按字断行，这样估和真排出来的行数几乎一致；差一行只是卡底多一点或少一点留白。
fn lines(m: &mut Measure, theme: &Theme, s: &str, t: &TextStyle, w: f32, d: f32) -> f32 {
    if s.is_empty() || w <= 0.0 {
        return 0.0;
    }
    (width(m, theme, s, t, d) / w).ceil().clamp(1.0, t.max_lines.max(1.0))
}

/// 一张卡画什么：收集盒里的卡，或一块白板。
#[derive(Clone, Copy)]
pub enum What<'a> {
    Card(&'a Item),
    Board(&'a Board),
}

impl What<'_> {
    pub fn id(&self) -> Id {
        match self {
            What::Card(i) => i.id,
            What::Board(b) => b.first,
        }
    }

    pub fn ts(&self) -> i64 {
        match self {
            What::Card(i) => i.ts,
            What::Board(b) => b.ts,
        }
    }
}

/// 卡的版面种类：按功能名和有没有附件挑。
#[derive(Clone, Copy, PartialEq)]
enum Shape {
    Plain,
    Audio,
    /// 照片、视频：卡顶下面出血一块（真图片以后接）。
    Photo,
    File,
    Board,
}

fn shape(w: &What) -> Shape {
    match w {
        What::Board(_) => Shape::Board,
        What::Card(i) => match i.kind.as_str() {
            "audio" => Shape::Audio,
            "photo" | "video" => Shape::Photo,
            _ if i.file.is_some() => Shape::File,
            _ => Shape::Plain,
        },
    }
}

fn icon(w: &What) -> Icon {
    match shape(w) {
        Shape::Board => Icon::Board,
        Shape::Audio => Icon::Mic,
        Shape::Photo => Icon::Image,
        Shape::File => Icon::Clip,
        Shape::Plain => Icon::Text,
    }
}

/// 一张卡的版面（物理像素，卡左上角在 (0, 0) 的 rect 里）：每块的矩形，空的块是零矩形。
#[derive(Clone, Default)]
pub struct Layout {
    pub rect: Rect,
    /// 角注行：图标、时间字的左上角、去处（色签 + 名字，整块是按钮）、色签、名字的左上角。
    pub icon: Rect,
    pub time: [f32; 2],
    pub dest: Rect,
    pub chip: Rect,
    pub dest_name: [f32; 2],
    /// 出血的一块（照片、白板缩略）、附件缩略、播放钮、波形那一行。
    pub bleed: Rect,
    pub thumb: Rect,
    pub play: Rect,
    pub wave: Rect,
    /// 标题、正文（或转写、文件名）的左上角和宽。
    pub title: [f32; 3],
    pub body: [f32; 3],
    /// 白板名字后面"n 张"的左上角。
    pub count: [f32; 2],
}

impl Layout {
    pub fn height(&self) -> f32 {
        self.rect[3] - self.rect[1]
    }

    /// 整张卡挪到 r（同宽）：place.rs 排好列之后，画之前挪一次。
    pub fn at(&self, r: Rect) -> Layout {
        let (dx, dy) = (r[0] - self.rect[0], r[1] - self.rect[1]);
        let mv = |q: Rect| if q == [0.0; 4] { q } else { [q[0] + dx, q[1] + dy, q[2] + dx, q[3] + dy] };
        let pt = |p: [f32; 2]| [p[0] + dx, p[1] + dy];
        let tx = |p: [f32; 3]| if p == [0.0; 3] { p } else { [p[0] + dx, p[1] + dy, p[2]] };
        Layout {
            rect: mv(self.rect),
            icon: mv(self.icon),
            time: pt(self.time),
            dest: mv(self.dest),
            chip: mv(self.chip),
            dest_name: pt(self.dest_name),
            bleed: mv(self.bleed),
            thumb: mv(self.thumb),
            play: mv(self.play),
            wave: mv(self.wave),
            title: tx(self.title),
            body: tx(self.body),
            count: if self.count == [0.0; 2] { self.count } else { pt(self.count) },
        }
    }
}

/// 部件 base；托盘里的小卡再叠上它的 `_tray` 变体（卡 2 行正文 + 最高、照片 / 白板缩略矮一截，ui-redesign.md「白板托盘规矩」）。
fn skin(base: &'static str, tray: bool) -> Vec<&'static str> {
    let variant = match base {
        "inbox_card" => "inbox_card_tray",
        "inbox_photo" => "inbox_photo_tray",
        _ => "inbox_board_tray",
    };
    if tray { vec![base, variant] } else { vec![base] }
}

/// 宽 cw 的一张卡的版面（卡左上角在原点）。tray：白板托盘里的小卡，卡高不超过 `[ui.inbox_card_tray]` size[1]。
pub fn layout(theme: &Theme, m: &mut Measure, w: &What, cw: f32, d: f32, tray: bool) -> Layout {
    let (card, meta, dest) = (style(theme, &skin("inbox_card", tray), None), style(theme, &["inbox_meta"], None), style(theme, &["inbox_dest"], None));
    let pad = card.padding * d;
    let inner = cw - 2.0 * pad;
    let (x0, x1) = (pad, cw - pad);
    let mut l = Layout::default();
    // 角注行：左图标 + 时间，右去处（色签 + 区域名）。
    let row = meta.size[1] * d;
    let ic = meta.size[0] * d;
    let mid = |h: f32| pad + (row - h) / 2.0;
    l.icon = [x0, mid(ic), x0 + ic, mid(ic) + ic];
    let tl = line(&meta.title, d);
    l.time = [l.icon[2] + meta.padding * d, mid(tl)];
    if let What::Card(Item { dest: Some(to), .. }) = w {
        let nw = width(m, theme, &to.name, &meta.minor, d);
        let [chw, chh] = dest.size.map(|v| v * d);
        let gap = dest.padding * d;
        let left = x1 - nw - gap - chw;
        l.chip = [left, mid(chh), left + chw, mid(chh) + chh];
        l.dest_name = [left + chw + gap, mid(tl)];
        l.dest = [left - gap, pad, x1 + gap, pad + row];
    }
    let mut y = pad + row + card.band * d;
    let (ts, bs) = (card.title, card.body);
    let title = |m: &mut Measure, l: &mut Layout, y: &mut f32, s: &str| {
        let n = lines(m, theme, s, &ts, inner, d);
        if n > 0.0 {
            l.title = [x0, *y, inner];
            *y += n * line(&ts, d) + card.band * d;
        }
    };
    match shape(w) {
        Shape::Board | Shape::Photo => {
            let part = if shape(w) == Shape::Board { "inbox_board" } else { "inbox_photo" };
            let h = style(theme, &skin(part, tray), None).size[1] * d;
            l.bleed = [0.0, y, cw, y + h];
            y += h + pad;
            let name = match w {
                What::Board(b) => b.name.as_str(),
                What::Card(i) => i.title.as_str(),
            };
            let top = y;
            title(m, &mut l, &mut y, name);
            if let What::Board(_) = w {
                let minor = style(theme, &["inbox_board"], None).minor;
                let nx = x0 + width(m, theme, name, &card.title, d).min(inner) + card.band * d;
                l.count = [nx, top + (line(&card.title, d) - line(&minor, d)) / 2.0];
            }
        }
        Shape::Audio => {
            let (play, wave) = (style(theme, &["inbox_play"], None), style(theme, &["inbox_wave"], None));
            let [pw, ph] = play.size.map(|v| v * d);
            l.play = [x0, y, x0 + pw, y + ph];
            l.wave = [l.play[2] + play.padding * d, y, x1, y + ph.max(wave.size[1] * d)];
            y += ph + card.band * d;
        }
        Shape::File => {
            let th = style(theme, &["inbox_thumb"], None);
            if let What::Card(i) = w {
                title(m, &mut l, &mut y, &i.title);
            }
            let [tw, thh] = th.size.map(|v| v * d);
            l.thumb = [x0, y, x0 + tw, y + thh];
            // 文件名在缩略右边，竖着居中（借正文那一格画）。
            let bl = line(&bs, d);
            l.body = [l.thumb[2] + th.padding * d, y + (thh - bl) / 2.0, x1 - l.thumb[2] - th.padding * d];
            y += thh + card.band * d;
        }
        Shape::Plain => {
            if let What::Card(i) = w {
                title(m, &mut l, &mut y, &i.title);
            }
        }
    }
    // 正文：普通卡、便签的正文头，语音的转写（附件的文件名上面已经摆好）。
    if let What::Card(i) = w
        && matches!(shape(w), Shape::Plain | Shape::Audio)
    {
        let n = lines(m, theme, &i.text, &bs, inner, d);
        if n > 0.0 {
            l.body = [x0, y, inner];
            y += n * line(&bs, d) + card.band * d;
        }
    }
    // 最后一块下面多加的那个 band 换成内边距；出血下面没有字时，出血下留一个内边距就收。
    let bottom = if l.bleed != [0.0; 4] && l.title == [0.0; 3] { l.bleed[3] + pad } else { y - card.band * d + pad };
    let bottom = if tray { bottom.min(card.size[1] * d) } else { bottom };
    l.rect = [0.0, 0.0, cw, bottom];
    l
}

/// 记录时间的写法：5 分钟内"刚才"，否则 HH:MM（本地时间）。
fn when(ts: i64, now: i64) -> String {
    use chrono::TimeZone;
    if (now - ts).abs() < 300 {
        return "刚才".into();
    }
    chrono::Local.timestamp_opt(ts, 0).single().map_or_else(String::new, |t| t.format("%H:%M").to_string())
}

/// 波形第 k 根的高（0–1）：按卡 id 和 k 哈希定，每次画都一样，不随机（真波形以后从录音探测接）。
fn bar(id: Id, k: usize) -> f32 {
    let mut x = (id.0 as u64) ^ (k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) % 1000) as f32 / 1000.0
}

/// 每帧画一张卡要的：版面（已挪到位）、悬停没有、去处的区域色板名、现在（Unix 秒）。
pub struct Paint<'a> {
    pub l: &'a Layout,
    pub hover: bool,
    pub tint: Option<&'a str>,
    pub now: i64,
    pub tray: bool,
}

/// 画一张卡。
pub fn draw(out: &mut Vec<Prim>, theme: &Theme, w: &What, p: &Paint, d: f32) {
    let l = p.l;
    let sticky = matches!(w, What::Card(i) if i.sticky);
    let parts: Vec<&str> = skin("inbox_card", p.tray).into_iter().chain(sticky.then_some("inbox_card_sticky")).chain(p.hover.then_some("inbox_card_hover")).collect();
    let card = style(theme, &parts, None);
    sheet(out, l.rect, &card, d);
    // 悬停时整张往上浮（影随高度变），里面的东西一起挪。
    let lift = card.lift * d;
    let l = &l.at([l.rect[0], l.rect[1] - lift, l.rect[2], l.rect[3] - lift]);
    let meta = style(theme, &["inbox_meta"], None);
    icon_prims(out, theme, icon(w), l.icon, meta.title.color.0, d);
    text(out, theme, l.time, l.rect[2] - l.time[0], &when(w.ts(), p.now), &meta.title, d, Align::Start);
    if let What::Card(Item { dest: Some(to), .. }) = w {
        let chip = style(theme, &["inbox_dest"], p.tint);
        outline(out, theme, l.chip, &chip, d);
        text(out, theme, l.dest_name, l.rect[2] - l.dest_name[0], &to.name, &meta.minor, d, Align::Start);
    }
    let radius = card.radius * d;
    if l.bleed != [0.0; 4] {
        let part = if matches!(w, What::Board(_)) { "inbox_board" } else { "inbox_photo" };
        let fill = style(theme, &[part], None).fill.0;
        // 出血：两边贴到卡边，裁进卡的圆角里。
        out.push(Prim::Clip { rect: l.rect, radius, corner: card.corner });
        out.push(Prim::Fill { rect: l.bleed, radius: 0.0, corner: 1.0, color: fill });
        out.push(Prim::Unclip);
    }
    if l.thumb != [0.0; 4] {
        let th = style(theme, &["inbox_thumb"], None);
        out.push(Prim::Fill { rect: l.thumb, radius: th.radius * d, corner: 1.0, color: th.fill.0 });
    }
    if l.play != [0.0; 4] {
        let play = style(theme, &["inbox_play"], None);
        let r = l.play;
        out.push(Prim::Fill { rect: r, radius: (r[2] - r[0]) / 2.0, corner: 1.0, color: play.fill.0 });
        // 三角：高 band，宽取高的 0.866（等边），重心放在圆心略右（看起来才居中）。
        let (h, c) = (play.band * d, [(r[0] + r[2]) / 2.0, (r[1] + r[3]) / 2.0]);
        let tw = h * 0.866;
        let x = c[0] - tw / 3.0;
        out.push(Prim::Poly { rings: vec![vec![[x, c[1] - h / 2.0], [x + tw, c[1]], [x, c[1] + h / 2.0]]], color: play.fill2.0 });
        let wave = style(theme, &["inbox_wave"], None);
        let (bw, gap, n) = (wave.size[0] * d, wave.padding * d, wave.band.max(1.0) as usize);
        let cy = (l.wave[1] + l.wave[3]) / 2.0;
        for k in 0..n {
            let x = l.wave[0] + k as f32 * (bw + gap);
            if x + bw > l.wave[2] {
                break;
            }
            let bh = wave.size[1] * d * (wave.lift + (1.0 - wave.lift) * bar(w.id(), k));
            out.push(Prim::Fill { rect: [x, cy - bh / 2.0, x + bw, cy + bh / 2.0], radius: bw / 2.0, corner: 1.0, color: wave.fill.0 });
        }
    }
    if l.title != [0.0; 3] {
        let name = match w {
            What::Card(i) => i.title.as_str(),
            What::Board(b) => b.name.as_str(),
        };
        text(out, theme, [l.title[0], l.title[1]], l.title[2], name, &card.title, d, Align::Start);
        // 白板：名字后面跟"n 张"。
        if let What::Board(b) = w {
            let board = style(theme, &["inbox_board"], None);
            text(out, theme, l.count, l.rect[2] - l.count[0], &format!("{} 张", b.count), &board.minor, d, Align::Start);
        }
    }
    if l.body != [0.0; 3]
        && let What::Card(i) = w
    {
        let s = if l.thumb != [0.0; 4] { i.file.as_deref().unwrap_or_default() } else { i.text.as_str() };
        let mut t = card.body;
        if l.thumb != [0.0; 4] {
            t.max_lines = 1.0;
        }
        text(out, theme, [l.body[0], l.body[1]], l.body[2], s, &t, d, Align::Start);
    }
}

/// 一枚图标画在 rect 正中、边长取 rect 的宽：主题 [doodle.<名>] 的线描（同 kb-ui 控件里的图标，kb-scene doodle.rs），线宽取 [ui.icon]。
/// 不经 kb-ui：角注的图标比界面图标小（[ui.inbox_meta] size[0]），还要和卡一起进飞走的那一层。
pub fn icon_prims(out: &mut Vec<Prim>, theme: &Theme, icon: Icon, rect: Rect, color: kb_scene::draw::Color, d: f32) {
    let Some(doodle) = theme.doodle.get(icon.doodle()) else { return };
    let size = rect[2] - rect[0];
    let ink = kb_scene::doodle::Ink { ink: color, paper: color, tint: None, width: theme.ui_style("icon", &[]).stroke.width * d };
    kb_scene::doodle::paint(out, doodle, [rect[0], (rect[1] + rect[3] - size) / 2.0], size, &ink);
}
