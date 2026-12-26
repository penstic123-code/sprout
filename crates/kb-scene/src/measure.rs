//! 折行：按字号估宽度、折行、超出最大行数时末尾加省略号。规则同实验室 lab/archive/old-canvas/text.js
//! （中文逐字可断、西文按词断、句号逗号不放行首）。
//! 场景层不碰字体文件，所以宽度按字符类别估（中日韩全角 1 个字号宽，西文按常见字体的平均宽度），
//! 估得略宽，渲染器拿到折好的行不会再折。排出的行数决定内容槽的高度，所以槽的排版在这里就定了。
//! 字距（tr，em）和画的时候同一个值（draw::Text.tracking）：每个字多 tr 个字号宽，不加的话中文字正好一字号宽，
//! 估的就比画的窄，渲染器会多折一行、被行数截掉。
//! 折行结果按参数记住（memo.rs）：白板每帧重画每张卡，同一段字一帧帧折出来都一样。

use std::{
    cell::RefCell,
    hash::{DefaultHasher, Hash, Hasher},
    rc::Rc,
};

use crate::memo::Memo;

/// 折好的几行：引用计数，记住的结果交出去只加计数，不逐行拷字符串。
pub type Lines = Rc<[String]>;

thread_local! {
    /// 每条线程一份：白板在界面线程画，框收不收（space.rs）在后台线程量，各记各的，不用锁。
    static WRAPS: RefCell<Memo<Lines>> = RefCell::default();
}

/// 一个字符大约多宽，单位是字号。
fn em(c: char) -> f32 {
    match c {
        '\u{2E80}'..='\u{9FFF}' | '\u{AC00}'..='\u{D7AF}' | '\u{F900}'..='\u{FAFF}' | '\u{FE30}'..='\u{FE4F}' | '\u{FF00}'..='\u{FFEF}' | '\u{20000}'..='\u{2FFFF}' => 1.0,
        // 省略号在中文字体里是一个全角宽：按西文估窄了，渲染器会把它（连同前一个字，它不放行首）折到看不见的第二行，
        // 标签级的标题就成了"截掉了却没有…"。
        '…' => 1.0,
        ' ' => 0.3,
        'i' | 'l' | 'j' | 't' | 'f' | 'r' | '.' | ',' | ';' | ':' | '!' | '\'' | '|' => 0.34,
        'm' | 'w' | 'M' | 'W' => 0.86,
        'A'..='Z' | '0'..='9' => 0.64,
        'a'..='z' => 0.55,
        _ => 0.62,
    }
}

pub fn width(s: &str, size: f32, tr: f32) -> f32 {
    s.chars().map(|c| em(c) + tr).sum::<f32>() * size
}

/// 宽字（中日韩、全角）：一个字就是一个可断开的单位。
pub fn cjk(c: char) -> bool {
    em(c) >= 1.0
}

/// 不能放在行首的标点（kb-ui 自己断行的聊天消息也用这条）。
pub fn closing(c: char) -> bool {
    "，。、；：！？）》」』”’,.;:!?)".contains(c)
}

/// 切成可断开的小段：宽字一字一段，西文一个词连同后面的空白一段（换行符也当空白）。
/// 白板卡片的折行和 kb-ui 的聊天断行共用这一份，两边断在同样的地方。
pub fn tokens(para: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    let mut last_space = false;
    for (i, c) in para.char_indices() {
        if cjk(c) {
            if let Some(s) = start.take() {
                out.push(&para[s..i]);
            }
            out.push(&para[i..i + c.len_utf8()]);
            last_space = false;
            continue;
        }
        let space = c.is_whitespace();
        // 空白之后来了新词：前一个词（带空白）结束。
        if !space && last_space && let Some(s) = start.take() {
            out.push(&para[s..i]);
        }
        start.get_or_insert(i);
        last_space = space;
    }
    if let Some(s) = start {
        out.push(&para[s..]);
    }
    out
}

