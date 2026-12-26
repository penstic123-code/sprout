//! 一个节点能拿出来的内容槽（design/visual.md 5.2a）：标题、副标题、正文、清单、图片、来源、公式、数量。
//! 功能提供内容，皮肤决定排哪些。笔记只有标题和正文两段文字，其余的槽从正文的 Markdown 块（kb_domain::markdown）里认：
//!   任务项 `- [ ] 项` / `- [x] 项` → 清单；单独一段 `$$ 式子 $$` → 公式；单独成段的图片 → 图片；`— 出处` 开头的段 → 来源；
//!   正文前头整段斜体 → 副标题；包含的子节点数 → 数量。其余的块去掉标记排成正文，列表项留个记号。
//! 也从普通文字里认（不加新语法）：标题或正文写着日期 → 底部元信息行的小日期。

use std::{ops::Range, sync::Arc};

use kb_domain::{Id, Mentions, markdown::{self, Block, Kind, Mark, Run}, media::Media};

use crate::draw::Span;

mod reflow;
pub use reflow::{pasted_title_repeats, split_pasted_prose};

/// 正文里的链接：双链 `[[...]]`（原文目标字符串，目标节点 Id 由 basis.rs 解析），或自动认出的关键词（auto，目标已知、target 空）。
/// 两种点了都跳到那张卡；样子不同：双链是字色下划线（spans 里），关键词是更淡的一道（画的时候按主题 [global] mention 加）。
#[derive(Clone, Debug)]
pub struct BodyLink {
    pub range: Range<usize>,
    pub target: String,
    pub node: Option<Id>,
    pub auto: bool,
}

pub struct Content {
    /// 正文已经包含由首行生成的标题。近看只排一次，远看仍用短标题导航。
    pub(crate) repeated_title: bool,
    pub title: String,
    pub sub: String,
    pub body: String,
    /// 正文里的加粗、斜体、双链下划线（body 的字节范围）：和编辑页同一份映射（`styled`），卡上和页上看着一样。
    pub body_spans: Vec<Span>,
    /// 正文里的双链目标与字节范围（由 basis.rs 解析目标节点 Id，卡面近看点击跳转用，design/map.md 第 5 节）。
    pub body_links: Vec<BodyLink>,
    pub items: Vec<(String, bool)>,
    /// 有图片行（有就排图片槽）。
    pub image: bool,
    /// 图片在知识库里的相对路径（kb_domain::media::path）；网址这类不在库里的是 None，只留图位。
    pub image_src: Option<Arc<str>>,
    /// 图的宽 / 高（basis.rs 按 `image_src` 查文件头填）：知道了图片槽就按它定高，整张图不裁；None 时按 [photo] ratio。
    pub aspect: Option<f32>,
    /// 录音、视频文件在知识库里的相对路径：不当图片解码。视频照样排图片槽（封面帧还没有，画空图位），录音不排；
    /// 录音卡的波形、播放进度按它查（skins/wave.rs），双击放 / 打开也按它找文件。
    pub media: Option<Arc<str>>,
    pub source: String,
    pub formula: String,
    pub count: String,
    /// 写着的第一个日期，排成"月.日"（照片卡页脚右边的角注）；空就是没有。
    pub date: String,
    /// 连着的关系线条数（已确认、不含包含；卡页脚的链接图标 + 数），先写成字（画的时候不每帧格式化）；空 = 没有线。
    /// 由 basis.rs 按快照填，parse 不知道。
    pub links: String,
    /// 功能的显示名（笔记是空：页脚不写）；由 basis.rs 按快照和主题填，parse 不知道。
    pub kind: String,
    /// 锁住了（笔记属性 `locked: true`，kb_domain::prop::LOCKED）：选中框换淡墨 + 小锁（marks.rs）。
    pub locked: bool,
    /// 已加进闪卡（kb_domain::deck::mark == Card）：白板上卡片底下多露一张卡边（T5，node.rs）。
    pub flash: bool,
    /// 编辑页上画的笔迹（点相对挂点，挂在哪一块也认好了），卡上按挂着的块在摘录里的位置缩着画（card_ink.rs）；由 basis.rs 按快照填，parse 不知道。
    pub ink: Vec<crate::card_ink::Line>,
    /// 正文里每块（含空行块）在 `body` 里从第几个字节起：（笔记里第几块，字节）；文末的空行块是 `body.len() + 1`。卡上的笔迹按挂着的那块定位（card_ink.rs）。
    pub starts: Vec<(usize, usize)>,
    /// 正在编辑的卡面（`typing`）：标题、正文两槽都排（空的也占一行，输入框盖在上面），大标题不放大。
    pub editing: bool,
}

