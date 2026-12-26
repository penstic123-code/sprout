//! 卡面（收集盒页、托盘、白板目录共用）：一张卡的版面和画法（ui-redesign.md「收集盒规矩」卡、角注行、去处色签、语音 / 照片 / 附件、便签、白板几行）。
//! 版面只有一个函数 `layout`：卡高和卡里每一块的矩形一起算，摆放（place.rs 排列要卡高）和画（`draw`）都用它，量的和画的不会对不上。
//! 画法小件（样式、面、字、量宽）在 paint.rs，各页共用。

use std::{collections::HashMap, hash::Hash, sync::Arc};

use kb_domain::{Id, Snapshot};
use kb_scene::{
    content::Content,
    decor,
    draw::{Align, Prim, Rect},
    frame,
    node::NodeView,
    skins::Sound,
    surface,
};
use kb_theme::{Lod, NodeStyle, Skin, Theme};
use kb_ui::Icon;

use crate::card_looks::Looks;
use crate::inbox_page::{Board, Item};
use crate::{measure::Measure, paint::{raised, rows, sheet, style, text, title, width}};

/// 无标题卡的短摘要：取正文首行清洗（去掉引用/标题/列表符号）并截断。
fn snippet_line(body: &str) -> Option<String> {
    let line = body
        .lines()
        .map(|l| l.trim().trim_start_matches(['>', '#', '-', '*', '+']).trim())
        .find(|l| !l.is_empty() && !l.starts_with("!["))?;
    let max_chars = 20;
    let mut out = String::new();
    for (i, ch) in line.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    (!out.is_empty()).then_some(out)
}

/// 复习和对话上的引用都能认出没有标题的摘录。
pub fn chip_title(n: &kb_domain::Node) -> String {
    let title = n.title.trim();
    if !title.is_empty() { return title.to_owned(); }
    snippet_line(&n.body).unwrap_or_else(|| {
        if n.body.trim_start().starts_with("![") { "图片".to_string() } else { "未命名卡片".to_string() }
    })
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
    /// 角注行的整行（悬停钮摆它右端）；行里没东西（普通文字卡）高为 0。
    pub row: Rect,
    /// 角注行：图标（只有附件类有）、日期字的左上角（只有 dated 有）、去处（色签 + 名字，整块是按钮）、色签、名字的左上角。
    pub icon: Rect,
    pub date: [f32; 2],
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
    /// 以下是排版时一次算好、画时只摆的字：标题每行的字宽（荧光笔条，和卡高同一次折行）、日期字、"n 张"、标题的解析结果。
    pub title_rows: Arc<[f32]>,
    pub day: Arc<str>,
    pub count_text: Arc<str>,
    pub content: Option<Arc<Content>>,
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
            row: mv(self.row),
            icon: mv(self.icon),
            date: if self.date == [0.0; 2] { self.date } else { pt(self.date) },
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
            title_rows: self.title_rows.clone(),
            day: self.day.clone(),
            count_text: self.count_text.clone(),
            content: self.content.clone(),
        }
    }
}

/// 卡版面缓存的键：数据、主题、像素比、列宽（物理像素）、卡带不带日期、是不是托盘小卡。变了整份重排。
#[derive(Clone, Copy, PartialEq)]
pub struct LayoutKey {
    pub serial: u64,
    pub theme: u64,
    pub dpr: u32,
    pub col: u32,
    pub dated: bool,
    pub tray: bool,
}

/// 卡版面缓存（收集盒页、托盘共用同一个）：键不变，每个条目只排一次；只有露过面的条目才排。
pub struct Layouts<K> {
    key: Option<LayoutKey>,
    map: HashMap<K, Layout>,
}

impl<K> Default for Layouts<K> {
    fn default() -> Self {
        Self { key: None, map: HashMap::new() }
    }
}

impl<K: Hash + Eq> Layouts<K> {
    /// 键和上次不同就清空（条目的下标可能全挪了）。
    pub fn fit(&mut self, key: LayoutKey) {
        if self.key != Some(key) {
            self.key = Some(key);
            self.map.clear();
        }
    }