/// 整句（不截字）写得进宽 1、高 aspect 的框的最大字号（字号 / 框宽），行数不限、高放得下几行就几行，行高 lh 倍。
/// side：每行另外要留出的宽（字号的几倍，跟着字号缩：框名前后的小签和张数）。
/// 折行只看 宽 / 字号，所以这个比和框多大无关：乘框宽就是字号。在宽 1000 的框里按整数字号二分。
pub fn fit(text: &str, tr: f32, lh: f32, aspect: f32, side: f32) -> f32 {
    const REF: u32 = 1000;
    let max_em = text.chars().map(em).fold(0.0f32, f32::max);
    let ok = |px: u32| {
        let lines = rows_in(REF as f32 * aspect, px as f32, lh);
        let w = REF as f32 - side * px as f32 - 1.0;
        lines > 0
            && w > 0.0
            && (max_em + tr) * (px as f32) <= w
            && wrap(text, px as f32, tr, w, lines + 1).len() <= lines
    };
    let (mut lo, mut hi) = (0, REF);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if mid > 0 && ok(mid) { lo = mid } else { hi = mid - 1 }
    }
    lo as f32 / REF as f32
}

/// 高 h 里放得下几行 px 号、行高 lh 倍的字。
pub fn rows_in(h: f32, px: f32, lh: f32) -> usize {
    (h / (px * lh)).floor() as usize
}

/// 同 `wrap`，折成几行时把行宽收到刚好还是这么多行：各行差不多长（"生活与 / 健康"，不是"生活与健 / 康"）。
/// 放不下、带省略号的照原样（收窄只会更放不下），试缩时也不会接受新冒出省略号的折法。
pub fn balanced(text: &str, size: f32, tr: f32, max_w: f32, max_lines: usize) -> Lines {
    let rows = wrap(text, size, tr, max_w, max_lines);
    let lines = rows.len();
    if lines < 2 || rows.iter().any(|x| x.ends_with('…')) {
        return rows;
    }
    let mut w = width(text, size, tr) / lines as f32;
    while w < max_w {
        let r = wrap(text, size, tr, w, lines + 1);
        let qw = quant(w);
        if r.len() <= lines && r.iter().all(|x| !x.ends_with('…') && width(x, size, tr) <= qw) {
            return r;
        }
        w += size / 2.0;
    }
    rows
}

fn quant(max_w: f32) -> f32 {
    if max_w.is_finite() && max_w > 0.0 { f32::from_bits(max_w.to_bits() & !0x3ff) } else { max_w }
}

/// 折成最多 max_lines 行，max_w 和 size 同一单位。
/// 宽度按字逐个累加（字号单位，乘 size 再比），每个词不拼字符串；行数一超过 max_lines 就停。
/// 累加的顺序和 `width` 对整串求和一样（从左到右），所以断在哪和整串算宽度时一致。
/// 宽先丢掉 f32 尾数的低 10 位（只往小取，相对差约 1/8000）再折、再当键：宽是屏上像素除回缩放倍数算的，
/// 缩放时每帧差几位浮点尾数，按原值当键几乎每帧都不中；往小取，折好的每行仍放得进调用方给的宽（渲染器不会再折）。
pub fn wrap(text: &str, size: f32, tr: f32, max_w: f32, max_lines: usize) -> Lines {
    let w = quant(max_w);
    let mut h = DefaultHasher::new();
    (text, size.to_bits(), tr.to_bits(), w.to_bits(), max_lines).hash(&mut h);
    WRAPS.with_borrow_mut(|m| m.get_or(h.finish(), || wrap_once(text, size, tr, w, max_lines).into()))
}