/// 摘进卡面正文的一块：它在笔记里是第几块、排好的字、前面隔着的空行块（`Kind::Gap`，第几块、共几行）。
struct Part<'a> {
    index: usize,
    block: &'a Block,
    text: String,
    spans: Vec<Span>,
    links: Vec<BodyLink>,
    gap: Option<(usize, usize)>,
}

impl Content {
    /// 远看写在卡上的那一行字：标题；没有标题的卡（引文）写正文第一行，中间档不留空白的纸（样张同）。
    pub fn far_title(&self) -> &str {
        if self.title.is_empty() { self.body.lines().next().unwrap_or("") } else { self.title.as_str() }
    }

    /// 纯文字的卡（没有图、清单、公式）：没拉过宽时随字变宽（fit.rs `grown_width`）。
    pub fn grows(&self) -> bool {
        !self.image && self.items.is_empty() && self.formula.is_empty()
    }

    /// 编辑中的卡面：输入框里还没保存的字。纯文字卡的正文就是框里的原字（框里看到什么就排什么，不按 Markdown 摘），
    /// 每个空行（含末尾刚回车出来的那行、没写正文时标题下的那行）都占一行——空行写成一个空格，折行（measure）就不把它当首尾空行丢掉。
    /// 卡面上和字无关的几样（链接数、子卡数、锁、闪卡、图的比例）取 old（白板上现有的）。
    pub fn typing(title: &str, body: &str, old: Option<&Content>) -> Content {
        let mut c = Content::card(title, body, 0, None, false);
        if c.grows() {
            c.body = body.split('\n').map(|l| if l.is_empty() { " " } else { l }).collect::<Vec<_>>().join("\n");
            (c.sub, c.source) = (String::new(), String::new());
            c.body_spans.clear();
            c.body_links.clear();
        }
        if let Some(old) = old {
            c.count.clone_from(&old.count);
            c.links.clone_from(&old.links);
            (c.locked, c.flash, c.aspect) = (old.locked, old.flash, old.aspect);
        }
        c.editing = true;
        c
    }

    /// children：这个节点包含的子节点数，0 表示不显示数量。
    pub fn parse(title: &str, body: &str, children: usize) -> Self {
        Self::linked(title, body, children, None)
    }

    /// 同 parse，再认出正文里别的卡的标题（自动链接，kb-domain mention.rs）；auto 是（规则，这张卡自己：不链自己）。
    pub fn linked(title: &str, body: &str, children: usize, auto: Option<(&Mentions, Id)>) -> Self {
        Self::card(title, body, children, auto, true)
    }