    pub fn clear(&mut self) {
        self.key = None;
        self.map.clear();
    }

    /// 取 k 的版面，没排过就用 make 排一次。
    pub fn get_or(&mut self, k: K, make: impl FnOnce() -> Layout) -> &Layout {
        self.map.entry(k).or_insert_with(make)
    }

    pub fn get(&self, k: &K) -> Option<&Layout> {
        self.map.get(k)
    }
}

/// 部件 base；托盘里的小卡再叠上它的 `_tray` 变体（卡 2 行正文 + 最高、照片 / 白板缩略矮一截，ui-redesign.md「白板托盘规矩」）。
fn skin(base: &str, tray: bool) -> &'static [&'static str] {
    match (base, tray) {
        ("inbox_card", false) => &["inbox_card"],
        ("inbox_card", true) => &["inbox_card", "inbox_card_tray"],
        ("inbox_photo", false) => &["inbox_photo"],
        ("inbox_photo", true) => &["inbox_photo", "inbox_photo_tray"],
        (_, false) => &["inbox_board"],
        (_, true) => &["inbox_board", "inbox_board_tray"],
    }
}

/// 卡面样式层：卡 + 托盘变体 + 悬停浮起。
fn card_parts(tray: bool, hover: bool) -> &'static [&'static str] {
    match (tray, hover) {
        (false, false) => &["inbox_card"],
        (false, true) => &["inbox_card", "inbox_card_hover"],
        (true, false) => &["inbox_card", "inbox_card_tray"],
        (true, true) => &["inbox_card", "inbox_card_tray", "inbox_card_hover"],
    }
}