/// 真正折一次（`wrap` 没记过时）。
fn wrap_once(text: &str, size: f32, tr: f32, max_w: f32, max_lines: usize) -> Vec<String> {
    let ems = |s: &str, from: f32| s.chars().fold(from, |w, c| w + em(c) + tr);
    let mut lines: Vec<String> = Vec::new();
    let mut line: Vec<&str> = Vec::new();
    // 开头结尾的空行不占行：标签级只有一行，标题以换行开头时整张纸条会是空白的。
    'paras: for para in text.trim_matches('\n').split('\n') {
        // 放不下的句号逗号不挂在行尾出头：和渲染器（parley）一样，把它前面那个字一起带到下一行。
        // 挂出头的话这里以为一行放得下，渲染器却会再折一次，多出来的那行被行数截掉，字少了却没有省略号。
        line.clear();
        let mut w = 0.0;
        // 一个词比一整行还宽（一长串数字、网址）：逐字可断，和渲染器（kb-text 的 overflow-wrap: anywhere）、聊天断行（kb-ui flow）一样，不截掉。
        // 词尾空白只有后面还放得下字时才占宽。不能因为分词时附带的空格把整词挤到下一行。
        let fits = |t: &str| ems(t.trim_end(), 0.0) * size <= max_w;
        // 放得下的词整个一段，放不下的逐字一段（不为每个词另开一个 Vec）。
        let units = tokens(para).into_iter().flat_map(|t| {
            let whole = fits(t);
            let chars = (!whole).then(|| t.char_indices().map(move |(i, c)| &t[i..i + c.len_utf8()]));
            whole.then_some(t).into_iter().chain(chars.into_iter().flatten())
        });
        for t in units {
            let next = ems(t, w);
            let visible = t.trim_end();
            if line.is_empty() || next * size <= max_w || visible.is_empty() ||
                (visible.len() < t.len() && ems(visible, w) * size <= max_w) {
                line.push(t);
                w = next;
                continue;
            }
            let carry = if t.chars().next().is_some_and(closing) && line.len() > 1 &&
                line.last().is_some_and(|s| !s.ends_with(char::is_whitespace) && ems(t, ems(s, 0.0)) * size <= max_w) {
                line.pop()
            } else { None };
            let row = line.concat();
            if !row.trim_end().is_empty() {
                lines.push(row.trim_end().to_string());
            }
            if lines.len() > max_lines {
                break 'paras;
            }
            line.clear();
            line.extend(carry.into_iter().chain([t]));
            line[0] = line[0].trim_start();
            w = line.iter().fold(0.0, |w, s| ems(s, w));
        }
        let mut row = line.concat();
        if w * size > max_w {
            row.truncate(row.trim_end().len());
        }
        lines.push(row);
        if lines.len() > max_lines {
            break;
        }
    }
    let cut = lines.len() > max_lines;
    lines.truncate(max_lines);
    // 截掉了后面的行，或者一行本身比宽度长（宽度连一个字都放不下）：截到放得下，补省略号。
    let n = lines.len();
    for (i, line) in lines.iter_mut().enumerate() {
        if (cut && i + 1 == n) || width(line, size, tr) > max_w {
            // 留下最长的、连省略号一起放得下的开头。
            let mut w = 0.0;
            let keep = line.char_indices().find(|&(_, c)| {
                w += em(c) + tr;
                (w + em('…') + tr) * size > max_w
            });
            line.truncate(keep.map_or(line.len(), |(i, _)| i));
            line.push('…');
        }
    }
    lines
}

#[cfg(test)]
mod long_word {
    use super::*;

    #[test]
    fn trailing_spaces_do_not_push_words_or_add_phantom_rows() {
        let rows = wrap("one two three", 10.0, 0.0, 37.5, 8);
        assert_eq!(&*rows, ["one two", "three"]);
        let rows = wrap("甲乙  丙丁  戊己", 10.0, 0.0, 20.0, 8);
        assert_eq!(&*rows, ["甲乙", "丙丁", "戊己"]);
        assert_eq!(&*wrap("甲乙  ", 10.0, 0.0, 20.0, 1), ["甲乙"]);
        assert_eq!(&*wrap("甲 乙\n丙", 10.0, 0.0, 120.0, 8), ["甲 乙", "丙"]);
    }

    /// 卡片正文里没有断点的一长串：逐字折成几行、不截掉（只有行数用完才有省略号）。
    #[test]
    fn breaks_instead_of_cutting() {
        let s = "1232141244444444444444444444444444444444444444";
        let rows = wrap(s, 10.0, 0.0, 80.0, 99);
        assert!(rows.len() > 1);
        assert_eq!(rows.concat(), s);
        assert!(rows.iter().all(|r| width(r, 10.0, 0.0) <= 80.0));
    }

    /// 细长竖框（高远大于宽）里 fit 不能算出比单字还宽的字号，否则每行都会被截成省略号。
    #[test]
    fn tall_narrow_fit_keeps_all_chars_without_ellipsis() {
        let text = "经典模型";
        let rw = 40.0;
        let ratio = fit(text, 0.02, 1.3, 3.5, 0.0);
        let size = ratio * rw;
        let rows = balanced(text, size, 0.02, rw, usize::MAX);
        assert_eq!(rows.concat(), text);
        assert!(rows.iter().all(|r| !r.contains('…')));
    }
}