    pub(crate) fn card(title: &str, body: &str, children: usize, auto: Option<(&Mentions, Id)>, reflow: bool) -> Self {
        let mut c = Content {
            repeated_title: false,
            title: title.to_string(),
            sub: String::new(),
            body: String::new(),
            body_spans: Vec::new(),
            body_links: Vec::new(),
            items: Vec::new(),
            image: false,
            image_src: None,
            aspect: None,
            media: None,
            source: String::new(),
            formula: String::new(),
            count: if children > 0 { format!("{children} 张卡") } else { String::new() },
            date: date(title).or_else(|| date(body)).unwrap_or_default(),
            links: String::new(),
            kind: String::new(),
            locked: false,
            flash: false,
            ink: Vec::new(),
            starts: Vec::new(),
            editing: false,
        };
        let blocks = markdown::parse(body);
        let mut rest: Vec<Part> = Vec::new();
        // 空行块攒着，下一块摘进正文时带上；文末的空行卡面上不留（卡面不留尾行）。
        let mut gap: Option<(usize, usize)> = None;
        for (index, b) in blocks.iter().enumerate() {
            match &b.kind {
                Kind::Item { task: Some(done), .. } => c.items.push((b.plain(), *done)),
                Kind::Image { dest } => {
                    let src = kb_domain::media::path(dest).map(Arc::<str>::from);
                    match src.as_deref().and_then(Media::of) {
                        Some(Media::Audio) => c.media = src,
                        Some(Media::Video) => (c.image, c.media) = (true, src),
                        _ => (c.image, c.image_src) = (true, src),
                    }
                }
                // 空行块：卡面上也留 n 个空行（超出卡高的照常截掉，卡不会因它变高）。
                Kind::Gap { lines } => gap = Some(gap.map_or((index, *lines), |(i, n)| (i, n + lines))),
                Kind::Rule => {}
                // 段落里按行认：副标题、来源、公式各占一行，常和正文写在同一段（`*label*\n正文`、`引文\n— 出处`）。
                Kind::Para | Kind::Quote => {
                    let mut kept: Vec<Run> = Vec::new();
                    let mut source = body[b.src.clone()].lines();
                    let mut previous = None;
                    for mut line in b.lines() {
                        let raw = source.next().unwrap_or_default();
                        let prior = previous.take();
                        let text: String = line.iter().map(|r| r.text.as_str()).collect();
                        match line.as_slice() {
                            [Run { mark: Mark::Math { display: true }, text: f }] => c.formula = f.trim().to_string(),
                            [Run { mark: Mark::Emph, text: sub }] if c.sub.is_empty() && rest.is_empty() && kept.is_empty() => c.sub = sub.clone(),
                            _ => match text.strip_prefix("— ").or_else(|| text.strip_prefix("-- ")) {
                                Some(src) => c.source = src.to_string(),
                                None => {
                                    let prose = reflow && b.kind == Kind::Para;
                                    if prose {
                                        reflow::spaces(&mut line);
                                    }
                                    if !kept.is_empty() {
                                        let join = if prose && prior.is_some_and(|s| reflow::continues(s, raw)) {
                                            reflow::separator(&kept, &line)
                                        } else {
                                            "\n"
                                        };
                                        if !join.is_empty() {
                                            kept.push(Run { mark: Mark::Plain, text: join.into() });
                                        }
                                    }
                                    kept.extend(line);
                                    previous = Some(raw);
                                }
                            },
                        }
                    }
                    if !kept.is_empty() {
                        let (text, spans, links) = styled_with_links(body, &kept, auto);
                        rest.push(Part { index, block: b, text, spans, links, gap: gap.take() });
                    }
                }
                _ => {
                    let (text, spans, links) = line(body, b, auto.filter(|_| matches!(b.kind, Kind::Heading(_) | Kind::Item { .. })));
                    rest.push(Part { index, block: b, text, spans, links, gap: gap.take() });
                }
            }
        }
        // 块间照原文：隔着空行的留一行空。
        for (i, Part { index, block, text, spans, links, gap }) in rest.iter().enumerate() {
            if i > 0 {
                c.body.push_str(if gap.is_some() || markdown::blank_between(body, rest[i - 1].block, block) { "\n\n" } else { "\n" });
                // 空行块从"段间那一行空"的下一行起占 n 行。
                if let Some((at, lines)) = *gap {
                    c.starts.push((at, c.body.len()));
                    c.body.push_str(&"\n".repeat(lines));
                }
            }
            let at = c.body.len();
            c.starts.push((*index, at));
            c.body.push_str(text);
            c.body_spans.extend(spans.iter().map(|s| Span { range: s.range.start + at..s.range.end + at, ..s.clone() }));
            c.body_links.extend(links.iter().map(|l| BodyLink { range: l.range.start + at..l.range.end + at, ..l.clone() }));
        }
        // 文末的空行块：起在最后一行字下面空一行处，记成超出正文一格（block_rows 认这个）；卡面正文不写尾行。
        if let Some((at, _)) = gap {
            c.starts.push((at, c.body.len() + 1));
        }
        // 粘贴时用首行生成的检索标题可能只是半句话。已接回正文时，预览不重复画一遍。
        c.repeated_title = reflow && !c.body.is_empty() && pasted_title_repeats(title, body);
        c
    }
}
/// 正文里的一块排成文字（带行内样式与双链）：列表项按层级缩进、前面留"•"或序号，其余只留字。
fn line(body: &str, b: &Block, auto: Option<(&Mentions, Id)>) -> (String, Vec<Span>, Vec<BodyLink>) {
    let (text, spans, links) = styled_with_links(body, &b.runs, auto);
    match b.kind {
        Kind::Item { depth, number, .. } => {
            let mark = number.map_or("•".to_string(), |n| format!("{n}."));
            let lead = format!("{}{mark} ", "  ".repeat(depth as usize));
            let n = lead.len();
            (
                lead + &text,
                spans.into_iter().map(|s| Span { range: s.range.start + n..s.range.end + n, ..s }).collect(),
                links.into_iter().map(|l| BodyLink { range: l.range.start + n..l.range.end + n, ..l }).collect(),
            )
        }
        Kind::Table => {
            if let Some((headers, rows)) = markdown::table_cells(&text) {
                let join_row = |cells: &[Vec<Run>]| cells.iter().map(|c| c.iter().map(|r| r.text.as_str()).collect::<String>()).collect::<Vec<_>>().join(" · ");
                let mut lines = vec![join_row(&headers)];
                lines.extend(rows.iter().map(|r| join_row(r)));
                (lines.join("\n"), Vec::new(), Vec::new())
            } else {
                (text, spans, links)
            }
        }
        _ => (text, spans, links),
    }
}