/// 宽 cw 的一张卡的版面（卡左上角在原点）。tray：白板托盘里的小卡，卡高不超过 `[ui.inbox_card_tray]` size[1]。
/// dated：角注行带日期（卡不在日期标题下面时，见 `Paint::dated`）。
pub fn layout(theme: &Theme, m: &mut Measure, w: &What, cw: f32, d: f32, tray: bool, dated: bool) -> Layout {
    let (card, meta, dest) = (style(theme, skin("inbox_card", tray), None), style(theme, &["inbox_meta"], None), style(theme, &["inbox_dest"], None));
    let pad = card.padding * d;
    let inner = cw - 2.0 * pad;
    let (x0, x1) = (pad, cw - pad);
    let mut l = Layout::default();
    // 角注行：左图标（附件类才有）+ 日期（dated 才有），右去处（色签 + 区域名）。三样都没有就没有这一行（普通文字卡）。
    let (has_icon, has_dest) = (shape(w) != Shape::Plain, matches!(w, What::Card(Item { dest: Some(_), .. })));
    let shown = has_icon || dated || has_dest;
    let row = meta.size[1] * d;
    let ic = meta.size[0] * d;
    let mid = |h: f32| pad + (row - h) / 2.0;
    let tl = meta.title.line(d);
    l.row = [x0, pad, x1, pad + if shown { row } else { 0.0 }];
    let mut left = x0;
    if has_icon {
        l.icon = [x0, mid(ic), x0 + ic, mid(ic) + ic];
        left = l.icon[2] + meta.padding * d;
    }
    if dated {
        l.date = [left, mid(tl)];
        l.day = day(w.ts()).into();
    }
    if let What::Card(i) = w {
        l.content = Some(Arc::new(Content::parse(&i.title, "", 0)));
    }
    if let What::Card(Item { dest: Some(to), .. }) = w {
        let nw = width(m, theme, &to.name, &dest.title) * d;
        let (chh, gap) = (dest.size[1] * d, dest.padding * d);
        let left = x1 - nw - 2.0 * gap;
        l.chip = [left, mid(chh), x1, mid(chh) + chh];
        l.dest_name = [left + gap, mid(tl)];
        l.dest = [left - gap, pad, x1 + gap, pad + row];
    }
    let mut y = if shown { pad + row + card.band * d } else { pad };
    let (ts, bs) = (card.title, card.body);
    let title = |m: &mut Measure, l: &mut Layout, y: &mut f32, s: &str| {
        let r = rows(m, theme, s, &ts, inner, d);
        if !r.is_empty() {
            l.title = [x0, *y, inner];
            *y += r.len() as f32 * ts.line(d) + card.band * d;
            l.title_rows = r.into();
        }
    };
    match shape(w) {
        Shape::Board | Shape::Photo => {
            let part = if shape(w) == Shape::Board { "inbox_board" } else { "inbox_photo" };
            let name = match w {
                What::Board(b) => b.name.as_str(),
                What::Card(i) => theme.shown_title(&i.title).0,
            };
            let mut h = style(theme, skin(part, tray), None).size[1] * d;
            if tray {
                // 托盘一行有高度上限：缩略只占标题和边距之后剩下的，标题才不会被面板下沿切掉。
                let room = card.size[1] * d - y - 2.0 * pad - rows(m, theme, name, &ts, inner, d).len() as f32 * ts.line(d);
                h = h.min(room.max(0.0));
            }
            l.bleed = [0.0, y, cw, y + h];
            y += h + pad;
            let top = y;
            title(m, &mut l, &mut y, name);
            if let What::Board(b) = w {
                let minor = style(theme, &["inbox_board"], None).minor;
                let nx = x0 + (width(m, theme, name, &card.title) * d).min(inner) + card.band * d;
                l.count = [nx, top + (card.title.line(d) - minor.line(d)) / 2.0];
                l.count_text = format!("{} 张", b.count).into();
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
                title(m, &mut l, &mut y, theme.shown_title(&i.title).0);
            }
            let [tw, thh] = th.size.map(|v| v * d);
            l.thumb = [x0, y, x0 + tw, y + thh];
            // 文件名在缩略右边，竖着居中（借正文那一格画）。
            let bl = bs.line(d);
            l.body = [l.thumb[2] + th.padding * d, y + (thh - bl) / 2.0, x1 - l.thumb[2] - th.padding * d];
            y += thh + card.band * d;
        }
        Shape::Plain => {
            if let What::Card(i) = w {
                title(m, &mut l, &mut y, theme.shown_title(&i.title).0);
            }
        }
    }
    // 正文：普通卡、便签的正文头，语音的转写（附件的文件名上面已经摆好）。
    if let What::Card(i) = w
        && matches!(shape(w), Shape::Plain | Shape::Audio)
    {
        let n = rows(m, theme, &i.text, &bs, inner, d).len();
        if n > 0 {
            l.body = [x0, y, inner];
            y += n as f32 * bs.line(d) + card.band * d;
        }
    }
    // 最后一块下面多加的那个 band 换成内边距；出血下面没有字时，出血下留一个内边距就收。
    let bottom = if l.bleed != [0.0; 4] && l.title == [0.0; 3] { l.bleed[3] + pad } else { y - card.band * d + pad };
    let bottom = if tray { bottom.min(card.size[1] * d) } else { bottom };
    l.rect = [0.0, 0.0, cw, bottom];
    l
}

/// 记录日期的写法：几月几日（本地时间）。角注不写钟点：钟点对"回头翻"没用。
fn day(ts: i64) -> String {
    crate::dates::local(ts).map_or_else(String::new, |t| crate::dates::md(t.date_naive()))
}

/// 波形第 k 根的高（0–1）：按卡 id 和 k 哈希定，每次画都一样，不随机（真波形以后从录音探测接）。
fn bar(id: Id, k: usize) -> f32 {
    let h = kb_domain::fnv64_parts(&[&id.0.to_le_bytes(), &(k as u64).to_le_bytes()]);
    ((h >> 20) % 1000) as f32 / 1000.0
}

