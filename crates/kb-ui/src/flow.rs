//! 自己断行：一串带记号的文字（普通 / 粗体 / 代码）按宽度排成几行，每行几段同记号的文字。
//! 宽度由调用方的 Measure 量（和画的是同一套排版）。汉字逐字可断，其余按词（连着后面的空格）断；
//! 一个词比一整行还宽时逐字断。单位全是排版单位（逻辑像素）。

use crate::{
    markdown::{Mark, wide},
    measure::Measure,
};

/// 一行里的一段：从 x 起，同一种记号。
#[derive(Clone, Debug)]
pub struct Seg {
    pub x: f32,
    pub text: String,
    pub mark: Mark,
}

#[derive(Clone, Debug, Default)]
pub struct Lines {
    pub lines: Vec<Vec<Seg>>,
    /// 最宽那行的宽度。
    pub width: f32,
}

/// 每种记号的（字号, 字重）。
pub type Faces<'a> = dyn Fn(Mark) -> (f32, f32) + 'a;

pub fn flow(runs: &[(Mark, String)], max: f32, font: &str, face: &Faces<'_>, m: &mut dyn Measure) -> Lines {
    let mut out = Lines { lines: vec![Vec::new()], width: 0.0 };
    let mut x = 0.0;
    for (mark, text) in runs {
        let (size, weight) = face(*mark);
        for tok in tokens(text) {
            let mut w = m.width(tok, font, size, weight);
            // 放不下就换行；换行后行首的空格不要。
            if x > 0.0 && x + w > max {
                out.width = out.width.max(x);
                out.lines.push(Vec::new());
                x = 0.0;
                if tok.trim().is_empty() {
                    continue;
                }
            }
            if w > max {
                // 一个词比一行还宽：逐字放。
                for (i, c) in tok.char_indices() {
                    let s = &tok[i..i + c.len_utf8()];
                    let cw = m.width(s, font, size, weight);
                    if x > 0.0 && x + cw > max {
                        out.width = out.width.max(x);
                        out.lines.push(Vec::new());
                        x = 0.0;
                    }
                    put(&mut out, x, s, *mark);
                    x += cw;
                }
                w = 0.0;
            } else {
                put(&mut out, x, tok, *mark);
            }
            x += w;
        }
    }
    out.width = out.width.max(x);
    out
}

/// 接到本行最后一段后面（同记号就并成一段，少出几个文字图元）。
fn put(out: &mut Lines, x: f32, s: &str, mark: Mark) {
    let line = out.lines.last_mut().expect("至少一行");
    match line.last_mut() {
        Some(seg) if seg.mark == mark => seg.text.push_str(s),
        _ => line.push(Seg { x, text: s.to_string(), mark }),
    }
}

/// 断行的最小单位：一个宽字，或一个词连着它后面的空格。换行符当空格。
fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    let mut last_space = false;
    for (i, c) in text.char_indices() {
        if wide(c) {
            if let Some(s) = start.take() {
                out.push(&text[s..i]);
            }
            out.push(&text[i..i + c.len_utf8()]);
            last_space = false;
            continue;
        }
        let space = c.is_whitespace();
        // 空格之后来了新词：前一个词（带空格）结束。
        if !space && last_space && let Some(s) = start.take() {
            out.push(&text[s..i]);
        }
        start.get_or_insert(i);
        last_space = space;
    }
    if let Some(s) = start {
        out.push(&text[s..]);
    }
    out
}