/// 行内片段 → 纯文字 + 行内样式 + 双链范围（auto 给了再加认出的关键词）。
fn styled_with_links(body: &str, runs: &[Run], auto: Option<(&Mentions, Id)>) -> (String, Vec<Span>, Vec<BodyLink>) {
    let mut s = String::new();
    let mut spans = Vec::new();
    let mut links = Vec::new();
    for r in runs {
        let at = s.len();
        s.push_str(&r.text);
        let bold = matches!(r.mark, Mark::Strong | Mark::StrongEmph);
        let italic = matches!(r.mark, Mark::Emph | Mark::StrongEmph | Mark::Math { .. });
        let underline = matches!(r.mark, Mark::Wiki(_) | Mark::Link(_));
        let strike = matches!(r.mark, Mark::Strike);
        let mono = matches!(r.mark, Mark::Code | Mark::Math { .. });
        if bold || italic || underline || strike || mono {
            spans.push(Span { range: at..s.len(), bold, italic, underline, strike, mono, color: None, bg: None, line: None });
        }
        if let Mark::Wiki(ref orig) = r.mark
            && let Some(target) = body.get(orig.clone()).filter(|t| !t.is_empty())
        {
            links.push(BodyLink { range: at..s.len(), target: target.to_string(), node: None, auto: false });
        }
    }
    if let Some((m, own)) = auto {
        links.extend(m.in_runs(runs, Some(own)).into_iter().map(|(range, node)| BodyLink { range, target: String::new(), node: Some(node), auto: true }));
    }
    (s, spans, links)
}

/// 行内片段 → 纯文字 + 行内样式：加粗、斜体、删除线、等宽（代码/公式）、下划线（双链/链接）。卡片正文和编辑页共用这一份。
pub fn styled(runs: &[Run]) -> (String, Vec<Span>) {
    let (s, spans, _) = styled_with_links("", runs, None);
    (s, spans)
}

/// 文字里第一个日期 → "月.日"。认 2026-11-24、2026/11/24、2026.11.24、11月24日 四种写法；月日不合理的不算。
pub fn date(text: &str) -> Option<String> {
    let cs: Vec<char> = text.chars().collect();
    let num = |i: usize| -> (u32, usize) {
        let mut j = i;
        while j < cs.len() && cs[j].is_ascii_digit() && j - i < 4 {
            j += 1;
        }
        (cs[i..j].iter().collect::<String>().parse().unwrap_or(0), j - i)
    };
    let ok = |m: u32, d: u32| (1..=12).contains(&m) && (1..=31).contains(&d);
    let mut i = 0;
    while i < cs.len() {
        // 数字串只从开头认，不从中间截。
        if !cs[i].is_ascii_digit() || (i > 0 && cs[i - 1].is_ascii_digit()) {
            i += 1;
            continue;
        }
        let (a, la) = num(i);
        let sep = cs.get(i + la).copied();
        if la == 4 && matches!(sep, Some('-' | '/' | '.')) && cs.get(i + la + 1).is_some_and(|c| c.is_ascii_digit()) {
            let (m, lm) = num(i + la + 1);
            if lm <= 2 && cs.get(i + la + 1 + lm) == sep.as_ref() && cs.get(i + la + 2 + lm).is_some_and(|c| c.is_ascii_digit()) {
                let (d, ld) = num(i + la + 2 + lm);
                if ld <= 2 && ok(m, d) {
                    return Some(format!("{m}.{d}"));
                }
            }
        }
        if la <= 2 && sep == Some('月') && cs.get(i + la + 1).is_some_and(|c| c.is_ascii_digit()) {
            let (d, ld) = num(i + la + 1);
            if ld <= 2 && matches!(cs.get(i + la + 1 + ld), Some('日' | '号')) && ok(a, d) {
                return Some(format!("{a}.{d}"));
            }
        }
        i += la;
    }
    None
}