/// 每帧画一张卡要的：快照（用来取卡片在架子/白板上的实例样式覆盖）、版面（已挪到位）、悬停没有、去处的区域色板名、现在（Unix 秒）。
pub struct Paint<'a> {
    pub snap: &'a Snapshot,
    /// 实例样式覆盖的缓存（页面持有，每帧先 `sync`）。
    pub looks: &'a Looks,
    pub l: &'a Layout,
    pub hover: bool,
    pub tint: Option<&'a str>,
    pub tray: bool,
    /// 角注带不带日期：卡不在日期标题下面时（主题视图、白板目录、托盘）带，在日期标题下面（收集盒时间视图）不带。
    pub dated: bool,
    /// 去处色签被指着时垫的一层底（过渡中的当前色）；签不是钮时 None。
    pub chip: Option<kb_scene::draw::Color>,
}

/// 取出卡片在白板上的样式和皮肤（有架子实例或白板实例就带上它的 `style_override`，颜色、卡面材质、边框、装饰和白板一致）。
fn card_look<'a>(snap: &Snapshot, looks: &Looks, theme: &'a Theme, it: &Item, card: &NodeStyle, rect: Rect, d: f32) -> (NodeStyle, &'a Skin) {
    let node = snap.nodes.get(&it.id);
    let own = looks.of_card(snap, theme, it.id);
    let look = theme.look(Lod::Card, &it.kind, &[], own.as_ref(), node.map(|n| n.status.word()), &[]);
    let mut ns = look.style;
    if ns.fill.0[3] <= 0.0 {
        ns.fill = card.fill;
    }
    ns.size = [(rect[2] - rect[0]) / d, (rect[3] - rect[1]) / d];
    ns.scale = 1.0;
    ns.fixed = 1.0;
    ns.lift = 0.0;
    ns.opacity = 1.0;
    ns.shadow = card.shadow;
    ns.shadow2 = card.shadow2;
    (ns, look.skin)
}

/// 画一张卡（T10：单卡与白板共用白板卡的纸面、卡面纹理、边框、装饰与标题荧光笔）。
pub fn draw(out: &mut Vec<Prim>, theme: &Theme, w: &What, p: &Paint, d: f32) {
    let l = p.l;
    let card = style(theme, card_parts(p.tray, p.hover), None);
    // 悬停时整张往上浮（影随高度变），里面的东西一起挪。
    let l = &l.at(raised(l.rect, &card, d));
    let meta = style(theme, &["inbox_meta"], None);
    let (mut title_st, mut body_st, mut meta_title) = (card.title.clone(), card.body.clone(), meta.title.clone());
    let mut hl = card.hl;
    match w {
        What::Card(it) => {
            let (ns, skin) = card_look(p.snap, p.looks, theme, it, &card, l.rect, d);
            // 排版时解析好的标题；闪卡（少数）才另解析一份带 flash 的。
            let flash = p.snap.nodes.get(&it.id).is_some_and(|n| kb_domain::deck::mark(p.snap, n) == Some(kb_domain::deck::Mark::Card));
            let flashed;
            let content = match (&l.content, flash) {
                (Some(c), false) => &**c,
                _ => {
                    let mut c = Content::parse(&it.title, "", 0);
                    c.flash = flash;
                    flashed = c;
                    &flashed
                }
            };
            let view = NodeView {
                style: &ns,
                skin,
                center: [(l.rect[0] + l.rect[2]) / 2.0, (l.rect[1] + l.rect[3]) / 2.0],
                zoom: 1.0,
                dpr: d,
                content,
                kind_name: "",
                sound: Sound::default(),
                theme,
                seed: it.id.seed(),
                editing: false,
                missing: false,
            };
            view.paint_shell(out);
            title_st.color = ns.title.color;
            body_st.color = ns.body.color;
            if ns.tag.color.0[3] > 0.0 {
                meta_title.color = ns.tag.color;
            }
            hl = ns.hl;
            // 标题荧光笔跟去处区域的色（和去处色签同一个色板）；没去处沿用卡面原色。
            if let Some(t) = p.tint {
                theme.tint_heading(&mut hl, t);
            }
        }
        What::Board(_) => {
            sheet(out, l.rect, &card, d);
        }
    }
    if l.icon != [0.0; 4] {
        icon_prims(out, theme, icon(w), l.icon, meta_title.color.0, d);
    }
    if p.dated {
        text(out, theme, l.date, l.rect[2] - l.date[0], &l.day, &meta_title, d, Align::Start);
    }
    if let What::Card(Item { dest: Some(to), .. }) = w {
        let chip = style(theme, &["inbox_dest"], p.tint);
        if let Some(color) = p.chip.filter(|c| c[3] > 0.0) {
            out.push(Prim::Fill { rect: l.dest, radius: chip.radius * d, corner: 1.0, color });
        }
        // 去处标签 = 区域色淡底（@soft）+ 墨色字，和四象限的小签同一条规矩（visual-language.md）。
        out.push(Prim::Fill { rect: l.chip, radius: chip.radius * d, corner: 1.0, color: chip.fill.0 });
        text(out, theme, l.dest_name, l.rect[2] - l.dest_name[0], &to.name, &chip.title, d, Align::Start);
    }
    let radius = card.radius * d;
    if l.bleed != [0.0; 4] {
        // 出血：两边贴到卡边，裁进卡的圆角里；有框实例的白板沿用它原本的白板底色和材质。
        out.push(Prim::Clip { rect: l.rect, radius, corner: card.corner });
        match w {
            What::Board(b) => {
                let own = b.frame.and_then(|fid| p.looks.of_instance(p.snap, theme, fid));
                let look = theme.frame_for(own.as_ref());
                let bg = frame::fill_of(&look, own.as_ref().and_then(|o| o.tint.as_deref()), theme);
                let fill = if bg.0[3] > 0.0 { bg.0 } else { style(theme, &["inbox_board"], None).fill.0 };
                out.push(Prim::Fill { rect: l.bleed, radius: 0.0, corner: 1.0, color: fill });
                let ruler = surface::Ruler { unit: card.body.line(d), origin: [l.bleed[0], l.bleed[1]] };
                surface::paint(out, l.bleed, [0.0, 1.0], &look.surface, ruler, d, 1.0);
            }
            What::Card(_) => {
                let photo = style(theme, &["inbox_photo"], None);
                out.push(Prim::Fill { rect: l.bleed, radius: 0.0, corner: 1.0, color: photo.fill.0 });
                placeholder_icon(out, theme, icon(w), l.bleed, photo.band * d, meta_title.color.0, d);
            }
        }
        out.push(Prim::Unclip);
    }
    if l.thumb != [0.0; 4] {
        let th = style(theme, &["inbox_thumb"], None);
        out.push(Prim::Fill { rect: l.thumb, radius: th.radius * d, corner: 1.0, color: th.fill.0 });
        placeholder_icon(out, theme, icon(w), l.thumb, th.band * d, meta_title.color.0, d);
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
        if hl.mark.0[3] > 0.0 || hl.line > 0.0 {
            // 每行条宽用排版时和卡高同一次折行量好的（l.title_rows）。
            let lh = title_st.line(d);
            for (i, lw) in l.title_rows.iter().enumerate() {
                let lw = *lw;
                decor::line_marks(out, &hl, [l.title[0], lw], [l.title[1] + i as f32 * lh, lh], d, 1.0);
            }
        }
        title(out, theme, [l.title[0], l.title[1]], l.title[2], name, &title_st, d, Align::Start);
        // 白板：名字后面跟"n 张"。
        if matches!(w, What::Board(_)) {
            let board = style(theme, &["inbox_board"], None);
            text(out, theme, l.count, l.rect[2] - l.count[0], &l.count_text, &board.minor, d, Align::Start);
        }
    }
    if l.body != [0.0; 3]
        && let What::Card(i) = w
    {
        let s = if l.thumb != [0.0; 4] { i.file.as_deref().unwrap_or_default() } else { i.text.as_str() };
        let mut t = body_st;
        if l.thumb != [0.0; 4] {
            t.max_lines = 1.0;
        }
        text(out, theme, [l.body[0], l.body[1]], l.body[2], s, &t, d, Align::Start);
    }
}

/// 缩略还没生成：灰块正中垫一枚类型图标（边长 side），免得像坏图。
fn placeholder_icon(out: &mut Vec<Prim>, theme: &Theme, icon: Icon, in_rect: Rect, side: f32, color: kb_scene::draw::Color, d: f32) {
    let c = [(in_rect[0] + in_rect[2]) / 2.0, (in_rect[1] + in_rect[3]) / 2.0];
    icon_prims(out, theme, icon, [c[0] - side / 2.0, c[1] - side / 2.0, c[0] + side / 2.0, c[1] + side / 2.0], color, d);
}

/// 一枚图标画在 rect 正中、边长取 rect 的宽：主题 [doodle.<名>] 的线描（同 kb-ui 控件里的图标，kb-scene doodle.rs），线宽取 [ui.icon]。
/// 不经 kb-ui：角注的图标比界面图标小（[ui.inbox_meta] size[0]），还要和卡一起进飞走的那一层。
pub fn icon_prims(out: &mut Vec<Prim>, theme: &Theme, icon: Icon, rect: Rect, color: kb_scene::draw::Color, d: f32) {
    let Some(doodle) = theme.doodle.get(icon.doodle()) else { return };
    let size = rect[2] - rect[0];
    let ink = kb_scene::doodle::Ink { ink: color, paper: color, tint: None, width: theme.ui_style("icon", &[]).stroke.width * d };
    kb_scene::doodle::paint(out, doodle, [rect[0], (rect[1] + rect[3] - size) / 2.0], size, &ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixed_cjk_english_lines_uses_real_wrapping() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let card = style(&theme, &["inbox_card"], None);
        let mut m = Measure::default();
        let d = 1.0;
        let word = "configuration";
        let ww = width(&mut m, &theme, word, &card.body);
        // 选行宽为 1.45 个长词宽：前缀 + 两个长词总宽约 2.6w (< 2 * 1.45w)，宽度估算只算 2 行，
        // 但英文按词折行会让前缀和两个词各占一行（共 3 行）。
        let inner = ww * 1.45;
        let cw = inner + 2.0 * card.padding * d;
        let text = format!("中文前缀 {word} {word}");
        let est = (width(&mut m, &theme, &text, &card.body) * d / inner).ceil().clamp(1.0, card.body.max_lines.max(1.0));
        let real = rows(&mut m, &theme, &text, &card.body, inner, d).len() as f32;
        assert!(real > est, "真实折行数 {real} 应大于宽度估算 {est}，避免中英混排少算行");
        // 同理，卡版面高度应随真实行数增长（至少包含 real 行正文）。
        let item = Item { id: Id(1), title: String::new(), kind: "note".into(), ts: 0, text, file: None, dest: None, tint: None };
        let l = layout(&theme, &mut m, &What::Card(&item), cw, d, false, false);
        let body_bottom = l.body[1] + real * card.body.line(d);
        assert!(l.height() >= body_bottom, "卡高 {} 应容纳真实 {} 行正文底沿 {}", l.height(), real, body_bottom);
    }

    #[test]
    fn highlight_rows_come_from_the_same_wrap_as_card_height() {
        let theme = kb_theme::load(&[]).expect("内置主题");
        let card = style(&theme, &["inbox_card"], None);
        let mut m = Measure::default();
        let d = 1.0;
        let word = "configuration";
        let inner = width(&mut m, &theme, word, &card.title) * 1.45;
        let cw = inner + 2.0 * card.padding * d;
        let title = format!("中文前缀 {word} {word}");
        let item = Item { id: Id(1), title: title.clone(), kind: "note".into(), ts: 0, text: String::new(), file: None, dest: None, tint: None };
        let l = layout(&theme, &mut m, &What::Card(&item), cw, d, false, false);
        let n = rows(&mut m, &theme, theme.shown_title(&title).0, &card.title, inner, d).len() as f32;
        assert_eq!(l.title_rows.len() as f32, n, "荧光笔条数应等于卡高按的折行数");
        assert!(l.title_rows.iter().all(|w| *w <= inner + 0.01), "条宽不超过标题宽");
    }
}
